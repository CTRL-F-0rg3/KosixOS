#!/usr/bin/env python3
"""Teaches a crate source tree that only talks to the system through libc about
target_os = "kosix": it builds exactly like on linux-musl (crate_edits.linux_like)."""
import pathlib
import sys

from crate_edits import forget_checksums, linux_like


def main():
    root = pathlib.Path(sys.argv[1])
    linux_like(root)
    forget_checksums(root)


if __name__ == '__main__':
    main()
