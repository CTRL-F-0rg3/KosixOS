---
title: workshop-gate, the GPU layer
subtitle: A shared layer over the GPU, written in xore. Drawing surface, presentation, JSON settings, the gate tool, tests and adding backends.
kicker: Manual 6 · Graphics
---

# Overview

**workshop-gate** is the single way to the screen for xore programs. A program gets a surface (a pixel buffer), draws on it and presents the part that changed. It does not need to know which graphics card is present, or whether the GPU or the CPU copies the image.

```text
Vise, Titanus DE, Diamond, xore applications
                 |
                 |  gate, surface, settings
                 v
           workshop-gate
            |         |
            v         v
  vgpu backend       memory backend
            |         |
            v         v
  vgpu server        buffer in memory
            |
            +--> gpu-accel (intel-gen7, intel-gen12) or the CPU --> screen
```

The code is in `userspace/workshop-gate`, a submodule with its own `workshop-gate` repository.

| Directory | Contents |
|---|---|
| `lib/workshop_gate/` | the library |
| `tool/` | the `gate` program |
| `tests/` | the `gate-test` program |
| `config/gate.json` | default settings |
| `docs/backend.md` | how to add a backend (in Polish) |

## What the gate does not do

- It does not draw shapes or text. That is the role of Vise.
- It does not compose windows or route input. That is the role of the compositor.
- It does not run shaders or 3D commands. KosixOS drivers currently accelerate only rectangle copies.

# First program

```xore
use import workshop_gate::gate;
use import workshop_gate::gate::Gate;
use import workshop_gate::settings;
use import workshop_gate::settings::Settings;
use import workshop_gate::surface::{Rect, Surface};

fn main() -> unit ! str {
    let mut error : str = "";
    let chosen : Settings = settings::load(error) ?? { fail error; };
    let mut screen : Gate = gate::open(chosen, error) ?? { fail error; };

    let area : Surface = screen.surface();
    let button : Rect = Rect { x: 100, y: 100, width: 200, height: 60 };
    area.fill(area.bounds(), 0xFF1E1E2E);
    screen.present_all();

    area.fill(button, 0xFF8B5CF6);
    screen.present(button);
    screen.close();
}
```

`xore.toml` needs `emit = ["exe"]` and `target = "x86_64-unknown-kosix"`. Add the program's directory to the `xore_projects` variable in the `justfile`, and `just xore` builds it and copies it to `/usr/bin`.

> **Note:** call `close` before the program ends. The `vgpu` server is not told when a client dies, so without `close` the program's image stays on the screen and its buffer stays in the server's memory.

# API

## gate

| Item | Meaning |
|---|---|
| `gate::open(settings, error) -> Gate?` | tries the listed backends and returns the first that works; `error` holds the reasons of all failures |
| `screen.surface() -> Surface` | the drawing surface, valid until `close` |
| `screen.present(area) -> bool` | shows a rectangle, clipped to the screen; `false` when the server did not accept the image |
| `screen.present_all() -> bool` | shows the whole surface |
| `screen.info() -> Info` | `backend`, `width`, `height`, `accelerated` |
| `screen.is_open() -> bool` | whether the gate is open |
| `screen.close()` | releases the buffer; calling it again does nothing |

## surface

A pixel has 32 bits: `0xAARRGGBB`. The screen ignores the alpha channel.

| Item | Meaning |
|---|---|
| `Rect { x, y, width, height }` | a rectangle in pixels |
| `area.width`, `area.height`, `area.stride` | size and distance between rows (in pixels) |
| `area.bounds()`, `area.clip(rect)` | the whole area, the part of a rectangle inside the area |
| `area.pixel(x, y)`, `area.set_pixel(x, y, color)` | one pixel; outside the area a read gives 0 and a write does nothing |
| `area.fill(rect, color)` | fills a rectangle |
| `area.row(y)` | address of a row for fast drawing in `unsafe` |

`row` does not check its range. You may write `width` pixels at the address it returns.

## settings

