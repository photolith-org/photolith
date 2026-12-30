# Expected behavior

What the app does, as the user sees it, through the first prototype (M1). Where a number or rule is a choice of this project, it says "chosen"; those change by decision, not in passing. Everything else follows long-standing convention among professional image editors and each platform's interface guidelines. A mismatch between the app and this file is fixed in the code, or this file is changed by decision first.

**(M1)** marks what applies to the prototype only and is expected to relax later.

## 1. Documents and windows

- The window starts with the industry-standard workspace, so habits carry over ([0010](decisions/0010-desktop-workspace.md)):
  - the menus File, Edit, Image, Layer, Type, Select, Filter, View, Window, Help, never folded into one button;
  - the tool strip at the start side of the document, in grouped slots, in one column or two, with the foreground and background colors after the tools;
  - at its end side, a narrow column of panels folded to icons (History), then the open column: Color, Swatches, Gradients, Patterns; Properties, Adjustments; Layers, Channels, Paths;
  - every other panel in the Window menu. What is not built yet is shown but unavailable, with a tooltip saying so.
- The dock of tools and panels is arranged alike on every platform, and an arrangement can be carried from one to another. Where everything else stands is each platform's own ([0009](decisions/0009-shared-layout-native-materials.md)); on Linux ([0013](decisions/0013-window-surfaces.md)):
  - the menu bar and the name of the document in front are at the top of the window, with the documents' tabs under them once more than one is open;
  - under these, across the whole width, a panel shows the active tool and its options. It is always there and does not move with the dock;
  - the status bar at the foot, across the whole width, is there as long as the window and shows the zoom and the document's size. The zoom opens the presets and a field for a percentage: Enter applies it, Escape leaves the zoom as it was, and both give the keyboard back to what had it;
  - the canvas has scroll bars along its edges.
- However narrow a column, every tab of a group can be reached, and the panel in front keeps its tab. A strip of buttons too long for the window scrolls and shows that more lies past its end.
- Panels can be rearranged in every direction ([0011](decisions/0011-the-dock.md)): a panel by its tab or icon, a group by its header, a column by the handle across its end, dropped into a group or between its tabs, above or below a group, against either edge of a column, or against any side of the documents to start a column there. Every side takes columns, the tool strip is a column like the others, and every move also has a menu way without dragging. Widths and heights follow the boundary dragged between them, or the arrow keys on it. Pulled narrow enough, a column of panels folds to icons, the tools go from two columns to one, and a group shows its tabs alone; pulled back, they open again. A press on a column's handle and a double-click on a group's header do the same. Panels close and reopen from the Window menu; Window > Reset Workspace brings back the default.
- Several documents can be open, one tab each, in one window. A tab is one view of one document. A document that is open alone has no tab, as the window's title names it. Tabs can be put in another order by dragging, and each has a menu that closes documents.
- The top of the window shows the name of the file in front, and the app's name when none is open. The tab and the window's title show the file name, and a marker while there are unsaved changes.
- With nothing open, the window shows an empty state: open, new, recent files.
- A file has its place from the moment it is asked for, in the order of asking. If that takes more than a second, its tab spins and a bar with the document's name shows how far it is, or that it is at work while that is unknown; closing it cancels it. One that does not open gives way to the document that was in front.
- Opening a file that is already open, or opening, switches to its tab.
- The window opens at the size it had when it was closed.
- The app runs as one instance: launching it again, or opening a file from the file manager, uses the running instance.
- Dropping a file on the window opens it.

## 2. Opening

Files are recognized by content, never by extension.

| What is opened | Result |
|---|---|
| A PSD that can be rendered fully | An editable document |
| A PSD with layers that cannot be rendered yet (adjustments, effects, text, shapes, embedded documents, vector masks) | Editable. Those layers are listed with their kind and marked unsupported; one that carries a stored image is shown through it. A standing notice says the document is not fully rendered, and a view switch shows the composite stored in the file |
| A PSD in a depth or color mode outside scope **(M1: anything but 8-bit RGB)** | Opens **view-only**: the stored composite is shown, layers are listed, editing commands are disabled, and the notice says why. **(M1)** The image is shown for RGB, grayscale, indexed and bitmap files at any depth; for other color modes only when a correct conversion is possible, and otherwise the notice says the image cannot be displayed yet |
| A PSD whose stored composite is marked not authoritative | Treated as having no stored composite: never shown as the document's image, never trusted as a reference |
| A PSD that cannot be rendered and has no stored composite | Opens with what can be shown, and a notice; never a blank window without explanation |
| A damaged or truncated file | An error naming the problem. Nothing opens. No crash, no hang |
| A file whose decoded size exceeds the memory budget **(M1: no scratch file yet)** | Refused before decoding, with the estimated need and the limit |
| PNG, JPEG, WebP | A new single-layer document that keeps the image's name; it has no file of its own until saved as PSD |

