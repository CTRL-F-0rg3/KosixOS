use alloc::format;

use term::pty;
use term::vt::Screen;

const SHELLS: [&str; 2] = ["/bin/kosh", "/bin/sh"];
const ENV: [&str; 7] = ["PATH=/bin:/usr/bin", "HOME=/home", "PWD=/home", "TERM=xterm-256color", "SHELL=/bin/kosh", "LANG=pl_PL.UTF-8", "USER=kosix"];

pub struct Console {
    pub vt: usize,
    pub screen: Screen,
    pub scroll: usize,
    pub dirty: bool,
    session: Option<usize>,
}

impl Console {
    pub fn new(vt: usize, cols: usize, rows: usize) -> Self {
        let mut screen = Screen::new(cols, rows);
        screen.feed(format!("\x1b[1mKosixOS\x1b[0m  tty{vt}\r\n\r\n").as_bytes());
        Console { vt, screen, scroll: 0, dirty: true, session: None }
    }

    pub fn ensure_session(&mut self) {
        if self.session.is_some() {
            return;
        }
        let Some(id) = pty::create(self.screen.cols as u16, self.screen.rows as u16) else {
            self.screen.feed(b"\x1b[31mttyd: brak schematu tty\x1b[0m\r\n");
            return;
        };
        let Some((path, image)) = SHELLS.iter().find_map(|p| rt::fs::read(p).ok().map(|b| (*p, b))) else {
            self.screen.feed("\x1b[31mttyd: nie znaleziono powłoki\x1b[0m\r\n".as_bytes());
            pty::close(id);
            return;
        };
        let tty = format!("TTY=/dev/tty{}", self.vt);
        let mut env = ENV.to_vec();
        env.push(&tty);
        match pty::spawn(id, &image, &[path], &env) {
            Ok(_) => self.session = Some(id),
            Err(e) => {
                self.screen.feed(format!("\x1b[31mttyd: {path}: {}\x1b[0m\r\n", e.message()).as_bytes());
                pty::close(id);
            }
        }
        self.dirty = true;
    }

    pub fn send(&mut self, data: &[u8]) {
        self.scroll = 0;
        match self.session {
            Some(id) => pty::input(id, data),
            None => self.ensure_session(),
        }
    }

    pub fn scroll_by(&mut self, delta: isize) {
        let max = self.screen.scrollback.len() as isize;
        let next = (self.scroll as isize + delta).clamp(0, max) as usize;
        if next != self.scroll {
            self.scroll = next;
            self.dirty = true;
        }
    }

    pub fn poll(&mut self) {
        let Some(id) = self.session else { return };
        let out = pty::take_output(id);
        if !out.is_empty() {
            self.screen.feed(&out);
            self.scroll = 0;
            self.dirty = true;
        }
        if !self.screen.replies.is_empty() {
            let r = core::mem::take(&mut self.screen.replies);
            pty::inject(id, &r);
        }
        if let Some(code) = pty::exit_code(id) {
            let rest = pty::take_output(id);
            self.screen.feed(&rest);
            pty::close(id);
            self.session = None;
            self.screen.feed(format!("\r\n\x1b[2m[powłoka zakończona, kod {code} — dowolny klawisz uruchamia nową]\x1b[0m\r\n\r\n").as_bytes());
            self.dirty = true;
        }
    }
}
