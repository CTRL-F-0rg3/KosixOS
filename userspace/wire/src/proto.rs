use alloc::format;
use alloc::string::String;

pub const ENDPOINT: &str = "wire";

pub const RQ_HELLO: u64 = 1;
pub const RQ_CREATE: u64 = 2;
pub const RQ_COMMIT: u64 = 3;
pub const RQ_TITLE: u64 = 4;
pub const RQ_DESTROY: u64 = 5;
pub const RQ_GRAB: u64 = 6;
pub const RQ_CURSOR: u64 = 7;
pub const RQ_DECOR: u64 = 8;
pub const RQ_AREA: u64 = 9;
pub const RQ_BIND: u64 = 10;
pub const RQ_WM: u64 = 11;
pub const RQ_INFO: u64 = 12;
pub const RQ_INPUT: u64 = 13;
pub const RQ_WINDOWS: u64 = 14;
pub const RQ_LOOK: u64 = 15;
pub const RQ_STYLE: u64 = 16;
pub const RQ_MOVE: u64 = 17;
pub const RQ_ACTION: u64 = 18;
pub const RQ_WINDOW_LOOK: u64 = 19;
/// [surface, path...]: image file (SVG, PNG, QOI…) shown for the window in the dock.
pub const RQ_ICON: u64 = 20;
/// `[window]` -> path of the icon set with RQ_ICON, empty when none.
pub const RQ_ICON_OF: u64 = 21;

pub const EV_CONFIGURE: u64 = 1;
pub const EV_POINTER: u64 = 2;
pub const EV_KEY: u64 = 3;
pub const EV_CLOSE: u64 = 4;
pub const EV_STATE: u64 = 5;
pub const EV_BIND: u64 = 6;
pub const EV_SUPER: u64 = 7;
pub const EV_WINDOWS: u64 = 8;

pub const OK: u64 = 0;
pub const ERR: u64 = 1;

pub const HELLO_SHELL: u64 = 1;

pub const ROLE_TOPLEVEL: u64 = 0;
pub const ROLE_BACKGROUND: u64 = 1;
pub const ROLE_OVERLAY: u64 = 2;

pub const PTR_MOVE: u64 = 0;
pub const PTR_DOWN: u64 = 1;
pub const PTR_UP: u64 = 2;
pub const PTR_SCROLL: u64 = 3;
pub const PTR_LEAVE: u64 = 4;
pub const PTR_RELATIVE: u64 = 5;

pub const GRAB_NONE: u64 = 0;
pub const GRAB_INPUT: u64 = 1;
pub const GRAB_LOCK: u64 = 2;
/// Pointer locked to the window: the cursor hides and the app gets raw
/// movement (Pointer::Relative). Super gives the pointer back.
pub const GRAB_RELATIVE: u64 = 3;

pub const PTR_DOUBLE: u64 = 1;
pub const PTR_HELD: u64 = 2;

pub const KEY_PRESSED: u64 = 1;
pub const KEY_REPEAT: u64 = 2;

pub const MOD_SHIFT: u8 = 1;
pub const MOD_CTRL: u8 = 2;
pub const MOD_ALT: u8 = 4;
pub const MOD_LOGO: u8 = 8;
pub const MOD_ALTGR: u8 = 16;
pub const MOD_CAPS: u8 = 32;

pub const CONF_FOCUSED: u64 = 1;
pub const CONF_MAXIMIZED: u64 = 2;
pub const CONF_TILED: u64 = 4;

pub const WIN_FOCUSED: u64 = 1;
pub const WIN_MINIMIZED: u64 = 2;
pub const WIN_MAXIMIZED: u64 = 4;

pub const WM_CLOSE: u64 = 1;
pub const WM_MINIMIZE: u64 = 2;
pub const WM_RESTORE: u64 = 3;
pub const WM_FOCUS: u64 = 4;
pub const WM_MAXIMIZE: u64 = 5;
pub const WM_FLOAT: u64 = 6;
pub const WM_ORIENT: u64 = 7;
pub const WM_WORKSPACE: u64 = 8;
pub const WM_SEND: u64 = 9;
pub const WM_TILING: u64 = 10;
pub const WM_FOCUS_DIR: u64 = 11;
pub const WM_SNAP: u64 = 12;
pub const WM_CYCLE: u64 = 13;
pub const WM_OPACITY: u64 = 14;
pub const WM_DECORATION: u64 = 15;

