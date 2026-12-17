---
title: Porting Manual
subtitle: Bringing programs and libraries to KosixOS: the cross toolchain, musl with the KosixOS layer, port recipes, patches, dynamic linking and known limitations.
kicker: Manual 4 · Porting
---

# How ports work

Programs from other systems (vim, Neovim, tcc, Lua, Rust, Java, VLC) come to KosixOS as **ports**: a recipe in `ports/<name>/recipe.sh` downloads the sources, applies patches and builds them with the cross toolchain for the `x86_64-kosix` target. The result goes to `build/root` (image files) and `build/sysroot` (headers and libraries for later ports).

```sh
just ports              # all ports in dependency order
just ports vim nvim     # selected ports
just ports-check        # which optional ports are not built
just iso                # an image with the ports
```

Ports are not part of the git tree: sources are downloaded and checked against a SHA-256 sum, and the results live in `build/`.

## The C library: musl + the KosixOS layer

C programs use **musl 1.2.5** with the overlay `ports/musl/overlay/src/kosix`, which maps POSIX calls onto KosixOS mechanisms:

| Overlay file | What it implements |
|---|---|
| `syscall.c`, `kosix_impl.h` | translation of Linux system calls into KosixOS calls and schemes |
| `path.c`, `dir.c` | scheme paths, the current directory, `opendir`/`readdir` |
| `spawn.c` | `fork`, `exec`, `posix_spawn` with descriptor inheritance |
| `fdflags.c` | `FD_CLOEXEC`, `O_NONBLOCK` (emulated with poll) |
| `signal.c` | synchronous signals from CPU exceptions |
| `net.c` | BSD TCP/UDP sockets over `net:tcp`/`net:udp`, `getaddrinfo` |
| `unix.c` | Unix sockets and `socketpair` through `piped` |
| `epoll.c` | `epoll` emulated on poll |
| `memfd.c`, `shared_map.c` | `memfd_create`, shared mappings |
| `tty.c` | termios, terminal size, foreground group |
| `dlfo.c` | `dlopen`, `dl_iterate_phdr` for the dynamic linker |

## Toolchain

`just ports-toolchain` (also called by `just std`) builds musl and wrappers around the host gcc in `build/toolchain/bin`:

| Tool | Purpose |
|---|---|
| `x86_64-kosix-gcc`, `-g++`, `-cc`, `-c++` | static programs (the default) |
| `x86_64-kosix-dynamic-gcc`, `-dynamic-g++` | dynamic programs and libraries (`ld-musl` as interpreter) |
| `x86_64-kosix-ar`, `-ld`, `-nm`, `-strip`, `-objcopy`, `-readelf` | host binutils under the target name |
| `build/toolchain/lib/kosix.cmake` | CMake toolchain file (the `cross_cmake` function) |

The sysroot with headers and libraries is `build/sysroot`; `libkosix` and `libsys` install there together with the `kosix/*.h` and `sys/*.hpp` headers.

# A port recipe

## Directory layout

```text
ports/<name>/
  recipe.sh       # required: variables and a build() function
  patches/*.patch # optional patches (patch -p1), applied alphabetically
  overlay/        # optional files copied over the sources
```

## Example: an autotools program

```sh
VERSION=1.2.3
URL=https://example.org/foo-$VERSION.tar.gz
SHA256=0000000000000000000000000000000000000000000000000000000000000000
STAGE=$ROOT/build/root

build() {
	local src
	src=$(unpack "$(fetch $URL $SHA256)" foo-$VERSION)
	overlay foo "$src"
	cd "$src"
	cross_env
	./configure --host=x86_64-linux-musl --build="$(gcc -dumpmachine)" --prefix=/usr \
		--disable-nls --disable-shared >/dev/null
	make -j"$JOBS" >/dev/null
	make DESTDIR="$STAGE" install >/dev/null
}
```

Then add `foo` to the `order` array in `ports/build.sh` (after the ports it depends on), and if the port should be checked when building the image, to the list in the `ports-check` recipe in the `justfile`.

> **Tip:** `--host=x86_64-linux-musl` is deliberate: `configure` scripts do not know KosixOS, and the musl layer imitates Linux well enough for the checks to pass. Checks that cannot run when cross compiling are preset with `ac_cv_*` variables (see `ports/vim/recipe.sh`).

## Helper functions (ports/common.sh)

| Function / variable | Effect |
|---|---|
| `fetch URL SHA256` | downloads into `build/ports/src` (once), verifies the sum, returns the path |
| `unpack ARCHIVE DIR` | unpacks into `build/ports/work`, returns the source directory |
| `overlay NAME DEST` | copies `overlay/` and applies `patches/*.patch` |
| `cross_env` | sets `CC`, `AR`, `RANLIB`, `STRIP`, `CFLAGS`, disables `pkg-config` |
| `cross_cmake SRC DIR [options]` | configures, builds and installs a CMake project into the sysroot |
| `compile_archive ARCH OBJDIR files.c…` | compiles files and packs them into a static library |
| `log`, `stamp`, `built` | message, build stamp, stamp check |
| `$ROOT`, `$PORTS`, `$BUILD`, `$SRC`, `$WORK` | repository and build directories |
| `$SYSROOT`, `$TOOLS`, `$TARGET`, `$JOBS` | sysroot, toolchain, `x86_64-kosix`, number of cores |

