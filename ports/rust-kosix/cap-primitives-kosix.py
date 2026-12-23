#!/usr/bin/env python3
"""Teaches a cap-primitives crate source tree about target_os = "kosix".

cap-primitives runs on rustix and picks open(2) flags per OS. KosixOS is listed
with the systems that have neither O_PATH nor O_RSYNC: directories are opened
for reading and synchronous reads fall back to the plain flags.
"""
import pathlib
import sys

from crate_edits import apply_edits, forget_checksums

EDITS = {
    'src/rustix/fs/dir_utils.rs': [(
        '        target_os = "solaris",\n    ))]\n    {\n        OFlags::empty()\n    }',
        '        target_os = "solaris",\n        target_os = "kosix",\n    ))]\n    {\n        OFlags::empty()\n    }',
    )],
    'src/rustix/fs/oflags.rs': [(
        '        target_os = "fuchsia"\n    )))]\n    if options.rsync {',
        '        target_os = "fuchsia",\n        target_os = "kosix"\n    )))]\n    if options.rsync {',
    )],
}


def main():
    root = pathlib.Path(sys.argv[1])
    apply_edits(root, EDITS)
    forget_checksums(root)


if __name__ == '__main__':
    main()
