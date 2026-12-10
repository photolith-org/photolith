# Contributing to Photolith

Photolith is in early development. This file says how to set up a machine, check a change and propose one. The rules every change follows are in [AGENTS.md](AGENTS.md); the design is in [docs/](docs/).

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
4. Run `cargo xtask setup`. It checks the toolchain, the targets, the system libraries and the tools, installs the cargo-based tools at their pinned versions, and prints the exact command for anything it cannot install itself. It also turns on the git hooks in `.githooks/`, which check every commit and push.

## Check a change

```
cargo xtask check
```

This runs everything CI runs, in order, and stops at the first failure: format, banned names, spelling, license headers, dependency directions, lint, build, tests, license audit, and a compile check of the core for Windows, Android and the web. `cargo xtask check --fast` leaves out the three slowest steps and is meant for the inner loop. `cargo xtask help` lists the other commands.

Two things to know:

- **The names step needs a list that is not public.** Without it, run `cargo xtask check --without-names`. On GitHub, the Text workflow runs the names check on every pull request's title and changes, and on what the project's own people write in issues and comments; its reports never repeat a name.
- **CI is the reference.** It runs the check in the image defined in `tools/ci/Containerfile`. A check that passes on your machine and fails there is a problem with your machine. You can build and use that image locally (`podman build -f tools/ci/Containerfile -t photolith-ci .`), but you do not have to.

## Working with a coding agent

Agents read [AGENTS.md](AGENTS.md) on their own; its "Coding agents" section covers them. Once per clone:

- **Approve the documentation server** when the agent first asks. The project declares Context7, for current library and toolkit documentation, in `.mcp.json` and `.codex/config.toml`. An agent that takes MCP servers only from its own global settings needs it added there, for example with `agy mcp add context7 https://mcp.context7.com/mcp`. To use your own account's limits, sign in from the agent; most have a `/mcp` command for it.
- **Point the agent's memory** at `.agents/local/memory/`, if it keeps memory and lets you choose where. In `.claude/settings.local.json` that is `autoMemoryDirectory`, with an absolute path.
- **Install the language server plugin** if the agent reports it enabled but not installed. For `.claude/settings.json` that is `claude plugin install rust-analyzer-lsp@claude-plugins-official --scope project`.

On Windows, `.claude/skills` is a link to `.agents/skills/` only with Developer Mode on and a clone made with `git clone -c core.symlinks=true`. In another clone it is a small text file: delete it, run `git config core.symlinks true`, then `git checkout -- .claude/skills`.

Keep personal instructions in `.agents/local/AGENTS.md`: a `CLAUDE.md` or `CLAUDE.local.md` in the checkout makes the agent that reads it skip `AGENTS.md`. The agent asks before every commit, push, issue and pull request: the project's settings make those commands prompt.

## Propose a change

Issues are planned tasks and reports. The [milestones](https://github.com/photolith-org/photolith/milestones) hold the current plan, a phase each, with its goal and exit criteria. Reports from users come in through the Bug, File compatibility and Feature forms; they carry the `triage` label until someone has looked at them. Labels name the areas (`core`, `format`, `tools`, `ui-linux`, ...). The core and each native interface have a team that reviews changes to their folders, as `.github/CODEOWNERS` lists; a team does not own its area's issues.

1. **Pick an issue** with no open blocker and nobody assigned, in a milestone or not, and assign yourself. For new work, open an issue first with the Task or Decision form; a small fix, such as a typo, can go straight to a pull request.
2. **Branch** from `main`, one branch per issue: in this repository if you have write access, in your fork if not.
3. **Open a pull request** with the template. Its title becomes the commit message on `main`: an imperative sentence of at most 60 characters, such as "Open files dropped on the window"; a check enforces it. For a visual change, attach screenshots before and after it, and a video where the change shows in motion.
4. **Merge** happens by squash once the checks pass and every changed file has an approval from one of its owners in `.github/CODEOWNERS` other than the author.
5. **Note it** under "Unreleased" in [CHANGELOG.md](CHANGELOG.md) when users will notice the change.

Ask in the issue before adding a dependency. Features with the `gated` label are not to be implemented; ask the maintainer.

## Licenses of files

You keep the copyright to your contribution; it is licensed GPL-3.0-or-later like the rest of the project. Photolith is an independent implementation; [AGENTS.md](AGENTS.md), "Licensing and names", says what may be used and what may be named. Every file states its license. Source files start with an SPDX header:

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
