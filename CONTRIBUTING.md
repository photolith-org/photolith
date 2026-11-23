# Contributing to Photolith

Photolith is in early development. This file says how to set up a machine, how to check a change, and what a contribution has to respect. The coding standards themselves are in [AGENTS.md](AGENTS.md); they apply to everyone, with or without a coding agent.

## Security problems

Report a security problem in private, as [SECURITY.md](SECURITY.md) describes, never in a public issue.

## Set up a machine

1. Install [rustup](https://rustup.rs/). It reads `rust-toolchain.toml` and installs the pinned Rust version, its components and the extra targets by itself. If rustup comes from Homebrew, add `$(brew --prefix rustup)/bin` to your `PATH`; Homebrew does not do that for you.
2. On Linux, install a C compiler and the GTK 4 and libadwaita development files:

   | Distribution | Command |
   |---|---|
   | Fedora | `sudo dnf install gcc gtk4-devel libadwaita-devel` |
   | Debian, Ubuntu | `sudo apt install gcc libgtk-4-dev libadwaita-1-dev` |
   | Arch | `sudo pacman -S gcc gtk4 libadwaita` |

   Release builds use the GNOME 51 Flatpak runtime, which has GTK 4.24 and libadwaita 1.10.
3. Install [REUSE](https://reuse.software/) at the version `cargo xtask setup` names, for example with `pipx`.
4. Run `cargo xtask setup`. It checks the toolchain, the targets, the system libraries and the tools, installs the cargo-based tools at their pinned versions, and prints the exact command for anything it cannot install itself. It also turns on the git hooks in `.githooks/`, which check every commit and push, and runs your own `.agents/local/setup.sh` when you keep one (`AGENTS.md`, "Local notes").

## Check a change

```
cargo xtask check
```

This runs everything CI runs, in order, and stops at the first failure: format, banned names, spelling, license headers, dependency directions, lint, build, tests, license audit, and a compile check of the core for Windows, Android and the web. `cargo xtask check --fast` leaves out the three slowest steps and is meant for the inner loop. `cargo xtask help` lists the other commands.

Two things to know:

- **The names step needs a list that is not public.** Without it, run `cargo xtask check --without-names`. CI does the same for pull requests from forks and runs the step when the change is merged.
- **CI is the reference.** It runs the check in the image defined in `tools/ci/Containerfile`. A check that passes on your machine and fails there is a problem with your machine. You can build and use that image locally (`podman build -f tools/ci/Containerfile -t photolith-ci .`), but you do not have to.

## Workflow

The project follows [GitHub flow](https://docs.github.com/en/get-started/using-github/github-flow):

1. An issue describes the work.
2. One short-lived branch per issue.
3. A pull request that is small, has one purpose, links its issue, and says what changed, why, and how it was tested. Screenshots for interface changes.
4. Checks green before merging.
5. A line in [CHANGELOG.md](CHANGELOG.md) under "Unreleased" when users will notice the change.

Ask in the issue before adding a dependency. Say what it is for, its license, whether it is pure Rust, and how well it is maintained.

Some features are registered as unavailable placeholders and marked gated. Do not implement a gated feature; ask the maintainer.

## Sign-off

Sign off every commit with `git commit -s`. The line it adds certifies the [Developer Certificate of Origin](https://developercertificate.org/): that you wrote the change, or otherwise have the right to submit it under the project's license. You keep the copyright to your contribution; it is licensed GPL-3.0-or-later like the rest of the project.

## Clean implementation

Photolith is an independent implementation, and it has to stay one.

- Implement from published specifications, published papers, and your own observation of files and behavior.
- Code from a project whose license is compatible with GPL-3.0-or-later may be reused, with its notice kept and its origin recorded. Anything else may be read at most, never copied.
- Never use leaked, decompiled or proprietary source code, development kits under restrictive terms, or assets taken out of another product: icons, brushes, patterns, fonts, presets.
- Record the license and origin of every asset and dependency you add.
- Do not name other commercial products, their vendors or their trademarks anywhere: code, comments, documentation, interface text, commit messages, issues, pull requests. Describe the feature, or say "the format specification". Open-source projects whose work is used are named and credited as their licenses require.

Every file states its license. Source files start with an SPDX header:

```
// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later
```

Files that cannot carry a comment are listed in `REUSE.toml`. `reuse lint`, which the check runs, fails when a file has neither.

## Test files

Real documents are the best evidence of what the format contains, and the project needs them. A file can only be accepted when its origin and license are certain:

- Send only files you made yourself, from content you own, or files whose license explicitly permits redistribution.
- Say which program and version wrote the file, and under which license you provide it.
- Keep each file small and about one feature.
- Never send a file with private or confidential content.

Attach the file to a file-compatibility issue, or describe how to make it if you cannot share it.
