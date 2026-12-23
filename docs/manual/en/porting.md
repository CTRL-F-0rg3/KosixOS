---
title: Porting Manual
subtitle: Bringing programs and libraries to KosixOS: the cross toolchain, musl with the KosixOS layer, port recipes, patches, dynamic linking and known limitations.
kicker: Manual 4 · Porting
---

# How ports work

> **Note:** the Java, Minecraft, VLC, FFmpeg, Servo, Wine, RustPython, tcc, `sys` and `libkosix` ports are archived (`ports/archiwe`). `bash ports/build.sh <name>` still builds them, but they are not in the system image. The C and C++ tests are built by the `c-tests` port.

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

KosixOS has its own GCC and binutils target: `x86_64-kosix` (canonically `x86_64-pc-kosix`). It is neither the host gcc pretending to target another system nor a compiler for `x86_64-linux-musl`, but GCC 16.2.0 and binutils 2.47 with KosixOS added as an operating system. The compiler defines `__kosix__` and `__unix__` (not `__linux__`), links against musl from the sysroot, and dynamic programs get `/lib/ld-musl-x86_64.so.1` as their interpreter. This gives KosixOS full C++: libstdc++ with exceptions, RTTI, `std::thread`, `thread_local` and `std::filesystem`.

```sh
just ports-toolchain        # musl, binutils, gcc and the short names, if missing
bash ports/build.sh binutils gcc toolchain   # rebuild explicitly
```

The build order follows the dependencies: first `musl` (headers, `crt1.o`, `libc.so` in `build/sysroot`), then `binutils` (the target assembler and linker), then `gcc` (compiler, libgcc, libstdc++), and finally `toolchain` (short names and the CMake file). Everything installs into `build/cross`; sources are verified with the SHA-256 sums from the recipes (the sums were recorded after checking the GPG signatures against the GNU keyring).

### binutils patches (`ports/binutils/patches/0001-kosix-target.patch`)

| File | Change |
|---|---|
| `config.sub` | `kosix*` in the list of known systems, so `x86_64-kosix` becomes `x86_64-pc-kosix` |
| `bfd/config.bfd` | object format: ELF64 x86-64 (`x86_64_elf64_vec`), ELF32 as an extra |
| `gas/configure.tgt` | the assembler emits plain ELF without Linux extras |
| `ld/configure.tgt` | the linker uses the `elf_x86_64` emulation |

### GCC patches (`ports/gcc/patches/`)

| File | Change |
|---|---|
| `config.sub` | `kosix*` as an operating system |
| `gcc/config.gcc` | a `*-*-kosix*` block (GNU as and ld, `__cxa_atexit`, GCC's `stdint.h` wrapping musl's, `t-slibgcc`, so the driver knows about `libgcc_s` and adds `libgcc_eh` with `-static`, options from `kosix.opt`) and an `x86_64-*-kosix*` block (ELF x86-64 + `kosix.h`) |
| `gcc/config/kosix.h` | preprocessor macros (`__kosix__`, `__unix__`), start files (`crt1.o`, `crti.o`, `crtbegin*.o`), `-lc`, the dynamic linker `/lib/ld-musl-x86_64.so.1`, `--eh-frame-hdr`, 4 KiB page size, stack protector from libc, a `.note.GNU-stack` section (non-executable stack) in every object, `-D_GNU_SOURCE` for C++ (as g++ does on other libstdc++ systems: libstdc++ headers use `gmtime_r`, `strtold_l` and similar functions that musl only declares under `_GNU_SOURCE`) |
| `gcc/config/kosix.opt`, `.opt.urls` | the `-pthread` and `-rdynamic` driver options |
| `gcc/configure.ac`, `gcc/configure` | musl on KosixOS has `dl_iterate_phdr`, so the unwinder finds the `.eh_frame_hdr` tables of loaded objects |
| `libgcc/config.host` | `crtbegin/crtend` files (also `crtbeginT.o` for static programs), `libgcc_s.so.1` with symbol versioning, the `dl_iterate_phdr` based unwinder |
| `libgcc/unwind-dw2-fde-dip.c` | enables that unwinder for `__kosix__` |
| `libstdc++-v3/crossconfig.m4` | a `*-kosix*` branch: libc and math functions are detected with link tests against KosixOS musl instead of being copied from the Linux list |
| `libstdc++-v3/configure.host` | generic (`os/generic`) `ctype` definitions, as for musl |
| `libtool.m4` | libtool knows KosixOS: `libX.so.N` library names, the `ld-musl` interpreter, C and C++ shared libraries (without it libstdc++ was built only as `.a`) |
| `libatomic/configure.tgt` | KosixOS as a POSIX system, so `libatomic` is built (atomic operations wider than 8 bytes) |
| `fixincludes/mkfixinc.sh` | musl headers need no fixing |
| `0002-regenerate-configure.patch` | the libstdc++ and libatomic `configure` scripts regenerated with exactly autoconf 2.69 (as GCC requires) from the new `crossconfig.m4` and `libtool.m4` |

### Names used by the recipes

`ports/toolchain` creates short names in `build/toolchain/bin` that call the compiler from `build/cross`:

| Tool | Purpose |
|---|---|
| `x86_64-kosix-gcc`, `-g++`, `-cc`, `-c++` | static programs (`-static`) |
| `x86_64-kosix-dynamic-gcc`, `-dynamic-g++` | dynamic programs and libraries (`ld-musl` as interpreter) |
| `x86_64-kosix-ar`, `-as`, `-ld`, `-nm`, `-strip`, `-objcopy`, `-readelf` | target binutils from `build/cross/bin` |
| `build/toolchain/lib/kosix.cmake` | CMake toolchain file with `CMAKE_SYSTEM_NAME Kosix` and the platform description `cmake/Platform/Kosix.cmake` (the `cross_cmake` function) |

