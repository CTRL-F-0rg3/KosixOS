use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

use vise::Rect;
use vise::anim::{ease_out_cubic, progress};
use wire::{Decoration, Opacity, WindowLook, WindowStyle};

pub const TITLE_H: i32 = 38;
pub const WORKSPACES: usize = 4;
pub const OPEN_MS: u64 = 190;
pub const CLOSE_MS: u64 = 150;
pub const MOVE_MS: u64 = 210;
pub const EDGE: i32 = 6;

pub type WinId = u32;

static ANIMATIONS: AtomicBool = AtomicBool::new(true);
static BUTTONS_RIGHT: AtomicBool = AtomicBool::new(false);

pub fn configure(animations: bool, buttons_right: bool) {
    ANIMATIONS.store(animations, Ordering::Relaxed);
    BUTTONS_RIGHT.store(buttons_right, Ordering::Relaxed);
}

fn ms(duration: u64) -> u64 {
    if ANIMATIONS.load(Ordering::Relaxed) { duration } else { 0 }
}

pub struct Window {
    pub id: WinId,
    pub owner: u64,
    pub title: String,
    pub icon: String,
    pub size: (i32, i32),
    pub min: (i32, i32),
    pub workspace: usize,
    pub floating: bool,
    pub maximized: bool,
    pub minimized: bool,
    pub float_rect: Rect,
    pub rect: Rect,
    from: Rect,
    pub target: Rect,
    anim_start: u64,
    pub opened: u64,
    pub closing: Option<u64>,
    pub dragging: bool,
    pub style: WindowStyle,
    pub decoration_override: Option<Decoration>,
    pub opacity_override: Option<Opacity>,
    pub look: Option<WindowLook>,
}

impl Window {
    pub fn decoration(&self) -> Decoration {
        self.decoration_override.unwrap_or(self.style.decoration)
    }

    pub fn header(&self) -> i32 {
        if self.decoration() == Decoration::System { TITLE_H } else { 0 }
    }

    pub fn opacity(&self, focused: bool, defaults: Opacity) -> u8 {
        let o = self.opacity_override.unwrap_or(defaults);
        let environment = if focused { o.active } else { o.inactive };
        ((environment as u32 * self.style.opacity as u32 + 127) / 255) as u8
    }

    pub fn alpha(&self, now: u64) -> u8 {
        if let Some(t) = self.closing {
            return (255 - progress(t, now, ms(CLOSE_MS)) * 255 / 1024) as u8;
        }
        (ease_out_cubic(progress(self.opened, now, ms(OPEN_MS))) * 255 / 1024) as u8
    }

    pub fn content(&self) -> Rect {
        let header = self.header();
        Rect::new(self.rect.x, self.rect.y + header, self.rect.w, self.rect.h - header)
    }

    pub fn buttons(&self) -> [(i32, i32); 3] {
        let y = self.rect.y + TITLE_H / 2;
        if BUTTONS_RIGHT.load(Ordering::Relaxed) {
            let r = self.rect.right();
            [(r - 20, y), (r - 60, y), (r - 40, y)]
        } else {
            [(self.rect.x + 20, y), (self.rect.x + 40, y), (self.rect.x + 60, y)]
        }
    }

    pub fn animating(&self, now: u64) -> bool {
        self.closing.is_some() || now < self.opened + ms(OPEN_MS) || (!self.dragging && self.rect != self.target)
    }

    fn step(&mut self, now: u64) {
        if self.dragging || self.rect == self.target {
            return;
        }
        let t = ease_out_cubic(progress(self.anim_start, now, ms(MOVE_MS)));
        self.rect = self.from.lerp(&self.target, t);
    }

    fn retarget(&mut self, target: Rect, now: u64, animate: bool) {
        if !animate {
            self.target = target;
            self.rect = target;
            self.from = target;
            return;
        }
        if target == self.target && (self.rect == target || now < self.anim_start + ms(MOVE_MS)) {
            return;
        }
        self.target = target;
        self.from = self.rect;
        self.anim_start = now;
    }
}

