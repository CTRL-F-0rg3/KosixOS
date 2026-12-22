#!/usr/bin/env python3
"""Teaches a rustix crate source tree about target_os = "kosix".

rustix already falls back to its libc backend for every OS other than linux, so
kosix is built as a generic unix on top of the rewritten libc crate. Only the
places that list each OS explicitly need kosix added, with musl's choices.
"""
import pathlib
import sys

from crate_edits import apply_edits, forget_checksums

EDITS = {
    'src/ioctl/mod.rs': [(
        '// Musl uses `c_int`.\n#[cfg(all(\n    not(linux_raw),\n    target_os = "linux",',
        '// Musl uses `c_int`.\n#[cfg(all(\n    not(linux_raw),\n    any(target_os = "linux", target_os = "kosix"),',
    )],
    'src/backend/libc/fs/types.rs': [(
        '            target_os = "hurd",\n            target_os = "l4re",\n            target_os = "linux",\n            target_os = "wasi",\n        )))]\n        const NO_HIDE_STALE',
        '            target_os = "hurd",\n            target_os = "kosix",\n            target_os = "l4re",\n            target_os = "linux",\n            target_os = "wasi",\n        )))]\n        const NO_HIDE_STALE',
    )],
}


def main():
    root = pathlib.Path(sys.argv[1])
    apply_edits(root, EDITS)
    forget_checksums(root)


if __name__ == '__main__':
    main()
