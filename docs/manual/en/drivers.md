---
title: Driver Developer Manual
subtitle: KosixOS drivers and system services: user space daemons, schemes, PCI, MMIO, interrupts, DMA, and kernel drivers (block, USB, packet devices).
kicker: Manual 2 · Drivers
---

# The driver model

KosixOS has two kinds of drivers:

| Kind | Where | Examples | When |
|---|---|---|---|
| **user space daemon** | `userspace/<name>`, Rust `no_std` + `rt` | `netd` (e1000, rtl8169), `soundd` (HDA), `i2chidd` (touchpad), `ps2d`, `seriald`, `intel-gen7/9/12`, `intel-arc`, `amd-gpu`, `displayd`, `btd` | by default: a crash does not bring the system down, and the code is easier to test |
| **kernel driver** | `kernel/src/dev`, C (or Zig) | xHCI and USB, NVMe, AHCI, SDHCI, `usbnet`, `btusb`, ACPI, PCI | when throughput and latency matter (disks, USB) or the device is needed before the daemons start |

The rule: if a driver can be written as a daemon, it is written as a daemon. The kernel keeps only what it must.

## How a daemon sees hardware

A daemon gets a handful of primitives from the kernel, wrapped in `rt::hw` and `rt::dev`:

| Primitive | `rt` function | System call |
|---|---|---|
| PCI device list | `hw::pci_devices()` | `SYS_PCI_LIST` |
| PCI configuration space | `PciDev::read`, `write`, `enable`, `capabilities` | `SYS_PCI_CFG` |
| mapping a BAR (MMIO) | `PciDev::map(bar)` → `Mmio` | `SYS_DEV_MAP` |
| MMIO outside PCI (from ACPI) | `hw::map_phys(phys, len)` | `SYS_DEV_MAP` |
| I/O ports | `hw::inb`/`outb`/`inw`/`outw`/`inl`/`outl` | `SYS_PIO` |
| interrupts | `irq_claim`, `irq_claim_msi`, `irq_wait`, `irq_release` | `SYS_IRQ` |
| DMA memory | `hw::Dma::alloc(len)` | `SYS_DMA_ALLOC` |
| ACPI tables | `hw::acpi_table(b"DSDT", 0)` | `SYS_ACPI_TABLE` |
| input events | `hw::input_push(kind, code, value)` | `SYS_INPUT_PUSH` |
| kernel packet devices | `hw::pkt_devices`, `pkt_send`, `pkt_recv` | `SYS_PKT_*` |
| USB device list | `hw::usb_devices()` | `SYS_USB_LIST` |

Full API: [rt::hw](api:system/rt/hw/index.html) and [rt::dev](api:system/rt/dev/index.html).

## Capabilities

Hardware access requires process capabilities, which are granted **only at boot**: a process started later from user space (`spawn`, `exec`) has none, while threads and `fork` children inherit them from their parent.

| Capability | Word in `limine.conf` | What it unlocks |
|---|---|---|
| `CAP_DEV` | `dev` | PCI, MMIO, I/O ports, interrupts, DMA, ACPI, packets, input |
| `CAP_BLK` | `blk` | direct disk reads and writes (`fsd`) |
| `CAP_INPUT` | `input` | reading raw input and switching terminals (`loom`, `ttyd`) |
| `CAP_FB` | `fb` | mapping the framebuffer (`vgpu`) |
| `CAP_POWER` | `power` | power off, reboot, power profiles (`sysd`) |

Without the capability the call returns `K_EPERM`. Services that do not touch hardware (`authd`, `piped`) get `caps=none`.

# A first driver

## Daemon skeleton

```rust
#![no_std]
#![no_main]

extern crate alloc;

use rt::hw;
use rt::println;

rt::entry!(main);

const VENDOR: u16 = 0x8086;
const DEVICE: u16 = 0x100e;

fn main() {
    let Some(dev) = hw::pci_devices().into_iter().find(|d| d.vendor == VENDOR && d.device == DEVICE) else {
        println!("[mydrv] no device");
        return;
    };
    dev.enable(true, false, true);
    let Some(regs) = dev.map(0) else {
        println!("[mydrv] BAR0 not mapped");
        return;
    };
    println!("[mydrv] {} version {:#x}", dev.location(), regs.read32(0x08));
}
```

`Cargo.toml`:

```toml
[package]
name = "mydrv"
version = "0.1.0"
edition = "2024"
license = "GPL-3.0-only"

[dependencies]
rt = { path = "../rt" }
```

## Registering it in the system