| Item | Meaning |
|---|---|
| `settings::load(error)` | settings from the file, or the defaults when there is none; `none` for invalid JSON |
| `settings::parse(text, error)` | settings from JSON text |
| `settings::defaults()` | default values |

The fields of `Settings` are public, so a program can change them before `open`.

# Settings

`~/.config/kosix/gate.json` applies, or `/etc/sys/gate.json` when the personal file does not exist. The personal file replaces the system one as a whole. Missing fields have default values.

```json
{
  "backends": ["vgpu"],
  "console": "active",
  "connect_timeout_ms": 2000,
  "vgpu": {
    "display_endpoint": "vgpu",
    "accel_endpoint": "gpu-accel"
  },
  "memory": { "width": 1280, "height": 720 }
}
```

| Field | Meaning |
|---|---|
| `backends` | backends in the order they are tried: `vgpu`, `memory` |
| `console` | number of the console that shows the image; `"active"` is the console visible at opening |
| `connect_timeout_ms` | how long to wait for the display server |
| `vgpu.display_endpoint` | endpoint name of the display server |
| `vgpu.accel_endpoint` | endpoint name of the accelerated driver |
| `memory.width`, `memory.height` | buffer size of the `memory` backend |

# How it works

The `vgpu` backend talks to the `vgpu` server with IPC messages:

| Operation | Number | Registers | Reply |
|---|---|---|---|
| mode | 1 | none | width, height |
| attach | 2 | buffer id, console mask | 0 or an error |
| present | 3 | x, y, width, height | 0 |
| detach | 4 | none | 0 or an error |

1. `open` asks for the screen size, creates a buffer in shared memory and attaches it to the server.
2. `present` sends only coordinates. The pixels are already in shared memory, so they are not copied into the message.
3. The server copies the rectangle to the screen. When a driver offers `gpu-accel`, the GPU does it. The server compares selected pixels and falls back to the CPU on errors.
4. `close` sends detach. The server forgets the buffer and again shows what the remaining clients have on that console, for example the terminal.

The image is visible only while a console from the client's mask is active. Presenting on a hidden console is not an error.

The libraries used by the gate are in `userspace/xore/lib`: `kosix::ipc`, `kosix::shm` and `kosix::vt` (system calls), `json` (reading JSON) and `config` (settings paths).

# The gate tool

```sh
gate info         # backend, screen size, acceleration
gate test 5000    # colour bars and a progress bar for 5 seconds, then a measurement
```

The tool prints in Polish. The frame rate ("klatki na sekundę") counts presents of the bar alone (1/12 of the screen), not of the whole screen. Compare it only with other `gate test` results.

# A new backend

1. Create `lib/workshop_gate/backend/<name>.xro` with a `Session` structure (field `surface`) and the functions `open`, `present` and `close`.
2. In `gate.xro` add a variant to `enum Backend` and the name in `open_backend`. The compiler points at each `match` that lacks the new variant.
3. Add its own settings in `settings.xro` and `config/gate.json`.
4. Put the name in `backends`. Programs need no changes.

xore has no traits yet, which is why an `enum` and `match` select the backend.

# Limitations

- A process has one connection to `vgpu`. A second `open` in the same process replaces the buffer of the first.
- The screen size is read at opening. Changing the mode while running is not supported.
- `present` does not wait for vertical sync, so a fast animation may tear.
- When several clients draw on one console, the last one to present is visible. Composing windows is the compositor's job.

# Tests

`gate-test` checks settings, backend selection, clipping, pixels and closing. It uses the `memory` backend, so it also runs on the build machine:

```sh
export XORE_LIB=$PWD/Xore-L/lib
export XORE_PATH=$PWD/userspace/workshop-gate/lib:$PWD/userspace/xore/lib
Xore-L/selfhost/build/xore run userspace/workshop-gate/tests/main.xore
```

`gate-test`, `gate info`, `gate test` and the return of the terminal after closing were checked in QEMU (1280×800, no acceleration). The accelerated Intel path has not been checked on real hardware yet.
