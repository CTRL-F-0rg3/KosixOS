# Contributing to KosixOS

Help is welcome, especially with the scheduler, memory management and other parts of the system.

## Rules

- No AI-generated code.
- Changes go in through pull requests.
- Every pull request is reviewed. Please wait for it to be accepted before it is merged.
- Before a bigger change, open an issue so that two people don't work on the same thing.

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

KosixOS is licensed under GPLv3, with a userspace exception described in the [README](README.md).