1. Add `"mydrv"` to `members` and `default-members` in `userspace/Cargo.toml`.
2. Add `mydrv` to the `drivers` variable in the main `justfile` (copies `mydrv` to `build/mydrv.elf`).
3. Add `mydrv` to the `modules` variable in `boot/justfile` (puts it on the boot partition).
4. Add the module to `limine.conf` **and** `limine-live.conf`:

```text
    module_path: boot():/boot/mydrv.elf
    module_string: caps=dev
```

5. Optionally add the device class to the `driver-manager` application (`userspace/archiwe/apps/driver-manager`) so the Driver Manager shows which daemon handles it.

Modules start in the order of `limine.conf`. A daemon that needs another one (for example the file system) should wait for its scheme instead of relying on the order.

> **Note:** `println!` output from a daemon goes to the kernel log and the serial port, not to a terminal. Prefix it with `[name]`, like the rest of the system.

# Services: schemes

A daemon exposes a device to programs through a **scheme**: a named path space (`audio:`, `net:`, `i2c:`) on which programs call ordinary `open`, `read`, `write`, `close`. The kernel forwards each such call to the daemon as a packet, and the daemon replies with the result.

## The Scheme trait and Server

The simplest way is to implement `rt::scheme::Scheme` and hand the loop to `Server`:

```rust
use alloc::vec::Vec;
use rt::fs::{Error, Result, Stat, KIND_FILE};
use rt::scheme::{Handles, Scheme, Server};

struct Counter {
    handles: Handles<Vec<u8>>,
    value: u64,
}

impl Scheme for Counter {
    fn open(&mut self, path: &str, _flags: usize, _pid: usize) -> Result<usize> {
        match path.trim_matches('/') {
            "value" => Ok(self.handles.insert(alloc::format!("{}\n", self.value).into_bytes())),
            _ => Err(Error::NotFound),
        }
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let data = self.handles.get(id)?;
        let n = buf.len().min(data.len());
        buf[..n].copy_from_slice(&data[..n]);
        data.drain(..n);
        Ok(n)
    }

    fn write(&mut self, _id: usize, data: &[u8]) -> Result<usize> {
        self.value += 1;
        Ok(data.len())
    }

    fn close(&mut self, id: usize) -> Result<()> {
        self.handles.remove(id).map(|_| ())
    }

    fn fstat(&mut self, _id: usize) -> Result<Stat> {
        Ok(Stat { kind: KIND_FILE, mode: 0o644, nlink: 1, ..Stat::default() })
    }
}

fn main() {
    let mut server = Server::default();
    server.register("counter").expect("the counter scheme is taken");
    let mut scheme = Counter { handles: Handles::default(), value: 0 };
    server.serve(&mut [("counter", &mut scheme)]);
}
```

From now on `cat counter:value` in the shell prints the value and `echo x > counter:value` increments it. Methods you do not override (`seek`, `unlink`, `mkdir`, `rename`, `truncate`, `call`) return `Error::NoSys`.

| Item | Purpose |
|---|---|
| `Handles<T>` | table of open handles: `insert`, `get`, `remove`, `iter_mut` |
| `Tree` | a ready-made scheme with a tree of text files (`set(name, data)`); good for `status`, `log` |
| `caller()` | pid and credentials of the client of the current request |
| `normalize(path)` | removes `.`, `..` and double slashes |
| `call(id, req, buf)` | the `ioctl` equivalent: command `req` with an input/output buffer |
| `AT_OFFSET` | `pread`/`pwrite`: `Server` sets and restores the position itself |

## A loop that services hardware

A driver usually interleaves client requests with device work. `serve_once` (non-blocking) and `serve_within` (with a timeout) are made for this:

```rust
loop {
    while server.serve_once(&mut schemes, true) {}
    device.service();
    server.serve_within(&mut schemes, device.idle_ms());
}
```

An MSI interrupt claimed with `irq_claim_msi` also wakes a process waiting for a scheme request, so `serve_within` returns both when a request arrives and when the device interrupts. This is how `netd` (`scheme::recv_timeout`) and `soundd` work.

## Deferred requests

When the answer is not available yet (reading a serial port with no data), the daemon can remember `pkt.id` and reply later with `scheme::reply(id, result, data)` or `scheme::deliver`, which returns `false` if the client has died. This needs your own loop on `scheme::recv`, as in `seriald`.

## Security

- Check permissions **at `open`**: `rt::scheme::caller()` returns the client's `Cred` (`is_root()`, `in_group(10)` for the `wheel` group). Closing a file arrives from the kernel (pid 0), so do not check it by pid.
- Expose control files (`ctl`, `scan`) only to root or `wheel`, like `i2chidd`.
- Do not trust lengths from the packet: clamp them to the buffer size.

