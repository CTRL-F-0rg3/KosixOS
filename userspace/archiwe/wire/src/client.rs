use alloc::vec::Vec;

use rt::ipc::{Endpoint, Msg, Shm};

use crate::proto::*;

pub struct Conn {
    server: Endpoint,
    events: Endpoint,
    pub width: usize,
    pub height: usize,
}

pub struct Surface {
    pub id: u64,
    shm: Shm,
    pub w: i32,
    pub h: i32,
    pub stride: usize,
}

impl Conn {
    pub fn connect(shell: bool) -> Option<Conn> {
        let pid = rt::sys::call0(rt::sys::SYS_GETPID) as u64;
        let events = Endpoint::create(&client_endpoint(pid)).ok()?;
        let server = Endpoint::wait_for(ENDPOINT);
        let r = server.call(&Msg::new(RQ_HELLO, &[if shell { HELLO_SHELL } else { 0 }])).ok()?;
        if r.label != OK {
            events.destroy();
            return None;
        }
        Some(Conn { server, events, width: r.regs[0] as usize, height: r.regs[1] as usize })
    }

    pub fn request(&self, label: u64, regs: &[u64]) -> Option<Msg> {
        let r = self.server.call(&Msg::new(label, regs)).ok()?;
        (r.label == OK).then_some(r)
    }

    pub fn create(&self, role: u64, w: i32, h: i32, min: (i32, i32)) -> Option<Surface> {
        let shm = Shm::create(self.width * self.height * 4)?;
        let min = (min.0 as u32 as u64) | (min.1 as u32 as u64) << 32;
        let r = self.request(RQ_CREATE, &[role, shm.id, w as u64, h as u64, min])?;
        Some(Surface { id: r.regs[0], shm, w, h, stride: self.width })
    }

    pub fn commit(&self, s: &Surface, x: i32, y: i32, w: i32, h: i32) {
        let size = (s.w as u32 as u64) | (s.h as u32 as u64) << 32;
        self.request(RQ_COMMIT, &[s.id, x as u64, y as u64, w as u64, h as u64, size]);
    }

    pub fn input(&self, polish: bool, delay: u64, rate: u64, speed: i32, natural: bool, double_click: u64) {
        self.request(RQ_INPUT, &[polish as u64, delay, rate, speed as u64, natural as u64, double_click]);
    }

    pub fn set_title(&self, s: &Surface, title: &str) {
        let mut regs = [0u64; 6];
        regs[0] = s.id;
        pack_text(title, &mut regs[1..]);
        self.request(RQ_TITLE, &regs);
    }

    pub fn set_icon(&self, s: &Surface, path: &str) {
        let mut regs = [0u64; 6];
        regs[0] = s.id;
        pack_text(path, &mut regs[1..]);
        self.request(RQ_ICON, &regs);
    }

    pub fn icon_of(&self, win: u64) -> Option<alloc::string::String> {
        let r = self.request(RQ_ICON_OF, &[win])?;
        Some(unpack_text(&r.regs)).filter(|p| !p.is_empty())
    }

    pub fn destroy(&self, s: Surface) {
        self.request(RQ_DESTROY, &[s.id]);
    }

    pub fn grab(&self, s: &Surface, level: u64) {
        self.request(RQ_GRAB, &[s.id, level]);
    }

    pub fn cursor(&self, s: &Surface, shape: u64) {
        self.request(RQ_CURSOR, &[s.id, shape]);
    }

    pub fn decor(&self, d: &Decor) {
        self.request(RQ_DECOR, &d.pack());
    }

    pub fn style(&self, s: &Surface, style: WindowStyle) {
        self.request(RQ_STYLE, &[s.id, style.decoration.code(), style.opacity as u64, style.flags]);
    }

    /// Starts moving the window with the pointer; call it from a press in
    /// a title bar the application draws itself.
    pub fn begin_move(&self, s: &Surface) {
        self.request(RQ_MOVE, &[s.id]);
    }

    pub fn action(&self, s: &Surface, action: u64) {
        self.request(RQ_ACTION, &[s.id, action]);
    }

    /// Colours of the system title bar for this window only.
    pub fn window_look(&self, s: &Surface, l: &WindowLook) {
        let p = l.pack();
        self.request(RQ_WINDOW_LOOK, &[s.id, p[0], p[1], p[2], p[3], p[4]]);
    }

    /// Environment only: `win` 0 sets the default for every window,
    /// `OVERRIDE_CLEAR` as value drops a per-window override.
    pub fn set_opacity(&self, win: u64, opacity: Opacity) {
        self.request(RQ_WM, &[WM_OPACITY, win, opacity.pack()]);
    }

    pub fn clear_opacity(&self, win: u64) {
        self.request(RQ_WM, &[WM_OPACITY, win, OVERRIDE_CLEAR]);
    }

    pub fn set_decoration(&self, win: u64, decoration: Option<Decoration>) {
        self.request(RQ_WM, &[WM_DECORATION, win, decoration.map_or(OVERRIDE_CLEAR, Decoration::code)]);
    }

    pub fn look(&self, l: &WindowLook) {
        self.request(RQ_LOOK, &l.pack());
    }

    pub fn area(&self, x: i32, y: i32, w: i32, h: i32, gap: i32) {
        self.request(RQ_AREA, &[x as u64, y as u64, w as u64, h as u64, gap as u64]);
    }

    pub fn bind(&self, index: u64, mods: u8, usage: u16) {
        self.request(RQ_BIND, &[index, mods as u64, usage as u64]);
    }

    pub fn wm(&self, op: u64, win: u64, arg: u64) {
        self.request(RQ_WM, &[op, win, arg]);
    }

    pub fn title_of(&self, win: u64) -> Option<alloc::string::String> {
        let r = self.request(RQ_INFO, &[win])?;
        Some(unpack_text(&r.regs[1..]))
    }

    pub fn windows(&self) -> Vec<(WindowInfo, alloc::string::String)> {
        let mut out = Vec::new();
        let mut index = 0;
        while let Some(r) = self.request(RQ_WINDOWS, &[index]) {
            let info = WindowInfo::unpack(&r.regs);
            out.push((info, self.title_of(info.id).unwrap_or_default()));
            index += 1;
            if index >= r.regs[4] {
                break;
            }
        }
        out
    }

    pub fn wait(&self, timeout_ms: u64) -> Vec<Event> {
        let mut out = Vec::new();
        let first = if timeout_ms == 0 { self.events.try_recv() } else { self.events.recv_timeout(timeout_ms) };
        let Some(m) = first else { return out };
        out.extend(Event::decode(m.label, &m.regs));
        while let Some(m) = self.events.try_recv() {
            out.extend(Event::decode(m.label, &m.regs));
        }
        out
    }
}

impl Surface {
    pub fn buffer(&mut self) -> &mut [u32] {
        self.shm.as_u32_mut()
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        self.w = w.max(1);
        self.h = h.max(1);
    }
}
