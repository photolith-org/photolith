# Photolith

Native, offline image editor. PSD is the document format. Application ID `org.photolith.editor`. License GPL-3.0-or-later.

## Start of a session

1. If `git config core.hooksPath` is not `.githooks`, this checkout is not set up yet: run `cargo xtask setup` first.
2. If `.agents/local/AGENTS.md` exists, read it before anything else (see "Local notes").
3. See where the project stands: `git status`, the branch and its last commits, the latest CI runs, open issues and pull requests, and the changelog's Unreleased section.
4. Before a task, look in `.agents/skills/` for a skill that fits; each `SKILL.md` says when to use it.

## Local notes

Each contributor may keep personal agent notes in `.agents/local/`: memory, task tracking, rules of their own. Git ignores the folder. Those notes add to this file and never relax it. When `.agents/local/setup.sh` exists, `cargo xtask setup` runs it, and so does every new worktree: it writes that contributor's agent settings into the checkout. In a linked worktree the notes are in the main checkout: the parent of `git rev-parse --path-format=absolute --git-common-dir`.

## Product ground rules

- **Industry-standard workflow.** Tools, panels, shortcuts and behavior follow what professional image editors have made standard, so existing habits carry over. The implementation is our own.
- **Two interface designs, chosen by window size, not by platform.** The desktop design: tools on the left, options bar on top, layers and other panels on the right, status bar at the bottom. The mobile design comes later and is designed separately. Within one design, what is where is identical on every platform; it is defined once in the core as data and no UI rearranges it. A large window on a phone-class system gets the desktop design.
- **The platform changes the materials, not the layout.** Each platform's own toolkit supplies the controls, typography and spacing conventions, so the app looks and feels native. On every platform the app starts dark, surfaces stay neutral gray, and the accent is the system's unless the user picks one. Each UI uses the newest design language its platform offers in a stable release: current libadwaita on Linux, current WinUI on Windows, Material 3 Expressive on Android. Do not build a custom control where a stock one exists.
- **One icon set everywhere.** Every icon we choose (tools, commands, panel actions) comes from the project's single icon set on all platforms. Icons a stock control draws for itself stay the platform's.
- **Appearance is data.** UI code never hard-codes a color, font or metric beyond the toolkit's defaults; anything we draw ourselves reads named design tokens. A theme is one token set, applied the same way on every platform. Themes never change placement.
- **Preferences are the user's.** Stored as readable, versioned files; exportable, importable and resettable; machine-specific state kept separate.
- **Never lose data.** Anything in a file that is not understood is preserved and written back.
- **Every user action is a command**: plain data with a stable ID. Undo labels, menus, shortcuts, macros, tests and later automation all use the same commands.
- **Fully local.** No account, no network, no telemetry.
- **Accessibility and translation are part of every UI change**: accessible name on every control, reachable by keyboard, all text from message IDs, layouts that survive longer text and right-to-left.

## Architecture

- One Rust core does all the work: pixels, file format, document, history, tools, commands, view state.
- Thin native UIs: Rust with GTK4 and libadwaita (Linux), C# with WinUI 3 (Windows), Kotlin with Jetpack Compose (Android).
- A UI holds no document state and makes no decisions. It sends commands and renders the view state the core publishes. Logic found in a UI is a defect.
- The core produces the canvas as display-ready tiles plus overlay shapes and ruler ticks; the UI only places and strokes them. All viewport math, scaling and color conversion happen in the core.
- Nothing slow runs on a UI thread or inside a command handler. A handler changes state and starts a job; the work runs on the worker pool from an immutable snapshot, reports its state, and can be cancelled. Cost follows what is on screen, not the size of the document.
- Dependencies point one way. Lower crates never import higher ones. UIs import the facade crate only.
- Everything crossing the facade is plain serializable data. No callbacks carrying logic, no shared mutable objects.
- The core never calls a UI toolkit, never assumes a main thread, and takes byte streams, not file paths. It must keep compiling for every target the project checks, including ones with no UI yet.

## Working in this repository

| Command | Does |
|---|---|
| `cargo xtask setup` | Checks the machine, installs the pinned cargo tools and turns on the git hooks. Run it once after cloning |
| `cargo xtask check` | The project check: everything CI runs, in order, stopping at the first failure |
| `cargo xtask check --fast` | The check without the full build, the license audit and the portability check, for the inner loop |
| `cargo xtask test` | The tests alone |

`cargo xtask help` lists the other commands. The names step of the check reads a list that is not public; where it is not available, add `--without-names`.

