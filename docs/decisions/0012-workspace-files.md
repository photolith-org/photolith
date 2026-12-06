# Workspaces are files: the arrangement, its sizes, and named workspaces

Status: accepted

`workspace.toml`, in the config directory beside `settings.toml`, holds where the tools and panels stand, and is exported as the shortcuts are. The sizes the user gave columns and groups go in `state.toml`, machine state that is never exported.

Named workspaces come later. The user saves the current arrangement under a name, switches between workspaces, renames and deletes them, and exports or imports one as a file of its own; the whole-settings export carries them all. A few built-in workspaces follow common practice for the main kinds of work (photography, painting, design), the default among them, with names and contents of the project's own. Reset restores the workspace in use as it was saved, and a built-in one as it ships. Each saved workspace is one file under `workspaces/` in the config directory, in `workspace.toml`'s form plus a name; `workspace.toml` stays the arrangement in use and names the workspace it came from. They are managed from a drop-down at the right of the title bar.

## Why

Where things stand is a preference worth carrying to another machine; how wide a column is depends on the screen.

## Consequences

- Both files follow the rules for every settings file (decision 0016).
- Whether a saved workspace carries sizes is decided when named workspaces are built.