The `gcc` recipe copies the compiler runtime libraries (`libstdc++.so.6`, `libgcc_s.so.1`, `libatomic.so.1`) to `build/root/usr/lib`, so dynamically linked C++ programs run in the system without extra steps. The sysroot with headers and libraries is `build/sysroot`; `libkosix` and `libsys` install there together with the `kosix/*.h` and `sys/*.hpp` headers.

### Test

`test-cxx` and `test-cxx-dynamic` (`userspace/c/tests/cxx.cpp`, built by the `libkosix` port) check inside KosixOS: exceptions through 32 stack frames, `dynamic_cast` and `typeid`, `std::thread` with `mutex` and `atomic`, `thread_local`, passing an exception between threads, `std::filesystem` with `fstream`, and `std::chrono` with `sleep_for`. Each item prints `ok` or `BŁĄD` (error). Checked on 2026-12-18 in QEMU (KVM, 4 CPUs): every item `ok` in both builds, and the existing `test-threads`, `test-fork`, `test-dynamic` and `test-pipes` pass after being rebuilt with the new compiler.

### Ports moved off the "pretend Linux" setup

The old toolchain was the host gcc with a specs file and it defined `__linux__`, so every C port compiled as if it ran on Linux. After switching to the `x86_64-kosix` target the ports see the real system, and KosixOS had to be added wherever they used to fall into Linux branches:

| Port | Change | Why |
|---|---|---|
| `tinycc` | `ports/archiwe/tinycc/patches/0001-kosix-target.patch`, `--targetos=Kosix` in the recipe | tcc itself defined `__linux__` in the programs it compiles. The patch adds a `Kosix` system to `configure` (no `-ldl`, interpreter `/lib/ld-musl-x86_64.so.1`), turns off `TARGETOS_Linux` in `tcc.h`, predefines `__kosix__` and `__unix__` in `tccpp.c`, adds `__kosix__` to the type conditions in `include/tccdefs.h` (64-bit `long`, `wchar_t`, `HUGE_VAL`), and makes `tcc -v` and the target triplet say `KosixOS`/`kosix` |
| `nvim` | `ports/nvim/patches/0002-kosix-process-children.patch` | `os_proc_children` (the list of child processes, used when closing a terminal and by `jobstop`) only had branches for Linux (`/proc`), BSD and macOS. The `__kosix__` branch reads `sys:/proc`, where each line starts with `PID PPID`, collects the children of the given process and returns an error if the process does not exist |
| `libuv` | `-U__linux__ -U__linux -Ulinux` removed from the recipe | the Linux macros used to be removed by hand so libuv would not pick `epoll` and `linux.c`. The compiler no longer defines them, and libuv picks `unix/kosix.c` with the `posix-poll` backend on its own |
| `libkosix`, `sys` | `userspace/c/libkosix/src/cxxrt.cpp` removed, `-nostdlib++` gone from the recipes, `sys/base.hpp` always includes `<new>` | until now C++ on KosixOS only had a minimal runtime of its own (`operator new/delete`, `__cxa_pure_virtual`), with no exceptions and no standard library. C++ programs now link against libstdc++ from the target GCC, so that file is no longer needed. The KosixOS Studio preview (`tools/studio/kstudio/preview.py`) no longer needs `-DSYS_HOSTED` |
| `vim`, `msgpack` | unchanged | their only `__linux__` uses are Linux bug workarounds and `has("linux")`; musl exposes POSIX without extra macros |

Checked on 2026-12-18 in QEMU: `tcc -run` and `tcc -o` compile a program in which `__kosix__` is defined and `__linux__` is not; nvim starts, `has("linux")` returns 0 and `vim.loop.os_uname().sysname` returns `KosixOS`; `sysgallery` (C++ with libsys and libstdc++) works; `test-cxx` passes.

### Limitations

- `musl` is still compiled by the host gcc (for the `x86_64` CPU, without Linux headers); once GCC exists it can be rebuilt with the target compiler.
- No `libsanitizer`, `libgomp` (OpenMP), `libquadmath` or precompiled libstdc++ headers.
- Unwinding through signal frames (`MD_FALLBACK_FRAME_STATE_FOR`) is not described, so an exception cannot cross a signal handler.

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

# OpenJDK (the `java` port)

Java on KosixOS is OpenJDK 27.0.1.1 (`jdk27u`, tag `jdk-27.0.1.1-ga`) built from source for the `x86_64-kosix` target. Until now the image carried a prebuilt Temurin 25 for Alpine Linux, which only ran because the musl layer pretended to be Linux. Now KosixOS is a system of its own inside OpenJDK: `os.name` is `KosixOS`, the `release` file says `OS_NAME="KosixOS"`, and system-specific code has its own `KOSIX`/`__kosix__` branches instead of the Linux ones.

## How the build works

The recipe `ports/archiwe/java/recipe.sh` (`bash ports/build.sh java`) runs these steps:

| Step | Function | What it does |
|---|---|---|
| 1 | `check_boot_jdk` | checks for JDK 27 on the host (`BOOT_JDK`, default `/usr/lib/jvm/java-27-openjdk`, e.g. `pacman -S jdk-openjdk`). OpenJDK N is compiled with JDK N−1 or N |
| 2 | `host_zip` | builds Info-ZIP 3.0 from source into `build/host-tools/bin/zip`, which `configure` requires |
| 3 | `unpack` + `overlay` | unpacks the sources, copies `ports/archiwe/java/overlay` (new files) and applies `ports/archiwe/java/patches/*.patch` (changes to upstream files) |
| 4 | `jdk_headers` | extracts only the headers of fontconfig 2.15.0 and CUPS 2.4.11. The JDK compiles against them but does not need the libraries (it `dlopen`s them when present) |
| 5 | `build_host_jdk` | builds a regular host (Linux) JDK from the same tree in `build/ports/work/jdk-host`. This is the *build JDK*: `jlink` only accepts modules from an identical version, and OpenJDK's `configure` cannot build the build JDK by itself when host and target systems differ (it computes `-DLINUX`/`-DKOSIX` for the target) |
| 6 | `build_jdk` | `configure --openjdk-target=x86_64-kosix --with-sysroot=build/sysroot --with-build-jdk=…`, then `make images` |
| 7 | `install_jdk` | copies the image to `/usr/lib/jvm/java-27` without `jmods`, `src.zip`, `man` and `demo` (181 MB) and removes the old `/usr/lib/jvm/java-25` |
| 8 | `install_launchers`, `build_app` | `launcher.c` as `java`, `javac`, `jar`, `jshell` (`--execution local`), `javap`, plus `snake`, `kalkulator`, `minecraft` (they run `/usr/share/java/<name>.jar`) |

