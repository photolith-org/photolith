# Architecture

How the parts of Photolith fit together. What the user sees is in [behavior.md](behavior.md); why things are as they are is in [decisions/](decisions/).

## 1. Crates and dependency direction

```
core/pixels     photolith-pixels    pixel formats, tiles, kernels
core/color      photolith-color     profiles, transforms
core/document   photolith-document  layer tree, masks, selection, history
core/render     photolith-render    compositor, mip pyramid, viewport producer
core/psd        photolith-psd       file reader and writer (file model only)
core/psd-map    photolith-psd-map   file model <-> document
core/codecs     photolith-codecs    other image formats behind one trait, one cargo feature each
core/tools      photolith-tools     tool state machines, brush engine
core/app        photolith-app       commands, view state, actor, jobs, settings, translations
core/facade     photolith           the only crate an interface may depend on
apps/linux      photolith-gtk       the GTK interface
tools/golden    photolith-golden    test support: comparing pictures with stored ones
tools/scenario  photolith-scenario  test support: headless scenarios through the serialized facade
tools/sample    photolith-sample    generated reference documents
tools/bench     photolith-bench     measurements
xtask                               project commands
```

```
pixels <- color <- document <- render <- tools <- app <- facade <- apps
pixels <- psd          psd, document <- psd-map <- app
pixels <- codecs <- app
```

A new crate inherits the workspace's package fields and lints (`publish.workspace = true`, `[lints] workspace = true`); no crate is published. `cargo xtask layering` enforces the whole diagram from one table: a crate may depend only on what lies below it, and an interface crate only on the facade.

Other top-level directories: `locales/<tag>/` (message catalogs), `design/tokens/`, `design/icons/` and `design/logo/` (appearance sources), `tools/ci/` (the CI image), `tools/ui-shot/` (the screenshot container), `tests/corpus/` (a checkout of the corpus repository, ignored by git), `.agents/skills/` (guides for common tasks). Packaging (the Flatpak manifest and metadata) comes with phase 7.

## 2. Data flow

```
UI  --commands (data)-->  app actor (single writer, own thread)
 ^                              | edits build a new immutable Document
 |                              v
 +---view state + frames---  derived state, published by topic with versions
                                | snapshots
                                v
                     worker pool: decode, composite, viewport tiles, encode
```

- **One writer.** The actor owns all mutable application state; everything else reads immutable snapshots. The actor is a message loop. On native platforms it runs on its own thread; its API also lets a host drive it step by step, because the web build has no blocking threads. Its code is one type split by area into child modules ([0003](decisions/0003-application-actor.md)).
- **Time** comes only from the clock service. State that waits for time, such as a view settling after a gesture, names when it is due, and the loop wakes then unless input comes first. Frames are built once per batch of inputs, so input that arrives together costs one frame.
- **Commands** are plain serializable data with stable names. Document edits go through history. A handler validates everything in a command (ids exist, values in range, target allowed); a bad command is a typed error, never a panic, because later callers include other languages, scripts and tools.
- The facade reports a protocol version, so an interface and a core that do not match fail clearly.
- **Interactive edits** use begin, update, commit and cancel, so a drag is one history entry.
- **View state** is derived data shaped for display, published per topic with a version; lists also carry patches (insert, remove, move, change).
- **Jobs** are how anything slow is done and how the interface learns about it. Anything over about 100 ms is one. A job carries its kind (open, save, export, filter, model, ...); its state (`queued`, `preparing` with a stage label, `running` with progress or indeterminate and a stage label, `cancelling`, `done`, `failed`, `cancelled`); what it works on (document, layer, optionally a region); and whether it can be cancelled. States are published on the `jobs` topic, so an interface can show progress, and the viewport can show an effect over the region being worked on (the `working` overlay, section 5).
- **Facade surface:** `send(command)`, `subscribe(topic)`, `snapshot(topic)`, `register_services(...)`, `frame(view)`, `input(view, batch)`, and rules: pure functions of published state and what the interface measured, plain data in and out, with no state and no callbacks ([0002](decisions/0002-interfaces-measure-core-decides.md)). An interface measures what only its toolkit can (sizes, positions, text extents) and asks; anything that would be the same on every platform is a rule or published data, never interface code. Controls that act are published like menu items: what they show, their keys, and the command they send or what they ask the interface to measure first (`Ask`).
- **Serialized twin.** Every command, view-state type and frame description round-trips through serde, and the headless scenario tests drive the app through the serialized form only. Pixel buffers are the one exception: in serialized form a tile is a handle, and the pixels are fetched by that handle. A test fetches them to compare images; an interface gets the shared buffer.

