# One icon set on every platform

Status: accepted

Every icon the project chooses (tools, commands, panel actions) comes from one set on every platform and in every appearance: Lucide as the base (ISC, with the icons derived from Feather under MIT), pinned at 1.69.0, plus original icons in the same style. Icons a stock control draws for itself stay the platform's. Interface text uses the platform's font.

`cargo xtask icons` converts the set to each platform's form. For GTK it expands strokes into outlines and unions them, so crossings do not become holes. GTK 4.24 fills stroke-only symbolic icons into solid shapes. The icons are compiled into the app's resource bundle and named `photolith-*`, because GTK prefers the system theme's icons over an app's own of the same name.

The app icon puts the logo's inner square under a single pane of glass: a soft sheen from the top left that fades out before the middle, a faint shade toward the foot, and a lit rim one unit wide (of 128) that shines most at the top-left and bottom-right corners, with no frame band. Its body fills nine tenths of the 128-unit canvas, with the layered shadow inside the canvas, which a test checks. The symbolic logo (`design/logo/symbolic.svg`) is kept for when a symbolic app icon is needed.

## Why

One set keeps commands recognizable across platforms. The licenses are permissive and compatible with GPL-3.0-or-later.

## Consequences

- The icon pipeline's crates are build tools in `xtask`, never in the app (decision 0023).
- A new icon is added to `design/icons/manifest.toml` and converted by the pipeline, never drawn per platform.
