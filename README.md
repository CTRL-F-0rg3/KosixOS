# KosixOS

**KosixOS** is an independent, multi-language operating system built from scratch—without relying on the Linux kernel, BSD, or pre-existing compatibility layers.

The project evolved from experimental prototypes started in 2017 under the name **LightOS** by **Ctrl-F-0rg3**. Today, KosixOS is being built from a clean slate to provide a lightweight, responsive, and bloat-free environment for both developers and everyday users, with a strong focus on security, privacy, and day-to-day usability.

## Architecture & Design

KosixOS is officially designed as a **microkernel** operating system, making deliberate performance-oriented trade-offs where hardware throughput and low latency matter most:

* **Kernel Space:** Contains core primitives—such as physical/virtual memory management (`MM`), thread scheduling, and interrupt handling—alongside performance-critical subsystems including **USB**, **networking**, and **storage (disk) drivers**. Keeping these in kernel space avoids the overhead of heavy Inter-Process Communication (IPC) and frequent context switches.
* **Userspace:** All remaining system services, filesystems, and higher-level components run isolated in userspace to improve fault tolerance, security, and overall system stability.
* **Multi-Architecture Support:** Designed natively for `x86_64`, `ARM64`, and `RISC-V`, supporting both Legacy BIOS and UEFI boot environments.
* **Multi-Language Codebase:** Written in **Rust, C, Zig, C++, and Assembly**, using each language where it fits best across the hardware abstraction layer, kernel core, and userspace.

## Roadmap

KosixOS is currently in early active development from a clean slate.

* **Current Primary Milestone:** Booting and running the system on real, bare-metal `x86` hardware under both **UEFI** and **Legacy BIOS** firmware.
* **Next Steps:** Expanding core subsystem stability, followed by bring-up on `ARM64` and `RISC-V` platforms.

## Author

* **Ctrl-F-0rg3**

## License

This project is licensed under the **GNU General Public License v3.0 (GPLv3)**. See the `LICENSE` file for details.