- Work that takes more than a second shows how far it is, and it can be cancelled from its start. A cancelled open leaves no trace.
- A bottom layer without a transparency channel is the background layer: opaque and fixed in place. Commands that need transparency or movement first offer to turn it into a normal layer.

## 3. Saving and exporting

| Command | Behavior |
|---|---|
| Save | A document that came from a PSD is written back to the same place. Any other document goes to Save As |
| Save As | Asks for a place; the name ends in `.psd`; the new file becomes the document's file |
| Export | Writes a copy in another format. It never changes the document's file, name or unsaved state |

- A save is all or nothing. If it fails, the previous file is intact and the error says what went wrong.
- If the file changed on disk since it was opened, saving asks first: overwrite, save as, cancel.
- Quitting waits for a running save to finish.
- Save is unavailable when there is nothing to save.
- Saving works from a snapshot: editing can continue, and edits made meanwhile leave the document marked unsaved.
- Data that is not understood is written back. A file opened and saved without edits is byte-identical.
- The stored composite and thumbnail are refreshed when visible content changed.
- **A document that is not fully rendered** keeps its original stored composite as long as nothing visible changed. If visible content did change, a correct composite cannot be produced: the file is written with its "composite is not authoritative" flag set, and the user is told once that previews in other programs may be stale until the file is saved there again.
- Metadata follows the preference: keep what the file has (the default), strip it, or add the app's information ([0007](decisions/0007-metadata.md)). The default adds nothing.
- A view-only document cannot be saved; Export is available.

## 4. Closing and quitting

- Closing a document with unsaved changes asks: save, discard, cancel. Quitting with several lists them and asks once.
- **(M1)** There is no autosave or crash recovery, and the list of limitations says so plainly.

## 5. Undo and history

- One gesture is one entry: a stroke, a slider drag, a move, a transform. A run of arrow-key nudges is one entry.
- Undoable: every change to the document, including selection changes.
- Not undoable: zoom and pan, tool choice and tool options, the panel layout, preferences.
- Layer visibility is not a history entry by default, following convention; a preference makes it one. It still marks the document unsaved.
- The History panel lists entries with localized labels. Clicking one jumps to it; acting after a jump discards the entries after it.
- Default limits (chosen): 50 entries or the memory budget, whichever is reached first; the oldest entries go first, silently.
- History is per document, survives saving, and ends when the document closes.

## 6. View

- Zoom range 1% to 6400% (chosen). Keyboard zoom moves through fixed stops and keeps the view's center fixed; wheel, touchpad and pinch zoom keep the point under the pointer fixed.
- The wheel scrolls up and down, with Ctrl sideways, and with Alt it zooms by 10% a notch; Shift takes bigger steps, a screenful a notch or, with Alt, the next zoom stop. A two-finger scroll on a touchpad answers to the same keys but Shift, zooming continuously with Alt; a pinch zooms. The preference to zoom with the scroll wheel, off by default, swaps scrolling and zooming: with it on, Alt with the wheel scrolls, and Ctrl and Alt with it scroll sideways ([0030](decisions/0030-wheel-and-touchpad.md)).
- Page Up and Page Down scroll a screenful, as Shift with the wheel does, and with Ctrl sideways; with Shift they scroll 10 document pixels, in whole device pixels and at least one. These steps, and Shift's screenful with the wheel, stop where the canvas's edge meets the view's, and move nothing along an axis on which the canvas fits. Home and End bring the canvas's top-left and bottom-right corners to the view's, along each axis on which the canvas does not fit. These keys answer while the document has the keyboard, and none of them is a history entry.
- A drag pans with the Hand tool, or with Space held in any tool; the middle button does not pan.
- Fit shows the whole canvas; 100% shows exactly one document pixel per device pixel.
- At 100% and above, pixels are shown unfiltered, and a pixel grid appears from 800% (chosen). Below 100% the image is filtered.
- The view can be panned past the canvas's edge, but some canvas always stays visible.
- Transparency shows as a checkerboard. The area around the canvas is a neutral tone of the interface theme's palette, in keeping with the window, never a fixed gray that clashes with it.
- Rulers run along the top and left in document pixels, with the origin at the top-left corner.
- View state belongs to the tab. It is not saved in the file and never marks the document unsaved.

## 7. Layers

