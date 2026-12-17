//! A terminal emulator core: the VT parser, pseudo terminals, keyboard
//! encoding and rendering of the cell grid.

#![no_std]

extern crate alloc;

pub mod keys;
pub mod pty;
pub mod render;
pub mod vt;
