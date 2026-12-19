# Contributing to KosixOS

Help is welcome, especially with the scheduler, memory management and other parts of the system.

## Rules

- Code written with AI tools is allowed, but a human must check it line by line before it is submitted. The person who opens the pull request is responsible for every line in it, as if they had written it themselves, and must be able to explain it.
- Changes go in through pull requests.
- Every pull request is reviewed. Please wait for it to be accepted before it is merged.
- Before a bigger change, open an issue so that two people don't work on the same thing.

## Documentation of every addition

Every new element, whether a driver, daemon, library, application, port, system call or scheme, comes with a detailed description in the same pull request. It must say:

- what the element does and why it is needed;
- how it works: its structure, the data flow, the protocols or hardware registers it uses, and the order in which things happen;
- how it connects to the rest of the system: which schemes, endpoints, system calls, capabilities and configuration files it uses or provides;
- what it does not support yet, its known limitations and what happens when it fails;
- how it was tested: in QEMU, on which real hardware, and with which commands.

The description goes into the manual (`docs/manual/`, in Polish and English) or into the crate documentation (`//!`), not only into the pull request text. A pull request that adds something without such a description is not merged, even if the code works.

## Ports are built from source

A port means software built from its source code for KosixOS, against the KosixOS libc, system calls and libraries. KosixOS is not a Linux compatibility layer, and it should not pretend to be Linux.

- Do not ship prebuilt binaries made for Linux distributions (Alpine, glibc builds, vendor tarballs) as a port, even if they happen to run thanks to musl compatibility.
- Patch the source where KosixOS differs from Linux, and keep those patches in `ports/<name>/` with a description of each one.
- A port whose source has not been built yet can stay temporarily as a prebuilt binary only if its recipe and its documentation clearly mark it as a temporary stand-in, and an issue tracks the real port.

The reason is that a downloaded Linux binary only shows that KosixOS can imitate Linux well enough. It says nothing about whether the program works on KosixOS's own interfaces. It also hides missing system features behind Linux-specific behavior that may break at any time, and it cannot be fixed or adapted here. The Java runtime is the example: it was meant to be OpenJDK built from source for KosixOS, not the Temurin binary for Alpine Linux.

## Code review

Code review is the most important step before a merge. A reviewer reads the whole diff, not only the description, and does not approve code that nobody can explain.

For changes to graphics, the compositor, animations or the desktop, the reviewer also runs the change and looks for:

- flickering, for example a frame drawn with half of its content or an empty frame between two others;
- glitches: tearing, leftover pixels after a window moves, wrong clipping, artifacts at rounded corners;
- animations that jump, stutter or end in a different place than they should.

Such problems are bugs and are fixed before the merge.

## Empty headers

Some headers are intentionally empty or partial. They are prepared first to plan the work and are filled in later. If you want to work on one, say so in an issue first.

## Building and running

See [run.md](run.md).

## How to open a pull request

1. Click **Fork** on <https://github.com/CTRL-F-0rg3/KosixOS> to get your own copy.
2. Clone your fork and create a branch:

   ```bash
   git clone https://github.com/YOUR_USERNAME/KosixOS
   cd KosixOS
   git switch -c my-change
   ```

3. Make your changes, then commit and push them:

   ```bash
   git status
   git add path/to/changed/file
   git commit -m "sched: short description of the change"
   git push -u origin my-change
   ```

4. On GitHub, click **Compare & pull request**.
5. Check that the base is `CTRL-F-0rg3/KosixOS`, branch `main`, and the source is your fork and branch.
6. Describe what you changed, why, and how you tested it. Then click **Create pull request**.
7. If changes are requested, commit them on the same branch and run `git push`. The pull request updates automatically.

## License

KosixOS is licensed under GPLv3, with a userspace exception described in the [README](README.md). Userspace components are under MIT, Apache 2.0 or GPLv3; see [userspace/LICENSE.md](userspace/LICENSE.md) for which license applies to which component. New code is contributed under the license of the component it goes into.
