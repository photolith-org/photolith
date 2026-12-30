# Themes are neutral gray palettes; accents are the system's by default

Status: accepted

Interface themes are gray palettes, from darkest to lightest: Black (for OLED screens, on a black ground), Dark (the default), Gray (the middle gray of photography around the canvas), and Light, then System. A palette sets the toolkit's dark or light mode to match, and the app never follows the system's light or dark setting. The System theme hands colors and light or dark entirely to the platform.

All colors live in one file, `design/tokens/tokens.toml`. Every color is a tone named by its CIELAB L* (`gray-13`, `blue-48`), so the WCAG contrast of two tones follows from their names whatever their hues; white text needs a tone of 49 or less. Grays are neutral, each the 8-bit gray nearest its L*. Nine hue families use libadwaita's accent hues, at as much chroma as sRGB holds up to that accent's.

The accent is the system's by default (`appearance.accent`: `system`). The user can pick one of a fixed palette instead, the same on every platform: the nine hues at tone 48 with white text, yellow at tone 80 with dark text, and white, which shows as black on light themes. Accent text stands at tone 84 on dark themes and 40 on light ones. Status colors (success, warning, error, which also marks destructive actions) work the same way. Layer label colors are tone 70 on dark themes and 48 on light ones. Canvas overlays are fixed under every theme: guides cyan, smart guides magenta, grids, quick mask, crop shade, handles, and the selection's two tones.

A theme names ten surfaces and texts: the canvas's surround, the window, its header and sidebars, views, cards, dialogs, popovers, text, and the shade behind a dialog and at a surface's edge. Header and sidebar share one tone (decision 0013). Every other color a toolkit has is made from these in that interface's folder, so no part of a window keeps the toolkit's own tint. On GTK that is `apps/linux/data/theme.css`.

## Why

A fixed neutral surround keeps the eye's color balance and the working environment steady, whatever the system does. Naming tones by lightness makes contrast checkable by reading.

## Consequences

- A theme covers every color of the app on every platform. How strong a line or a shadow is stays each toolkit's own (decision 0009).
- Tests recompute every promise: each tone's name, the order of the themes, AA contrast for text, dimmed, accent and status text on every surface of every theme, AA for text on accents and statuses, and 3:1 for labels on panels.
- Dimmed text has two strengths in every theme, the second for a desktop that asks for more contrast.
