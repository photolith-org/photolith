# The canvas is display-ready tiles from the core

Status: accepted

The core delivers the canvas as display-ready screen tiles, overlay shapes and ruler ticks; the interface only places and strokes them. All viewport math, scaling and color conversion happen in the core. The document is an immutable tree with copy-on-write tiles, so undo, background saving, export and rendering read snapshots without locks.

The CPU tile engine is the reference. A still view shows its exact grid, 1:1: tiles at the view's zoom that show, from 100% up, the document pixel under each device pixel's center, and below 100% the average of what each device pixel covers, with the canvas at its subpixel position. While a zoom moves, the view shows the reduced level nearest its zoom, stretched by the presenter and held while the stretch stays within 0.72 to 1.6; a level's tiles are its own pixels, made once and kept across gestures. A zoom moves during a pinch, a touchpad or a high-resolution wheel, and through steps less than `BURST` (160 ms) apart; it is still once that ends or pauses for `SETTLE` (120 ms), and at once after a lone step, fit, 100% or a typed zoom.

No part of the canvas waits empty: each open document has a base, the reduced level with at most `BASE_EXTENT` (2048 device pixels) on its longer side, made once in the background after opening. A frame lists layers back to front: the base, at most two stand-ins within an octave of the view's zoom, and the grid the view wants. The presenter draws each tile within its clip and lays the checkerboard under those that are not opaque; it makes textures within a budget of bytes per refresh, and shows a new exact grid only once it can show all of it. The rules live in `core/render/src/view.rs`, `screen.rs` and `frame.rs`, and in `core/app/src/application/views.rs`.

## Why

- Tiles plus a thin presenter avoid three unproven GPU surface integrations and a heavy dependency, and make viewport output testable without a display.
- A CPU engine is exact, testable and works everywhere.
- Making a 4K view's tiles on a desktop processor takes 2 to 25 ms (`cargo xtask bench`), well within the 100 ms target. What reads as delay is empty canvas and textures spread over refreshes, which the base and the drawing order remove.
- A reduced level costs nothing to show once its tiles are made, and stretched by less than 1.6 it stays close to sharp, so a gesture gets a new image every refresh; the exact grid follows once the zoom stops, so every zoom ends sharp.
- Showing a new exact grid whole avoids a patchwork of sharp and stretched tiles. Clips on grid lines that neighbors round alike, and gutters, keep stretched tiles free of cracks and seams.
- Averaging what each device pixel covers keeps fine detail from aliasing below 100%.
- With the checkerboard laid by the presenter, a stretched layer never stretches it, and each tile hides what lies under it.

## Rejected

- An exact grid made at every update of a gesture: a viewport of resampling per update, and an image that trails the fingers.
- A report from the presenter that it drew a grid: a reply every presenter must send, where holding the grid back in the presenter needs none.
- A GPU tile producer or compositor (wgpu with dmabuf textures, or Vulkan directly). It would bring a large dependency tree or `unsafe` FFI, GPU drivers in CI, and a second implementation to keep exact against the CPU reference, for little gain on one layer. The gain comes with many layers and filters. A spike measures it before the compositor work, and any GPU path goes behind the same traits.

## Consequences

- Cost follows what is on screen, not the document's size.
- The interface never resamples or converts pixels itself: it draws each tile where the frame places it, with the filter the frame names.
