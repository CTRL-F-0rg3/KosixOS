#!/usr/bin/env python3
"""Teaches a nix crate source tree about target_os = "kosix".

nix builds on libc exactly like on linux-musl (crate_edits.linux_like). The few
calls that go straight to libc::syscall(SYS_...) go through nix_syscall!
instead: on other systems it is the same libc::syscall, on KosixOS, which has
no Linux syscall numbers, gettid comes from the C library and the rest fail
with ENOSYS.
"""
import pathlib
import re
import sys

from crate_edits import forget_checksums, linux_like

RAW_SYSCALL = re.compile(r'libc::syscall\(\s*libc::(SYS_\w+)')
FIRST_ITEM = re.compile(r'^(#\[macro_use\]|(pub )?mod )', re.M)
MACRO = '''#[cfg(not(target_os = "kosix"))]
macro_rules! nix_syscall {
    ($name:ident $(, $arg:expr)* $(,)?) => { libc::syscall(libc::$name $(, $arg)*) };
}

#[cfg(target_os = "kosix")]
macro_rules! nix_syscall {
    (SYS_gettid) => { libc::gettid() as libc::c_long };
    ($name:ident $(, $arg:expr)* $(,)?) => {{
        $(let _ = &$arg;)*
        *libc::__errno_location() = libc::ENOSYS;
        -1 as libc::c_long
    }};
}

'''


def route_raw_syscalls(root):
    for path in root.glob('src/**/*.rs'):
        text = path.read_text()
        if 'libc::syscall(' in text:
            text = RAW_SYSCALL.sub(r'nix_syscall!(\1', text)
            if 'libc::syscall(' in text or 'libc::SYS_' in text:
                sys.exit(f'nix-kosix: {path}: libc::syscall left that is not a direct SYS_ call')
            path.write_text(text)
    lib = root / 'src/lib.rs'
    text = lib.read_text()
    first = FIRST_ITEM.search(text)
    lib.write_text(text[:first.start()] + MACRO + text[first.start():])


def main():
    root = pathlib.Path(sys.argv[1])
    linux_like(root)
    route_raw_syscalls(root)
    forget_checksums(root)


if __name__ == '__main__':
    main()