#[derive(Clone, Debug)]
pub enum Tile {
    Leaf(WinId),
    Split { vertical: bool, ratio: i32, a: Box<Tile>, b: Box<Tile> },
}

#[derive(Clone, Debug)]
pub struct Handle {
    pub path: Vec<bool>,
    pub rect: Rect,
    pub vertical: bool,
    pub area: Rect,
}

impl Tile {
    fn contains(&self, id: WinId) -> bool {
        match self {
            Tile::Leaf(w) => *w == id,
            Tile::Split { a, b, .. } => a.contains(id) || b.contains(id),
        }
    }

    fn insert(&mut self, near: WinId, new: WinId, area: Rect, gap: i32) -> bool {
        let mut rects = Vec::new();
        self.layout(area, gap, &mut rects, &mut Vec::new(), &mut Vec::new());
        let leaf_rect = rects.iter().find(|r| r.0 == near).map(|r| r.1).unwrap_or(area);
        self.insert_at(near, new, leaf_rect.w >= leaf_rect.h)
    }

    fn insert_at(&mut self, near: WinId, new: WinId, vertical: bool) -> bool {
        match self {
            Tile::Leaf(w) if *w == near => {
                *self = Tile::Split { vertical, ratio: 500, a: Box::new(Tile::Leaf(near)), b: Box::new(Tile::Leaf(new)) };
                true
            }
            Tile::Leaf(_) => false,
            Tile::Split { a, b, .. } => a.insert_at(near, new, vertical) || b.insert_at(near, new, vertical),
        }
    }

    fn remove(self, id: WinId) -> Option<Tile> {
        match self {
            Tile::Leaf(w) if w == id => None,
            Tile::Leaf(w) => Some(Tile::Leaf(w)),
            Tile::Split { vertical, ratio, a, b } => match (a.remove(id), b.remove(id)) {
                (Some(a), Some(b)) => Some(Tile::Split { vertical, ratio, a: Box::new(a), b: Box::new(b) }),
                (Some(x), None) | (None, Some(x)) => Some(x),
                (None, None) => None,
            },
        }
    }

    pub fn layout(&self, r: Rect, gap: i32, out: &mut Vec<(WinId, Rect)>, handles: &mut Vec<Handle>, path: &mut Vec<bool>) {
        match self {
            Tile::Leaf(id) => out.push((*id, r)),
            Tile::Split { vertical, ratio, a, b } => {
                let (ra, rb, h) = if *vertical {
                    let wa = (r.w - gap) * ratio / 1000;
                    (
                        Rect::new(r.x, r.y, wa, r.h),
                        Rect::new(r.x + wa + gap, r.y, r.w - wa - gap, r.h),
                        Rect::new(r.x + wa, r.y, gap.max(8), r.h),
                    )
                } else {
                    let ha = (r.h - gap) * ratio / 1000;
                    (
                        Rect::new(r.x, r.y, r.w, ha),
                        Rect::new(r.x, r.y + ha + gap, r.w, r.h - ha - gap),
                        Rect::new(r.x, r.y + ha, r.w, gap.max(8)),
                    )
                };
                handles.push(Handle { path: path.clone(), rect: h, vertical: *vertical, area: r });
                path.push(false);
                a.layout(ra, gap, out, handles, path);
                path.pop();
                path.push(true);
                b.layout(rb, gap, out, handles, path);
                path.pop();
            }
        }
    }

    fn at_path(&mut self, path: &[bool]) -> Option<&mut Tile> {
        match (path.split_first(), self) {
            (None, t) => Some(t),
            (Some((&second, rest)), Tile::Split { a, b, .. }) => if second { b } else { a }.at_path(rest),
            _ => None,
        }
    }

