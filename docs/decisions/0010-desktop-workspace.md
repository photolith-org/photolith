# The desktop workspace follows the industry-standard default

Status: accepted

The desktop design follows the default workspace that professional image editors have made standard, so existing habits carry over:

- a menu bar at the top: File, Edit, Image, Layer, Type, Select, Filter, View, Window, Help;
- a full-width options bar under it;
- the tool strip at the left;
- document tabs above the canvas;
- the status bar along the window's foot;
- two panel columns at the right: a narrow one folded to icons holding History, then an open one with three tab groups, top to bottom: Color, Swatches, Gradients, Patterns; Properties, Adjustments; Layers, Channels, Paths.

Every other panel that works offline (Actions, Brush Settings, Brushes, Character, Character Styles, Clone Source, Glyphs, Histogram, Info, Layer Comps, Measurement Log, Navigator, Notes, Paragraph, Paragraph Styles, Shapes, Styles, Timeline, Tool Presets) is in the panel table and the Window menu, and opens into the narrow column. Each group has a panel menu.

The tool strip is one column of grouped slots in the usual order. Tools that share a slot sit behind one button with a corner mark; a secondary click or a long press opens the group, and Shift with the slot's key cycles it. The foreground and background colors, with swap and reset, sit at its foot, then quick mask and screen mode.

On GTK the menu bar is GTK's own, at the start of the header bar, and never folds into a button. The app's name stands centered in the header, and the window's title names the document for the system's window lists. The app's own items live in the menus: Edit > Preferences, Edit > Keyboard Shortcuts, Help > About. Window > Reset Workspace is an item of the Window menu itself.

## Why

- The same placement, panels and tabs as the standard workspace, with nothing missing, lets users work from habit.
- Reset is an item of the Window menu, not of a submenu, so no nested GTK popover is open while Reset rebuilds the menus; that path can leave the pointer grabbed.

## Consequences

- Features that need an account or the network are left out. Coined feature names are replaced by plain descriptions.
- Features not built yet, gated ones included, are present as unavailable placeholders, never hidden. No setting or option is invented ahead of its behavior.
