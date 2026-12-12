#![no_std]

extern crate alloc;

pub mod cea;
pub mod displayid;
pub mod dp;
pub mod edid;
pub mod hdmi;
pub mod infoframe;
pub mod mode;

pub use edid::{Edid, Interface};
pub use mode::Mode;