    fn swap(&mut self, x: WinId, y: WinId) {
        match self {
            Tile::Leaf(w) if *w == x => *w = y,
            Tile::Leaf(w) if *w == y => *w = x,
            Tile::Leaf(_) => {}
            Tile::Split { a, b, .. } => {
                a.swap(x, y);
                b.swap(x, y);
            }
        }
    }

    fn flip_parent(&mut self, id: WinId) -> bool {
        if let Tile::Split { vertical, a, b, .. } = self {
            if matches!(**a, Tile::Leaf(w) if w == id) || matches!(**b, Tile::Leaf(w) if w == id) {
                *vertical = !*vertical;
                return true;
            }
            return a.flip_parent(id) || b.flip_parent(id);
        }
        false
    }

    fn leaves(&self, out: &mut Vec<WinId>) {
        match self {
            Tile::Leaf(w) => out.push(*w),
            Tile::Split { a, b, .. } => {
                a.leaves(out);
                b.leaves(out);
            }
        }
    }
}

#[derive(Default)]
pub struct Workspace {
    pub tiling: bool,
    pub tree: Option<Tile>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Close(WinId),
    Minimize(WinId),
    Maximize(WinId),
    Title(WinId),
    Content(WinId),
    Resize(WinId, u8),
}

pub const RESIZE_L: u8 = 1;
pub const RESIZE_R: u8 = 2;
pub const RESIZE_T: u8 = 4;
pub const RESIZE_B: u8 = 8;

pub struct Wm {
    pub windows: Vec<Window>,
    pub order: Vec<WinId>,
    pub workspaces: Vec<Workspace>,
    pub current: usize,
    pub area: Rect,
    pub gap: i32,
}

impl Wm {
    pub fn new(area: Rect, gap: i32, tiling: bool) -> Self {
        let workspaces = (0..WORKSPACES).map(|_| Workspace { tiling, tree: None }).collect();
        Wm { windows: Vec::new(), order: Vec::new(), workspaces, current: 0, area, gap }
    }

    pub fn get(&self, id: WinId) -> Option<&Window> {
        self.windows.iter().find(|w| w.id == id)
    }

    pub fn get_mut(&mut self, id: WinId) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    fn visible(&self, w: &Window) -> bool {
        w.workspace == self.current && !w.minimized
    }

    pub fn ws(&self) -> &Workspace {
        &self.workspaces[self.current]
    }

    pub fn is_tiled(&self, w: &Window) -> bool {
        self.workspaces[w.workspace].tiling && !w.floating && !w.maximized
    }

    pub fn stacking(&self) -> Vec<WinId> {
        let mut ids: Vec<WinId> = self.order.iter().copied().filter(|id| self.get(*id).is_some_and(|w| self.visible(w) || w.closing.is_some() && w.workspace == self.current)).collect();
        ids.sort_by_key(|id| self.get(*id).map(|w| !self.is_tiled(w)).unwrap_or(false));
        ids
    }

    pub fn focused(&self) -> Option<WinId> {
        self.stacking().into_iter().rev().find(|id| self.get(*id).is_some_and(|w| w.closing.is_none()))
    }

    pub fn focus(&mut self, id: WinId) {
        if let Some(pos) = self.order.iter().position(|w| *w == id) {
            self.order.remove(pos);
            self.order.push(id);
        }
    }

    fn cascade_rect(&self, size: (i32, i32)) -> Rect {
        let n = self.windows.iter().filter(|w| w.workspace == self.current && w.closing.is_none()).count() as i32;
        let w = size.0.min(self.area.w);
        let h = size.1.min(self.area.h);
        let step = n / 2 % 4;
        let x = if n % 2 == 0 { self.area.x + self.area.w / 10 + step * 40 } else { self.area.right() - w - self.area.w / 14 - step * 40 };
        let y = self.area.y + self.area.h / 9 + (n % 2) * self.area.h / 7 + step * 34;
        Rect::new(x.clamp(self.area.x, self.area.right() - w), y.clamp(self.area.y, self.area.bottom() - h), w, h)
    }