## Scheme file conventions

| File | Contents |
|---|---|
| `status` | one or more `key: value` lines, readable by people and scripts |
| `log` | recent driver messages (ring buffer) |
| `ctl` | writable text commands, e.g. `echo rescan > i2c:ctl` |
| root directory | list of files, one per line |

Messages and file names are written in Polish, like the rest of the system.

# Hardware from a daemon

## PCI

`PciDev` has the fields `bus`, `slot`, `func`, `vendor`, `device`, `class`, `subclass`, `prog_if`, `revision`, `irq`, `bar[6]` and `bar_size[6]`.

```rust
for dev in hw::pci_devices().iter().filter(|d| d.class == 0x04 && d.subclass == 0x03) {
    dev.enable(true, false, true);
    let caps = dev.capabilities();
    println!("[soundd] HDA {:04x}:{:04x} @ {}, cap {:?}", dev.vendor, dev.device, dev.location(), caps);
}
```

`enable(memory, io, bus_master)` sets bits of the Command register; without `bus_master` the device cannot do DMA. The kernel assigns addresses to 64-bit BARs the firmware left unset (as happens with the I²C controller on Tiger Lake laptops), so `bar[i] == 0` after boot usually means the BAR is unused. For virtio devices `virtio_cap(VIRTIO_COMMON_CFG)` finds the right region.

## MMIO and I/O ports

`Mmio` has `read8/16/32/64` and `write8/16/32/64` with a byte offset; accesses are volatile. I/O ports are handled by `hw::inb`…`outl`.

```rust
let regs = dev.map(0).expect("BAR0");
regs.write32(CTRL, regs.read32(CTRL) | CTRL_RESET);
while regs.read32(CTRL) & CTRL_RESET != 0 {
    rt::time::sleep_ms(1);
}
```

Controllers described only in ACPI (no BAR) are mapped with `hw::map_phys(phys, len)`: the range must be page aligned, up to 64 KiB and inside the `0xFE000000` window.

## Interrupts

| Method | Call | Notes |
|---|---|---|
| ISA/IOAPIC line | `irq_claim(irq)` | number from `PciDev::irq` or fixed (PS/2: 1 and 12, COM: 3 and 4) |
| MSI | `irq_claim_msi(&dev)` → line 16–31 | preferred for PCI; also wakes a wait for scheme requests |
| waiting | `irq_wait(mask, timeout_ns)` | returns the mask of lines that fired (0 = timeout) |
| release | `irq_release(irq)` | when the daemon exits |

```rust
let line = hw::irq_claim_msi(&dev).expect("MSI");
loop {
    let fired = hw::irq_wait(1 << line, 10_000_000);
    if fired != 0 {
        device.handle_interrupt();
    }
    while server.serve_once(&mut schemes, true) {}
}
```

> **Good practice:** never poll hardware in a loop without sleeping. The kernel is tickless: every needless wakeup costs energy on a laptop. The `power top` command shows which processes wake the CPU most often.

## DMA

`Dma::alloc(len)` returns physically contiguous, zeroed memory. `phys` is the address for the device, `as_slice`/`as_mut_slice` the view for the program, and `read32`/`write32`/`read64`/`write64` access descriptors.

```rust
let ring = hw::Dma::alloc(NRX * 16).expect("DMA");
for i in 0..NRX {
    ring.write64(i * 16, bufs.phys + (i * BUF) as u64);
}
regs.write32(RDBAL, ring.phys as u32);
regs.write32(RDBAH, (ring.phys >> 32) as u32);
```

## ACPI

`hw::acpi_table(b"DSDT", 0)` returns a copy of a table (the index selects among tables with the same signature, for example several `SSDT`s). `i2chidd` searches it for `PNP0C50` devices (HID over I²C) and their resources. There is no AML interpreter yet, so methods (`_STA`, `_BIX`) cannot be executed; this blocks reading the battery, among other things.

## Input: keyboard, mouse, touchpad

An input driver does not talk to the compositor directly. It sends events to the kernel with `hw::input_push(kind, code, value)`, and `loom` and `ttyd` read them with `dev::input_read`.

| Kind | Code | Value |
|---|---|---|
| `INPUT_KEY` | HID keyboard usage code | 1 pressed, 0 released |
| `INPUT_REL` | axis (0 X, 1 Y, 2 wheel, `AXIS_HWHEEL`) | delta |
| `INPUT_ABS` | axis | absolute position (tablet, touch screen) |
| `INPUT_BTN` | button | 1/0 |
| `INPUT_GESTURE` | `GESTURE_SWIPE_*` | finger count |

