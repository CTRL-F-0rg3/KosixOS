---
title: System Architecture
subtitle: How KosixOS works: boot, the microkernel, processes and memory, system calls, IPC and schemes, users, graphics, input, networking and sound.
kicker: Manual 3 · System
---

# Overview

KosixOS is a **microkernel** system for x86_64 (UEFI and BIOS), with ARM64 and RISC-V support planned. The kernel (C, Zig, assembly) manages memory, processes, interrupts and IPC, and contains a few drivers where performance matters: USB (xHCI), disks (NVMe, AHCI, SD) and part of USB networking. Everything else, the file system, TCP/IP, graphics, sound and login, runs as user space processes written mostly in Rust.

```text
  applications:  kterm  Files  Settings  plasma-fox  C/Java/std programs
      │  open/read/write on schemes            │  wire protocol
      ▼                                        ▼
  services:  fsd  sysd  netd  soundd  authd  piped  ttyd     loom (compositor)
             btd  i2chidd  ps2d  seriald  displayd           vgpu  intel-*  amd-gpu
      │  system calls (syscall)
      ▼
  kernel:  memory · processes and threads · scheduler · IPC · schemes · capabilities
           xHCI/USB · NVMe · AHCI · SDHCI · usbnet · btusb · ACPI · PCI
```

## Languages in the system

| Layer | Language |
|---|---|
| kernel | C (`kernel/src`), Zig (`ahci.zig`), x86_64 assembly |
| daemons, drivers, desktop libraries | Rust `no_std` (`userspace/`) |
| new applications | Rust std (`userspace/std`), C/C++ (musl, `libkosix`, `libsys`) |
| ports | C, C++, Java, Lua, Rust (see the [Porting Manual](porting.md)) |
| host tools | Python (KosixOS Studio, documentation), `just` |

# Boot

1. **Limine** (UEFI or BIOS) loads `kosixos.elf` and the modules listed in `limine.conf` (disk image) or `limine-live.conf` (USB stick).
2. `kmain` sets up the GDT, IDT, FPU, system calls, ACPI, the clock (invariant TSC), power management and PCI, then the disk and USB drivers.
3. `spawn_modules` starts the modules in the order of the configuration file, each with the capabilities from `module_string: caps=…`.
4. `fsd` mounts KosixFS (`file:`) and the FAT partition (`boot:`); in live mode the root is a ramdisk.
5. `greeter` runs the session: it starts `login-screen`, and after login `kterm` as the user; `kterm` starts the programs listed in `/etc/sys/session` (for example the Aurora desktop).

Instead of Limine the image can boot with the own **kboot** bootloader (xore and FASM, the same protocol and the same `limine.conf`): `just img-kboot`, `just run-kboot`. See [kboot, the KosixOS bootloader](bootloader.md).

| Module | Capabilities | Role |
|---|---|---|
| `fsd` | `blk` | file systems `file:`, `boot:`, `install:` |
| `sysd` | `power,dev` | `sys:` (information, power, host name, USB) |
| `authd` | none | `auth:` (passwords, accounts, privilege elevation) |
| `piped` | none | `pipe:` (pipes, Unix sockets) |
| `ps2d`, `seriald` | `dev` | PS/2 keyboard and mouse, COM ports |
| `displayd` | `dev` | display outputs |
| `intel-gen7`, `intel-gen9`, `intel-gen12`, `intel-arc`, `amd-gpu`, `soundd`, `i2chidd` | `dev` | started by `sysd` only when their hardware is present (`/etc/sys/drivers.conf`, state in `sys:/drivers`) |
| `netd`, `btd` | `dev` | networking, Bluetooth |
| `vgpu` | `fb` | framebuffer for the compositor |
| `loom` | `input` | window compositor |
| `greeter`, `ttyd` | none / `input` | session and text terminals |

# The kernel

## Memory

- Physical memory is handed out by the page allocator (`pmm`), virtual memory through per-process page tables.
- Anonymous memory is **lazy** (`PTE_LAZY`): a page is created on first access, so programs can reserve large areas (e.g. 64 GiB for the JVM). `PROT_NONE` is real protection.
- `fork` copies pages eagerly (no copy-on-write); `exec` replaces the process image.
- Shared memory (`SYS_SHM_*`) is used for window buffers and large transfers between processes.

## Processes and threads

A process is a group of threads sharing an address space, descriptors and credentials (`struct cred`: uid, gid, groups). Threads are created with `SYS_THREAD_CREATE` and synchronise with futexes (`SYS_FUTEX_WAIT`/`WAKE`). The limit is 256 processes.

