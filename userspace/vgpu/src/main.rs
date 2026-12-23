#![no_std]
#![no_main]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use rt::dev::{self, FbInfo, VT_GRAPHICS};
use rt::gpu::*;
use rt::ipc::{self, Endpoint, Msg, Shm};
use rt::println;

rt::entry!(main);

struct Client {
    back: Shm,
    vt_mask: u32,
}

struct Display {
    info: FbInfo,
    fb: usize,
    clients: BTreeMap<u64, Client>,
    /// GPU driver offering accelerated present (intel-gen7 / intel-gen12)
    accel: Option<Endpoint>,
    accel_checked_ms: u64,
    /// set for good once the GPU path misbehaved
    accel_off: bool,
    accel_blits: u64,
    accel_failures: u32,
}

impl Display {
    fn width(&self) -> usize {
        self.info.width as usize
    }

    fn height(&self) -> usize {
        self.info.height as usize
    }

    fn attach(&mut self, sender: u64, id: u64, vt_mask: u64) -> bool {
        let len = self.width() * self.height() * 4;
        let Some(back) = Shm::map(id, len) else { return false };
        let vt_mask = if vt_mask == 0 { 1 << VT_GRAPHICS } else { vt_mask as u32 };
        self.clients.insert(sender, Client { back, vt_mask });
        true
    }

    /// Forgets a client and shows what the remaining ones have on the active console.
    fn detach(&mut self, sender: u64) -> bool {
        if self.clients.remove(&sender).is_none() {
            return false;
        }
        let remaining: Vec<u64> = self.clients.keys().copied().collect();
        for client in remaining {
            self.present(client, 0, 0, self.width(), self.height());
        }
        true
    }

    fn present(&mut self, sender: u64, x: usize, y: usize, w: usize, h: usize) {
        let (sw, sh) = (self.width(), self.height());
        let active = dev::vt_active();
        let Some(client) = self.clients.get_mut(&sender) else { return };
        if client.vt_mask & (1 << active) == 0 || x >= sw || y >= sh {
            return;
        }
        let w = w.min(sw - x);
        let h = h.min(sh - y);
        let now = rt::time::now_ms();
        if !self.accel_off && self.accel.is_none() && now.saturating_sub(self.accel_checked_ms) > 1000 {
            self.accel_checked_ms = now;
            self.accel = Endpoint::lookup(ACCEL_ENDPOINT);
            if self.accel.is_some() {
                println!("[vgpu] akceleracja sprzętowa dostępna");
            }
        }
        let pitch = self.info.pitch as usize;
        if let (Some(ep), false) = (self.accel, self.accel_off) {
            let regs = [client.back.id, client.back.len as u64, sw as u64, x as u64 | (y as u64) << 32, w as u64 | (h as u64) << 32];
            let started = rt::time::now_ms();
            let reply = ep.call(&Msg::new(OP_ACCEL_BLIT, &regs));
            let took = rt::time::now_ms().saturating_sub(started);
            let problem = match reply {
                Ok(r) if r.label == OP_OK => {
                    self.accel_blits += 1;
                    // Trust, but verify: read the screen back where the GPU
                    // was supposed to write.
                    let check = self.accel_blits <= 32 || self.accel_blits % 64 == 0;
                    let src = client.back.as_u32_mut();
                    if check && !same_pixels(src, sw, self.fb, pitch, x, y, w, h) {
                        Some("GPU zgłosiło kopiowanie, ale ekran ma inne piksele")
                    } else if took > 100 {
                        Some("kopiowanie przez GPU trwa za długo")
                    } else {
                        return;
                    }
                }
                Ok(_) => {
                    self.accel_failures += 1;
                    (self.accel_failures >= 3).then_some("GPU odrzuciło kopiowanie 3 razy")
                }
                Err(_) => Some("sterownik GPU nie odpowiada"),
            };
            if let Some(why) = problem {
                println!("[vgpu] akceleracja wyłączona: {why} ({took} ms), rysuję przez CPU");
                self.accel = None;
                self.accel_off = true;
            }
        }
        let src = client.back.as_u32_mut();
        for row in y..y + h {
            let line = &src[row * sw + x..row * sw + x + w];
            let dst = unsafe { core::slice::from_raw_parts_mut((self.fb + row * pitch + x * 4) as *mut u32, w) };
            dst.copy_from_slice(line);
        }
    }

    fn handle(&mut self, msg: &Msg) -> Msg {
        let r = &msg.regs;
        match msg.label {
            OP_MODE => msg.reply_to(OP_OK, &[self.info.width, self.info.height]),
            OP_ATTACH => msg.reply_to(if self.attach(msg.sender, r[0], r[1]) { OP_OK } else { OP_ERR }, &[]),
            OP_DETACH => msg.reply_to(if self.detach(msg.sender) { OP_OK } else { OP_ERR }, &[]),
            OP_PRESENT => {
                self.present(msg.sender, r[0] as usize, r[1] as usize, r[2] as usize, r[3] as usize);
                msg.reply_to(OP_OK, &[])
            }
            _ => msg.reply_to(OP_ERR, &[]),
        }
    }
}

/// Samples a few pixels of the rectangle (corners and centre).
#[allow(clippy::too_many_arguments)]
fn same_pixels(src: &[u32], sw: usize, fb: usize, pitch: usize, x: usize, y: usize, w: usize, h: usize) -> bool {
    if w == 0 || h == 0 {
        return true;
    }
    let points = [(x, y), (x + w - 1, y), (x, y + h - 1), (x + w - 1, y + h - 1), (x + w / 2, y + h / 2)];
    points.iter().all(|&(px, py)| {
        let screen = unsafe { core::ptr::read_volatile((fb + py * pitch + px * 4) as *const u32) };
        // the scanout ignores the alpha byte
        (screen ^ src[py * sw + px]) & 0x00FF_FFFF == 0
    })
}

fn main() {
    let (Some(info), Some(fb)) = (dev::fb_info(), dev::fb_map()) else {
        println!("[vgpu] no framebuffer access");
        return;
    };
    if info.bpp != 32 {
        println!("[vgpu] unsupported depth {}", info.bpp);
        return;
    }
    let ep = Endpoint::create(ENDPOINT).expect("vgpu endpoint");
    println!("[vgpu] {}x{} ready", info.width, info.height);
    let mut display = Display { info, fb, clients: BTreeMap::new(), accel: None, accel_checked_ms: 0, accel_off: false, accel_blits: 0, accel_failures: 0 };
    loop {
        if let Ok(msg) = ep.recv() {
            let reply = display.handle(&msg);
            ipc::reply(&reply);
        }
    }
}