## 3. Document

- An immutable tree, with nodes shared by reference counting; an edit copies the path from the root to the changed node.
- Pixels in sparse copy-on-write tiles; a snapshot copies no pixels.
- Layer kinds in M1: pixel, group, solid fill, and **opaque**: anything not rendered yet, carried with its stored raster rendition and all its file data.
- A history entry is a command record plus the document before and after; undo is a pointer swap.
- A few properties sit outside history by convention (layer visibility, by default). They survive undo and history jumps unchanged; the mechanism is chosen in phase 3.
- A document can be **view-only** (a depth or color mode not editable yet): it has structure and a stored image, and every editing command is unavailable.
- Colors in commands and view state always name their color space.

## 4. Compositor

- CPU and tile-based: the reference for correctness ([0004](decisions/0004-canvas-tiles.md)). One trait, one implementation until a GPU one is added and tested against it.
- Region and mip-level requests. Each layer keeps its own lazy mip pyramid, and the compositor composites **at the requested level from the layers' levels**, never at full resolution and then reduced: a zoomed-out view of a huge document costs in proportion to the screen. Full resolution is composited only where it is looked at (100% and above), and for export, save, merge and flatten.
- First paint: while layers are still decoding, the file's stored composite is shown when it is authoritative, then replaced tile by tile.
- What changed between two documents (undo, redo, a history jump) is found by comparing shared structure: tiles that are the same object are unchanged, so undo recomposites only the difference.
- Groups isolated or pass-through; clipping groups; masks; fill and opacity; 27 blend modes.
- Blending space is a parameter: encoded for 8 and 16 bits, linear for 32 ([0006](decisions/0006-blending-space.md)).
- Subtree results are cached per node, keyed on an owned reference to it (never a bare address); dirty rectangles limit recomposition; the stacks below and above the active layer are cached during interactive edits.
- A result at a reduced level is an approximation wherever a step is non-linear (most blend modes). That is accepted for viewing; anything written to a file or merged into pixels is computed at full resolution.

## 5. Viewport: tiles to a presenter

The core turns the composite into **screen tiles** and describes how to place them. The interface is a presenter with no knowledge of documents. The toolkit's own compositor moves and stretches the tiles on the GPU.

**Screen tiles**

