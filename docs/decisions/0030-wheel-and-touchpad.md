# The wheel scrolls, and Alt with it zooms

Status: accepted

On the canvas the mouse wheel and a touchpad's two-finger scroll follow the leading image editors:

| Held | The wheel | A two-finger scroll |
|---|---|---|
| Nothing | Scrolls up and down; a sideways tilt scrolls sideways | Pans with the fingers |
| Ctrl | Scrolls sideways | Pans, its two directions swapped |
| Alt | Zooms by 10% a notch | Zooms with its motion up and down, doubling or halving every 200 device pixels |
| Shift | Takes bigger steps: a screenful a notch, or with Alt the next zoom stop | Changes nothing |

A pinch zooms. Every zoom keeps the point under the pointer in place.

The preference "Zoom with scroll wheel" (`tools.wheel-zoom`, off by default, in the Tools category) swaps scrolling and zooming: the wheel and the touchpad zoom with nothing held, scroll with Alt, and scroll sideways with Ctrl and Alt. Shift still takes the bigger steps.

A notch scrolls the visible page's length along its axis to the power 2/3, in device pixels; with Shift, the page less 16 device pixels, stopping where the canvas's edge meets the view's and moving nothing along an axis on which the canvas fits, as a page key's screenful does. A wheel that reports fractions of a notch scrolls and zooms by those fractions, and with Shift its fractions add up to a stop. `scrolled` in `core/app/src/application/views.rs` applies these rules.

A drag pans with the Hand tool, or with Space held in any tool; the middle button does not pan.

## Why

- Users who move from the leading editors keep their habits, which come before other conventions (`AGENTS.md`, "Industry-standard workflow"). Their wheel works as the table and the preference say, a touchpad's scroll does what their wheel does, and they keep the preference in a Tools category.
- 10% a notch, not snapped to the zoom stops, is chosen from their wheel zoom as measured: one notch took 100% to 110%, the next to 121%. Their documentation gives no step.
- Shift's bigger steps are theirs: their guides describe Shift with Alt and the wheel moving through the zoom stops, and a notch with Shift was measured to scroll 801 pixels of an 817-pixel view.
- How far a plain notch scrolls is not documented for them. The power 2/3 is GTK's step for its scrolled views (`get_wheel_detent_scroll_step` in `gtkscrolledwindow.c`), so the canvas scrolls about as far as the rest of the desktop. GTK takes the page in logical pixels and the core knows device pixels, so at a display scale of 2 a notch scrolls a fifth less than GTK's.
- The touchpad's 200 device pixels per doubling are chosen to feel like the platform's image viewers. A touchpad has no notches, so Shift leaves it as it is.

## Rejected

- Ctrl with the wheel zooming, Shift with it scrolling sideways, and the middle button panning, as in GIMP and Inkscape, with Ctrl zooming in most other programs too: it breaks the habits of the users the app is made for.
- The wheel zooming with nothing held, by default: the preference offers it.
- A plain notch of 16 pixels, which one report measured in the leading editors: the report gives no method or conditions, and GTK's step keeps the canvas in line with the rest of the desktop.

## Consequences

- Until the Hand tool and Space are built, a drag with any button pans.
