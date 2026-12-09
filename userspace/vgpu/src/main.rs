#![no_std]
#![no_main]

extern crate alloc;

use alloc::collections::BTreeMap;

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

    fn present(&mut self, sender: u64, x: usize, y: usize, w: usize, h: usize) {
        let (sw, sh) = (self.width(), self.height());
        let active = dev::vt_active();
        let Some(client) = self.clients.get_mut(&sender) else { return };
        if client.vt_mask & (1 << active) == 0 || x >= sw || y >= sh {
            return;
        }
        let w = w.min(sw - x);
        let h = h.min(sh - y);
        let src = client.back.as_u32_mut();
        let pitch = self.info.pitch as usize;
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
            OP_PRESENT => {
                self.present(msg.sender, r[0] as usize, r[1] as usize, r[2] as usize, r[3] as usize);
                msg.reply_to(OP_OK, &[])
            }
            _ => msg.reply_to(OP_ERR, &[]),
        }
    }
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
    let mut display = Display { info, fb, clients: BTreeMap::new() };
    loop {
        if let Ok(msg) = ep.recv() {
            let reply = display.handle(&msg);
            ipc::reply(&reply);
        }
    }
}