- A view has a document, zoom, pan, rotation, flip, viewport size in device pixels, scale factor and display profile.
- A view **moves** while its zoom changes continuously: a pinch, a touchpad, a high-resolution wheel, or zoom steps closer together than `SETTLE` (80 ms). It is **still** once the gesture ends or nothing has changed its zoom for `SETTLE`, and at once after a lone step, fit, 100%, a typed zoom or a change of what covers the view. Panning leaves it as it is.
- From 100% up, a view shows the document's own pixels, level 0, enlarged with nearest sampling, whether it moves or is still: nearest sampling picks the pixel an exact grid would, so nothing changes on screen when a zoom stops, and level 0's tiles serve every zoom. At exactly 100% they are drawn 1:1.
- Below 100%, a still view shows its **exact grid**: tiles of `SCREEN_TILE` (256) device pixels at the view's zoom, drawn 1:1. The grid keeps the canvas's subpixel position from when it was made (its phase), so a pan by any amount moves it by whole pixels and keeps it; a zoom makes a new one. A tile shows, at a reduced level's own zoom, that level's pixels, and otherwise the average of the reduced level's pixels each device pixel covers, weighted by alpha. Then the display color transform, and the presenter's 8-bit premultiplied format.
- Below 100%, a moving view shows a **reduced level**, stretched: the mip level nearest its zoom, held while the stretch stays within 0.72 to 1.6 so a gesture near a switch does not flip between two. A level's tiles are its pixels with a gutter of `GUTTER` (2) pixels from their neighbors, the edge repeated at the canvas's edge, so stretched tiles meet without seams down to half size. Levels have stable grids: their tiles are made once and kept across gestures, at most 512 of them and a sixteenth of the memory limit, the least recently shown dropped first, never one the view shows or one made ahead of need. A document left for another keeps only the tiles its still view shows.
- Each document has a **base**: the reduced level whose longer side is at most `BASE_EXTENT` (2048 device pixels), in one tile whose mipmaps the presenter makes across the whole canvas, made at once after opening and kept, so no part of the canvas waits empty. It stands in for every coarser level.
- **Ahead of need**: while the view shows a reduced level at a stretch of at least 0.85, the ring of its tiles around the view is made too, so a pan or a zoom out finds them; and once a still view below 100% is whole, the level a zoom from it would show first is made, in view and around it. Both come after everything in view.
- Tiles are produced on the worker pool, nearest the gesture's anchor first while the view moves and nearest its center when still; a task whose grid the view no longer wants is skipped. An edit invalidates only the screen tiles its dirty rectangle touches.

**Frame description** (plain data, published per view)

```
Frame {
  layers:    [ { grid, filter, tiles: [ { key, clip, dest, pixels } ] } ]   // back to front
  canvas:    the device pixels whose centers fall on the canvas
  checker:   { light, dark, square, origin }   // laid under each tile that is not opaque
  keep:      [ key ]                           // textures to keep though not listed now
  glass:     the whole canvas very small and blurred, in a margin the blur spreads into;
             what shows through translucent chrome
  state:     moving, waiting (still, with tiles of the grid it wants to make), or complete
  overlays:  [ shape ]                         // paths in device pixels, and a style
  rulers:    { horizontal: [tick], vertical: [tick] }
  cursor:    shape or named system cursor
}
```

- The layers: the base at the bottom; until the grid the view wants is complete, at most two **stand-ins** (reduced levels, or the exact grid before), the nearest its zoom with tiles in view, none shrunk more than twice, the one that fits worse first; the grid the view wants on top. A grid the view wants that misses tiles, after a pan or a zoom, brings the stand-ins back.
- A tile's `key` names its pixels: grid, place in the grid and version. Its `clip` is the whole device pixels it alone covers, from grid lines that both neighbors round the same way, so tiles of a layer neither overlap nor leave cracks; at the canvas's edge, only those whose centers its texture covers. Its `dest` is where the whole texture lies, gutter included: whole pixels 1:1, fractional while stretched. Its `pixels` are a shared buffer, with a flag that says whether every pixel is opaque.
- `filter` says how to sample a layer: `exact` 1:1; `nearest` with the view and the layer both at 100% or above; `trilinear` where the layer is shrunk; `linear` otherwise.

**Presenter contract**

