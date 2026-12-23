---
title: kboot, the KosixOS bootloader
subtitle: An own bootloader in xore and FASM that speaks the Limine protocol: BIOS, UEFI x86_64, UEFI ARM64 and UEFI RISC-V, the boot menu, building, disk installation and tests.
kicker: Manual 5 · Bootloader
---

# Overview

**kboot** is the KosixOS bootloader, written in **xore** and **FASM**, in `boot/kboot`. It speaks the same protocol as [Limine](https://github.com/limine-bootloader/limine) (base revision 3) and reads the same `limine.conf`, so the KosixOS kernel cannot tell which of the two started it. Limine stays the default bootloader of the image; kboot is selected with `loader=kboot`.

| Platform | Firmware | File | Status |
|---|---|---|---|
| x86_64 | UEFI | `EFI/BOOT/BOOTX64.EFI` | works (QEMU + OVMF), boots full KosixOS, SMP |
| x86_64 | BIOS | MBR + `kboot-bios.sys` in the "BIOS boot" partition | works (QEMU + SeaBIOS), boots full KosixOS, SMP |
| ARM64 | UEFI | `EFI/BOOT/BOOTAA64.EFI` | works (QEMU `virt` + edk2) with the test kernel |
| RISC-V 64 | UEFI | `EFI/BOOT/BOOTRISCV64.EFI` | works (QEMU `virt` + edk2) with the test kernel |

The KosixOS kernel is x86_64 only for now. On ARM64 and RISC-V kboot is checked with a small test kernel (`boot/kboot/test`) that prints the protocol responses and draws a gradient on the screen.

## What kboot does

1. Starts the platform: under UEFI it keeps the system table and protocols, under BIOS it reads the E820 memory map and sets up its own page allocator.
2. Looks for the ACPI **SPCR** table and, if present, logs to the serial port it names (on x86 without SPCR: COM1, on RISC-V: the SBI console).
3. Sets a graphics mode (GOP or VBE) and draws the **menu**.
4. Opens the boot partition (FAT12/16/32) and reads the configuration.
5. After an entry is chosen it loads the ELF64 kernel and the modules, builds page tables, the memory map and the protocol responses, leaves the firmware (`ExitBootServices`), starts the other processors (x86) and jumps to the kernel.

# Boot menu

The menu screen has a header with a name (`interface_branding` or "KosixOS"), a numbered list of entries with their comments (`comment:`), an auto-boot countdown and a key hint. The bottom-right corner shows the version, firmware and CPU, for example `kboot 0.1 · uefi · x86_64`. Text is drawn with an own bitmap font with Polish letters (`lib/kboot/font.xro`, generated from the fonts in `userspace/assets/fonts`). The interface language is Polish.

| Key | Action |
|---|---|
| `↑` `↓` | move the selection (stops the countdown) |
| `Enter` | boot the selected entry |
| `1`–`9` | boot the entry with that number |

The menu draws into a buffer in RAM and copies only changed pixels to the screen, because the framebuffer may be uncached memory. The countdown follows the firmware clock (an `EVT_TIMER` event under UEFI, the tick counter at 0x46C under BIOS), not the number of loop turns. While loading, the menu shows a progress bar with the current file name. An error (missing file, bad ELF, out of memory) shows a separate screen with the reason; any key returns to the menu.

# Configuration

kboot looks for the configuration file on the boot partition in this order: `/boot/kboot.conf`, `/boot/limine.conf`, `/boot/limine/limine.conf`, `/limine.conf`, `/EFI/BOOT/limine.conf`. The syntax is a subset of Limine's:

```text
timeout: 5
default_entry: 1
interface_branding: KosixOS

/KosixOS
    comment: Aurora desktop
    protocol: limine
    path: boot():/boot/kosixos.elf
    cmdline: quiet
    resolution: 1280x800
    module_path: boot():/boot/fsd
    module_string: caps=blk
```

| Key | Meaning |
|---|---|
| `timeout` | seconds until auto-boot, `no` = wait for a key (default 5) |
| `default_entry` | number of the entry selected at start, from 1 |
| `interface_branding` | menu header |
| `/name` | start of an entry (more `/` are accepted, but kboot does not nest entries) |
| `protocol` | only `limine` |
| `path`, `kernel_path` | kernel file |
| `cmdline`, `kernel_cmdline` | kernel command line |
| `comment` | description under the entry name |
| `resolution` | preferred screen mode `WIDTHxHEIGHT` (depth is ignored) |
| `module_path` | a module; each `module_path` starts a new module |
| `module_string`, `module_cmdline` | string of the last module |

Paths may use the `boot():` resource or none; other resources (`guid()`, `fslabel()`) are not supported and kboot always reads from the partition it started from.

# Limine protocol

kboot answers these requests (IDs as in `limine.h`):

| Request | Response |
|---|---|
| bootloader info | name `kboot`, version `0.1` |
| firmware type | 0 (BIOS) or 2 (UEFI 64-bit) |
| HHDM | `0xffff800000000000` (x86_64, RISC-V), `0xffff000000000000` (ARM64) |
| paging mode | 4 levels (x86_64 4-level, ARM64 48 bits, RISC-V Sv48) |
| stack size | 64 KiB kernel stack (more if requested) |
| entry point | entry address used instead of `e_entry` |
| memory map | regions from E820 or `GetMemoryMap`, merged, with Limine types |
| framebuffer | one framebuffer, 32 bits per pixel |
| module | modules from `module_path`, with string and path |
| executable file, executable cmdline, executable address | kernel file, command line, physical and virtual base |
| RSDP | physical address of the RSDP |
| EFI system table | address of the system table (UEFI only) |
| device tree blob | DTB from the UEFI configuration table (ARM64, RISC-V) |
| RISC-V BSP hart id | from `RISCV_EFI_BOOT_PROTOCOL` |
| MP | x86_64 only: all enabled processors from the MADT (types 0 and 9) |

## Memory at kernel entry

- The ELF64 kernel is loaded by its program headers into the higher half (usually `0xffffffff80000000`), each segment with the permissions from `p_flags`.
- The HHDM maps the low 4 GiB and every 1 GiB block that contains anything from the memory map. On ARM64 a block with RAM gets normal memory, a block holding only the framebuffer its own AttrIndx ("framebuffer"), and the rest device memory (MMIO); on x86_64 and RISC-V the memory type comes from the platform's MTRRs or PMAs.
- The lower half (the identity map kboot itself uses) is removed before the jump: x86_64 moves to its HHDM alias and clears PML4 entries 0–255, ARM64 sets an empty `TTBR0`, RISC-V clears the lower 256 root entries.
- kboot and firmware memory (including the page tables) is reported as `BOOTLOADER_RECLAIMABLE`, ACPI code and data as `ACPI_RECLAIMABLE`/`ACPI_NVS`.

| CPU | State at kernel entry |
|---|---|
| x86_64 | 64-bit mode, kboot's GDT (code 0x28, data 0x30), interrupts off, SSE on |
| ARM64 | EL1 (kboot drops from EL2 to EL1), MMU and caches on, MAIR `0xFF0044FF` |
| RISC-V | S mode, `satp` = Sv48, `a0`/`a1` undefined (hart id is in the protocol response) |

## Multiprocessing (x86_64)

When the kernel sends the MP request, kboot reads the MADT, copies a FASM trampoline to a page below 1 MiB and wakes each processor with INIT–SIPI–SIPI (xAPIC or x2APIC). The processor goes from real mode to 64-bit mode on the same page tables as the BSP, sets its own 64 KiB stack and spins until `goto_address` in its `limine_mp_info` is set. KosixOS booted by kboot with `-smp 4` reports "4 logical processors (4 started)". ARM64 and RISC-V do not answer the MP request yet.

# Source layout

```text
boot/kboot/
  main.xore                entry: kboot::run()
  lib/kboot/               shared part (xore)
    lib.xro                boot flow, mapping, kernel handoff
    menu.xro draw.xro      menu, drawing, text
    font.xro               bitmap font (generated)
    config.xro             limine.conf parser
    partition.xro fat.xro  GPT/MBR and FAT12/16/32
    elf.xro                ELF64 loading
    limine.xro             protocol requests and responses
    memmap.xro paging.xro  memory map, page tables
    acpi.xro smp.xro       SPCR, MADT, processor start
    heap.xro mem.xro text.xro
  platform/uefi/platform/  UEFI firmware (xore)
  platform/bios/platform/  BIOS: E820, int 13h, VBE, keyboard (xore + FASM)
  cpu/x86_64/cpu/          page tables, GDT, jump, SMP trampoline (xore + FASM)
  cpu/aarch64/cpu/         page tables, EL2→EL1, PL011 (xore + AArch64 asm)
  cpu/riscv64/cpu/         Sv48, SBI (xore + RISC-V asm)
  bios/mbr.asm             MBR sector (FASM)
  bios/stage2.asm          stage 2: real mode → 64-bit, BIOS calls (FASM)
  link/                    linker scripts
  tools/                   elf2efi, kboot-install (xore), make_font.py
  test/                    test kernel and QEMU scripts
```

The shared code knows neither the firmware nor the CPU: it calls the `platform` and `cpu` modules, and the build script picks their implementation with `XORE_PATH=lib:platform/<firmware>:cpu/<cpu>`. Every implementation has the same public functions (`allocate_pages`, `read_sectors`, `framebuffer`, `read_key`, `exit_firmware` in `platform`; `leaf_entry`, `table_entry`, `enter`, `halt`, `debug_byte` in `cpu`).

## Inline assembly

xore has two kinds of `fasm { }` blocks:

- **inside a function**: LLVM inline assembly with `{variable}` operands; the syntax follows the CPU (Intel on x86_64, GNU on AArch64 and RISC-V). UEFI calls on ARM64/RISC-V, system registers and barriers are written this way;
- **at module level**: real FASM assembled into a separate ELF64 object (x86_64 only). The SMP trampoline, `kboot_enter` and the gate to BIOS calls are written this way.

The BIOS MBR sector and stage 2 are separate FASM files in `bios/`.

On x86-64 the xore compiler does not use the red zone (128 bytes below RSP) in programs without an OS. Under UEFI kboot runs on the firmware stack with interrupts enabled, and every timer interrupt pushes a frame below RSP; variables in the red zone would be overwritten at random.

## UEFI path

xore compiles kboot into a PIE ELF linked at address 0 (`link/uefi.ld`, `link/ld-pie.sh`). The `tools/elf2efi.xore` tool turns the `PT_LOAD` segments into PE32+ sections and the `R_*_RELATIVE` relocations into a `.reloc` table (DIR64), so firmware can load the image at any address. The subsystem is EFI application (10), the machine x64 (0x8664), AA64 (0xAA64) or RISCV64 (0x5064).

## BIOS path

```text
sector 0      mbr.asm (440 B)  → reads stage 2 with int 13h AH=42h to 0x8000
0x8000        stage2.asm       → A20, GDT, 4 GiB page tables, SSE, 64-bit mode
0x10000       kboot core       → the same code as under UEFI, "bios" platform
```

- `stage2.asm` maps the low 4 GiB with 2 MiB pages (tables at 0x1000–0x6FFF), enables long mode and calls the core through the address stored at its start (`link/bios.ld`: header `QUAD(_start) QUAD(__kboot_end)`). The stack is at 0x90000.
- Stage 2 exposes the address of `bios_call` at 0x8008: the core fills a register block at 0x600, and `bios_call` drops to compatibility mode, turns paging off, goes through 16-bit protected mode to real mode, runs `int N` and comes back the same way. This lets the disk (int 13h), screen (VBE int 10h), keyboard (int 16h), time (int 15h) and memory map (E820) code be written in xore.
- Disk reads go through a bounce buffer at 0x70000, because the BIOS only sees the first 1 MiB.
- Screen mode: kboot walks the VBE mode list (32 bits, linear framebuffer) and picks the entry's `resolution` first, then 1280×800, 1280×720, 1024×768, 800×600, and finally the largest mode not above 1920×1080.
- `kboot-bios.sys` is stage 2 padded to 32 KiB plus the core; the whole thing must end below 0x78000.

## Installing on a disk (BIOS)

```sh
boot/kboot/build/kboot-install disk.img \
    boot/kboot/build/bios-x86_64/kboot-mbr.bin boot/kboot/build/bios-x86_64/kboot-bios.sys
```

`kboot-install` writes stage 2 into the GPT partition of type "BIOS boot" (`21686148-6449-6E6F-744E-656564454649`), or on an MBR disk into the sectors from 1 up to the first partition. It copies the 440 bytes of MBR code to sector 0 (the partition table is kept), writes the stage 2 LBA (offset 0x1A0, 8 bytes) and the sector count (0x1A8, 2 bytes) and sets the 0x55AA signature. It then prints "kboot: etap 2 w sektorach A..B" (stage 2 in sectors A..B). The image from `just img` has the "BIOS boot" partition from 1 MiB to 2 MiB and the ESP from 2 MiB.

# Building and running

You need the xore compiler from the submodule (`Xore-L/selfhost/build/xore`), `ld.lld`, `llvm-objcopy`, `fasm`, and for the tests QEMU with edk2 for all three CPUs and SeaBIOS.

```sh
just kboot                 # tools + all four variants → boot/kboot/build
just kboot-test            # the test kernel on every platform in QEMU
just img-kboot             # KosixOS image with kboot instead of Limine (UEFI and BIOS)
just run-kboot             # that image under OVMF
just run-kboot bios        # that image under SeaBIOS
```

By hand, from `boot/kboot`:

```sh
./build.sh tools           # build/elf2efi, build/kboot-install
./build.sh uefi x86_64     # build/uefi-x86_64/BOOTX64.EFI
./build.sh uefi aarch64    # build/uefi-aarch64/BOOTAA64.EFI
./build.sh uefi riscv64    # build/uefi-riscv64/BOOTRISCV64.EFI
./build.sh bios x86_64     # build/bios-x86_64/kboot-mbr.bin, kboot-bios.sys
```

In `boot/justfile` the `loader` variable selects the image's bootloader: `just loader=kboot img` copies kboot's `BOOTX64.EFI` to the ESP and installs its BIOS stage with `kboot-install` instead of `limine bios-install`. `limine.conf` stays the same.

## Test kernel

`boot/kboot/test` holds a kernel in xore with the Limine requests in C (`requests.c`). It prints every response to the serial port (COM1, PL011 at HHDM+0x09000000 or the SBI console), draws a gradient on the screen and ends with `kboot-test: OK`.

```sh
test/build.sh aarch64      # kernel for the CPU
test/make-disk.sh aarch64  # GPT disk with ESP, kernel, hello.txt module and limine.conf
test/run.sh aarch64 20     # QEMU; serial-aarch64.txt and screen-aarch64.ppm in build/test-aarch64
test/all.sh                # everything on all four platforms
```

| Variant | QEMU machine | Result |
|---|---|---|
| `x86_64` | q35, OVMF | `kboot-test: OK` |
| `bios` | q35, SeaBIOS | `kboot-test: OK` |
| `aarch64` | virt, cortex-a72, edk2, ramfb, virtio-blk | `kboot-test: OK`, 800×600 screen |
| `riscv64` | virt, edk2 (pflash), ramfb, virtio-blk | `kboot-test: OK` |

Full KosixOS with kboot was booted from `build/kboot.img`: under SeaBIOS (1280×800 screen, 4 CPUs, login screen) and under OVMF (desktop, 4 CPUs).

# Limitations

- No ISO image (El Torito); kboot boots from a GPT/MBR disk or USB stick.
- Only a FAT boot partition; no ext2, KosixFS or `guid()`/`fslabel()` resources.
- Only the `limine` protocol; no `linux`, `multiboot` or chainloading (`efi_chainload`).
- Additional processors are started on x86_64 only.
- ARM64 and RISC-V need a GOP screen with a linear framebuffer (for example `ramfb` or VGA); `virtio-gpu` under edk2 does not provide one.
- RISC-V needs Sv48 (`satp` mode 9); Sv39-only machines are not supported.
- Under BIOS the kernel and modules must fit into the largest free RAM region between 1 MiB and 4 GiB.
- There is no entry editor in the menu yet (like `e` in Limine).