The scheduler (`fair.c`) shares time fairly, with the policies `SCHED_NORMAL`, `SCHED_BATCH`, `SCHED_IDLE` and the real-time `SCHED_FIFO` and `SCHED_RR` (`rt::proc::sched_set`, `nice`). The kernel supports multiple cores (SMP).

The scheduler accounts the CPU time of every thread (`se.sum_exec`), without splitting it into user and kernel time. `SYS_SCHED_GET` returns it for any thread (`runtime_ns`), and the `cpu_ns` field of `SYS_PROC_INFO` is the sum over all threads of the process, including threads that have already exited (`exited_exec`). The musl overlay exposes it through `clock_gettime(CLOCK_THREAD_CPUTIME_ID)`, `CLOCK_PROCESS_CPUTIME_ID`, `pthread_getcpuclockid`, `clock_getcpuclockid` and `getrusage` (`RUSAGE_SELF`, `RUSAGE_THREAD`; all of it goes to `ru_utime`). Test: `test-cputime`.

A process name (16 characters, shown by `ps` and `sys:/proc`) comes from `argv[0]`. musl starts a dynamic program as `ld-musl-x86_64.so.1 <program> <arguments>`, so in that case the kernel takes the name from the second argument: a Java process is called `java`, not `ld-musl-x86_64`.

## Signals and exceptions

CPU exceptions (page fault, division by zero) are delivered by the kernel to a dispatcher in user space (`SYS_FAULT_ENTRY`/`SYS_FAULT_RETURN`), which musl turns into synchronous signals (`SIGSEGV`, `SIGFPE`). Asynchronous signals between threads (`kill`, `tkill`) are still ignored.

## Power management

The kernel is **tickless**: idle cores stop the LAPIC timer, and the boot core programs a one-shot alarm for the nearest deadline. Idle uses `MWAIT` (C-states), performance uses HWP and EPB; RAPL and temperature are reported through `SYS_POWER` (`rt::dev::power_info`). In QEMU an idle system wakes up about 18 times per second.

# System calls

## Convention

| Architecture | Instruction | Number | Arguments | Result |
|---|---|---|---|---|
| x86_64 | `syscall` | `rax` | `rdi`, `rsi`, `rdx`, `r10`, `r8`, `r9` | `rax` |
| aarch64 | `svc #0` | `x8` | `x0`–`x5` | `x0` |
| riscv64 | `ecall` | `a7` | `a0`–`a5` | `a0` |

A non-negative result means success, a negative one is an error code. On x86_64 `syscall` clobbers `rcx` and `r11`. The functions `rt::sys::call0`…`call6` and `kx_syscall` from `kosix/sys.h` wrap this convention.

## Error codes

| Code | Kernel | `rt::fs::Error` | Meaning |
|---|---|---|---|
| −1 | `K_EINVAL` | `Invalid` | invalid argument |
| −2 | `K_ENOSYS` | `NoSys` | operation not supported |
| −3 | `K_ENOMEM` | `NoMemory` | out of memory |
| −4 | `K_EPERM` | `Denied` | permission denied |
| −5 | `K_EBADCAP` | `NoScheme` | bad handle or no such scheme |
| −6 | `K_EAGAIN` | `Busy` | try again |
| −7 | `K_EDEAD` | `Dead` | the other side is dead |
| −8 | `K_EFAULT` | `Fault` | bad pointer |
| −9 | `K_ETIMEDOUT` | | timed out |
| −10 | `K_EEXIST` | `Exists` | already exists |
| −11 | `K_E2BIG` | | data too large |
| −20…−29 | | `NotFound`, `NotDir`, `IsDir`, `NotEmpty`, `NoSpace`, `Io`, `ReadOnly`, `NameTooLong`, `BadHandle`, `BrokenPipe` | file errors reported by services |

## Call table

Numbers are stable: new calls are only ever appended to `kernel/include/syscall_nr.h`.

