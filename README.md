# KosixOS

**KosixOS** is an independent, multi-language operating system built from scratch—without relying on the Linux kernel, BSD, or pre-existing compatibility layers.

The project evolved from experimental prototypes started in 2017 under the name **LightOS** by **Ctrl-F-0rg3**. Built from a clean slate, KosixOS provides a lightweight, responsive, and bloat-free environment for both developers and everyday users, with a strong focus on security, privacy, and day-to-day usability. It already boots and runs natively on real `x86_64` bare-metal hardware under both **UEFI** and **Legacy BIOS** firmware.

## Architecture & Design

KosixOS is designed as a **microkernel** operating system, making deliberate performance-oriented trade-offs where hardware throughput and low latency matter most:

- **Kernel Space:** Contains core primitives—such as physical/virtual memory management (`MM`), thread scheduling, and interrupt handling—alongside performance-critical subsystems including **USB**, **networking**, and **storage (disk) drivers**. Keeping these in kernel space avoids the overhead of heavy Inter-Process Communication (IPC) and frequent context switches.
- **Userspace:** All remaining system services, filesystems, and higher-level components run isolated in userspace to improve fault tolerance, security, and overall system stability.
- **Multi-Architecture Support:** Designed natively for `x86_64`, `ARM64`, and `RISC-V`, supporting both Legacy BIOS and UEFI boot environments.
- **Multi-Language Codebase:** Written in **Rust, C, Zig, C++, and Assembly**, using each language where it fits best across the hardware abstraction layer, kernel core, and userspace.

## Userspace & Desktop Environment

KosixOS ships with a functional graphical environment and a self-hosted developer toolchain:

- **Aurora & Loomcos:** Native desktop environment and window compositor modules providing a complete graphical shell.
- **Vise LG & UI Studio:** Working macro-based graphics language and dedicated interface design studio for building native graphical interfaces.
- **Native Application Development:** Full support for building custom applications directly against the system's built-in libraries, native Rust `std` / `cargo` toolchain, and a custom-adapted port of **egui**.
- **Ported Software & Runtimes:** Includes working ports of **Neovim**, **Vim**, **Servo**, a **Java** runtime, and **Lua** scripting/configuration support.

## Building & Running

The build system is orchestrated via `just`:

- `just std` — Build the native standard library (`std`) and core runtime libraries.
- `just img` — Generate raw bootable disk images.
- `just iso` — Build a bootable ISO image for UEFI and Legacy BIOS systems.
- `just run` — Boot and run the system inside a virtual machine (QEMU).
- `just studio` — Launch the graphical interface design studio.

## Roadmap

KosixOS has moved past initial bring-up and is now focused on hardening and expanding the live system:

- **Current Focus:** Improving overall system stability, advancing the network stack and full internet connectivity, and expanding broader physical hardware driver support.
- **Next Steps:** Completing architecture bring-up and hardware support for `ARM64` and `RISC-V` platforms.

## Authors & Contributors

### Authors
- **Ctrl-F-0rg3**
- **BunkerForge**

### Contributors
- **maksenix**

## License

USERSPACE EXCEPTION

As an additional permission under section 7 of the GNU GPL
version 3, the copyright holders grant the following:

Applications and drivers that run in userspace as separate
programs, and use the kernel or other system components only
through system calls and documented system protocols, are not
considered works based on this system by reason of that use.
They may be distributed under any license, including
proprietary licenses.

This exception covers only such programs running on top of the
system's userspace. It does NOT cover the userspace itself:
daemons, services, system libraries, the compositor and other
components that are part of this system remain under their own
licenses (GPLv3 unless stated otherwise).

The license of each userspace component (MIT, Apache 2.0 or GPLv3)
is listed in [userspace/LICENSE.md](userspace/LICENSE.md). Libraries
under MIT or Apache 2.0, such as the runtime and the desktop toolkit,
may be linked from programs under any license.

Linking with a system library is permitted only as allowed by
that library's license. This exception does not apply to code
copied or derived from this system.

This project is licensed under the **GNU General Public License v3.0 (GPLv3)**. See the `LICENSE` file for details.