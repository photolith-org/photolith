# Photolith

A native, offline image editor with PSD as its document format. Application id `org.photolith.editor`; license GPL-3.0-or-later.

This file holds the project's rules and engineering standards; they apply to every change, whoever or whatever writes it. [CONTRIBUTING.md](CONTRIBUTING.md) covers setting up a machine and proposing a change; [docs/](docs/) explains the design.

## Before starting

1. If `.agents/local/AGENTS.md` exists, read it first: a contributor's own notes, which add to this file and never relax it.
2. Run `cargo xtask setup` once per clone: it installs the pinned tools and turns on the git hooks. A clone whose `git config core.hooksPath` is not `.githooks` is not set up.
3. Find the work: the current milestone's issues, open reports, open pull requests. Any open issue with a clear scope, no open blocker or open decision, and nobody assigned can be taken, in a milestone or not; assign yourself first. An issue is a starting point written before the work, not a finding: reproduce a report before fixing it, check the issue's code, likely files and approach against the current code, and note in the issue what turns out wrong.
4. Read what the change touches: `docs/architecture.md` for the design (section 1 maps the crates and folders), `docs/behavior.md` for anything a user sees, `docs/format.md` for the file format, `docs/decisions/` for what is settled.
5. Follow the task's guide in `.agents/skills/` where one exists: adding a command or text the user sees, changing the GTK interface, recording a decision, reviewing a pull request or a phase.

## Licensing and names

- **Clean implementation.** Implement from published specifications and observed files and behavior; never from leaked, decompiled or proprietary code, development kits under restrictive terms, or another product's assets. Code under a license compatible with GPL-3.0-or-later may be reused with its notice kept; record the license and origin of every asset and dependency.
- **Names.** Never name other commercial products, their vendors or their trademarks, in code, comments, docs, interface text, commit messages, issues or pull requests, nor point at one indirectly ("the reference editor", "<name>-style", "as in <name>"). Describe the feature, or say "the format specification". A user's report may name products; replies, titles and summaries describe the behavior instead. The one exception: a machine identifier a format or platform requires verbatim, in code only, approved by the maintainer. Open-source projects whose work is used are credited as their licenses require.
- **Dependencies.** Ask the maintainer in the issue before adding one: its purpose, license, maintenance, and whether it is pure Rust. Prefer pure Rust; no git dependencies; licenses from the allow-list in `deny.toml` ([0022](docs/decisions/0022-dependency-licenses.md)); the minimum Rust version never above the Flatpak SDK's.
- **Gated features** are registered as unavailable placeholders (`Gate::Gated` in `core/app/src/toolbox.rs`), with the `gated` label on their issues. Do not implement one, not even in part; the maintainer decides each. Why a feature is gated is never written anywhere.

## Product principles

- **Industry-standard workflow.** Tools, panels, shortcuts and behavior follow what the leading professional image editors have made standard, so habits carry over. Before choosing a default, look up their documented defaults and preferences: they come before the conventions of open-source editors and of the platform, and a departure says why. The implementation is the project's own.
- **Two designs, chosen by window size.** Desktop: a dock of tools and panels around the document; mobile comes later. How the dock is arranged is the user's, and the same on every platform. Where everything else stands is each platform's own.
- **Native materials.** Each platform's toolkit supplies controls, typography, spacing, lines, shadows and corners, in the newest design language of its stable releases: libadwaita, WinUI, Material 3 Expressive. Use a stock control wherever one exists, follow the toolkit's own practices unprompted, and never imitate one toolkit on another.
- **Appearance is data.** Themes and accents are token sets, the same on every platform; interface code hard-codes no color, font or size. The app starts dark on neutral gray surfaces with the system's accent.
- **One icon set** on every platform, for every icon the project chooses. Icons a stock control draws stay the platform's.
- **Every user action is a command:** plain data with a stable id, shared by menus, shortcuts, undo labels, tests and later automation.
- **Never lose data.** Anything in a file that is not understood is preserved and written back.
- **Preferences are the user's:** readable, versioned files that can be exported, imported and reset; machine state kept apart.
- **Fully local.** No account, no telemetry, no network code, and no network permission on any platform.
- **Accessible and translatable** in every interface change, from the start.