Precision touchpads use the shared [gesture](api:system/gesture/index.html) crate: the driver passes successive frames of finger positions in device units, and the library recognises taps, two-finger scrolling and three-finger gestures. `i2chidd` (HID over I²C) and `ps2d` (Synaptics, Elantech) use it.

## Graphics

GPU drivers (`intel-gen7`, `intel-gen9`, `intel-gen12`, `intel-arc`, `amd-gpu`) use the [display](api:system/display/index.html) crate (EDID, DisplayID, CEA-861, DisplayPort, HDMI, InfoFrames) to choose modes. The `vgpu` server exposes the framebuffer through the `vgpu` endpoint (`rt::gpu::GpuClient`), and an accelerated driver can register the `gpu-accel` endpoint and handle `OP_ACCEL_BLIT`: copying a rectangle from a shared buffer to every active output.

### Loading on demand

Hardware drivers are not Limine modules. They live in `/usr/lib/drivers/`; once the file system is up, `sysd` reads `/etc/sys/drivers.conf` and starts only those with a matching PCI device. A rule line is `name caps patterns…`; a pattern `vvvv:dddd` (`?` is any digit, `*` any ID) may carry a class `/cc` or `/ccss`, and `always` starts the driver unconditionally. The driver gets the matched devices as `bb:ss.f` arguments and only the listed caps (`rt::proc::spawn_with_caps`). State: `cat sys:/drivers`.

Intel cards are handled by separate projects in `userspace/intel/`: `gen7` (Ironlake – Haswell, Bay Trail; BCS blitter on Sandy/Ivy Bridge and Haswell), `gen9` (Broadwell – Ice Lake), `gen12` (Tiger – Raptor Lake, execlist blitter) and `arc` (DG1, Arc A, Arc B). Shared code (platform table, GMBUS, AUX, planes, report server) is in `intel/gfx`.

## Disks and packet devices from the kernel

Some devices are handled by the kernel, and a daemon receives ready data:

- **disks**: `dev::blk_count`, `blk_info`, `blk_read`, `blk_write`, `blk_flush` (requires `CAP_BLK`; only `fsd` uses them). Sectors are always 512 bytes, at most 128 sectors per call.
- **packets**: USB network adapters (CDC-ECM, RNDIS) and Bluetooth adapters. `hw::pkt_devices()` returns the list (including unplugged devices, with `present() == false`), `pkt_send(handle, type, data)` sends and `pkt_recv(handle, buffer)` receives one packet. `netd` adds the interfaces `usb0`, `usb1`… on the fly, `btd` reads HCI packets.

# Kernel drivers

Kernel code is C (`kernel/src/dev`, headers in `kernel/include/dev`), with parts in Zig (`ahci.zig`). Everything is built by `just kernel`: every `.c`, `.S` and `.zig` file in `kernel/src` ends up in the image automatically.

> **Note:** the kernel runs without FPU and SSE (`-mgeneral-regs-only`, `-mno-red-zone`). Do not use floating point or large arrays on the stack.

## Boot order

`kmain` in `kernel/src/kernel.c` initializes, in order: ACPI, the timer and power management, `devio_init` (PCI and device access for daemons), processes, disks (`ahci_init`, `nvme_init`, `sdhci_init`), USB (`usb_init`), and finally `spawn_modules` starts the modules from `limine.conf`. The init call of a new kernel driver is added in the same place.

## Block driver

A disk registers with the block layer (`dev/blk.h`) and from then on `fsd`, the installer and `SYS_BLK_*` can see it:

```c
static int32_t mydisk_read(void *ctx, uint64_t lba, uint32_t count, uint64_t phys)
{
        struct mydisk *d = ctx;
        return mydisk_transfer(d, lba, count, phys, false);
}

static const struct blk_ops mydisk_ops = {
        .read = mydisk_read,
        .write = mydisk_write,
        .flush = mydisk_flush,
};

uint32_t mydisk_init(void)
{
        struct mydisk *d = mydisk_probe();
        if (!d)
                return 0;
        blk_register(BLK_NVME, d->model, 4096, d->blocks, 256, 0, &mydisk_ops, d);
        return 1;
}
```

`lba` and `count` are in native device blocks; `blk.c` converts from the 512-byte sectors seen by user space. The `phys` buffer is physically contiguous and 4 KiB aligned. Flags: `BLK_F_READONLY`, `BLK_F_REMOVABLE`, and `blk_set_gone` marks a removed disk (every request then fails).

## USB function driver

On top of the xHCI driver sits the `usbfn` layer (`dev/usbfn.h`) for devices the kernel claims: USB networking (`usbnet.c`) and Bluetooth (`btusb.c`).