    pub fn open(&mut self, id: WinId, owner: u64, size: (i32, i32), min: (i32, i32), now: u64) -> WinId {
        let rect = self.cascade_rect(size);
        let focused = self.focused();
        let start = rect.inset(rect.w.min(rect.h) / 28);
        self.windows.push(Window {
            id,
            owner,
            title: String::new(),
            icon: String::new(),
            size,
            min,
            workspace: self.current,
            floating: false,
            maximized: false,
            minimized: false,
            float_rect: rect,
            rect: start,
            from: start,
            target: rect,
            anim_start: now,
            opened: now,
            closing: None,
            dragging: false,
            style: WindowStyle::default(),
            decoration_override: None,
            opacity_override: None,
            look: None,
        });
        self.order.push(id);
        let ws = &mut self.workspaces[self.current];
        if ws.tiling {
            Self::tree_insert(ws, focused, id, self.area, self.gap);
        }
        self.relayout(now, true);
        id
    }

    fn tree_insert(ws: &mut Workspace, near: Option<WinId>, id: WinId, area: Rect, gap: i32) {
        match &mut ws.tree {
            None => ws.tree = Some(Tile::Leaf(id)),
            Some(tree) => {
                let mut leaves = Vec::new();
                tree.leaves(&mut leaves);
                let target = near.filter(|n| tree.contains(*n)).or(leaves.last().copied()).unwrap_or(id);
                tree.insert(target, id, area, gap);
            }
        }
    }

    fn tree_remove(&mut self, id: WinId) {
        for ws in self.workspaces.iter_mut() {
            if ws.tree.as_ref().is_some_and(|t| t.contains(id)) {
                ws.tree = ws.tree.take().and_then(|t| t.remove(id));
            }
        }
    }

    pub fn close(&mut self, id: WinId, now: u64) {
        if let Some(w) = self.get_mut(id)
            && w.closing.is_none() {
                w.closing = Some(now);
            }
        self.tree_remove(id);
        self.relayout(now, true);
    }

    pub fn reap(&mut self, now: u64) -> bool {
        let before = self.windows.len();
        self.windows.retain(|w| w.closing.is_none_or(|t| now < t + ms(CLOSE_MS)));
        let ids: Vec<WinId> = self.windows.iter().map(|w| w.id).collect();
        self.order.retain(|id| ids.contains(id));
        before != self.windows.len()
    }

    pub fn tile_layout(&self) -> (Vec<(WinId, Rect)>, Vec<Handle>) {
        let mut out = Vec::new();
        let mut handles = Vec::new();
        if let Some(t) = &self.ws().tree {
            t.layout(self.area, self.gap, &mut out, &mut handles, &mut Vec::new());
        }
        (out, handles)
    }

    pub fn relayout(&mut self, now: u64, animate: bool) {
        let (tiles, _) = self.tile_layout();
        let area = self.area;
        let tiling = self.ws().tiling;
        for w in self.windows.iter_mut().filter(|w| w.closing.is_none()) {
            let target = if w.maximized {
                area
            } else if tiling && !w.floating && w.workspace == self.current {
                tiles.iter().find(|t| t.0 == w.id).map(|t| t.1).unwrap_or(w.float_rect)
            } else {
                w.float_rect
            };
            w.retarget(target, now, animate);
        }
    }

    /// Applies a style change; the window keeps its content size when the
    /// title bar appears or disappears.
    pub fn restyle(&mut self, id: WinId, now: u64, change: impl FnOnce(&mut Window)) {
        let Some(w) = self.get_mut(id) else { return };
        let before = w.header();
        change(w);
        let delta = w.header() - before;
        if delta != 0 {
            w.float_rect.h += delta;
            w.min.1 = (w.min.1 + delta).max(1);
        }
        self.relayout(now, false);
    }