| No | Name | No | Name | No | Name |
|---|---|---|---|---|---|
| 0 | `EXIT` | 33 | `FB_INFO` | 66 | `DEV_MAP` |
| 1 | `YIELD` | 34 | `FB_MAP` | 67 | `PIO` |
| 2 | `DEBUG_WRITE` | 35 | `INPUT_READ` | 68 | `IRQ` |
| 3 | `GETPID` | 36 | `BLK_INFO` | 69 | `INPUT_PUSH` |
| 4 | `GETTID` | 37 | `BLK_READ` | 70 | `SCHED_SET` |
| 5 | `SLEEP_NS` | 38 | `CLOCK_REALTIME` | 71 | `SCHED_GET` |
| 6 | `TIME_NS` | 39 | `SYSINFO` | 72 | `DMA_ALLOC` |
| 7 | `VM_MAP` | 40 | `BLK_WRITE` | 73 | `BLK_COUNT` |
| 8 | `VM_UNMAP` | 41 | `BLK_FLUSH` | 74 | `ACPI_TABLE` |
| 9 | `VM_PROTECT` | 42 | `POWER` | 75 | `SHM_PHYS` |
| 10 | `PROC_SPAWN` | 43 | `PROC_INFO` | 76 | `KLOG` |
| 11 | `PROC_WAIT` | 44 | `SCHEME_CREATE` | 77 | `FUTEX_WAIT` |
| 12 | `PROC_KILL` | 45 | `SCHEME_RECV` | 78 | `FUTEX_WAKE` |
| 13 | `THREAD_CREATE` | 46 | `SCHEME_REPLY` | 79 | `THREAD_CLEAR_TID` |
| 14 | `THREAD_EXIT` | 47 | `SCHEME_LIST` | 80 | `FORK` |
| 15 | `EP_CREATE` | 48 | `OPEN` | 81 | `EXEC` |
| 16 | `EP_DESTROY` | 49 | `READ` | 82 | `VM_QUERY` |
| 17 | `IPC_SEND` | 50 | `WRITE` | 83 | `FAULT_ENTRY` |
| 18 | `IPC_RECV` | 51 | `SEEK` | 84 | `FAULT_RETURN` |
| 19 | `IPC_CALL` | 52 | `CLOSE` | 85 | `PREAD` |
| 20 | `IPC_REPLY` | 53 | `FSTAT` | 86 | `PWRITE` |
| 21 | `IPC_REPLY_RECV` | 54 | `FSYNC` | 87 | `CRED_GET` |
| 22 | `NOTIFY_CREATE` | 55 | `UNLINK` | 88 | `CRED_SET` |
| 23 | `NOTIFY_SIGNAL` | 56 | `MKDIR` | 89 | `GETPPID` |
| 24 | `NOTIFY_WAIT` | 57 | `RENAME` | 90 | `FOREIGN_ENTRY` |
| 25 | `NOTIFY_POLL` | 58 | `DUP` | 91 | `BLK_UNLOCK` |
| 26 | `SHM_CREATE` | 59 | `SCHEME_FD` | 92 | `USB_LIST` |
| 27 | `SHM_MAP` | 60 | `FCALL` | 93 | `PKT_LIST` |
| 28 | `SHM_UNMAP` | 61 | `FTRUNCATE` | 94 | `PKT_SEND` |
| 29 | `CAP_DUP` | 62 | `FS_BASE` | 95 | `PKT_RECV` |
| 30 | `CAP_DROP` | 63 | `VT` | 96 | `FD_PASS` |
| 31 | `CAP_TRANSFER` | 64 | `PCI_LIST` | 97 | `GS_BASE` |
| 32 | `EP_LOOKUP` | 65 | `PCI_CFG` | | |

