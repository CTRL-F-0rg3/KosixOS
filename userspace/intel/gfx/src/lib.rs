//! Code shared by the Intel graphics drivers (`intel-gen7`, `intel-gen9`,
//! `intel-gen12`, `intel-arc`): which GPU a PCI ID is, finding and mapping
//! the card, the display planes the firmware left running, EDID over GMBUS
//! and DP AUX, and the `intelgpu:` report / `gpu-accel` server every driver
//! runs. Each driver crate adds what its architecture does differently.

#![no_std]

extern crate alloc;

pub mod aux;
pub mod card;
pub mod connector;
pub mod gmbus;
pub mod plane;
pub mod platform;
pub mod server;
