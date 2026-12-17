//! The protocol of the loom compositor: connections, window surfaces in
//! shared memory, input events, decorations and window styles.
//!
//! Applications usually go through `sys-app`, `eframe` or `libkosix`;
//! shells and panels use [`Conn`] directly.

#![no_std]

extern crate alloc;

pub mod client;
pub mod proto;

pub use client::{Conn, Surface};
pub use proto::*;