- Pull, do not get pushed: the core only signals that a newer frame exists, and the presenter asks for the latest frame once per display refresh. Frames nobody drew are never queued.
- Keep one texture per tile key, for the tiles the frame lists and those in `keep`; drop the rest.
- Make the glass's texture at once, as it is small, and the layers' in the order `Frame::order` gives, what shows now or next first. Until the frame is complete, within a budget of bytes per refresh, the rest waiting for a later one, so one refresh never carries the whole viewport; a complete frame's all at once, as nothing stands in under its grid, which shows whole in that refresh. An opaque tile's texture is made in a format that says so, so the GPU skips what it hides.
- Draw the layers `Frame::shown` gives, back to front, each tile within its clip and sampled as its layer's filter says; a tile without a texture yet leaves what lies under it showing. Under a tile that is not opaque, lay the checkerboard within the clip first, in whole copies from `checker.origin` at whole device pixels.
- While the view is still, a top layer whose grid the last draw drew nothing of waits, the layers under it showing, until it can show whole (`Frame::shown`). A grid on screen is never hidden for something blurrier.
- With transparency effects on, draw each chrome surface in its own color and the glass stretched over it by that surface's share ([0015](decisions/0015-transparency-effects.md)); never blur in the presenter.
- Stroke overlay shapes with the styles below; draw ruler ticks and labels with the native text renderer.
- Report viewport size, scale factor and display profile, and forward input, the end of a gesture included. Nothing else.

**Overlay styles** (fixed, so every platform looks the same)

| Style | Rendering |
|---|---|
| `selection-outline` | 1 device pixel, alternating black and white dashes of 4, the dash phase advancing with time; still under reduced motion |
| `pixel-grid` | 1 device pixel, low-contrast lines between document pixels, sent only at the zoom where the grid applies |
| `handle` | 7x7 device-pixel square, white fill, black 1-pixel border |
| `guide` | 1 device pixel, solid, the guide color |
| `tool-outline` | 1 device pixel, black with a white 1-pixel halo (brush cursor, transform box) |
| `shade` | Fill at 50% black (outside the crop rectangle) |
| `working` | An animated soft gradient with fine grain over the region a job works on; it carries the job's state, so the effect can change between preparing and running. Under reduced motion it is a still tint. Each platform implements this one effect to the same description |

Text never appears inside the canvas in M1; labels belong to rulers and native panels. This keeps a text engine out of the core until text layers.

## 6. Platform services

Traits the interface implements and registers at start-up. The core never touches the system directly.

| Service | Provides |
|---|---|
| Files | Byte source and sink for a user-chosen location; display name; a token to reopen it; atomic replace |
| Directories | Config, data, cache, scratch |
| Clipboard | Image read and write |
| Display | Per view: size, scale factor, color profile |
| Clock | Monotonic time |
| Environment | Locale and text direction; light or dark; contrast preference; reduced motion; text scale; the system accent color. Reported at start and whenever one changes |

## 7. Text, shortcuts, layout, errors

- **Translations:** Fluent catalogs in `locales/<tag>/`, owned by the core. View state carries finished strings of a `Text` type that can only be built from a message id. Numbers and units are formatted in the core.
- **Shortcuts:** a keymap of context, chord and command id, with defaults as data, user overrides and conflict detection. Interfaces send the physical and the logical key; the core decides ([0018](decisions/0018-tool-keys.md)).
- **Interface layout:** the core defines two layouts as data, desktop and mobile, selected by the window's size class ([0009](decisions/0009-shared-layout-native-materials.md)). An interface reports its window size, and the core answers with the layout. An Android app in a large or desktop-style window gets the desktop layout with Material controls, and must then meet desktop expectations too: hover, context menus, keyboard shortcuts, several windows. The desktop layout ([0010](decisions/0010-desktop-workspace.md)) lists the bars and the dock: its columns on all four sides of the documents, each side in screen order, each column holding the tools (one or two lanes) or groups of panels ([0011](decisions/0011-the-dock.md)). The core owns the writing direction and the counting: in a right-to-left language the columns at the sides trade places, and a column above or below the documents runs from the right, which the core publishes as the column's course for the interface to lay its bar, groups and foot out along. The sides at the window's left and right run its full height; those above and below the documents run between them. What is shared is data: placement, order, and the dock's sizes. How a region is built is each toolkit's own. Only the desktop layout exists before M3.
- **Command registry:** id, name and description messages, default shortcut, enabled predicate. Menus, shortcut help, accessibility names and the later command palette read it.
- **Errors:** typed, each with a message id and arguments for the user and a diagnostic form for the log.
- **Panics** in the actor or a worker are caught at the thread boundary, logged with a backtrace, and reported to the interface as a fatal notice; they never vanish silently.