## Architecture

- One Rust core does all the work: pixels, the file format, the document, history, tools, commands and view state.
- Thin native interfaces: Rust with GTK 4 and libadwaita on Linux, C# with WinUI 3 on Windows, Kotlin with Jetpack Compose on Android. An interface holds no document state: it sends commands and shows what the core publishes, in its toolkit's own way.
- **The core holds the skeleton, each interface gives it form** ([0009](docs/decisions/0009-shared-layout-native-materials.md)). The core says what must be true for the user, and each interface decides how its platform makes it true. What people must find the same everywhere is the core's: what exists, what a command, a key or a gesture does, how the dock is arranged and moves. How a platform normally places a thing, shows it or behaves is the interface's, even where it is plain arithmetic.
- The core delivers the canvas as display-ready tiles, overlay shapes and ruler ticks; all viewport math, scaling and color conversion happen in the core.
- Everything that crosses the facade is plain serializable data: no callbacks that carry logic, no shared mutable objects.
- Nothing that can take longer than about 100 ms runs on an interface thread or in a command handler: the handler changes state and starts a job, which runs on the worker pool from an immutable snapshot, reports its progress and can be cancelled. Cost follows what is on screen, not the document's size.
- Dependencies point one way: a crate never imports one above it, and an interface imports only the facade (`cargo xtask layering`).
- The core never calls a toolkit, never assumes a main thread, takes byte streams instead of paths, and compiles for every target the check covers.

## Code

### Writing it

- **Reuse first.** Search the workspace before adding a function, type or constant; a pull request that adds a helper says what was searched for. Each concept has one home: blend modes, tools, operations, formats, commands and preferences each live in one table, and adding one means adding an entry.
- **Unify with judgment.** Extract shared code after the third real use, when the meaning is shared and not only the shape; stop when the shared version needs a mode flag or its callers must know its insides.
- **Stay in scope.** Change only what the task needs: no drive-by reformatting or renaming. A small error met along the way is fixed in a pull request of its own.
- **Fix consistently.** A fix applies everywhere the same pattern occurs, at the level that owns the concern.
- **Facts, not guesses.** Look an API up before using it, never from memory: `cargo doc` for the pinned version, the documentation server ("Coding agents") for current library and toolkit docs, the guidelines in `docs/standards.md` for platform behavior; where they disagree, the pinned version wins. Every file-format field cites its specification section, or is marked as observed with the test file that shows it; never interpret unknown data by analogy. Constants carry their source. Performance claims come from a benchmark in this repository. When unsure, write the test first or ask.
- **Functions** take what they use: no context object that carries the whole application. Dependencies are supplied at construction. More than about five parameters means a missing type; a boolean that selects behavior is an enum or two functions; no parameter is kept for later.
- **Types carry meaning.** Units get types of their own, as does each distinction in "Domain invariants"; make invalid states unrepresentable instead of checking for them.

Do not write:

- wrappers that only forward, interfaces with one implementation, or a catch-all `utils` module;
- checks for what the types already rule out, error handling that hides a failure and continues, or fallbacks nobody specified;
- stubs that return success, placeholder bodies in finished work, or shims for code that never shipped;
- several words for one action (`get`, `fetch`, `load`), or stacked noun names;
- documents nobody needs: notes, summaries, extra READMEs.

### Rust

