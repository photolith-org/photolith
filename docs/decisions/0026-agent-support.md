# Coding agents are supported through open standards

Status: accepted

Working with a coding agent is optional. For those who do, the project supports any agent with files that every tool and person can read:

- **Instructions.** `AGENTS.md` is the one instruction file, for people and agents alike: no per-agent instruction files, and no links to it. Guides for common tasks are plain Markdown in `.agents/skills/`; `.claude/skills` is a link to that folder, for the agent that reads skills only there.
- **Checks.** What must hold for every commit is a git hook in `.githooks/`, with its logic in `cargo xtask hook`, so it applies whoever commits.
- **Permissions.** The committed `.claude/settings.json` and `.codex/rules/approvals.rules` let reads run, make every git and GitHub command that writes ask first, and keep links to agent sessions out of commits and pull requests. Whether a tool attributes its work is each contributor's own setting.
- **Tools.** The project's MCP servers are declared in the project files agents read (`.mcp.json`, `.codex/config.toml`); for an agent that takes them only from its own global settings, `CONTRIBUTING.md` gives the command that adds them. A server added to one is added to all three. Context7 is declared, without a key. The Rust language server comes with the toolchain and is turned on in `.claude/settings.json` for the agent that takes it as a plugin.
- **Personal.** Notes and memory are each contributor's own, in `.agents/local/`, which git ignores; they never relax `AGENTS.md`. Memory follows one convention for every agent: one file per fact in `.agents/local/memory/`, indexed by `MEMORY.md`. Where an agent takes its memory location only as an absolute path, the contributor sets it once in their own settings.

Agents' product names appear only in the configuration paths and setup commands those agents require; prose stays vendor-neutral.

## Why

- Contributors use different agents, or none. One copy of each rule, in formats every tool and person reads, serves all of them.
- A person reviews everything that enters history or goes public, so every agent asks before it writes, whoever set it up.
- Checks in git hooks hold for every commit, whoever or whatever makes it.
- A clone carries everything an agent needs; nothing of the project lands in a home folder.
- A link to an agent session leads to someone's private session, which nobody else can open.

## Rejected

A setup script per contributor that writes the agents' settings: the settings are the same for everyone, so they are committed.

Copies of the guides for each agent: they drift apart.

## Consequences

- A rule every contributor needs goes in `AGENTS.md`, a procedure in a skill, and a personal habit in the contributor's own settings.
- No language-server bridges or personal plugins in the project's settings.
- On Windows, the guides' link needs links turned on (`CONTRIBUTING.md`); without them, that agent goes without the guides.