Install libraries into `$SYSROOT` (for later ports), and programs and data into `build/root` (for the image).

## Patches

Keep patches small and named after what they do (`0001-kosix-no-timer_create.patch`). It is better to add a missing function to the musl overlay than to patch it in every port: if something is useful to more than one program, it belongs in `ports/musl/overlay`.

# Large ports: the Alpine environment

Projects that cannot reasonably be built with the cross toolchain (Servo, Wine, `kosix-fetch`) are not built with `recipe.sh` but with their own `build.sh` script. `ports/servo/alpine.sh` runs a command in an Alpine Linux container (`bwrap`, directory `build/alpine`, the repository mounted at `/kosix`), where ready packages (`apk add`) and native musl compilers are available:

```sh
ports/servo/alpine.sh "apk add build-base && cd /kosix/userspace/kosix-fetch && cargo build --release --target x86_64-unknown-linux-musl"
```

Programs built for `x86_64-linux-musl` may issue raw Linux system calls (without going through musl functions). The musl overlay registers a dispatcher for them (`SYS_FOREIGN_ENTRY`): the kernel forwards such a call to `__kosix_foreign_syscall`, which translates it like any other musl call.

# Dynamic linking

Ports are linked statically by default. Programs that load plugins (`dlopen`) or share libraries are built with the `x86_64-kosix-dynamic-gcc` wrapper: the ELF interpreter is `/lib/ld-musl-x86_64.so.1`, and libraries are looked up in `/usr/lib`. Example and test: `userspace/c/tests/dynamic` (`test-dynamic`).

```sh
x86_64-kosix-dynamic-gcc -fPIC -shared plugin.c -o libplugin.so
x86_64-kosix-dynamic-gcc main.c -o program -L. -lplugin
```

# Rust

## Rust std programs

Rust std for KosixOS is the target `userspace/std/x86_64-unknown-kosix.json` (musl + the KosixOS overlay, `build-std` with `RUSTC_BOOTSTRAP=1`, linker `x86_64-kosix-gcc`). Crates from crates.io that work on Linux with musl and do not use assembly or `libc` in unusual ways usually compile unchanged. Building: see the [Application Developer Manual](applications.md#rust-std).

## rustc and cargo inside the system

The `rust` port puts the official musl binaries of rustc and cargo into the image together with `~/.cargo/config.toml`, so `cargo build` and `cargo run` work inside KosixOS. It is a base port: `just iso` builds it if it is missing.

# Port status

| Port | Status | Notes |
|---|---|---|
| `musl`, `toolchain` | works | the base of all C ports |
| `ncurses`, `vim` | works | |
| `nvim` (+ `libuv`, `lua51`, `lpeg`, `luv`, `msgpack`, `unibilium`, `libvterm`, `treesitter`) | works | libuv with a posix-poll backend patch |
| `tinycc` | works | `cc` in the system, compiles programs using `libkosix` |
| `libkosix`, `sys` | works | the C and C++ system libraries, `test-*` tests, the `krypta` game, `sysgallery` |
| `rust` | works | rustc and cargo in the system |
| `java` | works | Temurin 25: `java`, `javac`, `jshell` (`--execution local`), `jar` |
| `minecraft` | works | `just minecraft`: SDL3 with the `kosix` backend, OpenAL, a glibc shim |
| `ffmpeg`, `vlc-kosix` | in progress | VLC modules: video through `kx_window`, audio to `audio:pcm` |
| `servo` | in progress | `just browser`, built in the Alpine environment; needs TLS, GL rendering, a full libstdc++ |
| `wine` | experimental | `ports/wine/build.sh`: Wine from Alpine packages and its own loader |

# Limitations to know about

| Missing | Effect on a port | Workaround |
|---|---|---|
| asynchronous signals (`kill`/`tkill` between threads) | programs that interrupt threads with signals do not work | flags and futexes instead of signals |
| copy-on-write on `fork` | `fork` of a large process copies all its memory | `posix_spawn` instead of `fork`+`exec` |
| demand-paged file mapping (page cache) | `mmap` of a file reads it at once | read with `read` |
| `listen`/`accept`, IPv6, TLS | no network servers or HTTPS | TCP/UDP clients work |
| full libstdc++ (exceptions, RTTI) | large C++ projects (LLVM, WebKit) | `-fno-exceptions -fno-rtti` |
| `timer_create`, `setpgid` | | disable in `configure` (`ac_cv_*`) |

The list changes quickly: the current state of the system foundations is in `TODO.md`. Test every new function of the musl layer with a test program in `userspace/c/tests` (like `threads`, `pipes`, `fork`, `signals`, `net`).

# Port licenses

A port keeps the license of the original. Patches and overlays in `ports/` are part of KosixOS. Do not put files into the repository whose license does not allow redistribution (e.g. Minecraft game files: `just minecraft-gra` downloads them only into your own image).