- Follow the Rust API Guidelines and default `rustfmt` (`docs/standards.md`). Clippy's `all` and `pedantic` groups are denied by the check ([0021](docs/decisions/0021-lints.md)).
- **Errors** are typed, one enum per crate or failure domain. Anything that can fail on input returns a `Result`. Outside tests there is no `unwrap`, `expect` or `todo!` (the lints deny them), and no `panic!` that input can reach. A failure is handled, returned, or shown to the user as a message with its arguments, never dropped.
- **Visibility** is the narrowest that works: `pub(crate)`, `pub(super)`.
- **Concurrency.** The actor owns all mutable state and workers read snapshots. No lock is held while calling a platform service or an interface callback, and nothing blocks an interface thread.
- **`unsafe`** only in crates designated for it, each block with a `SAFETY:` comment. None is designated yet.
- **Logging** goes through the `log` macros and never records image content or personal data.

### Interfaces

- Match the platform's official pattern: build as its maker builds its own apps, with their guidelines and sources (`docs/standards.md`) as the reference and the toolkit's own widgets, structure and features first.
- **Measure, then ask.** Where something the core decides depends on a size or a position, the interface measures it and calls the core's rule ([0002](docs/decisions/0002-interfaces-measure-core-decides.md)).
- Colors come from the design tokens and sizes from the toolkit; `cargo xtask literals` rejects literal colors, fonts and sizes in interface code.
- Change widgets in place; rebuild only when what they are built from changed, so focus and open menus survive.
- Look at every visual change in screenshots before and after it (`cargo xtask ui-shot`), in a narrow window, and right-to-left where it matters; the pull request shows both, and a video before and after where the change shows in motion.

### Tests

- New behavior has a test that fails without the change: a golden image where pixels are produced, a fuzz target for every parser, a scenario through the serialized facade where a command is added, unit and property tests against a simple reference implementation for kernels and parsers.
- Tests are deterministic: no network, no sleeping, no dependence on the clock, locale, time zone or thread count; random inputs use fixed seeds.
- A test's name states the behavior it checks: `a_banned_name_is_found_in_any_letter_case`.
- A changed expected value or golden image states its reason (`cargo xtask golden accept --reason <why>`).
- No test that restates the implementation or cannot fail.

### Performance

- Measure before optimizing, with `cargo xtask bench` on documents from `cargo xtask sample`, against the targets in `docs/architecture.md` section 13.
- A number states the machine it ran on (processor, memory, graphics, display size and scale) and the build profile.
- Kernels do not allocate per pixel or per dab, and do not branch on depth or color model in the inner loop.

### Robustness and security

- Every file, profile and clipboard payload is untrusted: checked arithmetic, upper bounds on every length, count and offset, output limits on decompression, fallible allocation for sizes that come from input, and no panic on any input.
- No secrets in the repository.

### Accessibility and translation

- WCAG 2.2 level AA for everything but the canvas image: every control has an accessible name and is reachable by keyboard, focus is always visible, every drag has a way without dragging, and no state is shown by color alone.
- All user-visible text is a Fluent message id with named arguments: no literal text, no concatenation. The core formats numbers and units. Layouts survive longer text and right-to-left.

## Domain invariants

- Straight-alpha and premultiplied colors are different types; so are encoded and linear values, and document, layer and view coordinates. Conversions are explicit calls.
- A pixel buffer always travels with its format: channels, depth, color profile.
- No code assumes 8 bits per channel, three color channels, sRGB, or a 64-bit address space.
- Every operation that reads neighboring pixels declares how far.

## Comments and prose

