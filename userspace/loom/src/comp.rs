use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use rt::dev::{GESTURE_SWIPE_DOWN, GESTURE_SWIPE_LEFT, GESTURE_SWIPE_RIGHT, GESTURE_SWIPE_UP, INPUT_VT, InputEvent};
use rt::gpu::GpuClient;
use rt::ipc::{self, Endpoint, Msg, Shm};
use vise::{Canvas, Color, Image, Rect};
use wire::*;

use crate::chrome::{self, Content, Style};
use crate::cursor::{self, Cursor};
use crate::input::{Event, Input, Key, KeyEvent};
use crate::wm::{self, Dir, Hit, TITLE_H, WinId, Wm};

const FRAME_MS: u64 = 16;
const ALIVE_MS: u64 = 1000;
const DRAG_THRESHOLD: i32 = 4;
const BTN_LEFT: u8 = 0;
const OVERLAY_SOLID_ALPHA: u32 = 0xA0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Drag {
    None,
    Pending { id: WinId, sx: i32, sy: i32, dx: i32, dy: i32 },
    Move { id: WinId, dx: i32, dy: i32, tiled: bool },
    Resize { id: WinId, edges: u8, start: Rect, sx: i32, sy: i32 },
    Ratio { path_len: usize, path: [bool; 16], vertical: bool, area: Rect },
    App { id: WinId },
    Overlay,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Grab {
    Input,
    Lock,
    Relative,
}

struct Client {
    events: Endpoint,
}

struct Surface {
    owner: u64,
    role: u64,
    shm: Shm,
    front: Vec<u32>,
    buf: (i32, i32),
    cursor: Cursor,
}

impl Surface {
    fn latch(&mut self, rect: Rect, stride: i32) {
        let src = self.shm.as_u32();
        let rows = (src.len().min(self.front.len()) / stride as usize) as i32;
        let r = rect.intersect(&Rect::new(0, 0, stride, rows));
        for y in r.y..r.bottom() {
            let o = (y * stride + r.x) as usize;
            self.front[o..o + r.w as usize].copy_from_slice(&src[o..o + r.w as usize]);
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Snap {
    id: WinId,
    rect: Rect,
    alpha: u8,
    focused: bool,
    hover: bool,
    opacity: u8,
    header: i32,
    title: alloc::string::String,
}

struct Bind {
    owner: u64,
    index: u64,
    mods: u8,
    usage: u16,
}

pub struct Comp {
    gpu: GpuClient,
    ep: Endpoint,
    screen: Rect,
    scene: Vec<u32>,
    backdrop: Image,
    decor: Decor,
    look: Option<WindowLook>,
    opacity: Opacity,
    wm: Wm,
    input: Input,
    clients: BTreeMap<u64, Client>,
    surfaces: BTreeMap<WinId, Surface>,
    next_surface: WinId,
    shell: Option<u64>,
    background: Option<WinId>,
    overlay: Option<WinId>,
    grab: Option<(WinId, Grab)>,
    binds: Vec<Bind>,
    drag: Drag,
    drop_target: Option<Rect>,
    cursor: Cursor,
    cursor_at: Rect,
    on_overlay: bool,
    hover_buttons: Option<WinId>,
    hover_app: Option<WinId>,
    damage: Vec<Rect>,
    fb_damage: Vec<Rect>,
    snaps: Vec<Snap>,
    configured: BTreeMap<WinId, (i32, i32, u64)>,
    state: State,
    windows_seen: u64,
    last_click: (u64, i32, i32),
    double_click: u64,
    logo_tap: bool,
    alive_at: u64,
}

fn pack_mods(k: &KeyEvent) -> u8 {
    let m = k.mods;
    let mut bits = m.bits();
    if m.altgr {
        bits |= MOD_ALTGR;
    }
    if m.caps {
        bits |= MOD_CAPS;
    }
    bits
}

impl Comp {
    pub fn new(mut gpu: GpuClient, ep: Endpoint) -> Self {
        let (w, h) = (gpu.width as i32, gpu.height as i32);
        let screen = Rect::new(0, 0, w, h);
        gpu.buffer().fill(0xFF00_0000);
        let area = Rect::new(10, 40, w - 20, h - 50);
        Comp {
            gpu,
            ep,
            screen,
            scene: vec![0xFF10_0C1C; (w * h) as usize],
            backdrop: Image::new(w, h, 0xFF10_0C1C),
            decor: Decor {
                glass: 0xC81E_1830,
                surface: 0xFF2A_2240,
                border: 0x40FF_FFFF,
                text: 0xFFF0_ECFA,
                text_dim: 0xFFA8_A0C0,
                shadow: 0xFF00_0000,
                close: 0xFFFF_5F57,
                minimize: 0xFFFE_BC2E,
                maximize: 0xFF28_C840,
                accent: 0xFF8B_5CF6,
                idle: 0x2EFF_FFFF,
                radius: 14,
                blur: 26,
                flags: DECOR_SHADOWS | DECOR_ANIMATIONS,
            },
            look: None,
            opacity: Opacity::OPAQUE,
            wm: Wm::new(area, 10, false),
            input: Input::new(w, h),
            clients: BTreeMap::new(),
            surfaces: BTreeMap::new(),
            next_surface: 1,
            shell: None,
            background: None,
            overlay: None,
            grab: None,
            binds: Vec::new(),
            drag: Drag::None,
            drop_target: None,
            cursor: Cursor::Arrow,
            cursor_at: Rect::default(),
            on_overlay: false,
            hover_buttons: None,
            hover_app: None,
            damage: vec![screen],
            fb_damage: Vec::new(),
            snaps: Vec::new(),
            configured: BTreeMap::new(),
            state: State::default(),
            windows_seen: 0,
            last_click: (0, -100, -100),
            double_click: 400,
            logo_tap: false,
            alive_at: 0,
        }
    }

    fn damage(&mut self, r: Rect) {
        let r = r.intersect(&self.screen);
        if !r.is_empty() {
            self.damage.push(r);
        }
    }

    fn damage_all(&mut self) {
        self.damage.push(self.screen);
    }

    fn send(&self, pid: u64, label: u64, regs: &[u64]) {
        if let Some(c) = self.clients.get(&pid) {
            c.events.send(&Msg::new(label, regs));
        }
    }

    fn send_surface(&self, id: WinId, label: u64, regs: &[u64]) {
        if let Some(s) = self.surfaces.get(&id) {
            let mut all = [0u64; 6];
            all[0] = id as u64;
            all[1..1 + regs.len()].copy_from_slice(regs);
            self.send(s.owner, label, &all[..1 + regs.len()]);
        }
    }

    fn to_shell(&self, label: u64, regs: &[u64]) {
        if let Some(pid) = self.shell {
            self.send(pid, label, regs);
        }
    }

    pub fn serve(&mut self, now: u64) {
        while let Some(msg) = self.ep.try_recv() {
            let reply = self.request(&msg, now);
            ipc::reply(&reply);
        }
        if now >= self.alive_at {
            self.alive_at = now + ALIVE_MS;
            let dead: Vec<u64> = self.clients.keys().copied().filter(|pid| Endpoint::lookup(&client_endpoint(*pid)).is_none()).collect();
            for pid in dead {
                self.drop_client(pid, now);
            }
        }
    }

    fn drop_client(&mut self, pid: u64, now: u64) {
        self.clients.remove(&pid);
        if self.shell == Some(pid) {
            self.shell = None;
            self.look = None;
            self.damage_all();
        }
        self.binds.retain(|b| b.owner != pid);
        let owned: Vec<WinId> = self.surfaces.iter().filter(|(_, s)| s.owner == pid).map(|(id, _)| *id).collect();
        for id in owned {
            self.destroy(id, now);
        }
    }

    fn is_shell(&self, msg: &Msg) -> bool {
        self.shell == Some(msg.sender)
    }

    fn owns(&self, msg: &Msg, id: WinId) -> bool {
        self.surfaces.get(&id).is_some_and(|s| s.owner == msg.sender)
    }

    fn restyle(&mut self, id: WinId, now: u64, change: impl FnOnce(&mut wm::Window)) {
        if let Some(r) = self.wm.get(id).map(|w| w.rect) {
            self.damage(chrome::bounds(r));
        }
        self.wm.restyle(id, now, change);
        if let Some(r) = self.wm.get(id).map(|w| w.rect) {
            self.damage(chrome::bounds(r));
        }
    }

    fn begin_client_move(&mut self, id: WinId) {
        if self.drag != (Drag::App { id }) {
            return;
        }
        let Some(rect) = self.wm.get(id).map(|w| w.rect) else { return };
        let (x, y) = (self.input.x, self.input.y);
        self.app_pointer(id, wire::Pointer::Up { x, y, button: BTN_LEFT });
        self.drag = Drag::Pending { id, sx: x, sy: y, dx: x - rect.x, dy: y - rect.y };
    }

    fn client_action(&mut self, id: WinId, action: u64, now: u64) {
        match action {
            ACTION_MINIMIZE => self.wm.minimize(id),
            ACTION_MAXIMIZE => self.wm.toggle_maximize(id, now),
            ACTION_CLOSE => self.send_surface(id, EV_CLOSE, &[]),
            _ => {}
        }
        self.damage_all();
    }

    fn request(&mut self, msg: &Msg, now: u64) -> Msg {
        let r = msg.regs;
        let ok = |regs: &[u64]| msg.reply_to(OK, regs);
        let err = || msg.reply_to(ERR, &[]);
        if msg.label != RQ_HELLO && !self.clients.contains_key(&msg.sender) {
            return err();
        }
        match msg.label {
            RQ_HELLO => {
                let Some(events) = Endpoint::lookup(&client_endpoint(msg.sender)) else { return err() };
                if r[0] & HELLO_SHELL != 0 {
                    if let Some(old) = self.shell.filter(|p| *p != msg.sender && Endpoint::lookup(&client_endpoint(*p)).is_none()) {
                        self.drop_client(old, now);
                    }
                    if self.shell.is_some_and(|p| p != msg.sender && self.clients.contains_key(&p)) {
                        return err();
                    }
                    self.shell = Some(msg.sender);
                    self.state = State { focused: u64::MAX, ..State::default() };
                }
                self.clients.insert(msg.sender, Client { events });
                ok(&[self.screen.w as u64, self.screen.h as u64])
            }
            RQ_CREATE => match self.create(msg.sender, r, now) {
                Some(id) => ok(&[id as u64]),
                None => err(),
            },
            RQ_COMMIT => {
                let id = r[0] as WinId;
                let Some(s) = self.surfaces.get_mut(&id) else { return err() };
                if s.owner != msg.sender {
                    return err();
                }
                s.buf = ((r[5] as u32 as i32).max(0), ((r[5] >> 32) as u32 as i32).max(0));
                let rect = Rect::new(r[1] as i32, r[2] as i32, r[3] as i32, r[4] as i32);
                s.latch(rect, self.screen.w);
                self.committed(id, rect);
                ok(&[])
            }
            RQ_TITLE => {
                let id = r[0] as WinId;
                if self.surfaces.get(&id).is_none_or(|s| s.owner != msg.sender) {
                    return err();
                }
                if let Some(w) = self.wm.get_mut(id) {
                    w.title = unpack_text(&r[1..]);
                }
                ok(&[])
            }
            RQ_ICON => {
                let id = r[0] as WinId;
                if self.surfaces.get(&id).is_none_or(|s| s.owner != msg.sender) {
                    return err();
                }
                if let Some(w) = self.wm.get_mut(id) {
                    w.icon = unpack_text(&r[1..]);
                }
                ok(&[])
            }
            RQ_ICON_OF => {
                let Some(w) = self.wm.get(r[0] as WinId) else { return err() };
                let mut regs = [0u64; 6];
                pack_text(&w.icon, &mut regs);
                ok(&regs)
            }
            RQ_DESTROY => {
                let id = r[0] as WinId;
                if self.surfaces.get(&id).is_none_or(|s| s.owner != msg.sender) {
                    return err();
                }
                self.destroy(id, now);
                ok(&[])
            }
            RQ_GRAB => {
                let id = r[0] as WinId;
                if self.surfaces.get(&id).is_none_or(|s| s.owner != msg.sender) {
                    return err();
                }
                let grab = match r[1] {
                    GRAB_NONE => None,
                    GRAB_INPUT => Some((id, Grab::Input)),
                    GRAB_RELATIVE => Some((id, Grab::Relative)),
                    _ => Some((id, Grab::Lock)),
                };
                self.set_grab(grab);
                self.logo_tap = false;
                ok(&[])
            }
            RQ_CURSOR => {
                let shape = match r[1] {
                    CURSOR_HAND => Cursor::Hand,
                    CURSOR_TEXT => Cursor::Text,
                    _ => Cursor::Arrow,
                };
                match self.surfaces.get_mut(&(r[0] as WinId)) {
                    Some(s) if s.owner == msg.sender => {
                        s.cursor = shape;
                        let (x, y) = (self.input.x, self.input.y);
                        self.hover(x, y, now);
                        ok(&[])
                    }
                    _ => err(),
                }
            }
            RQ_STYLE => {
                let id = r[0] as WinId;
                if !self.owns(msg, id) {
                    return err();
                }
                let style = WindowStyle { decoration: Decoration::from_code(r[1]), opacity: r[2].min(255) as u8, flags: r[3] };
                self.restyle(id, now, |w| w.style = style);
                ok(&[])
            }
            RQ_MOVE => {
                let id = r[0] as WinId;
                if !self.owns(msg, id) {
                    return err();
                }
                self.begin_client_move(id);
                ok(&[])
            }
            RQ_ACTION => {
                let id = r[0] as WinId;
                if !self.owns(msg, id) {
                    return err();
                }
                self.client_action(id, r[1], now);
                ok(&[])
            }
            RQ_WINDOW_LOOK => {
                let id = r[0] as WinId;
                if !self.owns(msg, id) {
                    return err();
                }
                let look = WindowLook::unpack(&r[1..6]);
                self.restyle(id, now, |w| w.look = Some(look));
                ok(&[])
            }
            RQ_LOOK if self.is_shell(msg) => {
                self.look = Some(WindowLook::unpack(&r[..5]));
                self.damage_all();
                ok(&[])
            }
            RQ_DECOR if self.is_shell(msg) => {
                let d = Decor::unpack(&r);
                if d.blur != self.decor.blur {
                    self.decor = d;
                    self.refresh_backdrop();
                }
                self.decor = d;
                wm::configure(d.flags & DECOR_ANIMATIONS != 0, d.flags & DECOR_BUTTONS_RIGHT != 0);
                self.damage_all();
                ok(&[])
            }
            RQ_AREA if self.is_shell(msg) => {
                let area = Rect::new(r[0] as i32, r[1] as i32, r[2] as i32, r[3] as i32).intersect(&self.screen);
                if !area.is_empty() {
                    self.wm.set_area(area, r[4] as i32, now);
                    self.damage_all();
                }
                ok(&[])
            }
            RQ_BIND => {
                let owner = msg.sender;
                if r[0] == BIND_CLEAR {
                    self.binds.retain(|b| b.owner != owner);
                } else {
                    let (mods, usage) = (r[1] as u8, r[2] as u16);
                    self.binds.retain(|b| !(b.mods == mods && b.usage == usage));
                    self.binds.push(Bind { owner, index: r[0], mods, usage });
                }
                ok(&[])
            }
            RQ_WM if self.is_shell(msg) => {
                self.wm_op(r[0], r[1] as WinId, r[2], now);
                ok(&[])
            }
            RQ_INFO => {
                let Some(w) = self.wm.get(r[0] as WinId) else { return err() };
                let mut regs = [0u64; 6];
                regs[0] = w.owner;
                pack_text(&w.title, &mut regs[1..]);
                ok(&regs)
            }
            RQ_WINDOWS if self.is_shell(msg) => {
                let focused = self.wm.focused();
                let mut live = self.wm.windows.iter().filter(|w| w.closing.is_none());
                let total = self.wm.windows.iter().filter(|w| w.closing.is_none()).count();
                let Some(w) = live.nth(r[0] as usize) else { return err() };
                let info = WindowInfo {
                    id: w.id as u64,
                    owner: w.owner,
                    workspace: w.workspace,
                    focused: focused == Some(w.id),
                    minimized: w.minimized,
                    maximized: w.maximized,
                };
                let regs = info.pack();
                ok(&[regs[0], regs[1], regs[2], regs[3], total as u64])
            }
            RQ_INPUT if self.is_shell(msg) => {
                self.input.configure(r[0] != 0, r[1], r[2]);
                self.input.configure_pointer(r[3] as i32, r[4] != 0);
                self.double_click = r[5].clamp(100, 2000);
                ok(&[])
            }
            _ => err(),
        }
    }

    fn create(&mut self, owner: u64, r: [u64; 6], now: u64) -> Option<WinId> {
        let len = self.screen.w as usize * self.screen.h as usize * 4;
        let shm = Shm::map(r[1], len)?;
        let id = self.next_surface;
        self.next_surface += 1;
        let (w, h) = (r[2] as i32, r[3] as i32);
        let min = (r[4] as u32 as i32, (r[4] >> 32) as u32 as i32);
        let role = r[0];
        self.surfaces.insert(id, Surface { owner, role, front: vec![0; shm.as_u32().len()], shm, buf: (0, 0), cursor: Cursor::Arrow });
        match role {
            ROLE_BACKGROUND => {
                if let Some(old) = self.background.replace(id) {
                    self.surfaces.remove(&old);
                }
            }
            ROLE_OVERLAY => {
                if let Some(old) = self.overlay.replace(id) {
                    self.surfaces.remove(&old);
                }
            }
            _ => {
                self.wm.open(id, owner, (w.max(1), h.max(1) + TITLE_H), (min.0.max(120), min.1.max(60) + TITLE_H), now);
                self.drag = Drag::None;
            }
        }
        Some(id)
    }

    fn set_grab(&mut self, grab: Option<(WinId, Grab)>) {
        let relative = grab.is_some_and(|g| g.1 == Grab::Relative);
        if relative != self.input.relative {
            self.input.relative = relative;
            self.fb_damage.push(self.cursor_at);
        }
        self.grab = grab;
    }

    /// Gives the pointer back from a game holding it.
    fn release_relative(&mut self) {
        if self.grab.is_some_and(|g| g.1 == Grab::Relative) {
            self.set_grab(None);
        }
    }

    fn destroy(&mut self, id: WinId, now: u64) {
        if self.grab.is_some_and(|g| g.0 == id) {
            self.set_grab(None);
        }
        if self.hover_app == Some(id) {
            self.hover_app = None;
        }
        if matches!(self.drag, Drag::App { id: d } | Drag::Move { id: d, .. } | Drag::Resize { id: d, .. } | Drag::Pending { id: d, .. } if d == id) {
            self.drag = Drag::None;
        }
        if self.background == Some(id) {
            self.background = None;
            self.surfaces.remove(&id);
            self.damage_all();
        } else if self.overlay == Some(id) {
            self.overlay = None;
            self.on_overlay = false;
            self.surfaces.remove(&id);
            self.damage_all();
        } else if self.wm.get(id).is_some_and(|w| w.closing.is_none()) {
            self.wm.close(id, now);
        } else if self.wm.get(id).is_none() {
            self.surfaces.remove(&id);
        }
    }

    fn committed(&mut self, id: WinId, rect: Rect) {
        if self.background == Some(id) {
            if rect.intersect(&self.screen) == self.screen {
                self.refresh_backdrop();
                self.damage_all();
            } else {
                self.damage(rect);
            }
        } else if self.overlay == Some(id) {
            self.damage(rect);
        } else if let Some(w) = self.wm.get(id)
            && w.workspace == self.wm.current
            && !w.minimized
        {
            let area = w.content();
            let r = Rect::new(area.x + rect.x, area.y + rect.y, rect.w, rect.h).intersect(&area);
            self.damage(r);
        }
    }

    fn refresh_backdrop(&mut self) {
        let (w, h) = (self.screen.w, self.screen.h);
        let Some(bg) = self.background.and_then(|id| self.surfaces.get(&id)) else { return };
        let pixels = bg.front[..(w * h) as usize].iter().map(|p| p | 0xFF00_0000).collect();
        let img = Image { width: w, height: h, pixels };
        self.backdrop = vise::blur::frosted(&img, self.decor.blur as i32);
    }

    fn environment_override(&mut self, op: u64, win: WinId, arg: u64, now: u64) {
        let clear = arg == OVERRIDE_CLEAR;
        match op {
            WM_OPACITY if win == 0 => self.opacity = Opacity::unpack(arg),
            WM_OPACITY => self.restyle(win, now, |w| w.opacity_override = (!clear).then(|| Opacity::unpack(arg))),
            _ => self.restyle(win, now, |w| w.decoration_override = (!clear).then(|| Decoration::from_code(arg))),
        }
        self.damage_all();
    }

    fn wm_op(&mut self, op: u64, win: WinId, arg: u64, now: u64) {
        if matches!(op, WM_OPACITY | WM_DECORATION) {
            self.environment_override(op, win, arg, now);
            return;
        }
        let target = if win == 0 { self.wm.focused() } else { Some(win) };
        let dir = match arg {
            DIR_LEFT => Dir::Left,
            DIR_RIGHT => Dir::Right,
            DIR_UP => Dir::Up,
            _ => Dir::Down,
        };
        match op {
            WM_CLOSE => {
                if let Some(id) = target {
                    self.send_surface(id, EV_CLOSE, &[]);
                }
            }
            WM_MINIMIZE => {
                if let Some(id) = target {
                    self.wm.minimize(id);
                }
            }
            WM_RESTORE => {
                if let Some(id) = target
                    && let Some(ws) = self.wm.get(id).map(|w| w.workspace)
                {
                    if ws != self.wm.current {
                        self.wm.switch(ws, now);
                    }
                    self.wm.restore(id, now);
                    self.wm.focus(id);
                }
            }
            WM_FOCUS => {
                if let Some(id) = target {
                    self.wm.focus(id);
                }
            }
            WM_MAXIMIZE => {
                if let Some(id) = target {
                    self.wm.toggle_maximize(id, now);
                }
            }
            WM_FLOAT => {
                if let Some(id) = target {
                    self.wm.toggle_floating(id, now);
                }
            }
            WM_ORIENT => {
                if let Some(id) = target {
                    self.wm.toggle_orientation(id, now);
                }
            }
            WM_WORKSPACE => {
                let n = arg as usize;
                if n < wm::WORKSPACES && n != self.wm.current {
                    self.wm.switch(n, now);
                }
            }
            WM_SEND => {
                if let Some(id) = target
                    && (arg as usize) < wm::WORKSPACES
                {
                    self.wm.send(id, arg as usize, now);
                }
            }
            WM_TILING => {
                let on = match arg {
                    TILING_ON => true,
                    TILING_OFF => false,
                    _ => !self.wm.ws().tiling,
                };
                self.wm.set_tiling(on, now);
            }
            WM_FOCUS_DIR => {
                if let Some(id) = target
                    && let Some(n) = self.wm.neighbor(id, dir)
                {
                    self.wm.focus(n);
                }
            }
            WM_SNAP => {
                if let Some(id) = target {
                    self.wm.snap(id, dir, now);
                }
            }
            WM_CYCLE => {
                let ids = self.wm.stacking();
                if let Some(&first) = ids.iter().find(|id| self.wm.get(**id).is_some_and(|w| w.closing.is_none()))
                    && ids.len() > 1
                {
                    self.wm.focus(first);
                }
            }
            _ => {}
        }
        self.damage_all();
    }

    pub fn feed(&mut self, events: &[InputEvent], now: u64) {
        for ev in events {
            if ev.kind == INPUT_VT {
                self.input.reset_keys();
                self.logo_tap = false;
                if ev.value != 0 {
                    self.damage_all();
                    self.fb_damage.push(self.screen);
                }
                continue;
            }
            self.input.feed(ev, now);
        }
        self.input.flush_pending();
        self.input.tick(now);
        for e in self.input.drain() {
            match e {
                Event::Motion { x, y } => self.motion(x, y, now),
                Event::Relative { dx, dy } => {
                    if let Some((id, Grab::Relative)) = self.grab {
                        self.send_surface(id, EV_POINTER, &wire::Pointer::Relative { dx, dy }.pack());
                    }
                }
                Event::Button { button, pressed: true } => self.press(button, now),
                Event::Button { button, pressed: false } => self.release(button, now),
                Event::Scroll { dy, dx } => self.scroll(dy, dx),
                Event::Gesture { kind } => self.gesture(kind, now),
                Event::Key(k) => self.key(&k),
            }
        }
    }

    fn key(&mut self, ev: &KeyEvent) {
        let locked = self.grab.is_some_and(|g| g.1 == Grab::Lock);
        if ev.key == Key::Logo {
            if ev.pressed {
                self.logo_tap = true;
            } else if core::mem::take(&mut self.logo_tap) && !locked {
                self.release_relative();
                self.to_shell(EV_SUPER, &[]);
            }
            return;
        }
        if ev.pressed {
            self.logo_tap = false;
        }
        let usage = ev.usage;
        if !locked && ev.pressed && (!ev.repeat || matches!(ev.key, Key::Left | Key::Right | Key::Up | Key::Down)) {
            let bits = ev.mods.bits();
            if let Some(b) = self.binds.iter().find(|b| b.mods == bits && b.usage == usage) {
                let (owner, index) = (b.owner, b.index);
                self.release_relative();
                self.send(owner, EV_BIND, &[index]);
                return;
            }
        }
        let target = match self.grab {
            Some((id, _)) => Some(id),
            None => self.wm.focused(),
        };
        if let Some(id) = target {
            let key = wire::Key { usage, pressed: ev.pressed, repeat: ev.repeat, text: ev.text, mods: pack_mods(ev) };
            self.send_surface(id, EV_KEY, &key.pack());
        }
    }

    fn overlay_hit(&self, x: i32, y: i32) -> bool {
        if self.grab.is_some() {
            return true;
        }
        let Some(s) = self.overlay.and_then(|id| self.surfaces.get(&id)) else { return false };
        if !self.screen.contains(x, y) {
            return false;
        }
        s.front.get((y * self.screen.w + x) as usize).is_some_and(|p| p >> 24 >= OVERLAY_SOLID_ALPHA)
    }

    fn to_overlay(&self, ev: wire::Pointer) {
        let target = match self.grab {
            Some((id, _)) => Some(id),
            None => self.overlay,
        };
        if let Some(id) = target {
            self.send_surface(id, EV_POINTER, &ev.pack());
        }
    }

    fn app_pointer(&self, id: WinId, ev: wire::Pointer) {
        let Some(w) = self.wm.get(id) else { return };
        let a = w.content();
        let local = match ev {
            wire::Pointer::Move { x, y, held } => wire::Pointer::Move { x: x - a.x, y: y - a.y, held },
            wire::Pointer::Down { x, y, button, double } => wire::Pointer::Down { x: x - a.x, y: y - a.y, button, double },
            wire::Pointer::Up { x, y, button } => wire::Pointer::Up { x: x - a.x, y: y - a.y, button },
            wire::Pointer::Scroll { x, y, dy, dx } => wire::Pointer::Scroll { x: x - a.x, y: y - a.y, dy, dx },
            other => other,
        };
        self.send_surface(id, EV_POINTER, &local.pack());
    }

    fn motion(&mut self, x: i32, y: i32, now: u64) {
        match self.drag {
            Drag::Pending { id, sx, sy, dx, dy } => {
                if (x - sx).abs() + (y - sy).abs() >= DRAG_THRESHOLD {
                    let maximized = self.wm.get(id).is_some_and(|w| w.maximized);
                    let tiled = self.wm.get(id).is_some_and(|w| self.wm.is_tiled(w));
                    let mut dx = dx;
                    if maximized {
                        let size = self.wm.get(id).map(|w| w.float_rect).unwrap_or_default();
                        if let Some(w) = self.wm.get_mut(id) {
                            w.maximized = false;
                        }
                        dx = dx * size.w / self.wm.area.w.max(1);
                        self.wm.place(id, Rect::new(x - dx, y - dy, size.w, size.h));
                        self.wm.relayout(now, true);
                    }
                    if tiled && let Some(w) = self.wm.get_mut(id) {
                        w.dragging = true;
                    }
                    self.drag = Drag::Move { id, dx, dy, tiled: tiled && !maximized };
                    self.motion(x, y, now);
                }
            }
            Drag::Move { id, dx, dy, tiled } => {
                self.cursor = Cursor::Move;
                let Some(cur) = self.wm.get(id).map(|w| w.rect) else {
                    self.drag = Drag::None;
                    return;
                };
                let area = self.wm.area;
                let ny = (y - dy).clamp(area.y.min(self.screen.y + 30), area.bottom() - TITLE_H);
                let r = Rect::new(x - dx, ny, cur.w, cur.h);
                if tiled {
                    if let Some(w) = self.wm.get_mut(id) {
                        w.rect = r;
                    }
                    let target = self.wm.tile_at(x, y, id).map(|t| t.1);
                    if target != self.drop_target {
                        for t in [self.drop_target, target].into_iter().flatten() {
                            self.damage(t.outset(4));
                        }
                        self.drop_target = target;
                    }
                } else {
                    self.wm.place(id, r);
                }
            }
            Drag::Resize { id, edges, start, sx, sy } => {
                let (dx, dy) = (x - sx, y - sy);
                let (mw, mh) = self.wm.get(id).map(|w| w.min).unwrap_or((200, 150));
                let top = self.wm.area.y;
                let mut r = start;
                if edges & wm::RESIZE_L != 0 {
                    let nx = (start.x + dx).min(start.right() - mw);
                    r.w = start.right() - nx;
                    r.x = nx;
                }
                if edges & wm::RESIZE_R != 0 {
                    r.w = (start.w + dx).max(mw);
                }
                if edges & wm::RESIZE_T != 0 {
                    let ny = (start.y + dy).min(start.bottom() - mh).max(top);
                    r.h = start.bottom() - ny;
                    r.y = ny;
                }
                if edges & wm::RESIZE_B != 0 {
                    r.h = (start.h + dy).max(mh);
                }
                self.wm.place(id, r);
            }
            Drag::Ratio { path_len, path, vertical, area } => {
                let ratio = if vertical { (x - area.x) * 1000 / area.w.max(1) } else { (y - area.y) * 1000 / area.h.max(1) };
                self.wm.set_ratio(&path[..path_len], ratio, now);
                self.damage(area.outset(chrome::SHADOW_PAD));
            }
            Drag::App { id } => self.app_pointer(id, wire::Pointer::Move { x, y, held: true }),
            Drag::Overlay => self.to_overlay(wire::Pointer::Move { x, y, held: true }),
            Drag::None => self.hover(x, y, now),
        }
    }

    fn leave_app(&mut self) {
        if let Some(old) = self.hover_app.take() {
            self.app_pointer(old, wire::Pointer::Leave);
        }
    }

    fn hover(&mut self, x: i32, y: i32, _now: u64) {
        if self.overlay_hit(x, y) {
            self.leave_app();
            self.hover_buttons = None;
            self.on_overlay = true;
            self.to_overlay(wire::Pointer::Move { x, y, held: false });
            let id = self.grab.map(|g| g.0).or(self.overlay);
            self.cursor = id.and_then(|id| self.surfaces.get(&id)).map_or(Cursor::Arrow, |s| s.cursor);
            return;
        }
        if core::mem::take(&mut self.on_overlay) {
            self.to_overlay(wire::Pointer::Leave);
        }
        let mut cursor = Cursor::Arrow;
        let hit = self.wm.hit(x, y);
        self.hover_buttons = match hit {
            Some(Hit::Close(id) | Hit::Minimize(id) | Hit::Maximize(id)) => Some(id),
            _ => None,
        };
        match hit {
            Some(Hit::Resize(_, e)) => {
                cursor = match e {
                    wm::RESIZE_L | wm::RESIZE_R => Cursor::ResizeH,
                    wm::RESIZE_T | wm::RESIZE_B => Cursor::ResizeV,
                    e if e == wm::RESIZE_L | wm::RESIZE_T || e == wm::RESIZE_R | wm::RESIZE_B => Cursor::ResizeNwse,
                    _ => Cursor::ResizeNesw,
                }
            }
            None => {
                if let Some(h) = self.handle_at(x, y) {
                    cursor = if h.vertical { Cursor::ResizeH } else { Cursor::ResizeV };
                }
            }
            _ => {}
        }
        let content = match hit {
            Some(Hit::Content(id)) => Some(id),
            _ => None,
        };
        if content != self.hover_app {
            self.leave_app();
            self.hover_app = content;
        }
        if let Some(id) = content {
            cursor = self.surfaces.get(&id).map_or(Cursor::Arrow, |s| s.cursor);
            self.app_pointer(id, wire::Pointer::Move { x, y, held: false });
        }
        self.cursor = cursor;
    }

    fn handle_at(&self, x: i32, y: i32) -> Option<wm::Handle> {
        if !self.wm.ws().tiling {
            return None;
        }
        self.wm.tile_layout().1.into_iter().find(|h| h.rect.outset(2).contains(x, y))
    }

    fn press(&mut self, button: u8, now: u64) {
        let (x, y) = (self.input.x, self.input.y);
        self.logo_tap = false;
        let double = button == BTN_LEFT && now - self.last_click.0 < self.double_click && (x - self.last_click.1).abs() < 5 && (y - self.last_click.2).abs() < 5;
        if button == BTN_LEFT {
            self.last_click = if double { (0, -100, -100) } else { (now, x, y) };
        }
        if self.overlay_hit(x, y) {
            self.drag = Drag::Overlay;
            self.to_overlay(wire::Pointer::Down { x, y, button, double });
            return;
        }
        match self.wm.hit(x, y) {
            Some(hit) => {
                let id = match hit {
                    Hit::Close(id) | Hit::Minimize(id) | Hit::Maximize(id) | Hit::Title(id) | Hit::Content(id) | Hit::Resize(id, _) => id,
                };
                self.wm.focus(id);
                let rect = self.wm.get(id).map(|w| w.rect).unwrap_or_default();
                let modifier = self.input.kb.mods.logo || self.input.kb.mods.alt;
                match hit {
                    _ if button != BTN_LEFT => {
                        if let Hit::Content(id) = hit {
                            self.app_pointer(id, wire::Pointer::Down { x, y, button, double: false });
                        }
                    }
                    Hit::Close(id) => self.send_surface(id, EV_CLOSE, &[]),
                    Hit::Minimize(id) => self.wm.minimize(id),
                    Hit::Maximize(id) => self.wm.toggle_maximize(id, now),
                    Hit::Title(id) if double => {
                        self.drag = Drag::None;
                        self.wm.toggle_maximize(id, now);
                    }
                    Hit::Title(id) => self.drag = Drag::Pending { id, sx: x, sy: y, dx: x - rect.x, dy: y - rect.y },
                    Hit::Content(id) if modifier => self.drag = Drag::Pending { id, sx: x, sy: y, dx: x - rect.x, dy: y - rect.y },
                    Hit::Content(id) => {
                        self.drag = Drag::App { id };
                        self.app_pointer(id, wire::Pointer::Down { x, y, button, double });
                    }
                    Hit::Resize(id, edges) => self.drag = Drag::Resize { id, edges, start: rect, sx: x, sy: y },
                }
            }
            None => {
                if let Some(h) = self.handle_at(x, y) {
                    let mut path = [false; 16];
                    let n = h.path.len().min(16);
                    path[..n].copy_from_slice(&h.path[..n]);
                    self.drag = Drag::Ratio { path_len: n, path, vertical: h.vertical, area: h.area };
                }
            }
        }
    }

    fn release(&mut self, button: u8, now: u64) {
        let (x, y) = (self.input.x, self.input.y);
        let drag = core::mem::replace(&mut self.drag, Drag::None);
        match drag {
            Drag::Move { id, tiled: true, .. } => {
                if let Some(w) = self.wm.get_mut(id) {
                    w.dragging = false;
                }
                if let Some((other, _)) = self.wm.tile_at(x, y, id) {
                    self.wm.swap(id, other, now);
                }
                if let Some(t) = self.drop_target.take() {
                    self.damage(t.outset(4));
                }
                self.wm.relayout(now, true);
            }
            Drag::App { id } if button == BTN_LEFT => self.app_pointer(id, wire::Pointer::Up { x, y, button }),
            Drag::Overlay if button == BTN_LEFT => self.to_overlay(wire::Pointer::Up { x, y, button }),
            _ => {
                if matches!(drag, Drag::App { .. } | Drag::Overlay) {
                    self.drag = drag;
                }
                if button != BTN_LEFT {
                    self.release_other(x, y, button);
                }
            }
        }
        if self.drag == Drag::None {
            self.hover(x, y, now);
        }
    }

    /// Right and middle buttons have no drag; their release goes where the
    /// press went: the grabbing window, the overlay or the app under the cursor.
    fn release_other(&mut self, x: i32, y: i32, button: u8) {
        let up = wire::Pointer::Up { x, y, button };
        if self.overlay_hit(x, y) {
            self.to_overlay(up);
        } else if let Some(Hit::Content(id)) = self.wm.hit(x, y) {
            self.app_pointer(id, up);
        }
    }

    fn scroll(&mut self, dy: i32, dx: i32) {
        let (x, y) = (self.input.x, self.input.y);
        if self.overlay_hit(x, y) {
            self.to_overlay(wire::Pointer::Scroll { x, y, dy, dx });
        } else if let Some(Hit::Content(id)) = self.wm.hit(x, y) {
            self.app_pointer(id, wire::Pointer::Scroll { x, y, dy, dx });
        }
    }

    /// Three-finger swipes: sideways change the workspace (the desktop
    /// follows the fingers), up opens the app menu, down minimizes.
    fn gesture(&mut self, kind: u16, now: u64) {
        if self.grab.is_some_and(|g| g.1 == Grab::Lock) {
            return;
        }
        self.release_relative();
        let current = self.wm.current;
        match kind {
            GESTURE_SWIPE_LEFT if current + 1 < wm::WORKSPACES => self.wm.switch(current + 1, now),
            GESTURE_SWIPE_RIGHT if current > 0 => self.wm.switch(current - 1, now),
            GESTURE_SWIPE_UP => self.to_shell(EV_SUPER, &[]),
            GESTURE_SWIPE_DOWN => {
                if let Some(id) = self.wm.focused() {
                    self.wm.minimize(id);
                }
            }
            _ => {}
        }
    }

    pub fn next_wake(&self, now: u64) -> u64 {
        if self.animating(now) {
            return now + FRAME_MS;
        }
        let mut t = self.alive_at.max(now + 1);
        if let Some(v) = self.input.next_deadline() {
            t = t.min(v);
        }
        t
    }

    fn animating(&self, now: u64) -> bool {
        self.wm.animating(now) || matches!(self.drag, Drag::Move { .. } | Drag::Resize { .. })
    }

    fn update(&mut self, now: u64) {
        self.wm.step(now);
        if self.wm.reap(now) {
            let live: Vec<WinId> = self.wm.windows.iter().map(|w| w.id).collect();
            let gone: Vec<WinId> = self.surfaces.iter().filter(|(id, s)| s.role == ROLE_TOPLEVEL && !live.contains(id)).map(|(id, _)| *id).collect();
            for id in gone {
                self.surfaces.remove(&id);
                self.configured.remove(&id);
            }
        }
        let focused = self.wm.focused();
        let ids: Vec<WinId> = self.wm.windows.iter().filter(|w| w.closing.is_none()).map(|w| w.id).collect();
        for id in ids {
            let Some(w) = self.wm.get(id) else { continue };
            let mut flags = 0;
            if focused == Some(id) {
                flags |= CONF_FOCUSED;
            }
            if w.maximized {
                flags |= CONF_MAXIMIZED;
            }
            if self.wm.is_tiled(w) {
                flags |= CONF_TILED;
            }
            let conf = (w.target.w, (w.target.h - w.header()).max(1), flags);
            if self.configured.get(&id) != Some(&conf) {
                self.configured.insert(id, conf);
                self.send_surface(id, EV_CONFIGURE, &[conf.0 as u64, conf.1 as u64, conf.2]);
            }
        }
        let mut occupied = 0u32;
        for w in self.wm.windows.iter().filter(|w| w.closing.is_none()) {
            occupied |= 1 << w.workspace;
        }
        let state = State {
            focused: focused.map_or(0, |id| id as u64),
            workspace: self.wm.current,
            occupied,
            tiling: self.wm.ws().tiling,
            windows: self.wm.windows.iter().filter(|w| w.closing.is_none()).count(),
            floating: focused.and_then(|id| self.wm.get(id)).is_some_and(|w| w.floating || !self.wm.ws().tiling),
        };
        if state != self.state && self.shell.is_some() {
            self.state = state;
            self.to_shell(EV_STATE, &state.pack());
        }
        let seen = self.windows_fingerprint(focused);
        if seen != self.windows_seen && self.shell.is_some() {
            self.windows_seen = seen;
            self.to_shell(EV_WINDOWS, &[]);
        }
    }

    fn windows_fingerprint(&self, focused: Option<WinId>) -> u64 {
        let mut h: u64 = 0xCBF2_9CE4_8422_2325;
        let mut mix = |v: u64| h = (h ^ v).wrapping_mul(0x0100_0000_01B3);
        for w in self.wm.windows.iter().filter(|w| w.closing.is_none()) {
            mix(w.id as u64);
            mix(w.workspace as u64 | (w.minimized as u64) << 32 | (w.maximized as u64) << 33 | ((focused == Some(w.id)) as u64) << 34);
            w.title.bytes().chain(w.icon.bytes()).for_each(|b| mix(b as u64));
        }
        h
    }

    fn collect_damage(&mut self, now: u64) {
        let focused = self.wm.focused();
        let snaps: Vec<Snap> = self
            .wm
            .stacking()
            .into_iter()
            .filter_map(|id| self.wm.get(id))
            .map(|w| Snap {
                id: w.id,
                rect: w.rect,
                alpha: w.alpha(now),
                focused: focused == Some(w.id),
                hover: self.hover_buttons == Some(w.id),
                opacity: w.opacity(focused == Some(w.id), self.opacity),
                header: w.header(),
                title: w.title.clone(),
            })
            .collect();
        let order_changed = snaps.len() != self.snaps.len() || snaps.iter().zip(self.snaps.iter()).any(|(a, b)| a.id != b.id);
        let mut dmg = Vec::new();
        if order_changed {
            for s in self.snaps.iter().chain(snaps.iter()) {
                dmg.push(chrome::bounds(s.rect));
            }
        } else {
            for (a, b) in snaps.iter().zip(self.snaps.iter()) {
                if a != b {
                    if a.rect != b.rect || a.focused != b.focused || a.opacity != b.opacity || a.header != b.header {
                        dmg.push(chrome::bounds(a.rect));
                        dmg.push(chrome::bounds(b.rect));
                    } else {
                        dmg.push(a.rect.outset(2));
                    }
                }
            }
        }
        self.snaps = snaps;
        for r in dmg {
            self.damage(r);
        }
    }

    fn merge(rects: &mut Vec<Rect>, screen: Rect) {
        let total: i64 = rects.iter().map(|r| r.area()).sum();
        if total > screen.area() * 6 / 10 {
            rects.clear();
            rects.push(screen);
            return;
        }
        let mut i = 0;
        while i < rects.len() {
            let mut merged = false;
            for j in i + 1..rects.len() {
                let u = rects[i].union(&rects[j]);
                if rects[i].intersects(&rects[j].outset(16)) || u.area() <= (rects[i].area() + rects[j].area()) * 5 / 4 {
                    rects[i] = u;
                    rects.remove(j);
                    merged = true;
                    break;
                }
            }
            if !merged {
                i += 1;
            }
        }
    }

    fn render(&mut self, now: u64) {
        let mut dmg = core::mem::take(&mut self.damage);
        if dmg.is_empty() {
            return;
        }
        Self::merge(&mut dmg, self.screen);
        let focused = self.wm.focused();
        let order = self.wm.stacking();
        let Comp { scene, backdrop, decor, look, opacity, wm, surfaces, screen, drop_target, hover_buttons, background, overlay, .. } = self;
        let stride = screen.w as usize;
        let bg = background.and_then(|id| surfaces.get(&id));
        let ov = overlay.and_then(|id| surfaces.get(&id));
        let accent = Color(decor.accent);
        let mut c = Canvas::new(scene, screen.w, screen.h).with_backdrop(backdrop);
        for d in dmg.iter() {
            let d = d.intersect(screen);
            match bg {
                Some(s) => {
                    let src = &s.front;
                    for y in d.y..d.bottom() {
                        let o = y as usize * stride + d.x as usize;
                        for (dst, p) in c.row_mut(y, d.x, d.w).iter_mut().zip(&src[o..o + d.w as usize]) {
                            *dst = p | 0xFF00_0000;
                        }
                    }
                }
                None => c.fill_rect(d, Color(0xFF10_0C1C)),
            }
            c.clipped(d, |c| {
                for id in order.iter() {
                    let Some(w) = wm.windows.iter().find(|w| w.id == *id) else { continue };
                    if !chrome::bounds(w.rect).intersects(&d) {
                        continue;
                    }
                    let is_focused = focused == Some(*id);
                    let style = Style {
                        focused: is_focused,
                        hover_buttons: *hover_buttons == Some(*id),
                        tiled: wm.is_tiled(w),
                        now,
                        look: w.look.or(*look),
                        opacity: w.opacity(is_focused, *opacity),
                    };
                    let content = surfaces.get(id).filter(|s| s.buf.0 > 0 && s.buf.1 > 0).map(|s| Content { pixels: &s.front, stride, w: s.buf.0, h: s.buf.1 });
                    chrome::draw(c, w, decor, &style, content);
                }
                if let Some(t) = drop_target {
                    vise::vise! { c =>
                        rect(*t) { radius: decor.radius as i32; fill: accent.with_alpha(50); border: 2, accent.fade(200); }
                    }
                }
                if let Some(s) = ov {
                    c.blit_raw(&s.front, stride, *screen);
                }
            });
        }
        self.fb_damage.extend(dmg);
    }

    fn present(&mut self) {
        let (cx, cy) = (self.input.x, self.input.y);
        let hidden = self.input.relative;
        let cur = if hidden { Rect::new(cx, cy, 0, 0) } else { cursor::cursor_rect(self.cursor, cx, cy) };
        if cur != self.cursor_at {
            self.fb_damage.push(self.cursor_at);
            self.fb_damage.push(cur);
        }
        let mut rects = core::mem::take(&mut self.fb_damage);
        rects.retain(|r| !r.intersect(&self.screen).is_empty());
        if rects.is_empty() {
            return;
        }
        rects.push(cur);
        Self::merge(&mut rects, self.screen);
        let (w, h) = (self.screen.w, self.screen.h);
        let accent = Color(self.decor.accent);
        let fb = self.gpu.buffer();
        for r in rects.iter() {
            let r = r.intersect(&self.screen);
            for y in r.y..r.bottom() {
                let o = (y * w + r.x) as usize;
                fb[o..o + r.w as usize].copy_from_slice(&self.scene[o..o + r.w as usize]);
            }
        }
        if !hidden {
            let mut c = Canvas::new(fb, w, h);
            cursor::draw_cursor(&mut c, self.cursor, cx, cy, accent);
        }
        self.cursor_at = cur;
        for r in rects.iter() {
            let r = r.intersect(&self.screen);
            self.gpu.present(r.x as usize, r.y as usize, r.w as usize, r.h as usize);
        }
    }

    pub fn frame(&mut self, now: u64) {
        self.update(now);
        self.collect_damage(now);
        self.render(now);
        self.present();
    }
}