- The toolchain is pinned in the repository: `rustup` reads the Rust version and targets from `rust-toolchain.toml`, and the lockfile fixes every dependency. CI runs the same check in a pinned image and is the reference; a check that passes locally and fails there is a local problem.
- Ask the maintainer before adding a dependency. Say what it is for, its license, whether it is pure Rust, and how well it is maintained. Prefer pure Rust; no git dependencies; the minimum Rust version never exceeds the one in the Flatpak SDK.
- Some features are registered as unavailable placeholders and marked gated. Do not implement a gated feature; ask the maintainer.
- Do not edit generated files, license texts, or the lockfile by hand.

Before calling a change finished:

1. The project check passes: `cargo xtask check`.
2. New behavior has a test: a golden image where pixels are produced, a fuzz target where input is parsed, a scenario where a command is added.
3. For a UI change, take a screenshot and look at it.
4. No user-visible literal text, no hard-coded appearance values, nothing left for later without an issue.
5. Say what was verified and what was not.

## Git hooks

`cargo xtask setup` turns on the hooks in `.githooks/`. They run for everyone who commits or pushes, by hand or through an agent, in every worktree:

- before a commit: formatting, and the names check on what is staged;
- on the message: a subject under 70 characters, a blank line after it, no trailer but a sign-off, the names check;
- before a push: `cargo xtask check --fast`;
- when a new worktree is made: the contributor's local setup, if any (see "Local notes").

Fix what they report rather than getting round them. What may reach the server's branches is decided by the repository's rules on the server.

## Agent tools

- The project's MCP servers are declared for each agent in its own project settings: `.mcp.json`, `.agents/mcp_config.json`, and the settings folder of the agent that reads neither. A server added for one is added for all. Today there is one: Context7, current library documentation. For the version this project pins, `cargo doc` stays the authority. No key is committed; if you need higher limits, add your own key in your local settings.
- The Rust language server comes with the toolchain; an agent that can use one has it turned on in its project settings.
- Personal tools stay in your own local settings.

## Contributing changes

