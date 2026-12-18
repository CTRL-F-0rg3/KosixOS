//! What every Intel driver runs once the card is up: the `intelgpu:`
//! report scheme and, when the driver can copy with the GPU, the
//! `gpu-accel` endpoint vgpu presents through.

use alloc::format;
use alloc::string::String;
use core::arch::x86_64::{_mm_clflush, _mm_mfence};

use rt::gpu::{ACCEL_ENDPOINT, OP_ACCEL_BLIT, OP_ERR, OP_OK};
use rt::ipc::{self, Endpoint};
use rt::println;
use rt::scheme::{Server, Tree};

/// One OP_ACCEL_BLIT: copy the rectangle (x, y, w, h) of the shared buffer
/// `shm` (`len` bytes, rows of `width` pixels) to the same place on every
/// screen.
pub struct Blit {
    pub shm: u64,
    pub len: usize,
    pub width: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Blit {
    pub fn decode(r: &[u64; 6]) -> Option<Blit> {
        let b = Blit {
            shm: r[0],
            len: r[1] as usize,
            width: r[2] as u32,
            x: r[3] as u32,
            y: (r[3] >> 32) as u32,
            w: r[4] as u32,
            h: (r[4] >> 32) as u32,
        };
        let fits = (b.y as usize + b.h as usize) * b.pitch() as usize <= b.len && b.x + b.w <= b.width;
        (b.pitch().is_multiple_of(64) && fits).then_some(b)
    }

    pub fn pitch(&self) -> u32 {
        self.width * 4
    }

    /// The CPU drew into a write-back mapping at `base`: push the rectangle
    /// out of the CPU caches before the GPU reads it.
    pub fn flush(&self, base: usize) {
        for row in self.y..self.y + self.h {
            flush_range(base + (row * self.pitch() + self.x * 4) as usize, (self.w * 4) as usize);
        }
    }
}

pub fn flush_range(addr: usize, len: usize) {
    let mut p = addr & !63;
    while p < addr + len {
        unsafe { _mm_clflush(p as *const u8) };
        p += 64;
    }
    unsafe { _mm_mfence() };
}

pub trait Accel {
    fn blit(&mut self, b: &Blit) -> bool;
}

/// Serves the report tree under `scheme` and, with `accel`, the blits. Never
/// returns.
pub fn serve(scheme: &str, mut tree: Tree, mut accel: Option<&mut dyn Accel>) -> ! {
    let mut server = Server::default();
    let have_scheme = server.register(scheme).is_ok();
    if !have_scheme {
        println!("[{scheme}] schemat już zajęty, tylko akceleracja");
    }
    let ep = accel.as_ref().and_then(|_| Endpoint::create(ACCEL_ENDPOINT).ok());
    loop {
        if have_scheme {
            server.serve_once(&mut [(scheme, &mut tree)], true);
        }
        match (&ep, accel.as_deref_mut()) {
            (Some(ep), Some(a)) => {
                if let Some(msg) = ep.recv_timeout(20) {
                    let ok = msg.label == OP_ACCEL_BLIT && Blit::decode(&msg.regs).is_some_and(|b| a.blit(&b));
                    ipc::reply(&msg.reply_to(if ok { OP_OK } else { OP_ERR }, &[]));
                }
            }
            _ => rt::time::sleep_ms(20),
        }
    }
}

/// `cards` plus `cardN` entries for the reports.
pub fn tree(reports: &[String]) -> Tree {
    let mut tree = Tree::default();
    let mut list = String::new();
    for (i, r) in reports.iter().enumerate() {
        tree.set(&format!("card{i}"), r.clone());
        list.push_str(&format!("card{i}\n"));
    }
    tree.set("cards", list);
    tree
}
