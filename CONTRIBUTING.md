# Contributing to KosixOS

Help is welcome, especially with the scheduler, memory management and other parts of the system.

## Rules

- Code written with AI tools is allowed, but a human must check it line by line before it is submitted. The person who opens the pull request is responsible for every line in it, as if they had written it themselves, and must be able to explain it.
- Changes go in through pull requests.
- Every pull request is reviewed. Please wait for it to be accepted before it is merged.
- Before a bigger change, open an issue so that two people don't work on the same thing.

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
