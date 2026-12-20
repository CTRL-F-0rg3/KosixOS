//! A small Lua interpreter for configuration files.

#![no_std]

extern crate alloc;

mod interp;
mod lex;
mod parse;
mod stdlib;
mod value;

pub use interp::Lua;
pub use value::{TableRef, Value};