```c
static bool probe(struct usb_dev *d, const struct usb_info *info, const struct usbfn_configs *cfgs);
static void complete(void *ctx, unsigned ep, uint64_t tag, int status, uint32_t len);
static void gone(void *ctx);

const struct usbfn_driver mydev_driver = {
        .name = "mydev",
        .kind = USB_DRIVER_NET,
        .probe = probe,
        .complete = complete,
        .gone = gone,
};
```

| Step | Function |
|---|---|
| choosing a configuration and interface | `usbfn_interfaces(cfg, len, out, max)`, `usbfn_set_config(d, value)` |
| ep0 (control requests) | `usbfn_control(d, type, request, value, index, data, len)` |
| string descriptors | `usbfn_string(d, index, buffer, size)` |
| binding endpoints | `usbfn_bind(d, &driver, ctx, eps, n)` |
| asynchronous transfer | `usbfn_submit(d, ep, phys, len, tag)`; the result arrives in `complete` |
| buffers | `usbfn_alloc(&phys, pages)`, `usbfn_free` |

The driver is added to the `g_fn_drivers` table in `kernel/src/dev/xhci.c`. `probe` returns `true` when it takes the device; `complete` is called from the USB thread; after `gone` nothing reaches the driver any more. Everything runs under the big kernel lock. A transfer buffer must not cross a 64 KiB boundary.

## Packet devices

A driver that moves whole packets (Ethernet frames, HCI packets) hands them to a daemon through `dev/pktdev.h`:

```c
static bool mydev_send(void *ctx, uint8_t type, const uint8_t *data, uint32_t len);
static const struct pkt_ops mydev_ops = { .send = mydev_send };

int dev = pkt_register(PKT_ETHERNET, "mydev", model, vendor, product, &mydev_ops, ctx);
pkt_set_addr(dev, mac);
pkt_set_link(dev, true);
pkt_deliver(dev, 0, frame, len);
pkt_unregister(dev);
```

The daemon sees the device in `hw::pkt_devices()`. Unplugged devices stay on the list as absent, and a generation number tells a re-plugged device apart.

## PCI and MSI in the kernel

`dev/pci.h` provides `pci_enumerate(visit, ctx)`, `pci_read32`/`pci_write32`, `pci_bar`, `pci_enable_bus_master` and `pci_msi_attach(dev, fn, ctx)`, which attaches a kernel function to the device's MSI interrupt (this is how xHCI works).

## A new system call

When a daemon needs something the kernel does not provide yet:

1. add a number at the end of the enum in `kernel/include/syscall_nr.h` (before `SYS_COUNT`; numbers must never move),
2. implement `kret_t sys_name(ARGS)` in `kernel/src/sys.c`, checking the capability (`has_cap(CAP_DEV)`) and user space pointers (`user_ok`),
3. register it in `kernel/src/syscalls.c` (`SYSCALL(...)` and a table entry),
4. add the constant and a wrapper in `userspace/rt/src/sys.rs` and in `rt::hw` or `rt::dev`,
5. if C programs need it, also in the musl overlay `ports/musl/overlay/src/kosix`.

The calling convention (registers, error codes) is described in [System Architecture](system.md#system-calls).

# Testing and diagnostics

| Tool | Purpose |
|---|---|
| `just run` | QEMU with the serial console on the host terminal |
| `cat sys:/devices`, `cat sys:/usb` | PCI and USB devices and the drivers that claimed them |
| `cat <scheme>:status`, `<scheme>:log` | driver state and log |
| `power top`, `power watch` | CPU wakeups and interrupts |
| Driver Manager | device list with driver support information |
| `touchpad report` | a full touchpad report (`i2chidd`) |

QEMU devices useful for testing:

```sh
-device qemu-xhci,id=xhci -device usb-kbd,bus=xhci.0 -device usb-tablet,bus=xhci.0
-nic none -netdev user,id=u -device usb-net,netdev=u,bus=xhci.0      # USB networking (ECM/RNDIS)
-audiodev wav,path=out.wav -device intel-hda -device hda-duplex,audiodev=...  # sound to a file
```

Hardware QEMU does not emulate (LPSS I²C, Bluetooth, most Wi-Fi) cannot be tested in a virtual machine: give the driver a `status` or `log` file with a full report that the user can photograph on the real computer (the `boot:` partition is read only).

## Driver checklist

- works when the device is absent (prints one line and exits or waits),
- does not poll hardware without sleeping, uses MSI when the device supports it,
- checks client permissions at `open` of control files,
- has a human-readable `status`,
- survives unplugging (USB) and re-plugging,
- has a `license` field and an entry in `userspace/LICENSE.md`.