Some calls require boot capabilities (see the [Driver Developer Manual](drivers.md#capabilities)):

| Capability | Calls |
|---|---|
| `CAP_FB` | 33 `FB_INFO`, 34 `FB_MAP` |
| `CAP_INPUT` | 35 `INPUT_READ`, 63 `VT` |
| `CAP_BLK` | 36 `BLK_INFO`, 37 `BLK_READ`, 40 `BLK_WRITE`, 41 `BLK_FLUSH`, 73 `BLK_COUNT`, 91 `BLK_UNLOCK` |
| `CAP_POWER` | 42 `POWER` (power off and reboot; root may also change profiles) |
| `CAP_DEV` | 64 `PCI_LIST`, 65 `PCI_CFG`, 66 `DEV_MAP`, 67 `PIO`, 68 `IRQ`, 69 `INPUT_PUSH`, 72 `DMA_ALLOC`, 74 `ACPI_TABLE`, 75 `SHM_PHYS`, 93–95 `PKT_*` |

# IPC: endpoints

The simplest form of communication is messages through named **endpoints**. A message has a label (`label`) and six registers (`regs`); larger data goes through shared memory.

| Operation | Rust (`rt::ipc`) | C (`kosix/ipc.h`) |
|---|---|---|
| create | `Endpoint::create("name")` | `kx_endpoint_create` |
| look up | `Endpoint::lookup`, `wait_for` | `kx_endpoint_lookup`, `kx_endpoint_wait` |
| send | `send(&Msg)` | `kx_send` |
| request with reply | `call(&Msg)` | `kx_call` |
| receive | `recv`, `try_recv`, `recv_timeout` | `kx_recv`, `kx_try_recv` |
| reply | `rt::ipc::reply(&msg.reply_to(…))` | `kx_reply` |
| shared memory | `Shm::create`, `Shm::map` | `kx_shm_create`, `kx_shm_map` |

```rust
use rt::ipc::{Endpoint, Msg};

let server = Endpoint::create("echo").unwrap();
loop {
    let Ok(msg) = server.recv() else { continue };
    rt::ipc::reply(&msg.reply_to(0, &[msg.regs[0] + 1]));
}
```

```rust
let echo = Endpoint::wait_for("echo");
let answer = echo.call(&Msg::new(1, &[41])).unwrap();
assert_eq!(answer.regs[0], 42);
```

The compositor (`wire`), the framebuffer server (`vgpu`) and GPU acceleration (`gpu-accel`) run on endpoints.

# Schemes and files

Everything that looks like a file goes through **schemes**. A path `name:rest` goes to the process that registered the scheme `name` (`SYS_SCHEME_CREATE`); a path without a prefix belongs to `file:`. The kernel turns every `open`, `read`, `write`, `seek`, `fstat`, `close`, `unlink`, `mkdir`, `rename`, `ftruncate`, `fsync` and `fcall` (the `ioctl` equivalent) into a packet for the service and waits for the reply.

```text
 program                 kernel                         service (e.g. soundd)
 open("audio:volume") ─▶ OP_OPEN packet, client cred ─▶ Scheme::open → handle 3
 read(fd, buf)        ─▶ OP_READ packet, handle 3    ─▶ Scheme::read → "70\n"
 ◀────────────────────── reply: result + data ◀────────
```

A packet (`rt::scheme::Packet`) carries the request id, the operation, the pid, the handle, two arguments, the data length and the client's uid, gid and groups, so the service checks permissions itself. A single `fcall` carries up to 1 MiB of data.

Additional mechanisms:

- `SYS_SCHEME_FD` turns a service handle into a process descriptor (e.g. `piped` creates the pipe ends),
- `SYS_FD_PASS` parks a descriptor and hands it to another process for a token (descriptor passing over Unix sockets),
- a client gets `K_EDEAD` when the service has died; the service knows the client is dead when `scheme::deliver` returns `false`.

## Scheme map

| Scheme | Service | Contents |
|---|---|---|
| `file:` | `fsd` | KosixFS: home directories, `/usr`, `/etc` |
| `boot:` | `fsd` | the FAT partition with the kernel and modules (read only) |
| `install:` | `fsd` | the installer (live mode only): `disks`, `status`, `start` |
| `sys:` | `sysd` | `version`, `uptime`, `memory`, `proc`, `devices`, `usb`, `schemes`, `power`, `hostname`, `null`, `zero`, `random` |
| `auth:` | `authd` | login, `useradd`, `userdel`, `setadmin`, `setpass`, `lang` |
| `pipe:` | `piped` | pipes and Unix sockets for musl |
| `net:` | `netd` | `tcp`, `udp`, `interfaces`; DHCP, DNS from `/etc/resolv.conf` |
| `audio:` | `soundd` | `pcm`, `volume`, `mute`, `status` |
| `bt:` | `btd` | `status`, `devices`, `ctl` |
| `i2c:` | `i2chidd` | `status`, `log`, `devices`, `hid`, `events`, `ctl`… |
| `display:` | `displayd` | display outputs |
| `serial:` | `seriald` | `ttyS1`–`ttyS3`, `status` |
| `intelgpu:`, `intelarc:`, `amdgpu:` | GPU drivers | state and diagnostics |

## File systems

**KosixFS** (`userspace/kosixfs`) uses 4 KiB blocks, an owner (uid, gid) and an rwx mode with sticky and setgid bits. `fsd` enforces permissions on every operation; `chmod` and `chown` are the `fcall` requests 0x4b01 and 0x4b02. The boot partition is FAT (`userspace/kfat`). The disk image uses GPT: a BIOS boot partition, the ESP (FAT32 with Limine, the kernel and modules) and KosixFS on the rest of the disk.

## Configuration

| File | Meaning |
|---|---|
| `/etc/sys/theme.conf` | theme, accent, glass (`man wyglad`) |
| `/etc/sys/windows.conf` | window decorations and transparency (`man okna`) |
| `/etc/sys/wallpaper.conf` | wallpaper (`man tapeta`) |
| `/etc/sys/locale.conf` | system language |
| `/etc/sys/session` | programs started in the session |
| `/etc/sys/greeter.conf` | automatic login |
| `/etc/passwd`, `/etc/group`, `/etc/shadow` | accounts (PBKDF2-SHA256 passwords) |
| `/etc/hostname`, `/etc/resolv.conf` | host name, DNS servers |
| `/usr/share/apps/*.app` | applications in the launcher |

A file in `~/.config/kosix/` takes precedence over the same file in `/etc/sys/` (`rt::config`).

# Users and security

Every process has credentials (uid, gid, up to 16 groups), inherited on `spawn` and `fork`. The `root` account (uid 0) and members of the `wheel` group (gid 10) are administrators. Default accounts in the image: `root`/`root` and `kosix`/`kosix`.

The system has no setuid files. Changing identity goes through `authd`: a program (`login`, `su`, `sudo`, `passwd`) opens `auth:` and passes the password, and after verification `authd` changes the credentials of the waiting client (`SYS_CRED_SET`). Only processes with boot capabilities or root can change another process's credentials.

Hardware capabilities (`CAP_*`) are separate from users: only a process started by the kernel as a module has them, regardless of its uid.

# Graphics and windows

```text
  application ──wire──▶ loom ──vgpu──▶ framebuffer / intel-gen7/gen12 (gpu-accel) ──▶ screen
   (Surface in shm)      composition,    displayd: modes, EDID, outputs
                         decorations, glass
```

- **`vgpu`** provides the framebuffer (`CAP_FB`), and a GPU driver can accelerate copying (`gpu-accel`).
- **`loom`** is the compositor: it keeps window surfaces in shared memory, draws decorations, shadows, background blur and transparency, and routes input.
- **The desktop environment** (e.g. Aurora, generated by KosixOS Studio on top of `sys-studio` and `sys-shell`) is an ordinary client with the shell role: it draws the wallpaper, panel and dock, and applies the rules from `windows.conf` through `WM_DECORATION`/`WM_OPACITY`. The principle: the compositor only draws, the desktop decides how things look.
- Applications use `sys-app`, `eframe`, `libkosix` or `wire` directly (see the [Application Developer Manual](applications.md)).

# Input

Drivers (`ps2d`, `i2chidd`, USB HID in the kernel) turn device signals into `INPUT_KEY`, `INPUT_REL`, `INPUT_ABS`, `INPUT_BTN` and `INPUT_GESTURE` events in the kernel. The queue is read by `loom` (graphics mode, virtual terminal 7) and `ttyd` (text terminals 1–6). The compositor translates HID codes into characters according to the keyboard layout (Polish with AltGr), handles key repeat and sends `EV_KEY`/`EV_POINTER` to the focused window.

# Networking

`netd` (smoltcp) handles PCI network cards (e1000, rtl8169) and USB networking from the kernel (`usbnet`: CDC-ECM, RNDIS, phone tethering). It provides DHCP, DNS and TCP/UDP sockets under `net:tcp` and `net:udp`; musl maps BSD sockets onto them, so `connect`, `send`, `recv` and `getaddrinfo` work. Still missing: `listen`/`accept`, IPv6, TLS and Wi-Fi.

`net:/interfaces` describes the interfaces, one per line, with fields separated by two spaces: name, driver, model, MAC, link state, IPv4 address (or `brak IP`) and prefix length. It is read by Settings, the kosh `ip` command and `java.net.NetworkInterface`. New fields are only ever appended to the end of the line. `btd` handles Bluetooth adapters over HCI (device discovery for now).

# Sound

`soundd` drives the Intel HDA controller: it configures the codec, the stream and the DMA buffer, and programs write 16-bit samples to `audio:pcm`. Volume and mute are the files `audio:volume` and `audio:mute`. The `sound` library decodes WAV and MP3; the `play` and `volume` commands and the Music application are built on it.

# Repository layout

| Directory | Contents |
|---|---|
| `kernel/` | the kernel: `src/` (C, Zig, assembly), `include/` (headers, system call numbers) |
| `userspace/` | Rust `no_std` workspace: `rt`, daemons, drivers, libraries, applications |
| `userspace/std/` | Rust std workspace: `egui`, `eframe`, std programs |
| `userspace/c/` | `libkosix`, games and tests in C |
| `ports/` | port recipes (musl, toolchain, vim, nvim, tcc, Rust, Java…) |
| `desktops/` | desktop projects for KosixOS Studio |
| `tools/` | host tools: `studio` (KosixOS Studio), `docs` (this documentation) |
| `boot/` | building the disk image and ISO |
| `rootfs/` | files copied into the image |
| `docs/` | manuals (Markdown, PDF) and the documentation theme |
| `build/` | build output (images, toolchain, `build/docs`) |