- Follow [GitHub flow](https://docs.github.com/en/get-started/using-github/github-flow): an issue describes the work; one short-lived branch per issue; a pull request that is small, single-purpose, linked to its issue, and says what changed, why and how it was tested; checks green before merging. The default branch is never force-pushed. Update the changelog when users will notice the change.
- Commit messages: imperative subject under 70 characters; a short body saying why when it is not obvious; plain wording; no trailers other than a sign-off (the commit hook checks the form).

## Hard rules

- **Names.** Do not name other commercial products, their vendors or their trademarks anywhere in the repository: code, comments, docs, UI text, commit messages, issues, pull requests. Describe the feature, or say "the format specification". The only exception is a machine identifier that a file format or platform requires verbatim, in code only, with the maintainer's approval. Open-source projects whose work is used are named and credited as their licenses require.
- **Licensing.** Never copy code or assets whose license is unknown or incompatible with GPL-3.0-or-later. Implement from published specifications and our own observation of files. Record the license and origin of every asset and dependency.
- **No network.** The app contains no network code and requests no network permission, on any platform.

## Reference standards

Follow these for anything this file does not decide. Where this file and a reference disagree, this file wins. Where existing code and a reference disagree, follow the reference and fix the code.

| Area | Follow | Checked by |
|---|---|---|
| Rust | [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/); the [Rust Style Guide](https://doc.rust-lang.org/style-guide/) with default `rustfmt` | `rustfmt`, Clippy with the workspace lints |
| GTK UI | [GNOME Human Interface Guidelines](https://developer.gnome.org/hig/); patterns from the [gtk-rs book](https://gtk-rs.org/gtk4-rs/stable/latest/book/) (composite templates, subclassing only when needed); GNOME core apps written in Rust, such as Loupe, as the model for structure | Review |
| C# and WinUI | [.NET C# coding conventions](https://learn.microsoft.com/dotnet/csharp/fundamentals/coding-style/coding-conventions); [Windows app design guidance](https://learn.microsoft.com/windows/apps/design/); compiled bindings and source generators only, so the app stays compatible with ahead-of-time compilation | `dotnet format`, analyzers as errors |
| Kotlin and Compose | [Kotlin coding conventions](https://kotlinlang.org/docs/coding-conventions.html); the [Android Kotlin style guide](https://developer.android.com/kotlin/style-guide); Compose API guidelines (state hoisting, `modifier` first optional parameter, no side effects in composition); [Material 3 Expressive](https://m3.material.io/); the [adaptive app guidance](https://developer.android.com/develop/adaptive-apps) for window sizes and desktop use | ktlint, detekt |
| Shell scripts | [Google Shell Style Guide](https://google.github.io/styleguide/shellguide.html) | `shellcheck` clean |
| Translations | [Fluent](https://projectfluent.org/) syntax and its guidance for developers: one message per meaning, named placeholders, selectors for plurals | Catalog check |
| Accessibility | [WCAG 2.2](https://www.w3.org/TR/WCAG22/) level AA for everything except the canvas image itself | Review |
| Versions and changes | [Semantic Versioning](https://semver.org/); [Keep a Changelog](https://keepachangelog.com/) | Review |
| License notices | [REUSE](https://reuse.software/): an SPDX header on every source file | `reuse lint` |

## Writing code

Reuse before writing:

- Search the workspace before adding a function, type or constant. Say what you searched for when you add a new helper.
- Each concept has one home. Blend modes, tools, operations, formats, commands and preferences each live in one table or registry; adding one means adding one entry.
- Simplify and unify to increase reuse, until unifying itself becomes complex. Extract shared code after the third real use, when the meaning is shared and not only the shape. Stop when the shared version needs a mode flag or callers must know its internals.
- Change only what the task needs. No drive-by reformatting or renaming.

Facts, not guesses:

- Confirm a symbol exists in the pinned version of a dependency before using it.
- Every file-format field read or written cites the specification section, or is marked as observed with the test file that shows it. Never interpret unknown data by analogy.
- Constants carry a source. Performance claims come from a benchmark run in this repository.
- When unsure, write the test first or ask.

Function design:

- A function takes what it uses. No context or manager object that carries the whole application.
- Supply dependencies at construction, not through every call.
- More than about five parameters means a missing type. No boolean parameters that select behavior; use an enum or two functions. No parameters kept for later.

Comments and prose:

- A comment is a note from the code's author to the next maintainer: the reason, or a fact the code cannot show (a unit, a source, a limit). Never the action, never history: nothing about what changed, what was asked for, or what the old version did. Git keeps the history.
- No conversation in code, comments or docs: they address no one and answer no one. No "we", "you", "let's", "note that", "here we"; no questions and answers; no hedging ("probably", "seems", "hopefully"); no thanks or apologies. No "as requested", "per the user", "(updated)", "(new)", "now does", "improved", here or in commit messages. For example `// freed outside the lock, so readers never wait on it`, not `// Now we drop the old state after unlocking, as discussed.`
- One line by default, a fragment is fine; a second line only when the reason needs it. No filler words ("robust", "seamless", "comprehensive", "leverage", "simply"), no abbreviations the reader must decode, and no sentence that restates what the code plainly does. Spelling follows the locale in `typos.toml`.
- Item documentation uses `///`, private items included; `//` is for notes inside a body. Public items get one or two sentences stating the contract: units, coordinate space, alpha convention, errors.
- Plain ASCII in comments (no emoji or special symbols); no banners, no commented-out code, no `TODO` without an issue reference.
- Do not create README, summary or notes files that were not asked for.

Do not write:

- Wrappers that only forward; interfaces with one implementation; a catch-all "utils" module.
- Checks for conditions the types already rule out; error handling that hides a failure and continues; fallbacks nobody specified.
- Stubs that return success; placeholder bodies in finished work; shims for code that never shipped.
- Several words for one action (`get`, `fetch`, `load`); stacked noun names.
- Tests that restate the implementation or cannot fail. A changed expected value or golden image needs a stated reason.

## Domain invariants

- Straight-alpha and premultiplied colors are different types. So are encoded and linear values, and document, layer and view coordinates. Conversions are explicit calls.
- A pixel buffer always travels with its format: channels, depth, color profile.
- No code assumes 8 bits per channel, three color channels, the sRGB color space, or a 64-bit address space.
- Kernels do not allocate per pixel or per brush dab and do not branch on depth in the inner loop.
- Every operation that reads neighboring pixels declares how far.
- Parsers never trust a length, count or offset from a file: checked arithmetic, upper bounds, no panics. Every parser has a fuzz target.
- All user-visible text is a message ID with named arguments. No literals, no concatenation.
- Anything that can take longer than about 100 ms is a cancellable job with progress.
- `unsafe` only in crates designated for it, each block with a `SAFETY:` comment.