    pub fn place(&mut self, id: WinId, r: Rect) {
        if let Some(w) = self.get_mut(id) {
            w.float_rect = r;
            w.rect = r;
            w.from = r;
            w.target = r;
        }
    }

    pub fn step(&mut self, now: u64) {
        for w in self.windows.iter_mut() {
            w.step(now);
        }
    }

    pub fn animating(&self, now: u64) -> bool {
        self.windows.iter().any(|w| w.workspace == self.current && w.animating(now))
    }

    pub fn set_tiling(&mut self, enabled: bool, now: u64) {
        let current = self.current;
        let ids: Vec<WinId> = self
            .order
            .iter()
            .copied()
            .filter(|id| self.get(*id).is_some_and(|w| w.workspace == current && !w.floating && w.closing.is_none() && !w.minimized))
            .collect();
        let ws = &mut self.workspaces[current];
        ws.tiling = enabled;
        ws.tree = None;
        if enabled {
            for id in ids {
                let last = ws.tree.as_ref().map(|t| {
                    let mut l = Vec::new();
                    t.leaves(&mut l);
                    *l.last().unwrap()
                });
                Self::tree_insert(ws, last, id, self.area, self.gap);
            }
            for w in self.windows.iter_mut().filter(|w| w.workspace == current) {
                w.maximized = false;
            }
        }
        self.relayout(now, true);
    }

    pub fn toggle_floating(&mut self, id: WinId, now: u64) {
        let (ws_idx, floating) = match self.get_mut(id) {
            Some(w) => {
                w.floating = !w.floating;
                w.maximized = false;
                (w.workspace, w.floating)
            }
            None => return,
        };
        if self.workspaces[ws_idx].tiling {
            if floating {
                self.tree_remove(id);
            } else {
                let near = self.stacking().into_iter().rev().find(|w| *w != id && self.get(*w).is_some_and(|w| self.is_tiled(w)));
                let (area, gap) = (self.area, self.gap);
                Self::tree_insert(&mut self.workspaces[ws_idx], near, id, area, gap);
            }
        }
        self.relayout(now, true);
    }

    pub fn toggle_maximize(&mut self, id: WinId, now: u64) {
        if let Some(w) = self.get_mut(id) {
            w.maximized = !w.maximized;
        }
        self.focus(id);
        self.relayout(now, true);
    }

    pub fn minimize(&mut self, id: WinId) {
        if let Some(w) = self.get_mut(id) {
            w.minimized = true;
        }
    }

    pub fn restore(&mut self, id: WinId, now: u64) {
        let ws = match self.get_mut(id) {
            Some(w) => {
                w.minimized = false;
                w.workspace
            }
            None => return,
        };
        self.current = ws;
        self.focus(id);
        self.relayout(now, false);
    }

    pub fn toggle_orientation(&mut self, id: WinId, now: u64) {
        if let Some(tree) = self.workspaces[self.current].tree.as_mut() {
            tree.flip_parent(id);
        }
        self.relayout(now, true);
    }

    pub fn set_ratio(&mut self, path: &[bool], ratio: i32, now: u64) {
        if let Some(Tile::Split { ratio: r, .. }) = self.workspaces[self.current].tree.as_mut().and_then(|t| t.at_path(path)) {
            *r = ratio.clamp(150, 850);
        }
        self.relayout(now, false);
    }

    pub fn swap(&mut self, a: WinId, b: WinId, now: u64) {
        if let Some(tree) = self.workspaces[self.current].tree.as_mut() {
            tree.swap(a, b);
        }
        self.relayout(now, true);
    }

    pub fn switch(&mut self, ws: usize, now: u64) {
        if ws < WORKSPACES && ws != self.current {
            self.current = ws;
            self.relayout(now, false);
        }
    }

