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
| `tinycc` | `ports/tinycc/patches/0001-kosix-target.patch`, `--targetos=Kosix` in the recipe | tcc itself defined `__linux__` in the programs it compiles. The patch adds a `Kosix` system to `configure` (no `-ldl`, interpreter `/lib/ld-musl-x86_64.so.1`), turns off `TARGETOS_Linux` in `tcc.h`, predefines `__kosix__` and `__unix__` in `tccpp.c`, adds `__kosix__` to the type conditions in `include/tccdefs.h` (64-bit `long`, `wchar_t`, `HUGE_VAL`), and makes `tcc -v` and the target triplet say `KosixOS`/`kosix` |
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

The recipe `ports/java/recipe.sh` (`bash ports/build.sh java`) runs these steps:

| Step | Function | What it does |
|---|---|---|
| 1 | `check_boot_jdk` | checks for JDK 27 on the host (`BOOT_JDK`, default `/usr/lib/jvm/java-27-openjdk`, e.g. `pacman -S jdk-openjdk`). OpenJDK N is compiled with JDK N−1 or N |
| 2 | `host_zip` | builds Info-ZIP 3.0 from source into `build/host-tools/bin/zip`, which `configure` requires |
| 3 | `unpack` + `overlay` | unpacks the sources, copies `ports/java/overlay` (new files) and applies `ports/java/patches/*.patch` (changes to upstream files) |
| 4 | `jdk_headers` | extracts only the headers of fontconfig 2.15.0 and CUPS 2.4.11. The JDK compiles against them but does not need the libraries (it `dlopen`s them when present) |
| 5 | `build_host_jdk` | builds a regular host (Linux) JDK from the same tree in `build/ports/work/jdk-host`. This is the *build JDK*: `jlink` only accepts modules from an identical version, and OpenJDK's `configure` cannot build the build JDK by itself when host and target systems differ (it computes `-DLINUX`/`-DKOSIX` for the target) |
| 6 | `build_jdk` | `configure --openjdk-target=x86_64-kosix --with-sysroot=build/sysroot --with-build-jdk=…`, then `make images` |
| 7 | `install_jdk` | copies the image to `/usr/lib/jvm/java-27` without `jmods`, `src.zip`, `man` and `demo` (181 MB) and removes the old `/usr/lib/jvm/java-25` |
| 8 | `install_launchers`, `build_app` | `launcher.c` as `java`, `javac`, `jar`, `jshell` (`--execution local`), `javap`, plus `snake`, `kalkulator`, `minecraft` (they run `/usr/share/java/<name>.jar`) |

The `configure` options shared by both JDKs are in the `JDK_OPTIONS` array: headless AWT only (`--enable-headless-only`), the `server` VM, graphics libraries bundled with the JDK (`--with-freetype=bundled` and friends), version `27.0.1.1+-kosix` with vendor `KosixOS`. The target additionally has JFR, DTrace and Shenandoah disabled. A full build takes about an hour on 4 cores, half of it for the build JDK.

The binaries are dynamic: interpreter `/lib/ld-musl-x86_64.so.1`, the only dependency is `libc.so`. libstdc++ is linked statically into `libjvm.so`. Programs in `bin/` have `RPATH $ORIGIN:$ORIGIN/../lib`.

## Patches

The patches are produced from a working git repository (`git diff` against the pristine sources). New files live in `ports/java/overlay` under the same paths as in the JDK sources.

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
cp -a ../../../../ports/java/overlay/. . && for p in ../../../../ports/java/patches/*.patch; do patch -p1 < "$p"; done
# … changes, build in build/ports/work/jdk-build …
git diff -- make > ../../../../ports/java/patches/0001-kosix-build-system.patch   # and likewise 0002–0004
```

New files (`git ls-files --others`) are copied to `ports/java/overlay` keeping their paths. Files derived from OpenJDK keep the GPLv2 with Classpath exception header and Oracle's copyright; files written from scratch carry "Copyright (c) 2026, KosixOS contributors" under the same licence.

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
| `musl`, `binutils`, `gcc`, `toolchain` | works | the `x86_64-kosix` target: C and C++ with libstdc++, the base of every port |
| `ncurses`, `vim` | works | |
| `nvim` (+ `libuv`, `lua51`, `lpeg`, `luv`, `msgpack`, `unibilium`, `libvterm`, `treesitter`) | works | libuv with a posix-poll backend patch |
| `tinycc` | works | `cc` in the system, compiles programs using `libkosix` |
| `libkosix`, `sys` | works | the C and C++ system libraries, `test-*` tests, the `krypta` game, `sysgallery` |
| `rust` | works | rustc and cargo in the system |
| `java` | works | OpenJDK 27 built from source for KosixOS: `java`, `javac`, `jshell` (`--execution local`), `jar`, `javap`; see [OpenJDK](#openjdk-the-java-port) |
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
| `timer_create`, `setpgid` | | disable in `configure` (`ac_cv_*`) |

The list changes quickly: the current state of the system foundations is in `TODO.md`. Test every new function of the musl layer with a test program in `userspace/c/tests` (like `threads`, `pipes`, `fork`, `signals`, `net`).

# Port licenses

A port keeps the license of the original. Patches and overlays in `ports/` are part of KosixOS. Do not put files into the repository whose license does not allow redistribution (e.g. Minecraft game files: `just minecraft-gra` downloads them only into your own image).
