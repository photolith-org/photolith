# The window: the chrome over the canvas, on native surfaces

Status: accepted

The canvas runs under the whole window. Over it, flush with each other and with the window's edges, lies the chrome: the header with the menu bar, the options bar, the dock's columns with the tool strip, the document tabs, and the status bar along the foot. What the chrome leaves clear is the canvas's middle, with no margin and rounded corners. A fit, the scroll range and the scroll bars keep to that clear part: the interface reports what the chrome covers (`view.cover`) and the core fits in the rest.

Each part of the chrome takes its platform's surface for its role. On GTK:

- The window is an `AdwToolbarView` over the stage. Only the header is its bar, in libadwaita's header material.
- The options bar and the status bar are neither panels nor the header, and they do not move. They lie on the ground that runs from the header down to the window's foot, around the panels and around the canvas, with no material of their own.
- Dock columns take the sidebar's surface and libadwaita's stock `card` class for their edge. The document tabs head the canvas and have no edge, as libadwaita's inline tab bar has none.
- The canvas has libadwaita's overlay scroll bars. The core publishes a span per axis, and moving a scroll bar sends `view.scroll`.
- A dragged dock part's chip takes the CSS name `tab`, so libadwaita draws it exactly as a tab dragged out of its own tab bar.
- There are no separator lines between parts of the chrome; separators part the contents inside a panel.

## Why

- Native surfaces per role keep the app a real libadwaita app under every theme, with nothing drawn in a style of the app's own.
- Bars that never move should look neither like the movable panels nor like the title bar.
- libadwaita's card edge is the stock look of a surface standing on the window's background; a ring in the sidebar's border color reads as a dark stroke around a lighter panel.

## Consequences

- The canvas clips its tiles to itself, and the image keeps clear of the window's rounded corners.
- Another platform builds the same layers from its own surfaces; only placement and the theme's colors are shared (decision 0009).