The `configure` options shared by both JDKs are in the `JDK_OPTIONS` array: headless AWT only (`--enable-headless-only`), the `server` VM, graphics libraries bundled with the JDK (`--with-freetype=bundled` and friends), version `27.0.1.1+-kosix` with vendor `KosixOS`. The target additionally has JFR, DTrace and Shenandoah disabled. A full build takes about an hour on 4 cores, half of it for the build JDK.

The binaries are dynamic: interpreter `/lib/ld-musl-x86_64.so.1`, the only dependency is `libc.so`. libstdc++ is linked statically into `libjvm.so`. Programs in `bin/` have `RPATH $ORIGIN:$ORIGIN/../lib`.

## Patches

The patches are produced from a working git repository (`git diff` against the pristine sources). New files live in `ports/archiwe/java/overlay` under the same paths as in the JDK sources.

### `0001-kosix-build-system.patch` (autoconf and make)

| File | Change |
|---|---|
| `make/autoconf/build-aux/autoconf-config.sub` | `kosix*` as a known system, so `x86_64-kosix` is a valid triple |
| `make/autoconf/platform.m4` | `*kosix*` → `OPENJDK_TARGET_OS=kosix`, type `unix`, libc `musl`; `RELEASE_FILE_OS_NAME=KosixOS` |
| `make/autoconf/flags-cflags.m4` | for kosix: `-DKOSIX -D_GNU_SOURCE` (hotspot) and `-D_GNU_SOURCE -D_REENTRANT` (JDK libraries) |
| `make/autoconf/flags-ldflags.m4`, `toolchain.m4`, `lib-bundled.m4`, `lib-std.m4` | kosix uses the same settings as Linux: `-Wl,-O1`, `objcopy`, `HAVE_UNISTD_H` in zlib, static libstdc++ |
| `make/hotspot/lib/CompileJvm.gmk`, `JvmOverrideFiles.gmk` | `libjvm.so` symbol version script and fdlibm flags as on Linux |
| `make/hotspot/gensrc/GensrcAdlc.gmk` | `adlc` (the C2 machine code generator) gets `-DKOSIX=1` |
| `make/common/modules/LauncherCommon.gmk` | `LDFLAGS_kosix`: programs in `bin/` look for `libjli.so` in `$ORIGIN/../lib` |
| `make/modules/java.desktop/Gensrc.gmk` | generate the `sun.awt.X11` classes (needed to compile `java.desktop`) for kosix as well |
| `make/modules/java.desktop/Lib.gmk`, `lib/AwtLibraries.gmk` | no `libjsound` (no `javax.sound` devices), no X11/CUPS files in `libawt`, `libjawt` with `-DHEADLESS` |
| `make/modules/jdk.attach/Lib.gmk` | no `libattach` (see limitations) |
| `make/modules/jdk.net/Lib.gmk` | no `libextnet`: KosixOS has no extended socket options (`TCP_KEEPIDLE` and the like), so `jdk.net.ExtendedSocketOptions` uses the default implementation |
| `make/data/charsetmapping/stdcs-kosix` (overlay) | the charset list of `java.base`, same as for Linux |

### `0002-kosix-hotspot.patch` with `src/hotspot/os/kosix` and `src/hotspot/os_cpu/kosix_x86`

Hotspot got its own system layer `os/kosix` (derived from `os/bsd`, without the macOS code) and CPU layer `os_cpu/kosix_x86` (from `linux_x86`: signal handling, the `ucontext` context, `SafeFetch`, atomics). The key functions of `os_kosix.cpp`:

| Function | KosixOS implementation |
|---|---|
| physical and free memory, uptime | `sysinfo()` |
| processor count | `sysconf(_SC_NPROCESSORS_CONF)` |
| thread id | `gettid()` |
| thread CPU time | `pthread_getcpuclockid` + `clock_gettime`; required by G1 (without it the JVM exits with "G1 requires cpu time gathering support") |
| thread stack | `pthread_getattr_np` + `pthread_attr_getstack` |
| loaded libraries (`hs_err`, `jcmd`) | `dl_iterate_phdr` |
| process uid | `kx_proc_info` from libkosix |
| `java.home` | path of `libjvm.so` (`dladdr` + `realpath`) minus `lib/server/libjvm.so` |
| system description in `hs_err` | `uname` |
| thread names, NUMA, large pages | none (empty functions) |

The changes to shared hotspot code add `KOSIX` to conditions that so far only knew Linux, BSD and AIX: the `KOSIX_ONLY`/`NOT_KOSIX` macros (`macros.hpp`), the `os::Kosix` class (`os.hpp`), POSIX semaphores (`semaphore.hpp`), `pthread` in `mutex.hpp`, `park.hpp`, `threadCrashProtection.hpp`, types in `globalDefinitions_gcc.hpp`, `adlc.hpp`, `ostream.cpp`, `/bin/sh -c` in `vmError.cpp`, the signal handler name `JVM_handle_kosix_signal` (`signals_posix.cpp`), the `mincore` vector type (`os_posix.cpp`) and `SUPPORT_RESERVED_STACK_AREA` for x86 (`globalDefinitions_x86.hpp`).

