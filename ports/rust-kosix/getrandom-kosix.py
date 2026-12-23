#!/usr/bin/env python3
"""Teaches a getrandom crate source tree (0.2, 0.3 or 0.4) about target_os = "kosix".

The KosixOS C library provides getrandom(2) and musl's __errno_location, exactly
what getrandom uses on GNU Hurd, so kosix joins hurd in every list of targets.
"""
import pathlib
import sys

from crate_edits import forget_checksums

HURD = 'target_os = "hurd"'
HURD_AND_KOSIX = 'target_os = "hurd", target_os = "kosix"'


def main():
    root = pathlib.Path(sys.argv[1])
    for path in [*root.glob('src/**/*.rs'), root / 'Cargo.toml']:
        text = path.read_text()
        if HURD in text:
            path.write_text(text.replace(HURD, HURD_AND_KOSIX))
    forget_checksums(root)


if __name__ == '__main__':
    main()
