# The desktop workspace follows the industry-standard default

Status: accepted

The desktop design starts with the workspace that professional image editors have made standard, so existing habits carry over:

- the menus File, Edit, Image, Layer, Type, Select, Filter, View, Window, Help, in this order;
- the tool strip at the start side of the document;
- two panel columns at its end side: a narrow one folded to icons holding History, then an open one with three tab groups, top to bottom: Color, Swatches, Gradients, Patterns; Properties, Adjustments; Layers, Channels, Paths.

Where the menus, the open documents, a tool's options and the readouts of the document stand is each platform's own (decision 0009); decision 0013 has GTK's.

Every other panel that works offline (Actions, Brush Settings, Brushes, Character, Character Styles, Clone Source, Glyphs, Histogram, Info, Layer Comps, Measurement Log, Navigator, Notes, Paragraph, Paragraph Styles, Shapes, Styles, Timeline, Tool Presets) is in the panel table and the Window menu, and opens into the narrow column. Each group has a panel menu.

The tool strip is one column of grouped slots in the usual order. Tools that share a slot sit behind one button with a corner mark; a secondary click or a long press opens the group, and Shift with the slot's key cycles it. The foreground and background colors, with swap and reset, sit at its foot, then quick mask and screen mode.

The menus never fold into one button. The app's own items live in the menus: Edit > Preferences, Edit > Keyboard Shortcuts, Window > Reset Workspace, Help > About.

## Why

The same placement, panels and tabs as the standard workspace, with nothing missing, lets users work from habit.

## Consequences

- Features that need an account or the network are left out. Coined feature names are replaced by plain descriptions.
- Tools, panels and menu items not built yet, gated ones included, are present as unavailable placeholders, never hidden. No setting or option is invented ahead of its behavior.