pub const DIR_LEFT: u64 = 0;
pub const DIR_RIGHT: u64 = 1;
pub const DIR_UP: u64 = 2;
pub const DIR_DOWN: u64 = 3;

pub const TILING_OFF: u64 = 0;
pub const TILING_ON: u64 = 1;
pub const TILING_TOGGLE: u64 = 2;

pub const CURSOR_ARROW: u64 = 0;
pub const CURSOR_HAND: u64 = 1;
pub const CURSOR_TEXT: u64 = 2;

pub const BIND_CLEAR: u64 = u64::MAX;

pub const ACTION_MINIMIZE: u64 = 1;
pub const ACTION_MAXIMIZE: u64 = 2;
pub const ACTION_CLOSE: u64 = 3;

/// Who draws a window's title bar and frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Decoration {
    #[default]
    System,
    Client,
    None,
}

impl Decoration {
    pub fn code(self) -> u64 {
        match self {
            Decoration::System => 0,
            Decoration::Client => 1,
            Decoration::None => 2,
        }
    }

    pub fn from_code(code: u64) -> Decoration {
        match code {
            1 => Decoration::Client,
            2 => Decoration::None,
            _ => Decoration::System,
        }
    }

    pub fn parse(s: &str) -> Option<Decoration> {
        match s.trim() {
            "system" | "systemowe" => Some(Decoration::System),
            "client" | "własne" | "wlasne" => Some(Decoration::Client),
            "none" | "brak" => Some(Decoration::None),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Decoration::System => "system",
            Decoration::Client => "client",
            Decoration::None => "none",
        }
    }
}

pub const STYLE_BLUR_BEHIND: u64 = 1;
pub const STYLE_NO_SHADOW: u64 = 2;

/// What an application asks for its own window. The environment can
/// still override decoration and opacity through `WM_DECORATION` and
/// `WM_OPACITY`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowStyle {
    pub decoration: Decoration,
    pub opacity: u8,
    pub flags: u64,
}

impl Default for WindowStyle {
    fn default() -> Self {
        WindowStyle { decoration: Decoration::System, opacity: 255, flags: 0 }
    }
}

/// Opacity of a window while focused and while in the background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opacity {
    pub active: u8,
    pub inactive: u8,
}

impl Opacity {
    pub const OPAQUE: Opacity = Opacity { active: 255, inactive: 255 };

    pub fn pack(self) -> u64 {
        self.active as u64 | (self.inactive as u64) << 8
    }

    pub fn unpack(v: u64) -> Opacity {
        Opacity { active: v as u8, inactive: (v >> 8) as u8 }
    }
}

pub const WINDOW_DEFAULTS: u64 = 0;
pub const OVERRIDE_CLEAR: u64 = u64::MAX;

pub const TITLE_BYTES: usize = 40;

pub fn client_endpoint(pid: u64) -> String {
    format!("wc{pid}")
}

pub fn pack_text(s: &str, out: &mut [u64]) {
    let mut bytes = [0u8; 48];
    let cap = (out.len() * 8).min(bytes.len());
    let mut len = s.len().min(cap);
    while !s.is_char_boundary(len) {
        len -= 1;
    }
    bytes[..len].copy_from_slice(&s.as_bytes()[..len]);
    for (i, slot) in out.iter_mut().enumerate() {
        let mut word = [0u8; 8];
        word.copy_from_slice(&bytes[i * 8..i * 8 + 8]);
        *slot = u64::from_le_bytes(word);
    }
}

