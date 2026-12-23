use crate::ipc::{Endpoint, Msg, Shm};

pub const ENDPOINT: &str = "vgpu";
pub const OP_MODE: u64 = 1;
pub const OP_ATTACH: u64 = 2;
pub const OP_PRESENT: u64 = 3;
pub const OP_DETACH: u64 = 4;
pub const OP_OK: u64 = 0;
pub const OP_ERR: u64 = 1;

/// Hardware accelerated present, offered by a GPU driver (intel-gen7, intel-gen12) to
/// the display server. regs: [shm id, shm length, buffer width in pixels,
/// x | y << 32, w | h << 32]; the rectangle is copied from the shared
/// buffer to the same place on every active scanout.
pub const ACCEL_ENDPOINT: &str = "gpu-accel";
pub const OP_ACCEL_BLIT: u64 = 10;

pub struct GpuClient {
    ep: Endpoint,
    pub width: usize,
    pub height: usize,
    shm: Shm,
}

impl GpuClient {
    pub fn connect() -> Option<Self> {
        Self::connect_vt(1 << crate::dev::VT_GRAPHICS)
    }

    pub fn connect_vt(vt_mask: u32) -> Option<Self> {
        let ep = Endpoint::wait_for(ENDPOINT);
        let mode = ep.call(&Msg::new(OP_MODE, &[])).ok()?;
        let (width, height) = (mode.regs[0] as usize, mode.regs[1] as usize);
        let shm = Shm::create(width * height * 4)?;
        let r = ep.call(&Msg::new(OP_ATTACH, &[shm.id, vt_mask as u64])).ok()?;
        (r.label == OP_OK).then_some(GpuClient { ep, width, height, shm })
    }

    pub fn buffer(&mut self) -> &mut [u32] {
        let len = self.width * self.height;
        &mut self.shm.as_u32_mut()[..len]
    }

    pub fn present(&self, x: usize, y: usize, w: usize, h: usize) {
        let _ = self.ep.call(&Msg::new(OP_PRESENT, &[x as u64, y as u64, w as u64, h as u64]));
    }
}