### `0003-kosix-java-base.patch` and `src/java.base/kosix`

| Part | Implementation |
|---|---|
| `jdk.internal.util.OperatingSystem` | new value `KOSIX`, `isKosix()`; `PlatformProps` sets it when the target system is kosix |
| NIO selector (`DefaultSelectorProvider`) | `PollSelectorProvider` on `poll()` (KosixOS has neither epoll nor kqueue) |
| virtual thread poller (`KosixPoller`, `DefaultPollerProvider`) | a set of one-shot registrations and `poll()` in 100 ms slices, woken through a pipe |
| asynchronous channels (`KosixAsynchronousChannelProvider`, `KosixPollPort`) | a `poll()`-based port with wakeup and control pipes, like the `Port` of other systems |
| file system (`KosixFileSystemProvider`, `KosixFileSystem`, `KosixFileStore`, `KosixNativeDispatcher`) | a single mount point `/` (`kosixfs`, device number from `stat("/")`); `WatchService` checks for changes periodically (`PollingWatchService`) |
| `ProcessHandle` (`ProcessHandleImpl_kosix.c`) | children, parent, start time and CPU time from `kx_proc_info`, boot time from `kx_sysinfo`; user from `getpwuid`, the command is the process name |
| `ProcessImpl.java` | KOSIX in the same branches as Linux (pipes, `destroy`) |
| `childproc.c` | closes descriptors in the child with a loop up to `RLIMIT_NOFILE` (256) instead of reading `/proc/self/fd` |
| `NetworkInterface.c` | a `__kosix__` branch reads netd's `net:/interfaces` (name, MAC, link state, IPv4, prefix); MTU 1500 (`lo`: 65536), flags `UP`/`RUNNING`/`LOOPBACK`/`BROADCAST`; no IPv6 |
| `PortConfig.java` | ephemeral ports 49152–65535, as in netd |
| `NativeThread.c` | interrupt signal `SIGRTMAX - 2` |
| `java_md.c` (`libjli`) | program path from `/proc/self/exe` |
| `UnixNativeDispatcher.c` | `openat`, `fstatat`, `fdopendir` called directly (musl 1.2.5 has no `*64` variants, which Linux looks up with `dlsym`) |
| `io_util_md.c`, `java_props_md.c`, `TimeZone_md.c`, `DatagramChannelImpl.c` | missing headers and `__kosix__` branches (e.g. `FIONREAD`, the Unicode encoding from `__BYTE_ORDER__`) |

### `0004-kosix-desktop-management.patch`

| File | Change |
|---|---|
| `fontpath.c` | known font directory `/usr/share/fonts` (Noto Sans) |
| `j2d_md.h` | `<stdint.h>` for `intptr_t` |
| `OperatingSystemImpl.c` (`jdk.management`) | swap from `sysinfo`, open descriptor count with an `fcntl` loop, committed virtual memory unavailable (−1) |
| `UnixOperatingSystem.c` (overlay) | process CPU load from `cpu_ns` deltas of `kx_proc_info` |
| `AttachProviderImpl.java` (overlay, `jdk.attach`) | always `AttachNotSupportedException` |

## Changes to KosixOS needed by the port

The port does not work around gaps in the system. Where the JDK needed information that KosixOS did not provide, it was added to the system:

| Where | Change |
|---|---|
| kernel (`kernel/src/proc/proc.c`, `sys.c`) | `proc_cpu_ns`: `cpu_ns` in `SYS_PROC_INFO` is the sum over all threads of the process including exited ones (`exited_exec`), not just the main thread; a dynamic process is named after the program, not `ld-musl` |
| musl (`ports/musl/overlay/src/kosix/syscall.c`) | the clocks `CLOCK_THREAD_CPUTIME_ID`, `CLOCK_PROCESS_CPUTIME_ID` and clocks from `pthread_getcpuclockid`/`clock_getcpuclockid` through `SYS_SCHED_GET` and `SYS_PROC_INFO` (they used to return monotonic time); a real `getrusage` |
| libkosix (`kosix/sys.h`) | `kx_proc_info` (cursor-based process list) and `kx_sysinfo` |
| netd | `net:/interfaces` has a seventh field: the address prefix length |
| tests | `test-cputime` (`userspace/c/tests/cputime.c`) |

## Results in QEMU

Checked on 2026-12-19 (KVM, 4 CPUs, 4 GB):

| Test | Result |
|---|---|
| `java -version` | `openjdk version "27.0.1.1"`, `OpenJDK 64-Bit Server VM (build 27.0.1.1+-kosix, mixed mode)` |
| `jshell` | `System.getProperty("os.name")` → `KosixOS`, `availableProcessors()` → 4 |
| `NetworkInterface.networkInterfaces()` | `eth0 [/10.0.2.15]`, `lo [/127.0.0.1]` |
| `ProcessHandle.current().info()` | user `kosix`, start time and CPU time |
| `ProcessBuilder` | starting programs, `inheritIO`, pipes with the process output |
| `java File.java` | in-memory compilation and run (javac inside the JVM) |
| `kalkulator` | window through the FFM API, calculations |
| `minecraft` | downloads version 26.4.1 through `HttpClient` with TLS, the game reaches the main menu |
| `ps` | the process is called `java`, the CPU column sums 22 threads |
| `test-cputime` | all checks `OK` |

## Limitations

