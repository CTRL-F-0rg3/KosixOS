#!/usr/bin/env python3
"""Teaches a libc crate source tree about target_os = "kosix".

KosixOS's C library is musl 1.2.5 with a KosixOS system layer, so for kosix the
crate exposes the same C API and type layouts as for linux-musl. Linux syscall
numbers and the raw syscall() entry point are removed: on KosixOS a program
talks to the system only through the C library.
"""
import pathlib
import re
import sys

from crate_edits import forget_checksums, linux_like

NOT_KOSIX = '#[cfg(not(target_os = "kosix"))]'
SYSCALL_DECL = re.compile(r'^(\s*)(pub fn syscall\(num: c_long, \.\.\.\) -> c_long;)$', re.M)
SYSCALL_NUMBER = re.compile(r'^(\s*)(pub const SYS_\w+: c_long = )', re.M)


def hide_linux_syscalls(root):
    linux = root / 'src/unix/linux_like/linux'
    for path in [linux / 'mod.rs', *linux.glob('musl/**/*.rs')]:
        text = path.read_text()
        text = SYSCALL_DECL.sub(lambda m: f'{m[1]}{NOT_KOSIX}\n{m[1]}{m[2]}', text)
        text = SYSCALL_NUMBER.sub(lambda m: f'{m[1]}{NOT_KOSIX}\n{m[1]}{m[2]}', text)
        path.write_text(text)


def musl_is_recent(root):
    """KosixOS ships musl 1.2.5. Older libc releases gate a few definitions on
    musl_v1_2_3; newer ones only use it for 32-bit time64 layouts, which do not
    apply to x86_64 (and assert that it is set on linux only)."""
    build = root / 'build.rs'
    text = build.read_text()
    older = 'let musl = target_env == "musl" || target_env == "ohos";'
    if 'let mut musl_v1_2_3 =' in text and older in text:
        text = text.replace(older, older + '\n    if target_os == "kosix" {\n        musl_v1_2_3 = true;\n    }')
        build.write_text(text)



def main():
    root = pathlib.Path(sys.argv[1])
    linux_like(root)
    hide_linux_syscalls(root)
    musl_is_recent(root)
    forget_checksums(root)


if __name__ == '__main__':
    main()
