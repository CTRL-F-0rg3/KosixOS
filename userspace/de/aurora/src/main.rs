// Wygenerowane przez KosixOS Studio z projektu aurora/ — zmiany wprowadzaj w projekcie.

#![no_std]
#![no_main]

extern crate alloc;

mod logic;
mod view;

rt::entry!(main);

fn main() {
    sys_studio::shell::start(view::spec(), logic::Logic::new());
}