## 8. Testing

| Kind | What it checks | Reference |
|---|---|---|
| Unit and property tests | Kernels, tile store, parsers | A slow reference implementation written from the specification text |
| Golden images | Compositor and viewport output | Stored images with a tolerance, and a reason for every update |
| Corpus render | Real files render correctly | The composite embedded in each file |
| Corpus round-trip | Open then save is identical; open, edit, save changes only the edit | Byte comparison; structural comparison |
| Cross-reader | Files Photolith writes are valid for others | An independent open-source reader, run in a Python virtual environment kept out of the repository |
| Fuzz | Parsers never crash or hang | |
| Headless scenarios | Commands produce the right view state | Assertions through the serialized facade |
| Window pixels | The window looks right at four display scales | `cargo xtask exact-pixels` in the screenshot container ([0024](decisions/0024-screenshot-container.md)) |
| Portability | The core still builds for Windows, Android and the web target | `cargo check` for those targets in the full check |

The corpus has three tiers ([0008](decisions/0008-test-documents.md)): synthetic files the tests build byte by byte; files generated by open-source tools that write the format; and small files authored in other editors, one feature each. Only the third tier's embedded composites are the fidelity reference.

## 9. Development environment

- **Toolchain on the machine, pinned by the repository** ([0020](decisions/0020-toolchain-and-ci-image.md)). `rustup` reads the Rust version, components and check targets from `rust-toolchain.toml`; `Cargo.lock` fixes dependencies; `cargo xtask setup` installs the cargo-based tools at pinned versions and reports anything missing.
- **GTK from the distribution:** the GTK interface builds against the distribution's GTK 4 and libadwaita development packages.
- **CI is the reference.** It runs `cargo xtask check` in a pinned image defined in `tools/ci/`.
- **Release builds** are made by Flatpak builder against the GNOME runtime, offline, from sources generated from the lockfile. That build catches anything depending on the host's own libraries.
- **Other platforms** build on their own systems: Windows on a Windows machine and in a CI job, Android with its SDK and NDK.

## 10. Preferences and state

Three kinds of stored data, kept apart because they have different owners and lifetimes ([0016](decisions/0016-settings.md), [0012](decisions/0012-workspace-files.md)).

| Kind | File | Location | Exported |
|---|---|---|---|
| Preferences: choices the user made | `settings.toml` | Config directory | Yes |
| Shortcut overrides | `keymap.toml` | Config directory | Yes |
| Workspace: where the tools and panels stand | `workspace.toml` | Config directory | Yes |
| Named workspaces (later) | `workspaces/<name>.toml`, `workspace.toml`'s form plus a name | Config directory | Yes, each alone or all with the settings |
| Machine state: window size, column and group sizes, recent files, per-display profile choice | `state.toml` | State or data directory | No |
| Per-document local settings (what the file format cannot hold) | One small file per document identity | Data directory | No |
| Presets and assets (brushes, swatches, gradients; later) | One file per item | Data directory | Later, as part of the same export |

Rules for every file:

- Human-readable TOML with a `version` field. Loading runs migrations from the stored version to the current one, in order; each migration is a tested function. Versions stay at 1 until the first release.
- Keys the running version does not know are kept and written back, so an older build does not destroy a newer build's settings.
- Only values that differ from the default are written, in a stable key order, so files can be compared and kept under version control.
- Written atomically, and only when something changed.
- Each file kind has a check that runs after the migrations. A file that fails it is damaged: it is kept aside as `<name>.damaged`, the user is told, and the defaults are used.
- `workspace.toml` is all or nothing: an unknown panel, edge or key makes the whole arrangement unusable. Anything new it can name (a panel, an edge, a kind of column) therefore raises its version once releases exist, so an older build leaves the file alone. Sizes in `state.toml` stand under the first panel of their part, are clamped on reading, and are ignored when invalid.
- No absolute paths, credentials or identifiers in exported files.
- Code reads preferences through narrow typed accessors grouped by area; nothing reads the raw file.

