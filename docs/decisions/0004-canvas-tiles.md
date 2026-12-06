# The canvas is display-ready tiles from the core

Status: accepted

The core delivers the canvas as display-ready screen tiles, overlay shapes and ruler ticks; the interface only places and strokes them. All viewport math, scaling and color conversion happen in the core. The document is an immutable tree with copy-on-write tiles, so undo, background saving, export and rendering read snapshots without locks.

The CPU tile engine is the reference. No part of the canvas waits empty: each open document has a base, the whole canvas at low resolution (`BASE_EXTENT`, 2048 device pixels on its longer side, never enlarged), made once in the background after opening and drawn first, stretched. Then up to two earlier grids (`STALE_GRIDS`), the oldest first, then the current tiles, all kept to the canvas's area in the view. The presenter makes the current tiles' textures first, at most `TEXTURES_PER_REFRESH` per refresh, then the stand-ins'.

## Why

- Tiles plus a thin presenter avoid three unproven GPU surface integrations and a heavy dependency, and make viewport output testable without a display.
- A CPU engine is exact, testable and works everywhere.
- Making a 4K view's tiles on a desktop processor takes 2 to 25 ms (`cargo xtask bench`), well within the 100 ms target. What reads as delay is empty canvas and textures spread over refreshes, which the base and the drawing order remove.

## Rejected

A GPU tile producer or compositor (wgpu with dmabuf textures, or Vulkan directly). It would bring a large dependency tree or `unsafe` FFI, GPU drivers in CI, and a second implementation to keep exact against the CPU reference, for little gain on one layer. The gain comes with many layers and filters. A spike measures it before the compositor work, and any GPU path goes behind the same traits.

## Consequences

- Cost follows what is on screen, not the document's size.
- The interface never scales or converts pixels itself.