| Missing | Effect |
|---|---|
| attach API | `jcmd`, `jstack`, `jmap`, `jconsole` cannot attach to a running JVM. On Linux attach wakes the JVM with `SIGQUIT`, and on KosixOS a signal to another process kills it. The `jdk.attach` module stays because `jdk.jdi` requires it, and `jdk.jshell` requires that |
| signals to threads | `tgkill` to another thread does nothing, so closing a channel may not interrupt a platform thread blocked in I/O (virtual threads wait for I/O in the poller, so they are not affected) |
| JFR, ZGC, Shenandoah | disabled at build time (they need system features that are missing); G1 (default), Parallel, Serial and Epsilon are available |
| CDS archive | no default class archive (`-Xshare`), because it cannot be generated when cross-compiling; JVM start-up is slower |
| `FileStore` | a single mount point, file system sizes unavailable (KosixOS has no `statfs`) |
| `WatchService` | checks for changes periodically (no file change notifications in the kernel) |
| `ProcessHandle.Info.command()` | only the process name (15 characters), no arguments |
| CPU time | not split into user and kernel time (both variants return the total) |
| `javax.sound`, printing, windowed AWT | none (`--enable-headless-only`); Java window applications use the native KosixOS window through the FFM API |
| IPv6, `listen`/`accept` | as for the whole system |

## Changing the patches

```sh
# working directory with a git repository
mkdir -p build/ports/patchwork && cd build/ports/patchwork
tar xf ../src/jdk27u-jdk-27.0.1.1-ga.tar.gz && cd jdk27u-jdk-27.0.1.1-ga
git init -q && git add -A && git commit -qm upstream
cp -a ../../../../ports/archiwe/java/overlay/. . && for p in ../../../../ports/archiwe/java/patches/*.patch; do patch -p1 < "$p"; done
# … changes, build in build/ports/work/jdk-build …
git diff -- make > ../../../../ports/archiwe/java/patches/0001-kosix-build-system.patch   # and likewise 0002–0004
```

New files (`git ls-files --others`) are copied to `ports/archiwe/java/overlay` keeping their paths. Files derived from OpenJDK keep the GPLv2 with Classpath exception header and Oracle's copyright; files written from scratch carry "Copyright (c) 2026, KosixOS contributors" under the same licence.

# Large ports: the Alpine environment

Projects that cannot reasonably be built with the cross toolchain (Servo, Wine, `kosix-fetch`) are not built with `recipe.sh` but with their own `build.sh` script. `ports/archiwe/servo/alpine.sh` runs a command in an Alpine Linux container (`bwrap`, directory `build/alpine`, the repository mounted at `/kosix`), where ready packages (`apk add`) and native musl compilers are available:

```sh
ports/archiwe/servo/alpine.sh "apk add build-base && cd /kosix/userspace/archiwe/kosix-fetch && cargo build --release --target x86_64-unknown-linux-musl"
```

Programs built for `x86_64-linux-musl` may issue raw Linux system calls (without going through musl functions). The musl overlay registers a dispatcher for them (`SYS_FOREIGN_ENTRY`): the kernel forwards such a call to `__kosix_foreign_syscall`, which translates it like any other musl call.

# Dynamic linking

Ports are linked statically by default. Programs that load plugins (`dlopen`) or share libraries are built with the `x86_64-kosix-dynamic-gcc` wrapper: the ELF interpreter is `/lib/ld-musl-x86_64.so.1`, and libraries are looked up in `/usr/lib`. Example and test: `userspace/c/tests/dynamic` (`test-dynamic`).

```sh
x86_64-kosix-dynamic-gcc -fPIC -shared plugin.c -o libplugin.so
x86_64-kosix-dynamic-gcc main.c -o program -L. -lplugin
```

# LLVM, clang and lld (the `llvm` port)

The port builds LLVM 23.1.5 (the same version as on the host) from source for KosixOS: `libLLVM.so`, `clang`, `clang++`, `ld.lld` and the `llvm-*` tools. The native xore compiler (`-lLLVM`), C and C++ inside the system, and later rustc built from source all need it.

## The `0001-kosix-target.patch` patch and `overlay/`

KosixOS is a separate operating system in LLVM, like Serenity or Managarm:

| File | Change |
|---|---|
| `llvm/include/llvm/TargetParser/Triple.h`, `TripleName.def` | `Triple::Kosix`, name `kosix`, `isOSKosix()`; triple `x86_64-unknown-kosix` |
| `llvm/include/llvm/ADT/bit.h` | `<endian.h>` for `__kosix__` |
| `llvm/lib/Support/Unix/Path.inc` | program path from `argv[0]` (no `/proc`), local file systems only (no network ones) |
| `clang/lib/Basic/Targets/OSTargets.h`, `Targets.cpp` | `KosixTargetInfo`: `__kosix__`, `__unix__`, unsigned `wint_t` (musl), `_GNU_SOURCE` for C++ |
| `clang/lib/Lex/InitHeaderSearch.cpp` | header paths are set by the toolchain |
| `clang/lib/Driver/Driver.cpp`, `CMakeLists.txt` | the `Kosix` toolchain for `Triple::Kosix` |
| `overlay/clang/lib/Driver/ToolChains/Kosix.{h,cpp}` | the clang toolchain for KosixOS |

The clang toolchain for KosixOS:

- headers: `<sysroot>/usr/include`, and for C++ `<sysroot>/usr/include/c++/<gcc>` (libstdc++ from the `gcc` port);
- linker `ld.lld`;
- links dynamically through `/lib/ld-musl-x86_64.so.1` by default, and statically with `-static` (no PIE, like `x86_64-kosix-gcc`);
- startup files: `crt1.o`/`Scrt1.o`/`rcrt1.o` and `crti.o`/`crtn.o` from musl, `crtbegin*.o`/`crtend*.o` from `<sysroot>/usr/lib/gcc/x86_64-kosix/<version>`;
- runtime library: `libgcc` (static `-lgcc -lgcc_eh`, dynamic `-lgcc_s`) and `libstdc++`.

The recipe copies these files from `build/cross` into `build/sysroot` and into the image (`/usr/lib/gcc/x86_64-kosix/16.2.0`, `/usr/include/c++/16.2.0`).

## Building

