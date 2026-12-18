//! USB network adapters (phone tethering over RNDIS, CDC-ECM dongles). The
//! kernel driver moves whole Ethernet frames; this side only passes them on.

use rt::hw::{self, PktDev};
use rt::sys::E_DEAD;

use crate::nic::Driver;

const SEND_RETRIES: u32 = 4;

pub struct UsbNic {
    handle: usize,
    mac: [u8; 6],
    gone: bool,
    rx: u64,
    tx: u64,
}

impl UsbNic {
    pub fn new(dev: &PktDev) -> UsbNic {
        UsbNic { handle: dev.handle(), mac: dev.addr, gone: false, rx: 0, tx: 0 }
    }
}

impl Driver for UsbNic {
    fn mac(&self) -> [u8; 6] {
        self.mac
    }

    fn link(&self) -> (bool, u32, bool) {
        (!self.gone, 0, true)
    }

    fn send(&mut self, frame: &[u8]) -> bool {
        for _ in 0..SEND_RETRIES {
            match hw::pkt_send(self.handle, 0, frame) {
                Ok(true) => {
                    self.tx += 1;
                    return true;
                }
                // every transmit buffer is still on the wire
                Ok(false) => rt::time::sleep_ms(1),
                Err(e) => {
                    self.gone |= e == E_DEAD;
                    return false;
                }
            }
        }
        false
    }

    fn recv(&mut self, out: &mut [u8]) -> Option<usize> {
        match hw::pkt_recv(self.handle, out) {
            Ok(Some((_, n))) => {
                self.rx += 1;
                Some(n)
            }
            Ok(None) => None,
            Err(e) => {
                self.gone |= e == E_DEAD;
                None
            }
        }
    }

    fn counters(&self) -> (u64, u64) {
        (self.rx, self.tx)
    }
}
