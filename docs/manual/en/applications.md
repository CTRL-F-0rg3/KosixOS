---
title: Application Developer Manual
subtitle: Console and window programs for KosixOS in Rust, C and C++: system libraries, windows, graphics, sound, files and packaging.
kicker: Manual 1 · Applications
---

# Introduction

> **Note:** since version 0.4.2 loom, Aurora, the old Rust Vise, `sys-*`, egui, `libkosix`, `libsys` and the windowed applications are archived (`userspace/archiwe`). They are not in the system image, and the chapters about them describe archived code. The new interface is written in xore: [workshop-gate](workshop-gate.md), Vise, Titanus DE and Diamond.

KosixOS is a microkernel system: the kernel provides processes, memory, IPC and a few fast drivers, while everything else (the file system, networking, windows, sound) is handled by daemons in user space. An application talks to them in two ways:

- through **schemes**, paths such as `sys:/hostname` or `audio:volume` that are opened like ordinary files,
- through the **wire protocol** of the `loom` compositor when it needs a window.

The system libraries hide both mechanisms. This manual shows which of them to use and how to build a program with them.

## Which path to choose

| Path | Language and libraries | When |
|---|---|---|
| Rust **std** | `std` + `egui`/`eframe`, optionally `rt`, `vise`, `sys-*` | New applications and higher level libraries. The default choice. |
| Rust **no_std** | `rt`, `sys-app`, `sys-widgets`, `vise`, `wire` | System applications started very early, small tools, code shared with daemons. |
| **C** | musl + `libkosix` (`kosix/ui.h`, `kosix/draw.h`) | Simple window programs, games, ports of existing C code. Also compiles inside the system (`cc`). |
| **C++** | `libsys` (`sys/ui.hpp`) or `kosix/ui.hpp` | Programs with anti-aliasing, the system theme and widgets. |
| **xore** | `core`, `std`, `kosix` (the `Xore-L` submodule) | Small system tools without a C library (system calls only) and programs using `std`. See [Programs in xore](#programs-in-xore). |
| Other | Java (OpenJDK 27 built from source for KosixOS), Lua, programs using SDL3 | See the [Porting Manual](porting.md). |

> **Tip:** write new Rust programs against **std** (the `userspace/std` workspace, own target `x86_64-unknown-kosix` with `target_os = "kosix"`). Keep `no_std` for daemons, drivers and boot modules.

## Where things are

| Repository path | Contents |
|---|---|
| `userspace/rt` | Rust runtime: system calls, files, processes, IPC, schemes |
| `userspace/archiwe/wire`, `userspace/archiwe/loom` | window protocol and compositor |
| `userspace/archiwe/vise` | 2D graphics and the `vise!` macro |
| `userspace/archiwe/sys/*` | desktop libraries: theme, widgets, application skeleton, wallpapers, shell |
| `userspace/archiwe/apps/*` | system applications (no_std): Settings, Files, Music, Images… |
| `userspace/std/*` | the Rust std workspace: `egui`, `eframe`, `hello`, `egui-demo`, `cube-app-meneger` |
| `userspace/xore/*` | programs in xore (`nproc`, `seq`, `test-xore`) and the `kosix` library (`userspace/xore/lib/kosix`) |
| `Xore-L/` | git submodule: the `xore` compiler and the `core`/`std` libraries |
| `userspace/archiwe/c/libkosix` | the C library `libkosix` |
| `userspace/archiwe/sys/cpp` | the C++ library `libsys` |
| `rootfs/` | files copied into the image (configuration, `.app` files, man pages) |

In the installed system the Rust library sources are in `/usr/src/kosix`, the C headers in `/usr/include/kosix` and `/usr/include/sys`, and the static libraries in `/usr/lib`.

# Development environment

## Building on the host

Everything is built with `just` from the repository root:

```sh
just user        # daemons, drivers and no_std applications (userspace/)
just std         # the std workspace (userspace/std), needs the ports toolchain and the "kosix" Rust toolchain
just xore        # programs in xore (userspace/xore) and the xore libraries to /usr/lib/xore
just img         # disk image build/kosixos.img
just run         # image + QEMU
just iso         # live image for a USB stick: build/kosixos-live.iso
just docs        # this documentation and the API reference
```

The first `just std` builds musl and the cross toolchain (`just ports-toolchain`), so it takes longer. The toolchain ends up in `build/toolchain/bin` (`x86_64-kosix-gcc`, `x86_64-kosix-g++`, `x86_64-kosix-dynamic-gcc`).

> **Note:** `just img` does not rebuild binaries. After changing code run `just user` or `just std` first (or `just run`, which depends on everything).

## Building inside KosixOS

The system ships the C compilers `cc` (tcc) and `clang`/`clang++` (the `llvm` port), the `xore` compiler (the `xore` port), `rustc` and `cargo` (a port of the official musl binaries) and `python3` (RustPython). A C window program can be compiled without a host computer:

```sh
cc hello.c -lkosix -o hello
./hello
```

A Rust project using `eframe` builds with a plain `cargo build --release`; the first build needs a network connection because `vise` fetches `ab_glyph` and `libm` from crates.io.

## Testing in QEMU

`just run` starts QEMU with the serial console on standard output, so everything a program prints with `rt::println!` (or `eprintln!` in std) appears in the host terminal. Check window applications at resolutions other than the default 1280×800 too (`resolution:` in `limine.conf`).

# First program

## Rust std

The `userspace/std` workspace has its own target `x86_64-unknown-kosix.json` (Rust std on musl). The standard library works as on Linux: `std::fs`, `std::process`, `std::env`, `std::time`, `std::net`, threads.

```rust
use std::fs;
use std::process::Command;

fn main() -> std::io::Result<()> {
    println!("host: {}", fs::read_to_string("sys:/hostname")?.trim());
    for entry in fs::read_dir("/usr/bin")? {
        println!("  {}", entry?.file_name().to_string_lossy());
    }
    let status = Command::new("hello").arg("from-rust").status()?;
    println!("hello finished: {status}");
    Ok(())
}
```

To add the program to the image:

1. create `userspace/std/<name>` with a `Cargo.toml` (the `license` field is required, see [Licenses](#licenses)),
2. add `<name>` to `members` in `userspace/std/Cargo.toml`,
3. add the binary name to the copy loop of the `std` recipe in the `justfile`.

When a std program uses `rt` (for example `rt::config` or `rt::i18n`), enable the `hosted` feature, otherwise the allocator and `panic_handler` of `rt` clash with std, and pass the environment to `rt`:

```toml
[dependencies]
rt = { path = "../../rt", features = ["hosted"] }
```

```rust
fn main() {
    for (key, value) in std::env::vars() {
        rt::env::set_var(&key, &value);
    }
    let theme = rt::config::read("theme.conf");
}
```

## Rust no_std

Programs in `userspace/` (target `x86_64-unknown-none`) have no std. The entry point comes from the `rt::entry!` macro, the allocator and panic handler are provided by `rt`, and collections come from `alloc`.

```rust
#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;

rt::entry!(main);

fn main() {
    let host = rt::fs::read_to_string("sys:/hostname").unwrap_or_else(|_| String::from("?"));
    rt::println!("Hello from {}! arguments: {:?}", host.trim(), rt::env::args());
}
```

`Cargo.toml`:

```toml
[package]
name = "hello"
version = "0.1.0"
edition = "2024"
license = "MIT"

[dependencies]
rt = { path = "../../rt" }
```

Add the directory to `members` (and usually `default-members`) in `userspace/Cargo.toml`. `just user` copies applications from `userspace/archiwe/apps/*` to `/usr/bin` automatically, under the name from the `name` field.

## C

```c
#include <stdio.h>
#include <kosix/sys.h>

int main(void)
{
        printf("pid %ld, time %llu ms\n", kx_pid(), (unsigned long long)kx_time_ms());
        return 0;
}
```

```sh
x86_64-kosix-gcc hello.c -lkosix -o hello   # on the host
cc hello.c -lkosix -o hello                 # inside KosixOS
```

The process list and system state, without parsing the text of `sys:/proc`:

```c
struct kx_proc_info p;
for (long cursor = 0; (cursor = kx_proc_info(cursor, &p)) > 0;)
        printf("%llu %s, CPU %llu ms\n", (unsigned long long)p.pid, p.name, (unsigned long long)(p.cpu_ns / 1000000));
struct kx_sysinfo s;
kx_sysinfo(&s);   /* mem_total, mem_free, uptime_ns, procs, cpus, version */
```

`kx_proc_info` returns the next cursor, or 0 at the end of the list. `cpu_ns` is the CPU time of all threads of the process, `started_ns` the start time since boot, and `state` is `KX_PROC_READY`, `RUNNING`, `WAITING` or `ZOMBIE`.

The C library is musl with a KosixOS layer: files, `fork`/`exec`, `posix_spawn`, threads (`pthread`), pipes, TCP/UDP and Unix sockets (`socketpair`) and `dlopen` all work. Details and limits are in the [Porting Manual](porting.md).

# The rt library

`rt` is the layer under everything: every Rust program in the system, std ones included, calls into it sooner or later. Full API: [rt](api:system/rt/index.html).

| Module | Purpose |
|---|---|
| `rt::fs` | files and directories: `File`, `read`, `write`, `read_dir`, `stat`, `rename`, `copy`, `chmod` |
| `rt::io` | descriptors, `STDIN`/`STDOUT`, termios, terminal size |
| `rt::proc` | `spawn`, `wait`, `kill`, priorities (`sched_set`, `nice`) |
| `rt::env` | arguments and environment variables |
| `rt::time` | monotonic clock, `sleep_ms`, UNIX time, `DateTime` |
| `rt::config` | configuration files: personal (`~/.config/kosix`) before system (`/etc/sys`) |
| `rt::i18n` | system language, `tr`/`trf` translations, day and month names |
| `rt::cred` | user and groups of the current process |
| `rt::ipc` | IPC endpoints and shared memory |
| `rt::scheme` | writing your own services (schemes), see the [Driver Developer Manual](drivers.md) |
| `rt::dev`, `rt::hw` | hardware access, for drivers only |
| `rt::sys` | raw system calls |

## Files and schemes

A path can start with a scheme name: `name:path`. Without a prefix it refers to `file:`, the main file system. `rt::fs::schemes()` returns the list of registered schemes.

```rust
use rt::fs::{self, File, O_CREATE, O_WRITE, O_APPEND};

let text = fs::read_to_string("/etc/sys/theme.conf")?;
fs::write("/tmp/note.txt", b"first line\n")?;

let mut log = File::open("/tmp/log.txt", O_WRITE | O_CREATE | O_APPEND)?;
log.write_all(b"another entry\n")?;

for entry in fs::read_dir("/home/kosix")? {
    rt::println!("{}", entry.name);
}
```

Errors are `rt::fs::Error` (`NotFound`, `Denied`, `Exists`…); `message()` returns a description (in Polish). Permissions are checked by the `fsd` daemon according to the file owner and mode (rwx, sticky, setgid).

### Schemes useful to applications

| Scheme | Daemon | Provides |
|---|---|---|
| `file:` | `fsd` | the KosixFS file system (default) |
| `boot:` | `fsd` | the FAT boot partition, read only |
| `sys:` | `sysd` | `version`, `uptime`, `memory`, `proc`, `devices`, `usb`, `schemes`, `power`, `hostname`, `null`, `zero`, `random` |
| `net:` | `netd` | sockets `net:tcp`, `net:udp`, `net:/interfaces` |
| `audio:` | `soundd` | `pcm` (playback), `volume`, `mute`, `status` |
| `bt:` | `btd` | `status`, `devices`, `ctl` |
| `i2c:` | `i2chidd` | touchpad and HID over I²C devices |
| `display:` | `displayd` | display outputs and modes |
| `serial:` | `seriald` | serial ports `ttyS1`… |
| `pipe:` | `piped` | pipes and Unix sockets (used by musl) |
| `auth:` | `authd` | login and account management |

Most service files are plain text you can inspect with `cat` in the shell.

## Processes

```rust
let image = rt::fs::read("/usr/bin/obrazy")?;
let pid = rt::proc::spawn(&image, &["obrazy", "/home/kosix/photo.png"], &[], None)?;
if let Ok(Some(exit)) = rt::proc::wait(Some(pid), false) {
    rt::println!("exit code {}", exit.code);
}
```

`spawn` takes an ELF image in memory; for dynamic programs `rt::proc::interpreter` tells which loader to use. In std just use `std::process::Command`.

## Configuration

User settings live in `~/.config/kosix/<name>` and take precedence over the system ones in `/etc/sys/<name>`. An application writes only the personal file, so it needs no administrator rights.

```rust
let text = rt::config::read("music.conf").unwrap_or_default();
rt::config::write_user("music.conf", b"volume = 70\n")?;
if let Some((path, mtime)) = rt::config::active("theme.conf") {
    // compare mtime to notice a settings change
}
```

The `key = value` format is read by `sys_theme::pairs`. System applications check the mtime about every 2 seconds and refresh their look without a restart.

## Translations

`rt::i18n` picks the language from `LANG` or `/etc/sys/locale.conf` (Polish, English, Japanese). Strings in code are written in Polish, and `tr` replaces them using the catalogue `rootfs/usr/share/locale/<code>.txt`:

```rust
use rt::i18n::{tr, trf};

ui.label(r, tr("Zapisano"));
ui.label(r, &trf("Skopiowano {} plików", &[&n.to_string()]));
```

A catalogue consists of blocks of two lines, the Polish text and its translation, separated by an empty line. For Japanese `vise` loads a CJK font on its own.

## Users

`rt::cred::current()` returns the `uid`, `gid` and groups of the process, `rt::cred::is_root()` checks for an administrator. The `wheel` group (10) are administrators. Programs have no setuid: raising privileges is requested from the `authd` daemon (this is how `sudo` works).

# Window applications in Rust (sys-app)

`sys-app` is the application skeleton of the system: it opens a window, loads fonts and the theme, handles input, decorations and transparency, and you only provide `draw`. Settings, Files, Music and Images use it. API: sys_app.

## A minimal application

```rust
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use sys_app::sys_widgets::{Column, Ui};
use sys_app::vise::Rect;
use sys_app::{App, Control, Frame};

rt::entry!(main);

struct Counter {
    clicks: u32,
}

impl App for Counter {
    fn title(&self) -> String {
        String::from("Counter")
    }

    fn draw(&mut self, ui: &mut Ui, area: Rect, _frame: &Frame) -> Control {
        let mut col = Column::new(area.inset(20), 8);
        ui.heading(col.next(32), "Hello, KosixOS!");
        if ui.button(col.next(36).with_w(160), "Click") {
            self.clicks += 1;
        }
        ui.label(col.next(22), &alloc::format!("Clicks: {}", self.clicks));
        Control::Continue
    }
}

fn main() {
    sys_app::run(&mut Counter { clicks: 0 }, 480, 320);
}
```

`Cargo.toml` needs `rt` and `sys-app`; `sys-app` re-exports `vise`, `wire`, `sys_theme` and `sys_widgets`, so they need not be added separately.

## Life cycle

| `App` method | When |
|---|---|
| `title()` | window title and the name in the dock |
| `draw(ui, area, frame)` | every frame; `area` is the content area, `frame` gives pressed keys, time and sizes |
| `tick(now_ms)` | background work between frames; `Control::Redraw` asks for a new frame |
| `idle_ms()` | longest sleep without events (1000 ms by default) |
| `raw_pixels(canvas, area)` | drawing directly on pixels (video, image preview) |
| `style()` | the decoration and opacity the window asks for |

`draw` and `tick` return `Control`: `Continue`, `Redraw`, `Quit` or `Window(WindowRequest)` (`Move`, `Minimize`, `Maximize`, `Close`) for applications with their own title bar.

## Widgets

`Ui` from `sys_widgets` works in immediate mode: every frame draws the whole interface, and a widget function immediately reports whether the user changed something.

| Widget | Call |
|---|---|
| text | `label`, `dim`, `heading`, `text(rect, s, size, weight, color, align)` |
| buttons | `button`, `primary`, `icon_button(id, rect, Icon::Settings)` |
| switches | `switch(rect, label, &mut bool)`, `checkbox`, `toggle` |
| values | `slider(id, rect, &mut i32, min, max)`, `progress(rect, v, max)` |
| text fields | `text_field(id, rect, &mut String, placeholder)`, `secret_field` |
| lists | `list(id, rect, &items, &mut selected, &mut scroll)` |
| background | `panel(rect)`, `glass(rect, radius)`, `separator(rect)` |
| hints | `tooltip(anchor, s, above)`, `bubble`, `badge` |

Layout is done with rectangles: `Column::new(area, gap).next(h)`, `Row::new(area, gap).next(w)`, `layout::split_columns(area, n, gap)`, plus `Rect::inset`, `split_top`, `split_left`, `with_w`. System icons are `sys_widgets::Icon` (the same set in Rust, C++ and KosixOS Studio).

## Window appearance

```rust
use sys_app::wire::{Decoration, WindowStyle};

fn style(&self) -> WindowStyle {
    WindowStyle { decoration: Decoration::Client, ..WindowStyle::default() }
}

fn draw(&mut self, ui: &mut Ui, area: Rect, frame: &Frame) -> Control {
    let (bar, body) = area.split_top(sys_app::TITLE_BAR_H);
    if let Some(request) = sys_app::title_bar(ui, bar, "My application") {
        return Control::Window(request);
    }
    // content in body
    Control::Continue
}
```

The `loom` compositor only draws windows. The decoration (`System`, `Client`, `None`) and opacity are decided by the desktop environment according to `windows.conf` (see `man okna`); `style()` is a request that user rules may override.

## Icon in the menu and dock

A file `/usr/share/apps/<id>.app` (in the repository `rootfs/usr/share/apps/`) registers the application in the launcher:

```text
name = Obrazy
exec = /usr/bin/obrazy
icon = image
image = /usr/share/icons/apps/obrazy.svg
color = #f59e0b
pinned = false
```

`icon` is a system icon name (fallback), `image` your own SVG, PNG, JPEG or QOI image, `pinned` pins it to the dock, `name` goes through `tr`. A window can also set its icon itself with `wire::Conn::set_icon`.

# Graphics: vise

`vise` is the drawing library used by the compositor, the desktop and applications: an ARGB canvas with rounded rectangles, gradients, glass (background blur), shadows, text, vector paths, SVG and images. It needs no FPU in the kernel and no window system. API: vise.

## Canvas

```rust
use vise::{Canvas, Color, Rect, Weight};

let mut canvas = Canvas::new(&mut pixels, width, height);
canvas.fill_rounded(Rect::new(20, 20, 200, 120), 16, Color::rgb(0x1e, 0x1b, 0x2e));
canvas.shadow(Rect::new(20, 20, 200, 120), 16, 24, Color::BLACK.with_alpha(110), 0, 8);
canvas.text(36, 60, "Hello", 18, Weight::Bold, Color::WHITE);
canvas.clipped(Rect::new(0, 0, 100, 100), |c| c.fill_circle(50, 50, 80, Color::rgb(0x8b, 0x5c, 0xf6)));
```

The main `Canvas` methods: `fill_rect`, `fill_rounded`, `stroke_rounded`, `fill_circle`, `line`, `shadow`, `fill_path`, `blit`, `draw_image`, `text`, `text_aligned`, and for scopes `clipped` (clipping) and `faded` (shared transparency). `vise::svg::render(text, size)` turns SVG into an `Image`.

## The vise! macro

A CSS-like description of appearance, checked at compile time:

```rust
use vise::{vise, Canvas, Color, Rect};

fn card(c: &mut Canvas, r: Rect, title: &str, active: bool) {
    vise! { c =>
        shadow(r) { radius: 16px; blur: 24; color: Color::BLACK.with_alpha(110); offset: 0, 8; }
        glass(r) { radius: 16px; tint: "#1b1035"; border: 1, #ffffff30; }
        if active {
            rect(r.inset(6)) { radius: 12px; gradient: #8b5cf6, #3b82f6; opacity: 60%; }
        }
        text(title) { inside: r; align: center; size: 15; weight: bold; color: #ffffff; }
    }
}
```

Nodes: `shadow`, `rect`, `glass`, `circle`, `line`, `text`, `image`, `mask`, and scopes `clip(r) { … }` and `layer() { opacity: …; … }`. Inside, `if`, `for`, `let` and ordinary Rust blocks work. Colours are written as `#rgb`, `#rrggbb`, `#rrggbbaa` or a string. Full description: `man vise`.

# egui and eframe (Rust std)

`egui` on KosixOS is a rebuild of egui 0.29 on top of `vise`, using the system theme. Code written for egui mostly compiles unchanged. API: egui, eframe.

```toml
[dependencies]
eframe = { path = "../eframe" }      # in the repository (userspace/std/<name>)
# eframe = { path = "/usr/src/kosix/eframe" }   # inside KosixOS
```

```rust
use eframe::egui;

struct Counter {
    n: u32,
}

impl eframe::App for Counter {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            if ui.button("Add").clicked() {
                self.n += 1;
            }
            ui.label(format!("{}", self.n));
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::ViewportBuilder::default().with_inner_size([400.0, 300.0]).with_title("Counter"),
        ..Default::default()
    };
    eframe::run_native("counter", options, Box::new(|_cc| Ok(Box::new(Counter { n: 0 }))))
}
```

## Differences from egui

| Area | On KosixOS |
|---|---|
| drawing | shapes are drawn by `vise`, without tessellation or GPU; `pixels_per_point` = 1 |
| theme | `Visuals::kosix(&Theme)`; eframe follows theme changes live |
| fonts | system Noto Sans and Noto Sans Mono; no italics |
| icons | `egui::Icon`, `ui.icon(...)`, `ui.icon_button(...)`, `Button::icon_and_text` |
| Storage | `~/.config/kosix/eframe-<name>.conf`, values via `FromStr`/`Display`, no serde |
| extras | `App::tick` and `tick_interval` for background work, `ctx.load_vise_texture` for frequently changing frames |
| missing | multiple windows (viewports), wgpu/glow, egui_extras, AccessKit, serde |

Full list: `man egui`.

# Programs in C and C++

## A window in C (libkosix)

```c
#include <kosix/draw.h>
#include <kosix/ui.h>

int main(void)
{
        struct kx_window w;
        if (!kx_ui_connect() || !kx_window_open(&w, 360, 200, "Hello"))
                return 1;
        for (;;) {
                struct kx_canvas *c = &w.canvas;
                kx_fill_rect(c, 0, 0, c->width, c->height, 0xFF1E1B2E);
                kx_fill_circle(c, 60, 100, 30, 0xFF8B5CF6);
                kx_text(c, 110, 90, "Hello, KosixOS!", 0xFFFFFFFF, 2);
                kx_window_present(&w);

                struct kx_event ev;
                if (kx_ui_next_event(&w, &ev, 1000) && ev.type == KX_EVENT_CLOSE)
                        break;
        }
        kx_window_close(&w);
        return 0;
}
```

Colours have the form `0xAARRGGBB` (macros `KX_RGB`, `KX_RGBA`).

### The libkosix API

| Header | Functions |
|---|---|
| `kosix/ui.h` | `kx_ui_connect`, `kx_ui_screen_width/height`, `kx_window_open/close`, `kx_window_set_title`, `kx_window_present`, `kx_window_present_rect`, `kx_window_grab`, `kx_window_set_icon`, `kx_window_set_icon_pixels`, `kx_ui_next_event` |
| `kosix/draw.h` | `kx_clear`, `kx_pixel`, `kx_fill_rect`, `kx_rect`, `kx_line`, `kx_vline`, `kx_fill_circle`, `kx_blit`, `kx_text`, `kx_text_width`, `kx_blend`, `kx_shade` |
| `kosix/ipc.h` | `kx_endpoint_create/lookup/wait/destroy`, `kx_send`, `kx_call`, `kx_recv`, `kx_try_recv`, `kx_reply`, `kx_shm_create/map/unmap` |
| `kosix/sys.h` | `kx_syscall`, `kx_time_ms`, `kx_sleep_ms`, `kx_pid`, `kx_tid` |
| `kosix/ui.hpp` | C++ classes `kx::Window`, `kx::Canvas` over the same API |

`struct kx_event` events: `KX_EVENT_RESIZE` (new `width`, `height`; the canvas changes size), `KX_EVENT_KEY` (`key` is a HID usage code, `text` a Unicode character, `mods`), `KX_EVENT_POINTER_MOVE/DOWN/UP`, `KX_EVENT_SCROLL`, `KX_EVENT_CLOSE`, and `KX_EVENT_POINTER_RELATIVE` with `KX_GRAB_RELATIVE` (games: hidden cursor, raw motion, the Super key releases the mouse).

Window icon in the dock: `kx_window_set_icon(&w, "/path/icon.png")` (path up to 40 bytes) or `kx_window_set_icon_pixels(&w, argb, width, height)`.

## C++ (libsys)

`libsys` (`userspace/archiwe/sys/cpp`, namespace `sys`) is the C++ counterpart of the desktop libraries: an anti-aliased canvas, its own TrueType rasterizer, system icons, the theme and widgets. `sysgallery` is an example.

```sh
x86_64-kosix-g++ prog.cpp -lsys -lkosix -lm -o prog
```

C++ programs are compiled with `-std=c++20 -fno-exceptions -fno-rtti -fno-threadsafe-statics`; a full libstdc++ is not available yet.

## SDL3 and OpenGL

Programs using SDL3 can link `/usr/lib/minecraft/libSDL3.so` with the `kosix` video backend (OpenGL through EGL, `SDL_SetWindowIcon` works). This is how the Minecraft port runs.

# Programs in xore

[xore](https://github.com/CTRL-F-0rg3/Xore-L) is a compiled language (LLVM) with Rust-like ownership, manual memory management, `fasm { }` assembly blocks and macros. The compiler is written in xore itself and lives in the `Xore-L` submodule (full language reference: `Xore-L/docs/xore-manual.pdf`, in Polish). KosixOS uses it in two ways:

| Kind of program | Output | Libraries | What for |
|---|---|---|---|
| without a C library | `.elf` (`emit = ["elf"]`) | `core` + `kosix` | parts of the system: small static programs that talk to the kernel only through system calls |
| with a C library | program (`emit = ["exe"]`) | `core` + `std` (through musl) | ordinary programs: lists, `f"..."` strings, files, arguments, environment variables |

The KosixOS bootloader [kboot](bootloader.md) is also written in xore (with FASM).

## The `x86_64-unknown-kosix` target

The xore compiler knows KosixOS as a separate platform. Pass `--target x86_64-unknown-kosix` (or `target = "x86_64-unknown-kosix"` in `xore.toml`):

- **A program without a C library** gets its own `_start` for KosixOS. This `_start` saves the startup stack, on which the kernel puts `argc`, `argv` and `envp`, calls `main` and passes its result to the `exit` system call (number 0). The compiler adds two helpers: `xore_kosix_stack()` returns the startup stack and `xore_kosix_address(text)` the address of a string's bytes (xore has no address-of operator). It links with `ld.lld`.
- **A program with a C library** is linked by the KosixOS C compiler. On the host that is `x86_64-kosix-gcc` from `build/toolchain/bin` (it must be in `PATH`), inside the system `clang`. The plain `cc` in KosixOS is tcc and is not used, because it does not know every LLVM relocation.
- `fasm` blocks know the registers that instructions change implicitly: `syscall` (`rax`, `rcx`, `r11`), `cpuid`, `rdtsc`, `rdtscp`, `rdmsr`. A system call inside a block therefore does not corrupt variables held in registers.

Libraries outside the program's `lib/` are found through `XORE_PATH`: directories separated by `:`, searched before `core`/`std`. Inside KosixOS the compiler looks for `core` and `std` in `/usr/lib/xore`, where `just xore` also copies the `kosix` library.

## The kosix library

`userspace/xore/lib/kosix` holds the KosixOS system calls for programs without a C library. The call numbers are the same as in `userspace/rt/src/sys.rs`.

| Module | Contents |
|---|---|
| `kosix::sys` | constants `EXIT`, `WRITE`, `VM_MAP`, `SYSINFO`… and `call0` … `call5`: a `fasm` block with the `syscall` instruction (number in `rax`, arguments in `rdi`, `rsi`, `rdx`, `r10`, `r8`, result in `rax`, negative means an error) |
| `kosix::mem` | `map(length)` / `unmap`: memory pages from the kernel (`SYS_VM_MAP`, read and write), `read_u64`, `read_byte`, `write_byte` |
| `kosix::io` | `write`, `write_str`, `Bytes` (address + length), `Writer`: a 4 KiB buffer with `byte`, `text`, `bytes`, `line`, `unsigned`, `signed`, `flush`, `close` |
| `kosix::env` | `arg_count()`, `arg(i)`: arguments from the startup stack as `io::Bytes` |
| `kosix::proc` | `pid`, `parent_pid`, `now_ns`, `sleep_ns`, `system_info()` (memory, uptime, processes, processors) |
| `kosix::ipc` | `connect(name, ms)` and `Channel::call`: calls to services through endpoints |
| `kosix::shm` | `create`, `map`, `unmap`: shared memory |
| `kosix::vt` | `active()`: the visible console |

Next to it are libraries for programs with `std`: `json` (`json::reader::parse`, `json::value`, `json::writer::write`) and `config` (`config::paths`: personal file before the system one, `config::files::write`: safe writing). [workshop-gate](workshop-gate.md) gives access to the screen.

```xore
// nproc — the number of processors the kernel sees
use import kosix::io;
use import kosix::proc;

fn main() -> i32 {
    let mut out : io::Writer = io::writer(io::STDOUT);
    out.unsigned(proc::system_info().cpus);
    out.byte('\n' as u8);
    out.close();
    0
}
```

## A new program

1. Create `userspace/xore/<name>/main.xore` and `xore.toml`:

```toml
[package]
name = "<name>"
version = "0.1.0"
main = "main.xore"

[build]
emit = ["elf"]                  # or ["exe"] for a program using std
opt-level = 2
target = "x86_64-unknown-kosix"
```

2. `just xore` builds every directory with an `xore.toml` and copies the result to `/usr/bin/<name>` in the image. By hand: `XORE_PATH=userspace/xore/lib PATH=build/toolchain/bin:$PATH Xore-L/selfhost/build/xore build userspace/xore/<name>`.

The host compiler is built from the seed (`Xore-L/bootstrap.sh`, needs clang and LLVM). `just xore` does that by itself when it is missing.

Inside KosixOS (the `llvm` and `xore` ports) `xore run program.xore` or `xore build directory-with-xore.toml` is enough. There the compiler is a program using the C library, linked with `libLLVM.so`, and it links programs with `clang`. Details: the [Porting Manual](porting.md#the-native-xore-compiler-the-xore-port).

## Limitations

- A program without a C library has no heap, lists or `print`. It takes memory from `kosix::mem` and builds text in an `io::Writer`.
- The `kosix` library covers output, arguments, memory, time and system information for now. Files, schemes and IPC still have to be added (modelled on `rt`).
- The KosixOS platform is x86_64 only.

## Tests

`nproc`, `seq` (without a C library) and `test-xore` (with `std`: lists, strings, floating point numbers, arguments, environment variables, files) were run in QEMU: `nproc` prints the machine's processor count, `seq 10 -3 1` prints 10 7 4 1, and `test-xore` ends with "all ok". In the Xore-L repository the `build-kosix` case (`tests/run.sh`) checks the KosixOS `_start` and that `syscall` in a block reports `rcx` and `r11` as clobbered.

# Sound

The `sound` library decodes WAV and MP3, converts the sample rate and sends samples to `audio:pcm` (the `soundd` driver, Intel HDA). API: [sound](api:system/sound/index.html).

```rust
use sound::{Output, Track};

let mut track = Track::open("/home/kosix/Music/song.mp3")?;
let mut out = Output::open()?;
while out.pump(&mut track) {
    rt::time::sleep_ms(20);
}
```

`Output` also has `pause`, `resume`, `restart` and `write(&[i16])` for your own samples, and the functions `sound::volume`, `set_volume`, `mute`, `set_mute` control the system volume. From the console: `play file.mp3`, `volume 60`.

# Lower level: the wire protocol

`sys-app`, `eframe` and `libkosix` are built on `wire`, the protocol of the `loom` compositor. Using it directly is useful for shells, panels and unusual windows. API: wire.

```rust
use wire::{Conn, ROLE_TOPLEVEL};

let conn = Conn::connect(false).expect("no compositor");
let surface = conn.create(ROLE_TOPLEVEL, 640, 480, (320, 240)).unwrap();
conn.set_title(&surface, "Raw window");
// draw into surface (shared memory), then:
conn.commit(&surface, 0, 0, 640, 480);
```

| Concept | Meaning |
|---|---|
| `Conn` | a connection to the `wire` endpoint; `connect(true)` is a shell client |
| `Surface` | a pixel buffer in shared memory; `commit` shows the changed rectangle |
| roles | `ROLE_TOPLEVEL` (window), `ROLE_BACKGROUND` (desktop), `ROLE_OVERLAY` (panels, menus) |
| events | `EV_CONFIGURE` (size, focus, maximization), `EV_POINTER`, `EV_KEY`, `EV_CLOSE` |
| shells | `RQ_WINDOWS`/`EV_WINDOWS` (window list), `RQ_BIND` (shortcuts), `WM_DECORATION`, `WM_OPACITY` |

> **Note:** `loom` copies the committed frame into a private buffer and composites only from it. Always draw a complete frame before `commit`, otherwise the window flickers.

# Packaging and distribution

## Into the system image

| Kind | Where in the repository | How it gets into the image |
|---|---|---|
| xore program | `userspace/xore/<name>` or a submodule | the `xore_projects` variable in the `justfile`, `just xore` |
| no_std program | `userspace/<name>` | the `bin_programs` or `usr_bin_programs` variable in the `justfile`, `just user` |
| std program | `userspace/std/<name>` | the `std_programs` variable in the `justfile`, `just std` |
| C/C++ program | `userspace/c/...` + a recipe `ports/<name>/recipe.sh` | `just ports <name>` |
| autostart | `rootfs/etc/sys/autostart.json` | list of programs started after login |
| data files | `rootfs/...` | copied into the image unchanged |

After changes: `just run` (QEMU) or `just iso` (USB stick).

## Licenses

Every crate must have a `license` field in `Cargo.toml` (`MIT`, `Apache-2.0` or `GPL-3.0-only`) and an entry in `userspace/LICENSE.md`. The runtime and desktop libraries under MIT/Apache-2.0 may be linked from programs under any license. The user space exception in `README.md` states that separate programs using the system only through system calls and documented protocols are not works derived from KosixOS, so they may use any license, including proprietary ones.

# Debugging

- `rt::println!` (no_std) and `eprintln!`/`println!` (std in a terminal) are the simplest trace; messages from daemons and drivers go to the kernel log, which `rt::sys::klog()` prints and which appears on the serial port in QEMU.
- A panic in a no_std program prints `[panic] pid N: …` and ends the process with code 101.
- `power top` shows the processes that wake the CPU most often, and `rt::dev::processes()` lists processes.
- Check user interfaces at several resolutions and with both light and dark themes.
- In QEMU, clicks can be automated with QMP (`input-send-event` on `usb-tablet`).

## Further reading

- [Driver Developer Manual](drivers.md): schemes, hardware, interrupts, DMA.
- [System Architecture](system.md): kernel, system calls, IPC, boot.
- [Porting Manual](porting.md): toolchain, musl, port recipes.
- man pages (Polish): [programowanie](man:programowanie), [vise](man:vise), [egui](man:egui), [okna](man:okna), [wyglad](man:wyglad).
