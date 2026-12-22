# The canvas is display-ready tiles from the core

Status: accepted

The core delivers the canvas as display-ready screen tiles, overlay shapes and ruler ticks; the interface only places and strokes them. All viewport math, scaling and color conversion happen in the core. The document is an immutable tree with copy-on-write tiles, so undo, background saving, export and rendering read snapshots without locks.

The CPU tile engine is the reference. From 100% up a view shows the document's own pixels, enlarged by the presenter with nearest sampling, whether its zoom moves or is still: that picks the pixel an exact grid would. Below 100% a still view shows its exact grid, 1:1: tiles at the view's zoom that show the average of what each device pixel covers, with the canvas at its subpixel position. While a zoom below 100% moves, the view shows the reduced level nearest its zoom, stretched by the presenter and held while the stretch stays within 0.72 to 1.6; a level's tiles are its own pixels, made once and kept across gestures. A zoom moves during a pinch, a touchpad or a high-resolution wheel, and through steps less than `SETTLE` (80 ms) apart; it is still once that ends or nothing changes its zoom for `SETTLE`, and at once after a lone step, fit, 100%, a typed zoom or a change of what covers the view.

No part of the canvas waits empty: each open document has a base, the reduced level with at most `BASE_EXTENT` (2048 device pixels) on its longer side, in one tile, made at once after opening. The ring of level tiles around the view, and the level a zoom from a still view shows first, are made ahead of need. A frame lists layers back to front: the base; until the grid the view wants is complete, at most two stand-ins near the view's zoom with tiles in view, none shrunk more than twice; and the grid the view wants. The presenter draws each tile within its clip and lays the checkerboard under those that are not opaque; it makes textures within a budget of bytes per refresh until the frame is complete, then all of them at once, and while the view is still, holds back a grid it has not drawn until it can show all of it, never hiding one it has. The rules live in `core/render/src/view.rs`, `screen.rs` and `frame.rs`, whose `Frame` tells every presenter what to draw and which textures to make first, and in `core/app/src/application/views.rs`.

## Why

- Tiles plus a thin presenter avoid three unproven GPU surface integrations and a heavy dependency, and make viewport output testable without a display.
- A CPU engine is exact, testable and works everywhere.
- Making a 4K view's tiles on a desktop processor takes 2 to 25 ms (`cargo xtask bench`), well within the 100 ms target. What reads as delay is empty canvas and textures spread over refreshes, which the base and the drawing order remove.
- A reduced level costs nothing to show once its tiles are made, and stretched by less than 1.6 it stays close to sharp, so the image keeps up with a gesture; the exact grid follows once the zoom stops, so every zoom ends sharp.
- From 100% up the document's own pixels, sampled nearest, are already the exact image: an exact grid there would only be made again at every zoom, and while it was made the view would fall back to something blurrier. Its tiles serve every zoom above 100%, and at 6400% a few fill a 4K view.
- Something blurrier never replaces what is on screen: stand-ins stay until the wanted grid is complete, a grid on screen is never held back, and tiles a pan or zoom out shows next are made ahead.
- A held-back grid shows in one refresh that uploads all its textures, as GTK's renderers upload a texture the first time they draw it; making a complete frame's textures at once lets that refresh come at once, so nothing needs to stand in under it.
- Showing a new exact grid whole avoids a patchwork of sharp and stretched tiles. Clips on grid lines that neighbors round alike, and gutters, keep stretched tiles free of cracks and seams.
- Averaging what each device pixel covers keeps fine detail from aliasing below 100%.
- With the checkerboard laid by the presenter, a stretched layer never stretches it, and each tile hides what lies under it.

## Rejected

- An exact grid made at every update of a gesture: a viewport of resampling per update, and an image that trails the fingers.
- A report from the presenter that it drew a grid: a reply every presenter must send, where holding the grid back in the presenter needs none.
- Stand-ins kept for a fixed time after the grid is complete, while a presenter makes its textures: a guess at every presenter's pace, where making a complete frame's textures at once needs none.
- Textures made ahead of need for tiles out of view: GTK's renderers upload a texture when they first draw it, so making one early saves nothing; the core still makes those tiles ahead.
- An exact grid above 100%: the same pixels as nearest sampling of the document's own, made again at every zoom, with a flash of the base while it is made.
- A GPU tile producer or compositor (wgpu with dmabuf textures, or Vulkan directly). It would bring a large dependency tree or `unsafe` FFI, GPU drivers in CI, and a second implementation to keep exact against the CPU reference, for little gain on one layer. The gain comes with many layers and filters. A spike measures it before the compositor work, and any GPU path goes behind the same traits.

## Consequences

- Cost follows what is on screen, not the document's size.
- The interface never resamples or converts pixels itself: it draws each tile where the frame places it, with the filter the frame names.
