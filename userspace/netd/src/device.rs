use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use smoltcp::phy::{self, DeviceCapabilities, Medium};
use smoltcp::time::Instant;

use crate::nic::Driver;

const MTU: usize = 1514;

pub struct NicDevice {
    pub nic: Box<dyn Driver>,
    frame: Vec<u8>,
}

impl NicDevice {
    pub fn new(nic: Box<dyn Driver>) -> NicDevice {
        NicDevice { nic, frame: vec![0; 2048] }
    }
}

pub struct Rx(Vec<u8>);

pub struct Tx<'a>(&'a mut dyn Driver);

impl phy::RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}

impl phy::TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut frame = vec![0; len];
        let result = f(&mut frame);
        self.0.send(&frame);
        result
    }
}

impl phy::Device for NicDevice {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx<'a>;

    fn receive(&mut self, _now: Instant) -> Option<(Rx, Tx<'_>)> {
        loop {
            let n = self.nic.recv(&mut self.frame)?;
            if n > 0 {
                return Some((Rx(self.frame[..n].to_vec()), Tx(self.nic.as_mut())));
            }
        }
    }

    fn transmit(&mut self, _now: Instant) -> Option<Tx<'_>> {
        Some(Tx(self.nic.as_mut()))
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ethernet;
        caps.max_transmission_unit = MTU;
        caps
    }
}