`bash ports/build.sh llvm`. CMake with the `Kosix` toolchain file, in the variant with the `x86_64-kosix-dynamic-gcc/g++` wrappers, because `libLLVM.so` is a shared library and the usual `-static` wrappers would not link it. Settings:

- `LLVM_TARGETS_TO_BUILD=all`: xore initialises every LLVM target, so inside KosixOS it can cross-compile for other systems too;
- `LLVM_HOST_TRIPLE` and `LLVM_DEFAULT_TARGET_TRIPLE` = `x86_64-unknown-kosix`;
- `LLVM_BUILD_LLVM_DYLIB` and `LLVM_LINK_LLVM_DYLIB`;
- no zlib, zstd, libxml2, terminfo or tests;
- `CMAKE_EXE_LINKER_FLAGS=-Wl,-rpath-link,build/cross/x86_64-kosix/lib`: C programs linked against `libLLVM.so` (such as `clang-fuzzer-dictionary`) must find its `libstdc++.so.6` and `libgcc_s.so.1` dependencies;
- `LLVM_APPEND_VC_REV=OFF`: `clang --version` does not print the KosixOS git repository URL.

CMake first builds the tablegen tools with the host compiler. On 4 cores the whole build takes several hours. The result goes to `build/root/usr` (image) and `build/sysroot/usr` (headers and `libLLVM.so` for building programs that use it).

In the image `cc` stays tcc. The port adds `clang`, `clang++`, `c++` and `ld` (= `ld.lld`), and in `/usr/lib` `libLLVM.so.23.1` (about 160 MiB) and `libclang-cpp.so.23.1` (about 75 MiB).

## The native xore compiler (the `xore` port)

`bash ports/build.sh xore` builds the compiler from the `Xore-L` submodule with the host xore compiler for `x86_64-unknown-kosix` and links it with `libLLVM.so`. It links through a small `x86_64-kosix-dynamic-gcc` wrapper with `-rpath-link` to the cross toolchain's C++ libraries, because `build/sysroot/usr/lib` holds a `libgcc_s.so.1` stub from the `rust` port. The image gets `/usr/bin/xore`, the `core` and `std` libraries in `/usr/lib/xore` and the manual `/usr/share/doc/xore/xore-manual.pdf`. Inside the system xore links programs with `clang`.

## Test

In QEMU (image `build/xore-test.img`), in the KosixOS terminal:

```text
$ xore --version
xore 0.1.0 (LLVM 23.1.5, selfhost)
$ clang --version
clang version 23.1.5
Target: x86_64-unknown-kosix
$ xore run w.xore
   Compiling w (x86_64-unknown-kosix)
    Finished in 8.68s
xore w KosixOS: 42
$ clang c.c -o c && ./c
clang w KosixOS: 42
```

# Rust

## The `x86_64-unknown-kosix` target

Rust std programs build on KosixOS's own target. The spec is `userspace/std/x86_64-unknown-kosix.json`:

| Field | Value | Why |
|---|---|---|
| `os` | `kosix` | KosixOS is a separate system, not Linux: crates must not pick Linux code paths |
| `env` | `musl` | the system C library is musl 1.2.5 (with the KosixOS layer), so types and struct layouts are musl's |
| `target-family` | `unix` | the POSIX API of the C library |
| `llvm-target` | `x86_64-unknown-kosix` | LLVM emits plain ELF; the `llvm` port knows `kosix` as an OS |
| `linker` | `x86_64-kosix-gcc` | static programs with crt and libc from `build/sysroot` |

The target used to pretend to be Linux (`os = "linux"`). std then made Linux system calls (`futex`, `statx`, `getrandom` through `syscall()`), which musl translated into KosixOS calls. Now std for KosixOS calls only C library functions, and crates no longer carry Linux system call numbers.

## The `rust-kosix` port

`ports/rust-kosix/recipe.sh` turns the host's stable compiler into a rustup toolchain named `kosix`:

1. Copies the stable toolchain to `build/rust-kosix` as hard links (no extra space). Only `lib/rustlib/src`, the standard library sources, is a real copy.
2. `libc-kosix.py` rewrites `libc` from `library/vendor`:
   - every `target_os = "linux"` becomes `any(target_os = "linux", target_os = "kosix")`, so kosix gets the musl definitions;
   - hides the `SYS_*` constants and the `syscall()` function for kosix;
   - clears the crate checksums.

   `library/Cargo.toml` gets `[patch.crates-io] libc`, because `-Zbuild-std` takes `libc` from crates.io, not from `vendor`.
3. `patches/0001-std-kosix.patch` teaches std the `kosix` OS:

| Place in std | Change |
|---|---|
| `os/kosix` (`fs`, `raw`), `os/mod.rs`, `os/unix/mod.rs` | `std::os::kosix::fs::MetadataExt` and raw types (`stat` fields as in musl) |
| `build.rs` | kosix in the list of systems with full std (no `restricted_std`) |
| `sys/args/unix.rs` | `argc`/`argv` saved at program start |
| `sys/paths/unix.rs` | `current_exe` through `readlink("/proc/self/exe")`, which the KosixOS musl layer handles |
| `sys/random/mod.rs` | randomness from the C library's `getrandom()` |
| `sys/io/error/unix.rs` | `errno` through `__errno_location` (musl) |
| `sys/thread/mod.rs` | thread names unsupported (no such kernel function) |

   The rest of std uses the generic unix paths. Locks and condition variables use pthreads, because std uses futexes through `syscall()` only on Linux. Processes are created with `fork`+`exec`, threads with pthreads.
4. Copies the spec to `lib/rustlib/x86_64-unknown-kosix/target.json`, so the target works by name.
5. Downloads from crates.io the crates that choose code by OS and teaches them `kosix` (see below). The results go to `build/rust-kosix/crates/<name>-<version>`.
6. Runs `rustup toolchain link kosix build/rust-kosix`.