- A new layer is transparent, goes above the selected layer, is named by a localized numbered pattern, and becomes selected.
- A document always has at least one layer; deleting the last one is unavailable.
- Opacity and fill are shown in percent.
- Several layers can be selected; commands apply to all of them where that makes sense, and are unavailable otherwise.
- Locks are honored: a pixel-locked layer refuses painting, a position-locked one refuses moving. The refusal is a brief message, not silence.
- Painting on a hidden layer or on a group is refused with a brief message.
- **Unsupported layers** can be shown, hidden, renamed, reordered, duplicated and deleted. They cannot be painted on, moved, transformed or merged, because their preserved data would no longer match. Convert to Pixels is an explicit command that warns the original data will be dropped, and is available only when the layer carries a stored image.
- Merging and flattening produce exactly what was on screen. They are unavailable when an involved layer cannot be rendered.

## 8. Selection

- A selection limits painting, filling and moving to itself. No selection means the whole canvas.
- The outline is animated and stays visible on any image.
- A selection survives tool changes and is part of undo.
- **(M1)** Selections are not stored in the file.

## 9. Tools

- Escape cancels the gesture in progress. Enter commits a pending crop or transform.
- Changing tools with a crop or transform pending asks: apply, cancel, keep editing.
- Modifier keys mean the same everywhere: constrain proportions or angle; act from the center; reposition while dragging; add to or subtract from a selection.
- Painting is clipped to the canvas and to the selection, and goes to the mask when the mask is the target.
- The cursor shows the brush at its real size.
- There is a foreground and a background color. One key swaps them and one resets them to black and white; the eyedropper sets the foreground color, or the background color with a modifier.
- Fill and clear act on the selection, or on the whole layer when nothing is selected.
- A tool is chosen by its letter, on any keyboard layout ([0018](decisions/0018-tool-keys.md)). Single-key tool shortcuts are off while a text field has focus. Holding a tool key switches temporarily and returns on release.
- Gated tools appear in their place, unavailable, with a tooltip saying they are not available in this version.

## 10. Messages, notices, long work

- An error says what happened and what can be done, in the user's language. No bare codes. Nothing fails silently.
- Recoverable problems appear as brief messages; questions that need a choice are dialogs; standing conditions (not fully rendered, view-only, no color profile) stay in the status bar until they no longer apply.
- Long work shows progress and can be cancelled; a cancelled operation leaves the document as it was.
- Work on a document shows in its tab, so that several can go on side by side.
- Reading and writing a file is told apart from work on the image, such as a filter or a transform, as both can go on at once. The first shows with the document's name. The second shows its name, how far it is, and a way to cancel it.
- Long work always says what stage it is in (for example preparing, then working), not just that something is happening. While it works on part of the canvas, that part shows a soft animated effect, or a still tint with reduced motion on. The rest of the app stays usable.
- Nothing the user does freezes the window. Panning, zooming and switching tabs keep working while a document opens, saves or is being processed.
- If the core fails unexpectedly, the user is told, with the location of the log. The app does not vanish.

## 11. Preferences

- Changes apply at once; nothing needs a restart unless the setting says so.
- Interface theme ([0014](decisions/0014-themes-and-accents.md)): Black (for OLED screens), Dark (the default), Gray (middle gray around the image) or Light, the same on every platform, then System. A theme covers every part of the app; controls stay native, and only the accent carries color.
- The app never follows the system's light or dark setting, except under the System theme, which hands colors and light or dark to the platform. It is offered, not the default.
- Accent color: the system's by default. One of a fixed set of colors can be chosen instead, the same set on every platform; white is in it and shows as black on light themes.
- The preferences show one category's settings at a time, each with a short name and, only where the name does not say it, one short line under it ([0016](decisions/0016-settings.md)). Themes are shown as small pictures of the window, accents as their colors, side by side, and the chosen one has a ring. Typing searches the names and descriptions, and leaves the categories that hold what is searched for.
- Preferences can be exported to one file, imported from one, and reset, whole or by section. Import shows what will change before applying, and keeps a backup of the previous state. An export from any platform imports on any other; a setting only one toolkit has is kept but applies only there.
- Shortcuts and where the panels stand are part of the export. Window geometry, panel sizes, recent files and per-display choices are not: they describe this machine.

## 12. Keyboard, accessibility, language

- Every command and control is reachable from the keyboard; focus is always visible; every control has an accessible name and a tooltip with its shortcut.
- Every entry of a menu has a letter of its own that chooses it, as far as its name has one to spare. The core picks it, and a translation can name another; each platform marks and reads it its own way.
- Every drag has a way without dragging.
- The app follows the system's contrast setting, reduced-motion setting and text scale; light or dark only under the System theme (section 11).
- State is never shown by color alone.
- All text is translatable; numbers and units follow the locale; in right-to-left languages panels mirror and the canvas does not.

## 13. Privacy

- No network access of any kind. No telemetry.
- Logs stay on the machine and contain no image content.
- The recent-files list can be cleared.
