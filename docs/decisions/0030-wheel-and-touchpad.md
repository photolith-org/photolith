# The wheel scrolls, and Alt with it zooms

Status: accepted

On the canvas the mouse wheel and a touchpad's two-finger scroll follow the leading image editors:

| Held | The wheel | A two-finger scroll |
|---|---|---|
| Nothing | Scrolls up and down; a sideways tilt scrolls sideways | Pans with the fingers |
| Ctrl | Scrolls sideways | Pans, its two directions swapped |
| Alt | Zooms by 10% a notch | Zooms with its motion up and down, doubling or halving every 200 device pixels |

Shift changes nothing. A pinch zooms. Every zoom keeps the point under the pointer in place.

The preference "Zoom with scroll wheel" (`tools.wheel-zoom`, off by default, in the Tools category) swaps scrolling and zooming: the wheel and the touchpad zoom with nothing held, scroll with Alt, and scroll sideways with Ctrl and Alt.

A notch scrolls the visible page's length along its axis to the power 2/3, in device pixels. A wheel that reports fractions of a notch scrolls and zooms by those fractions. `scrolled` in `core/app/src/application/views.rs` applies these rules.

A drag pans with the Hand tool, or with Space held in any tool; the middle button does not pan.

## Why

- Users who move from the leading editors keep their habits, which come before other conventions (`AGENTS.md`, "Industry-standard workflow"). Their wheel works as the table and the preference say, a touchpad's scroll does what their wheel does, and they keep the preference in a Tools category.
- 10% a notch, not snapped to the zoom stops, is their wheel zoom as measured: one notch takes 100% to 110%, the next to 121%. The stops serve the keyboard, where a step is a deliberate choice.
- How far a notch scrolls is not documented for them. The power 2/3 is GTK's step for its scrolled views (`get_wheel_detent_scroll_step` in `gtkscrolledwindow.c`), so the canvas scrolls about as far as the rest of the desktop. GTK takes the page in logical pixels and the core knows device pixels, so at a display scale of 2 a notch scrolls a fifth less than GTK's.
- The touchpad's 200 device pixels per doubling are chosen to feel like the platform's image viewers.

## Rejected

- Ctrl with the wheel zooming, Shift with it scrolling sideways, and the middle button panning, as in GIMP and Inkscape, with Ctrl zooming in most other programs too: it breaks the habits of the users the app is made for.
- The wheel zooming with nothing held, by default: the preference offers it.
- Shift with Alt and the wheel snapping the zoom to the stops: only an old description of the leading editors says so, and nothing current confirms it.

## Consequences

- Until the Hand tool and Space are built, a drag with any button pans.