- A comment is a note from the code's author to the next maintainer: the reason, or a fact the code cannot show (a unit, a source, a limit). Never the action, never history: nothing about what changed, what was asked for, or what the old version did. Git keeps the history.
- No conversation in code, comments or docs: they address no one and answer no one. No "we", "you", "let's", "note that", "here we"; no questions and answers; no hedging ("probably", "seems", "hopefully"); no thanks or apologies. No "as requested", "per the user", "(updated)", "(new)", "now does", "improved", here or in commit messages. For example `// freed outside the lock, so readers never wait on it`, not `// Now we drop the old state after unlocking, as discussed.`
- One line by default, a fragment is fine; a second line only when the reason needs it. No filler words ("robust", "seamless", "comprehensive", "leverage", "simply"), no abbreviations the reader must decode, and no sentence that restates what the code plainly does. Spelling follows the locale in `typos.toml`.
- Item documentation uses `///`, private items included; `//` is for notes inside a body. Public items get one or two sentences stating the contract: units, coordinate space, alpha convention, errors.
- Plain ASCII in comments: no emoji or special symbols, no banners, no commented-out code, no `TODO` without an issue reference.
- Docs, issues and pull requests follow the same rules: the current state, plainly, without the story of how it came about.

## Working in the repository

| Command | Does |
|---|---|
| `cargo xtask setup` | Checks the machine, installs the pinned cargo tools, turns on the git hooks |
| `cargo xtask check` | Everything CI runs but the window's pixels, in order, stopping at the first failure |
| `cargo xtask check --fast` | The check without the full build, the license audit and the portability check |
| `cargo xtask test` | The tests alone |
| `cargo xtask exact-pixels` | The window's pixels at four display scales, in a Podman container: CI's Window check |

`cargo xtask help` lists the rest. The names step reads a list that is not public, which maintainers keep in `private/names.toml`; without it, add `--without-names`, and GitHub runs the step.

- `rust-toolchain.toml` pins the toolchain and `Cargo.lock` every dependency. CI runs the same checks in pinned images and is the reference: a check that passes locally and fails there is a local problem.
- Never edit generated files, license texts or the lockfile by hand.
- File and settings formats stay at version 1 until the first release.
- `private/` holds material maintainers share by hand; git ignores it, and nothing from it goes into tracked files, issues or pull requests.
- Temporary files go in `target/`. Downloaded files are untrusted: each in a directory of its own, and nothing is run from inside it.
- Never run a command that needs administrator rights; give the person the exact command. Ask before installing or downloading anything, starting a container, measuring, or showing windows on someone's machine. Never change their desktop or system settings, nor run `dbus-run-session` in their desktop session: its second set of desktop services can unmount folders other apps use.

### Git hooks

The hooks in `.githooks/` run for every commit and push in every worktree:

- before a commit: formatting, and the names check on what is staged;
- on the message: a subject under 70 characters, a blank line after it, the names check;
- before a push: `cargo xtask check --fast`.

On GitHub, the Text workflow holds pull request titles to the same message rules, and runs the names check on everything that lands in the repository and everything the project's own people write there ([0028](docs/decisions/0028-names-list.md)). Fix what a check reports instead of getting round it.

## Changes

Work lives on GitHub ([0027](docs/decisions/0027-github-workflow.md)): issues are planned tasks and users' reports, milestones group planned work into phases, pull requests are the record.

- **Roles.** The maintainer, named in `.github/CODEOWNERS`, decides dependencies, gated features and decisions, and owns every file outside the teams' folders, the project's rules included. The core and each native interface have a team named after its label (`core`, `ui-linux`) that reviews its folders; the maintainer is in every team. Teams do not own issues. Collaborators with write access branch in this repository, review and merge; everyone else works from a fork (`gh repo view --json viewerPermission` tells which).
- **Reports** (bugs, file compatibility, feature requests) arrive with the `triage` label. Triage confirms one, labels its area, and either gives it a milestone or leaves it open for anyone to take.
- **Tasks** are written so someone can start cold: the goal, what done means and which tests show it, what is out of scope, the files likely touched, the decisions and docs that apply. Dependencies are "blocked by" links; a large feature splits into sub-issues. When core and interface work depend on each other, the parent issue first fixes the data that crosses the facade, so both can start.
- **Decisions** are settled in an issue labeled `decision` and recorded in `docs/decisions/` by the pull request that adopts them. Changing a record or `docs/behavior.md` is a decision first. Where a decision's wording does not fit a case, follow its intent and say so.
- **Branches and commits.** One branch per issue; a small fix, such as a typo or a broken link, can go straight to a pull request. Commit subjects are imperative and under 70 characters, with a short body saying why when it is not obvious. Trailers, a tool's attribution among them, are the author's choice.
- **Pull requests** are small, have one purpose, close their issue, and say what changed, why, how it was tested and what was not verified. The title becomes the commit subject on `main`: imperative, plain, at most 60 characters. The docs, a decision record and the changelog's Unreleased section change in the same pull request as the code they describe.
- **Merging** is a squash merge, once the checks pass and every changed file has an approval from one of its owners in `.github/CODEOWNERS` other than the author. The maintainer may merge their own pull request once its checks pass. Nobody pushes to `main` directly, and it is never force-pushed.