    pub fn send(&mut self, id: WinId, ws: usize, now: u64) {
        if ws >= WORKSPACES {
            return;
        }
        self.tree_remove(id);
        let (area, gap) = (self.area, self.gap);
        let tiled = match self.get_mut(id) {
            Some(w) => {
                w.workspace = ws;
                !w.floating
            }
            None => return,
        };
        if self.workspaces[ws].tiling && tiled {
            Self::tree_insert(&mut self.workspaces[ws], None, id, area, gap);
        }
        self.relayout(now, true);
    }

    pub fn neighbor(&self, id: WinId, dir: Dir) -> Option<WinId> {
        let from = self.get(id)?.target.center();
        self.stacking()
            .into_iter()
            .filter(|w| *w != id)
            .filter_map(|w| self.get(w).map(|win| (w, win.target.center())))
            .filter(|(_, c)| match dir {
                Dir::Left => c.x < from.x,
                Dir::Right => c.x > from.x,
                Dir::Up => c.y < from.y,
                Dir::Down => c.y > from.y,
            })
            .min_by_key(|(_, c)| {
                let (dx, dy) = ((c.x - from.x).abs(), (c.y - from.y).abs());
                match dir {
                    Dir::Left | Dir::Right => dx + dy * 2,
                    Dir::Up | Dir::Down => dy + dx * 2,
                }
            })
            .map(|(w, _)| w)
    }

    pub fn snap(&mut self, id: WinId, dir: Dir, now: u64) {
        let a = self.area;
        let tiled = self.get(id).is_some_and(|w| self.is_tiled(w));
        if tiled {
            if let Some(n) = self.neighbor(id, dir) {
                self.swap(id, n, now);
            }
            return;
        }
        let half_w = (a.w - self.gap) / 2;
        let target = match dir {
            Dir::Left => Some(Rect::new(a.x, a.y, half_w, a.h)),
            Dir::Right => Some(Rect::new(a.right() - half_w, a.y, half_w, a.h)),
            Dir::Up => None,
            Dir::Down => self.get(id).map(|w| self.cascade_rect(w.size)),
        };
        if let Some(w) = self.get_mut(id) {
            match target {
                Some(r) => {
                    w.maximized = false;
                    w.float_rect = r;
                }
                None => w.maximized = true,
            }
        }
        self.relayout(now, true);
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        for id in self.stacking().into_iter().rev() {
            let w = self.get(id)?;
            if w.closing.is_some() {
                continue;
            }
            let r = w.rect;
            let resizable = !self.is_tiled(w) && !w.maximized;
            if resizable && r.outset(EDGE).contains(x, y) && !r.inset(EDGE).contains(x, y) {
                let mut edges = 0;
                if x < r.x + EDGE {
                    edges |= RESIZE_L;
                }
                if x >= r.right() - EDGE {
                    edges |= RESIZE_R;
                }
                if y < r.y + EDGE {
                    edges |= RESIZE_T;
                }
                if y >= r.bottom() - EDGE {
                    edges |= RESIZE_B;
                }
                if edges != 0 && !(edges == RESIZE_T && y >= r.y) {
                    return Some(Hit::Resize(id, edges));
                }
            }
            if !r.contains(x, y) {
                continue;
            }
            let header = w.header();
            if header == 0 {
                return Some(Hit::Content(id));
            }
            for (i, (bx, by)) in w.buttons().iter().enumerate() {
                if (x - bx).abs() <= 8 && (y - by).abs() <= 8 {
                    return Some([Hit::Close(id), Hit::Minimize(id), Hit::Maximize(id)][i]);
                }
            }
            if y < r.y + header {
                return Some(Hit::Title(id));
            }
            return Some(Hit::Content(id));
        }
        None
    }

    pub fn tile_at(&self, x: i32, y: i32, except: WinId) -> Option<(WinId, Rect)> {
        self.tile_layout().0.into_iter().find(|(id, r)| *id != except && r.contains(x, y))
    }

    pub fn set_area(&mut self, area: Rect, gap: i32, now: u64) {
        self.area = area;
        self.gap = gap;
        self.relayout(now, true);
    }
}