`just std` rebuilds the toolchain by itself when the port files or the spec change, and then cleans `userspace/std/target/x86_64-unknown-kosix`. Cargo does not track changes to std sources under `-Zbuild-std`, and without this a stale std would remain.

A workspace using the target needs:

```toml
# rust-toolchain.toml
[toolchain]
channel = "kosix"
```

```toml
# .cargo/config.toml
[build]
target = "x86_64-unknown-kosix"

[unstable]
build-std = ["std", "panic_abort"]

[target.x86_64-unknown-kosix]
linker = "../../build/toolchain/bin/x86_64-kosix-gcc"
rustflags = ["-Zunstable-options"]   # custom targets need this flag in rustc 1.100
```

```toml
# Cargo.toml
[patch.crates-io]
libc = { path = "../../build/rust-kosix/crates/libc-0.2.191" }
```

Building: `RUSTC_BOOTSTRAP=1 cargo build --release`. More on writing programs: the [Application Developer Manual](applications.md#rust-std).

### Crates outside std

A crates.io crate that checks `target_os` itself either fails to compile on a new OS or picks code without OS support. The `rust-kosix` port keeps a list of such crates in `recipe.sh`:

- `CRATES` from crates.io: name, version, sha256 of the `.crate` archive and the rewrite script;
- `GIT_CRATES` from GitHub: repository, commit and the checksum of the commit archive.

The recipe downloads the archive, checks the checksum, unpacks it into `build/rust-kosix/crates/<name>-<version>` and runs `ports/rust-kosix/<script>-kosix.py`. Every script finally clears `.cargo-checksum.json`, because cargo rejects modified crate files that have checksums.

| Crate | Script | What it changes |
|---|---|---|
| `libc` 0.2.191 | `libc-kosix` | every `target_os = "linux"` also covers `kosix` (musl definitions); `SYS_*` constants and `syscall()` hidden for kosix |
| `rustix` 1.1.6 | `rustix-kosix` | the `libc` backend (as for every OS but Linux); `ioctl` takes `c_int` as in musl, no `FALLOC_FL_NO_HIDE_STALE` |
| `getrandom` 0.2, 0.3, 0.4 | `getrandom-kosix` | kosix next to `hurd`: randomness from the C library's `getrandom()`, `errno` through `__errno_location` |
| `cap-primitives` 4.0.3 | `cap-primitives-kosix` | kosix in the list of systems without `O_PATH` and `O_RSYNC` |
| `nix` 0.31, 0.32 | `nix-kosix` | like `linux-like`. `libc::syscall(SYS_…)` calls go through the `nix_syscall!` macro: on other systems it is the same `syscall`, on kosix `gettid` comes from the C library and `openat2`, `execveat`, `pivot_root`, `copy_file_range` and kernel modules return `ENOSYS` |
| `socket2`, `termios`, `libloading` 0.8 and 0.9, `mac_address`, `errno`, `pymath` (git) | `linux-like` | every `target_os = "linux"` in the code and in `Cargo.toml` also covers `kosix`. These crates talk to the system only through `libc`, so the linux-musl code fits unchanged |

`crate_edits.py` holds the shared helpers: `linux_like`, `apply_edits` (replaces a fragment that must occur exactly once, otherwise the recipe stops) and `forget_checksums`.

A program using the rewritten crates points to them in its `Cargo.toml`. Several versions of one crate get separate keys with `package`:

```toml
[patch.crates-io]
nix = { path = "../../build/rust-kosix/crates/nix-0.32.0" }
nix_031 = { package = "nix", path = "../../build/rust-kosix/crates/nix-0.31.4" }

[patch."https://github.com/RustPython/pymath.git"]
pymath = { path = "../../build/rust-kosix/crates/pymath-2e5a45b9c0f7" }
```

To add a new crate:

1. Add a line to `CRATES` (the checksum is in the program's `Cargo.lock`, field `checksum`).
2. Pick a script. `linux-like` is enough when the crate calls only `libc` functions. When it calls `libc::syscall` or relies on Linux files (`/proc/self/fd`), write your own script modelled on `nix-kosix.py` or `rustix-kosix.py`.
3. Add a `[patch]` entry to the program.

### Limitations

- Crates that check `target_os` themselves have to be taught `kosix` (see "Crates outside std"). The list today covers everything `userspace/std` and RustPython need.
- The crate version in `[patch]` must match the program's `Cargo.lock`. After `cargo update` the new versions have to be added to `CRATES`.
- The compiler is still the stable host binary. The target is external (JSON) and std is built with `-Zbuild-std` (`RUSTC_BOOTSTRAP=1`). The next step is rustc built from source with the `kosix` target built into `rustc_target`. That port will then replace rustc and cargo in the image (the `rust` port, today the official musl binaries).

### Test

The whole `userspace/std` workspace (`hello-std`, `egui-demo`, `cube-app-meneger`, `egui`/`eframe` with `rt` in `hosted` mode) builds on this target. `cube-app-meneger` run in QEMU reads `sys:/hostname` and its arguments.

## rustc and cargo inside the system

The `rust` port puts the official musl binaries of rustc and cargo into the image together with `~/.cargo/config.toml`, so `cargo build` and `cargo run` work inside KosixOS. It is a base port: `just iso` builds it if it is missing. These are still Linux binaries, to be replaced by rustc built from source with the `kosix` target.

# RustPython (the `rustpython` port)

RustPython is a Python 3 interpreter written in Rust. Its sources are in `userspace/RustPython`. The port builds it for the own `x86_64-unknown-kosix` target with the `kosix` toolchain (the `rust-kosix` port), without pretending to be Linux. In the image it provides:

| File | What it is |
|---|---|
| `/usr/bin/rustpython` | the interpreter: a static ELF, about 26 MiB after `strip` |
| `/usr/bin/python3`, `/usr/bin/python` | links to `rustpython` |
| `/usr/lib/rustpython` | the Python standard library (`Lib/` without `test`, `idlelib`, `tkinter`, `turtledemo`), about 15 MiB |

## Building

```sh
just ports rustpython     # bash ports/build.sh rustpython
```

The recipe `ports/archiwe/rustpython/recipe.sh`:

1. Builds the `kosix` toolchain if needed.
2. Runs `cargo +kosix build --release --target x86_64-unknown-kosix -Zbuild-std=std,panic_abort`. Features: `malachite-bigint`, `threading`, `stdlib`, `stdio`, `importlib`, `host_env`, `doc`, `ucd_3_2_0`, without `ssl` and `mimalloc`.
3. `BUILDTIME_RUSTPYTHONPATH=/usr/lib/rustpython` bakes the standard library path into the program, so the interpreter needs no `RUSTPYTHONPATH`.
4. Copies the binary (after `x86_64-kosix-strip`) and `Lib/` into `build/root`.

The first build takes about 25 minutes on 4 cores, later ones a few seconds (`build/rustpython-target`).

## Changes for KosixOS

| Place | Change |
|---|---|
| `Cargo.toml` (`[patch.crates-io]`, `[patch."…pymath.git"]`) | crates rewritten by the `rust-kosix` port (`libc`, `rustix`, `getrandom` ×3, `cap-primitives`, `nix` ×2, `socket2`, `termios`, `libloading` ×2, `mac_address`, `errno`, `pymath`) |
| `crates/vm/src/stdlib/sys.rs` | `sys.platform == "kosix"` |
| `crates/host_env/src/posix.rs` | closing descriptors on `fork`+`exec` with a loop over numbers, because KosixOS has no `/proc/self/fd` directory |
| `crates/host_env/src/socket.rs` | `SOMAXCONN` from the C library (as on Linux), no fallback definition |

Python modules that check `sys.platform == "linux"` take the generic POSIX path on KosixOS.

## Test

`python3 -c 'print(2**100)'` and a test script in QEMU (image `build/xore-test.img`). Output in the KosixOS terminal:

```text
1267650600228229401496703205376
py 3.15.0.alpha kosix posix
math 1.4142135623730951 328350
json {"a": [1, 2.5, null], "ok": true}
re ['1', '22', '333']
os /root True True
file zapis
thread [42]
random True time True
subprocess 0 4 platform kosix
```

Checked: arbitrary-size integers, `math`, `json`, `re`, `os.getcwd`/`listdir`/`getpid`, writing and reading a file, `threading`, `random` (through `getrandom()`), `time` and `subprocess.run(["nproc"])` with captured output.

## Limitations

- No `ssl`/`hashlib` from OpenSSL: KosixOS has no TLS yet.
- The first `import` of a module compiles the `.py` file, so startup with many imports is slower than in CPython.
- `ctypes` loads libraries with `dlopen` from the musl dynamic linker. The interpreter is static, so `ctypes.CDLL` does not work.

# Port status

| Port | Status | Notes |
|---|---|---|
| `musl`, `binutils`, `gcc`, `toolchain` | works | the `x86_64-kosix` target: C and C++ with libstdc++, the base of every port |
| `ncurses`, `vim` | works | |
| `nvim` (+ `libuv`, `lua51`, `lpeg`, `luv`, `msgpack`, `unibilium`, `libvterm`, `treesitter`) | works | libuv with a posix-poll backend patch |
| `tinycc` | works | `cc` in the system, compiles programs using `libkosix` |
| `libkosix`, `sys` | works | the C and C++ system libraries, `test-*` tests, the `krypta` game, `sysgallery` |
| `rust` | works | rustc and cargo in the system |
| `rust-kosix` | works | the `kosix` rustup toolchain: std and crates with `target_os = "kosix"` |
| `rustpython` | works | Python 3 (`python3`) on KosixOS's own target |
| `llvm` | works | LLVM 23, clang, lld for KosixOS; `clang` compiles and links programs inside the system |
| `xore` | works | the xore compiler running inside KosixOS (`xore build`, `xore run`) |
| `java` | works | OpenJDK 27 built from source for KosixOS: `java`, `javac`, `jshell` (`--execution local`), `jar`, `javap`; see [OpenJDK](#openjdk-the-java-port) |
| `minecraft` | works | `ports/archiwe/minecraft`: SDL3 with the `kosix` backend, OpenAL, a glibc shim |
| `ffmpeg`, `vlc-kosix` | in progress | VLC modules: video through `kx_window`, audio to `audio:pcm` |
| `servo` | in progress | `ports/archiwe/servo/build.sh`, built in the Alpine environment; needs TLS, GL rendering, a full libstdc++ |
| `wine` | experimental | `ports/archiwe/wine/build.sh`: Wine from Alpine packages and its own loader |

# Limitations to know about

| Missing | Effect on a port | Workaround |
|---|---|---|
| asynchronous signals (`kill`/`tkill` between threads) | programs that interrupt threads with signals do not work | flags and futexes instead of signals |
| copy-on-write on `fork` | `fork` of a large process copies all its memory | `posix_spawn` instead of `fork`+`exec` |
| demand-paged file mapping (page cache) | `mmap` of a file reads it at once | read with `read` |
| `listen`/`accept`, IPv6, TLS | no network servers or HTTPS | TCP/UDP clients work |
| `timer_create`, `setpgid` | | disable in `configure` (`ac_cv_*`) |

The list changes quickly: the current state of the system foundations is in `TODO.md`. Test every new function of the musl layer with a test program in `userspace/c/tests` (like `threads`, `pipes`, `fork`, `signals`, `net`).

# Port licenses

A port keeps the license of the original. Patches and overlays in `ports/` are part of KosixOS. Do not put files into the repository whose license does not allow redistribution (e.g. Minecraft game files: the launcher (`minecraft.jar pobierz`) downloads them only into your own image).
