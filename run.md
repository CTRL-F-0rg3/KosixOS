# Running KosixOS

## Requirements

- `just`
- `gcc` and `ld` (native `base-devel` works when no cross-compiler or AUR is available)
- `parted` and `mtools`
- `qemu-system-x86_64`
- `third_party/limine.h` and Limine files under `boot/usr/`

## Commands

Run from the project root:

```bash
just kernel   # build build/kosixos.elf
just img      # build GPT/FAT32 image and install Limine
just run      # build image and run in QEMU
just clean    # remove build/