Export, import and reset (commands `settings.export`, `settings.import`, `settings.reset`):

- **Export** writes one file: a header (format version, app version) followed by the chosen sections (preferences, shortcuts, workspace, the named workspaces). A single named workspace also exports and imports alone.
- **Import** validates, migrates, shows what would change, lets the user choose replace or merge per section, backs up the current files, then applies.
- **Reset** restores the defaults for one section or all, after the same backup.
- **Across platforms:** an export from any platform imports on any other. A setting only one toolkit can honor travels along but applies only there.

A preference is added in one place: its key, type, default, range, the message ids for its label and description, whether the description shows under the label, and its place. The table is nested by category and group, as the window shows them. The preferences window, the export and the documentation are generated from that table.

## 11. Appearance

Each interface uses its platform's own controls, typography and spacing, in the newest design language the platform offers in a stable release, bounded by what the platform floor and the packaging runtime ship ([0009](decisions/0009-shared-layout-native-materials.md)). What the app sets itself is the color around the work ([0014](decisions/0014-themes-and-accents.md)):

- **Interface theme: a gray palette** (Black, Dark, Gray, Light) or **System**, which hands colors and light or dark to the platform. The interface sets its toolkit's dark or light mode to match the palette; the system's light or dark setting is never followed otherwise.
- **Accent:** the platform's by default, or one of a fixed palette, the same everywhere.
- **Tokens, one file.** Every palette, the accent palette, the status and layer label colors, the canvas surround and overlays, the checkerboard and the transparency shares live in `design/tokens/tokens.toml`. Lines, shadows, corners and spacing of native surfaces and controls are each platform's and never tokens. On GTK they come from libadwaita's style classes, and the few of its metrics Photolith's own pieces line up with are named in `apps/linux/src/metrics.rs`. The dock's sizes are layout data in the core (`DockSizes`). The core publishes on the `appearance` topic exactly the values that apply now, and each interface's adapter maps them onto its toolkit at run time (libadwaita CSS variables, WinUI theme resources, a Compose `ColorScheme`). No generated files.
- **Custom-drawn parts** (rulers, the canvas surround, the color field, later the curves and gradient editors) draw from tokens only; the system accent comes in the environment report.
- No literal color, font or metric in interface code beyond the toolkit's defaults; `cargo xtask literals` checks it.

### Design language

The main window's rules are the same on every platform; each platform supplies the controls, their sizes, and the values the rules name. GTK's values are in brackets: libadwaita's, named in `apps/linux/src/metrics.rs`. The surfaces themselves are in [0013](decisions/0013-window-surfaces.md).

