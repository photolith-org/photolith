# The core holds the skeleton; each toolkit gives it its own form

Status: accepted

The core says what must be true for the user; each interface decides how its platform makes it true.

What must be true is what someone who moves from one platform to another has to find the same: what exists and in what order, what a command, a key or a gesture does, how the dock is arranged and moves, what a typed value means. The industry-standard workflow is part of this, so it comes before a platform's habits. The core publishes it as data.

The dock is the one arrangement that is shared: it is the user's work, kept, exported and carried to another machine. The core knows its columns, groups and panels, the side of the document each stands on and their order, and nothing of a window around them.

The rest belongs to each interface, which follows its toolkit's own practice: where the menus, the open documents, the tool's options, the zoom and the messages stand, and whether they are bars at all; the control that shows a thing, its spacing, lines, corners, shadows and type, and how it opens and overflows.

A new rule goes to the core if people would get lost or lose work because two platforms differ. If it is how a platform normally does things, it goes to the interface, even where it is plain arithmetic that the core could hold.

| The core | Each interface |
|---|---|
| The panels, tools, menus and preferences there are, with their names, order and state | The control that shows each of them |
| The limits and defaults of what the user sets | How a control is dragged or stepped |
| The dock's columns and groups, and where a dragged part lands | Where everything outside the dock stands; the look and the default size of a panel and a drop mark |
| What is told of a document: its name, its state, its size and zoom | Whether that is a tab, a title, a bar or a page, and when it shows |
| That every tab can be reached, and the one in front always shows | What a row does when its tabs do not fit |
| The colors of themes, accents and canvas overlays; the icon set | The other colors its toolkit has, made from those; lines, shadows, corners, spacing, fonts |

There are two designs, desktop and mobile, chosen by the window's size class and not by the platform: a large window on a phone-class system gets the desktop design. Each interface uses the newest design language its platform offers in a stable release: current libadwaita, current WinUI, Material 3 Expressive.

## Why

- Habits carry over from one platform to another when the same things exist, do the same, and the workspace a user arranged comes along.
- An app feels native only when it looks and behaves as its platform does. A style shared by all platforms is one toolkit's style, imitated on the others.

## Consequences

- An interface starts from its toolkit's defaults: stock controls, stock styles, stock behavior. Anything of the app's own needs a reason that the stock one cannot meet, stated where it stands. No platform's widgets are imitated on another.
- An interface's design rules bind that interface alone. GTK's are in `docs/architecture.md` section 11 and decision 0013.
- Names and comments in the core say what a thing is, never where it stands.
- The token file holds only what is the same everywhere. A color that one toolkit alone needs is made from the theme's in that interface's own folder.