pub fn unpack_text(regs: &[u64]) -> String {
    let mut bytes = alloc::vec::Vec::with_capacity(regs.len() * 8);
    for r in regs {
        bytes.extend_from_slice(&r.to_le_bytes());
    }
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Decor {
    pub glass: u32,
    pub surface: u32,
    pub border: u32,
    pub text: u32,
    pub text_dim: u32,
    pub shadow: u32,
    pub close: u32,
    pub minimize: u32,
    pub maximize: u32,
    pub accent: u32,
    pub idle: u32,
    pub radius: u8,
    pub blur: u8,
    pub flags: u8,
}

pub const DECOR_SHADOWS: u8 = 1;
pub const DECOR_ANIMATIONS: u8 = 2;
pub const DECOR_BUTTONS_RIGHT: u8 = 4;

impl Decor {
    fn words(&self) -> [u32; 12] {
        let tail = self.radius as u32 | (self.blur as u32) << 8 | (self.flags as u32) << 16;
        [
            self.glass,
            self.surface,
            self.border,
            self.text,
            self.text_dim,
            self.shadow,
            self.close,
            self.minimize,
            self.maximize,
            self.accent,
            self.idle,
            tail,
        ]
    }

    pub fn pack(&self) -> [u64; 6] {
        let w = self.words();
        core::array::from_fn(|i| w[2 * i] as u64 | (w[2 * i + 1] as u64) << 32)
    }

    pub fn unpack(regs: &[u64; 6]) -> Decor {
        let w: [u32; 12] = core::array::from_fn(|i| (regs[i / 2] >> (32 * (i % 2))) as u32);
        Decor {
            glass: w[0],
            surface: w[1],
            border: w[2],
            text: w[3],
            text_dim: w[4],
            shadow: w[5],
            close: w[6],
            minimize: w[7],
            maximize: w[8],
            accent: w[9],
            idle: w[10],
            radius: w[11] as u8,
            blur: (w[11] >> 8) as u8,
            flags: (w[11] >> 16) as u8,
        }
    }
}

pub const LOOK_FROSTED: u8 = 1;
pub const LOOK_TITLE_LEFT: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct WindowLook {
    pub body: [u32; 3],
    pub body_at: u8,
    pub header: [u32; 3],
    pub header_at: u8,
    pub separator: u32,
    pub border: u32,
    pub title: u32,
    pub radius: u8,
    pub flags: u8,
}

impl WindowLook {
    fn words(&self) -> [u32; 10] {
        let tail = self.body_at as u32 | (self.header_at as u32) << 8 | (self.radius as u32) << 16 | (self.flags as u32) << 24;
        let [b0, b1, b2] = self.body;
        let [h0, h1, h2] = self.header;
        [b0, b1, b2, h0, h1, h2, self.separator, self.border, self.title, tail]
    }

    pub fn pack(&self) -> [u64; 5] {
        let w = self.words();
        core::array::from_fn(|i| w[2 * i] as u64 | (w[2 * i + 1] as u64) << 32)
    }

    pub fn unpack(regs: &[u64]) -> WindowLook {
        let w: [u32; 10] = core::array::from_fn(|i| (regs[i / 2] >> (32 * (i % 2))) as u32);
        WindowLook {
            body: [w[0], w[1], w[2]],
            header: [w[3], w[4], w[5]],
            separator: w[6],
            border: w[7],
            title: w[8],
            body_at: w[9] as u8,
            header_at: (w[9] >> 8) as u8,
            radius: (w[9] >> 16) as u8,
            flags: (w[9] >> 24) as u8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct State {
    pub focused: u64,
    pub workspace: usize,
    pub occupied: u32,
    pub tiling: bool,
    pub windows: usize,
    pub floating: bool,
}

impl State {
    pub fn pack(&self) -> [u64; 6] {
        [self.focused, self.workspace as u64, self.occupied as u64, self.tiling as u64, self.windows as u64, self.floating as u64]
    }

    pub fn unpack(r: &[u64; 6]) -> State {
        State { focused: r[0], workspace: r[1] as usize, occupied: r[2] as u32, tiling: r[3] != 0, windows: r[4] as usize, floating: r[5] != 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct WindowInfo {
    pub id: u64,
    pub owner: u64,
    pub workspace: usize,
    pub focused: bool,
    pub minimized: bool,
    pub maximized: bool,
}

impl WindowInfo {
    pub fn pack(&self) -> [u64; 4] {
        let flags = if self.focused { WIN_FOCUSED } else { 0 } | if self.minimized { WIN_MINIMIZED } else { 0 } | if self.maximized { WIN_MAXIMIZED } else { 0 };
        [self.id, self.owner, self.workspace as u64, flags]
    }

    pub fn unpack(r: &[u64]) -> WindowInfo {
        WindowInfo {
            id: r[0],
            owner: r[1],
            workspace: r[2] as usize,
            focused: r[3] & WIN_FOCUSED != 0,
            minimized: r[3] & WIN_MINIMIZED != 0,
            maximized: r[3] & WIN_MAXIMIZED != 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Move { x: i32, y: i32, held: bool },
    Down { x: i32, y: i32, button: u8, double: bool },
    Up { x: i32, y: i32, button: u8 },
    /// Wheel steps, positive towards the end: dy > 0 scrolls down, dx > 0
    /// scrolls right (two-finger swipe sideways).
    Scroll { x: i32, y: i32, dy: i32, dx: i32 },
    Leave,
    Relative { dx: i32, dy: i32 },
}

impl Pointer {
    pub fn pack(&self) -> [u64; 5] {
        let c = |v: i32| v as u32 as u64;
        match *self {
            Pointer::Move { x, y, held } => [PTR_MOVE, c(x), c(y), 0, if held { PTR_HELD } else { 0 }],
            Pointer::Down { x, y, button, double } => [PTR_DOWN, c(x), c(y), button as u64, if double { PTR_DOUBLE } else { 0 }],
            Pointer::Up { x, y, button } => [PTR_UP, c(x), c(y), button as u64, 0],
            Pointer::Scroll { x, y, dy, dx } => [PTR_SCROLL, c(x), c(y), c(dy), c(dx)],
            Pointer::Leave => [PTR_LEAVE, 0, 0, 0, 0],
            Pointer::Relative { dx, dy } => [PTR_RELATIVE, c(dx), c(dy), 0, 0],
        }
    }

    pub fn unpack(r: &[u64]) -> Pointer {
        let (x, y, arg, flags) = (r[1] as u32 as i32, r[2] as u32 as i32, r[3], r[4]);
        match r[0] {
            PTR_DOWN => Pointer::Down { x, y, button: arg as u8, double: flags & PTR_DOUBLE != 0 },
            PTR_UP => Pointer::Up { x, y, button: arg as u8 },
            PTR_SCROLL => Pointer::Scroll { x, y, dy: arg as u32 as i32, dx: flags as u32 as i32 },
            PTR_LEAVE => Pointer::Leave,
            PTR_RELATIVE => Pointer::Relative { dx: x, dy: y },
            _ => Pointer::Move { x, y, held: flags & PTR_HELD != 0 },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub usage: u16,
    pub pressed: bool,
    pub repeat: bool,
    pub text: Option<char>,
    pub mods: u8,
}

impl Key {
    pub fn pack(&self) -> [u64; 4] {
        let flags = if self.pressed { KEY_PRESSED } else { 0 } | if self.repeat { KEY_REPEAT } else { 0 };
        [self.usage as u64, flags, self.text.map_or(u64::MAX, |c| c as u64), self.mods as u64]
    }

    pub fn unpack(r: &[u64]) -> Key {
        Key {
            usage: r[0] as u16,
            pressed: r[1] & KEY_PRESSED != 0,
            repeat: r[1] & KEY_REPEAT != 0,
            text: char::from_u32(r[2] as u32).filter(|_| r[2] != u64::MAX),
            mods: r[3] as u8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Configure { surface: u64, w: i32, h: i32, flags: u64 },
    Pointer { surface: u64, ev: Pointer },
    Key { surface: u64, key: Key },
    Close { surface: u64 },
    State(State),
    Bind(u64),
    Super,
    Windows,
}

impl Event {
    pub fn decode(label: u64, r: &[u64; 6]) -> Option<Event> {
        Some(match label {
            EV_CONFIGURE => Event::Configure { surface: r[0], w: r[1] as i32, h: r[2] as i32, flags: r[3] },
            EV_POINTER => Event::Pointer { surface: r[0], ev: Pointer::unpack(&r[1..]) },
            EV_KEY => Event::Key { surface: r[0], key: Key::unpack(&r[1..]) },
            EV_CLOSE => Event::Close { surface: r[0] },
            EV_STATE => Event::State(State::unpack(r)),
            EV_BIND => Event::Bind(r[0]),
            EV_SUPER => Event::Super,
            EV_WINDOWS => Event::Windows,
            _ => return None,
        })
    }
}
