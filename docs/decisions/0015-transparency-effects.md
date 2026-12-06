# Transparency effects show the image through the chrome from a glass the core makes

Status: accepted

Transparency effects are a preference, off by default, for immersion in the canvas: the image shows through behind the bars and panels, while the window itself never becomes see-through.

For each document the core makes a glass once, in the background: the whole canvas fitted into `GLASS_EXTENT` (128) pixels, in a transparent margin, blurred by three box passes and premultiplied so the blur fades into the margin by coverage. The frame places the glass over the canvas, so it moves and scales with the view.

With the preference on, the interface draws each surface of the chrome in its own color and lays the glass over it, at what that surface leaves:

- the ground: 1 - `transparency.base` = 12%;
- the header and the panels: (1 - base)(1 - `transparency.surface`) = 7.44%.

Where no image lies behind, a surface is exactly its own color, as with the effects off. Popovers, dialogs and the drag chip stay opaque. Nothing is blurred in the interface.

## Why

- `transparency.base` is 88% because that is the least at which every text keeps 4.5:1 over a white or black image in every theme; at 87% it is just at 4.50. A core test works it out.
- A blur under the chrome costs a pass over the whole window every frame: in the pan measurement it takes about a third of the frame rate (Vulkan renderer: 622 frames against 918 without), while the glass costs nothing measurable (931).
- Only the image shows through: tinting each surface by whatever lies behind it, an empty page included, would dim every surface.

## Rejected

CSS `backdrop-filter`. It blurs only what lies under each widget, and GTK 4.24.2's render-node diff leaves stale trails where copied regions are pasted at a widget's offset.
