"""Shared helpers for the *-kosix.py crate rewrites."""
import json
import sys


def forget_checksums(root):
    checksum = root / '.cargo-checksum.json'
    if checksum.exists():
        data = json.loads(checksum.read_text())
        data['files'] = {}
        checksum.write_text(json.dumps(data))


def apply_edits(root, edits):
    """edits: {relative path: [(old, new), ...]}; every old fragment must occur exactly once."""
    for name, pairs in edits.items():
        path = root / name
        text = path.read_text()
        for old, new in pairs:
            if text.count(old) != 1:
                sys.exit(f'{root.name}: {name}: fragment not found exactly once:\n{old}')
            text = text.replace(old, new)
        path.write_text(text)


LINUX = 'target_os = "linux"'
LINUX_OR_KOSIX = 'any(target_os = "linux", target_os = "kosix")'


def linux_like(root):
    """Every cfg that selects linux selects kosix too: the C library has the
    linux-musl API, so code written for linux on top of libc fits kosix.
    Cargo.toml too, for dependencies that are only pulled in on linux."""
    for path in [*root.rglob('*.rs'), root / 'Cargo.toml']:
        text = path.read_text()
        if LINUX in text:
            path.write_text(text.replace(LINUX, LINUX_OR_KOSIX))