- **One gap, one owner.** One gap (the platform's toolbar spacing [6]) parts everything on the background from its neighbors: panel from panel, a panel from the window's edge, a bar's controls from the panels, the controls of one bar from the next. The layout that places the panels keeps it: the full gap between panels and at a bare edge, none beside a bar, whose own padding provides it. A bar pads the gap on every side, so its controls stand a gap from the window's edge and their rounded corners are concentric with the window's (window 15 = control 9 + gap 6). Nothing inside a panel adds space outside it. A resize handle lies in the gap it resizes across.
- **Inside a panel, separators, not space.** A column's parts are parted by the platform's separator: its bar, then its tools and their foot (colors, quick mask, screen mode), its groups, or its folded groups' icons. A separator between open groups is also their resize handle. The dock builds every column's structure (parts, separators, scrolling); the tool strip is content only.
- **One row.** Every bar and panel head is one row high [40]: the platform's standard control [34] with padding above and below [3, libadwaita's compact bars]. Icon buttons are one square everywhere, tools, folded panels and fold buttons alike, and stay in place when a column folds or opens; a strip of them is as wide as a row is high. A bar that holds no control yet is still a row high.
- **Radii are concentric.** Panels and the canvas round as the platform's card [12]: its control radius [9] plus the padding. Controls keep the platform's own radius. A panel keeps everything it holds to its rounded corners [`overflow: hidden` on every panel].
- **Bars run the window's whole width.** The header, the options bar and the status bar each span the window at its side, a row high whatever they hold, so nothing below or above them moves as their content comes and goes. The panels lie between them.
- **Alignment.** Controls on the background line up with the panels' edges; content inside a panel is inset by the padding on every side. A stock control that keeps a wider inset of its own is brought to the padding [the tab bar's 5, by CSS margins].
- **Scrolling.** A strip of buttons (the tool slots, a folded column's icons) shows no scroll bar, which would lie over its buttons and take their clicks. It scrolls by wheel, touch and focus, and the platform's edge shade marks an end while more lies past it [libadwaita's undershoot]. Content (a panel's list, the canvas) keeps its scroll bars.
- **Grip and fold button.** A column's bar keeps its fold button at the window's edge, where it stands folded or open, and the grip at its other end, in a square a control's size; never in the middle.
- **Lines.** No line under the header or between bars; separators only inside panels.
- **Colors to choose from** stand side by side, wrapping where they do not fit [`AdwWrapBox`]: each a round color inside a round button a control's size, framed so white and black read on any surface. The system's own color is a framed icon. The chosen one carries a check mark in the accent at the corner; to assistive technology they are radio buttons. The core says what each looks like (`ColorLook`).

### Icons and fonts

- One icon set on every platform ([0017](decisions/0017-icons.md)). Sources are SVG files under `design/icons/` with a manifest: name, origin (upstream name and version, or "original"), license. Company logos are never included. Icons take their color from the theme; none carries a color of its own. An icon that must face the other way in right-to-left languages, such as a tool slot's corner mark, has a second source named `<icon>-rtl` with its right-to-left form, which each platform shows in the icon's place where text runs right to left; on GTK the icon theme picks it by itself.
- Interface text uses the platform's font, so it follows the user's size and script settings. Fonts for document text are decided with text layers: a small bundled set under open font licenses, so documents render the same everywhere.

## 12. Web build (after the first release)

A fourth thin interface at `editor.photolith.org`, static files only ([0019](decisions/0019-platforms-and-distribution.md)). No web work happens before M2; until then its constraints apply.

- **Shape:** the core compiled to WebAssembly and run in a worker; a web interface that sends commands and renders view state exactly as the native ones do; the tile presenter drawing to a canvas.
- **Appearance:** the web has no native look, so it takes the gray palettes and the accent from the tokens as style-sheet variables, without the System theme.
- **For speed:** vector instructions in the WebAssembly build; worker threads for tile work where the page is cross-origin isolated, with a single-threaded fallback; tiles handed to the presenter without copying; the origin-private file system as the scratch store; streaming compilation, compressed assets and a service worker, so the app loads fast and runs offline after the first visit.
- **Constraints that hold already:** the core compiles for the web target (the portability check); no assumption of a 64-bit address space; no direct use of threads, clocks or files outside the platform services; the actor can be driven by the host.
- **Known limits:** memory near 4 GB per page on browsers without the newer memory model, so document size is bounded; threads need response headers some static hosts cannot set; system fonts are not readable; opening and saving local files differs by browser.
- **Fully local still holds:** the site serves the program; documents never leave the browser.

## 13. Responsiveness

Every action should feel immediate. These rules make that true by construction; the targets are what measurements are checked against.

**Rules**

1. **The interface thread only forwards input and draws.** No file access, no pixel work, no waiting on the core.
2. **A command handler never does slow work.** It changes state, starts jobs, and returns in well under a millisecond: one actor handles everything in order, so one slow handler delays every pan, stroke and click behind it. A development build times every handler and logs any that exceeds the budget.
3. **Slow work runs on the worker pool from immutable snapshots** and can be cancelled. A newer request for the same thing cancels the older one (a second zoom step, a newer slider position).
4. **Interactive work outranks background work.** Visible viewport tiles and the stroke in progress come first; thumbnails, off-screen mip levels, history trimming and encoding come after.
5. **Superseded input is merged, never queued:** pan and zoom deltas, hover, slider drags, repeated key commands. Brush samples are the exception and are never dropped.
6. **Cost follows the screen, not the document:** composite at the level being viewed (section 4), produce only visible tiles, recomposite only dirty regions, reuse the caches below and above the active layer.
7. **Pixels cross boundaries by reference.** Tiles are shared buffers end to end; only small descriptions are ever serialized.
8. **Nothing unbounded.** Queues between interface and core are bounded; history and caches live inside the memory budget; thumbnails are debounced while a stroke or drag is in progress.
9. **Freeing is work too.** Dropping a large history entry or a closed document releases gigabytes; it happens off the actor.
10. **Failure stays local.** A panic in a job fails that job; allocation sizes that come from a file or from user input use fallible allocation, so running out of memory is an error message, not an abort; no lock is held while calling into a platform service or an interface callback.

**Targets**

| Interaction | Target |
|---|---|
| Command handler | Under 1 ms |
| Pan | Follows the pointer in the same or the next refresh |
| Zoom step | Stretched image at once; sharp image within about 100 ms on a 4K viewport |
| Continuous zoom (pinch, touchpad, a spin of the wheel) | A new image every refresh while it moves; sharp image within about 100 ms of its end on a 4K viewport |
| Brush stroke, pointer to pixel | Under about 30 ms on desktop |
| Slider drag (opacity, blend mode) | A new image every refresh on a 4K viewport |
| Undo, redo | Next refresh for the visible area |
| Opening a large document | First image within about 2 seconds when a stored composite exists |
| Any job | Visible state change within 100 ms of starting; cancel takes effect within 100 ms |

A measurement states the machine it ran on (processor, memory, graphics, display size and scale) and the build profile, and uses generated reference documents (`cargo xtask sample`), so anyone can repeat it.

Where lag most likely comes from, in the order to check: a handler doing work inline; texture creation on the interface thread after a zoom; compositing at full resolution when a lower level would do; thumbnails regenerating during a stroke; freeing memory on the actor.

## 14. Plugins (later)

No plugin work happens before M2; nothing built earlier may rule out this shape.

- Plugins are third-party. The project does not vet, license or answer for them. The app's guarantees (no network, no telemetry) describe the app, not code a user chooses to add, and installing a plugin says so.
- Plugins add no controls to the toolbox, menus or panels. They live in one separate place in the interface that lists what each installed plugin offers.
- A plugin offers commands and operations. Their parameters use the same form description that preferences, tool options and filter dialogs use, so the interface is rendered natively on every platform without the plugin drawing anything.
- A plugin command declares its target (selected layers or the whole document) and where the result goes (in place, a new layer above, a new layer on top).
- A plugin follows the metadata preference like the rest of the app.
- What keeps this possible, and is worth doing anyway: built-in tools, operations, formats and commands register in tables with no private back door; one form description for every set of parameters; operations are pure functions of parameters and a region.
- Open: how plugin code is isolated and run, and whether a bundle may carry its own model. A document layer made by a plugin that is no longer installed opens through the unsupported-layer path.
- Models are files the user imports, following instructions in the app; the app never downloads anything.

## 15. The file format

What is known about PSD and PSB, the reader's and writer's rules, and how compatibility is measured are in [format.md](format.md).