Before a change is finished:

1. `cargo xtask check` passes, and `cargo xtask exact-pixels` too for a change to the window or the canvas.
2. New behavior has its test.
3. A visual change has been looked at in screenshots before and after it, and the pull request shows both, with a video where it shows in motion.
4. No literal user-visible text, no hard-coded appearance, nothing left for later without an issue.
5. The pull request says what was verified and what was not.

### Review

Every pull request is reviewed against its issue and this file: correctness, tests, scope, reuse, simplicity, cost, the depth of a fix, and the records kept in step (`.agents/skills/pull-request-review/` walks through each). Comments are specific and give their reason. A change is held back only for a defect, a broken rule or a missing test; preferences are offered as suggestions.

## Coding agents

Working with an agent is optional; everything in this file applies to it as to anyone.

- **An agent asks before every commit, push, issue, pull request and other change on GitHub:** one question per commit, each `git commit` and `git push` a command of its own, so its person reviews everything that enters history or goes public. Before asking, it says what good practice calls for and whether the action follows it. The committed settings (`.claude/settings.json`, `.codex/rules/approvals.rules`) make those commands prompt and keep links to agent sessions out of commits and pull requests; personal settings may add to them, never loosen them.
- **An agent writes as its person.** Commits, issues, pull requests and comments go out under that person's name and read as their own words: they never mention that person in the third person, by name or by role such as "the maintainer", nor the conversation behind a change ("Comments and prose").
- **An agent works within its person's role** ("Changes"): from a fork without write access, and never taking its person's agreement for the maintainer's approval unless they are the maintainer; what needs the maintainer is asked in the issue.
- **An agent says what it verified and what it did not** at the end of every task.
- **Memory** is each contributor's own, in `.agents/local/memory/` of their checkout, which git ignores: one file per fact, indexed by `MEMORY.md`, read at the start of a session and kept current. Where the location is a setting, the contributor's own settings point it there (`autoMemoryDirectory` in `.claude/settings.local.json`, an absolute path).
- **Personal notes** go in `.agents/local/AGENTS.md`, never in an instruction file of an agent's own in the checkout, which some agents read in place of this one. In a linked worktree the folder is in the main checkout: the parent of `git rev-parse --path-format=absolute --git-common-dir`.
- **Tools.** Context7, the project's one MCP server, serves current library and toolkit documentation: query it before using an API that is new to the task or may have changed; for pinned versions `cargo doc` stays the authority. `.mcp.json` and `.codex/config.toml` declare it, and `CONTRIBUTING.md` says how to add it to an agent that reads neither; a server added to one is added to all three. No key is committed: a contributor signs in from the agent (most have `/mcp`) to use their own limits. Each agent's project settings turn on the Rust language server where supported.

## Reference standards

For anything this file does not decide, follow the reference for the area in [docs/standards.md](docs/standards.md): Rust, the GTK, WinUI and Compose interfaces, shell scripts, translations, accessibility, versions and changes, license notices. Where this file and a reference disagree, this file wins; where code and a reference disagree, follow the reference and fix the code.
