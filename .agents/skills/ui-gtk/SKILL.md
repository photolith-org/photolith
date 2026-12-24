---
name: ui-gtk
description: Changes the Linux interface in apps/linux, built with GTK 4 and libadwaita, covering layout, styles, design tokens, icons, focus, keyboard use and accessibility, checked with screenshots. Use for any change to what the GTK window shows or how it responds.
---

# Change the GTK interface

The interface shows what the core publishes, the way libadwaita apps do, and sends commands. What has to be the same on every platform is decided in the core first and published; how GTK shows it is decided here (decision 0009).

## How it fits together

- `bridge.rs` is the only code that talks to the core. `Window::update` (`window.rs`) gives each changed topic to the module that shows it, usually through its `show`.
- The comment at the top of each file says what it does. Read it before adding a file.
- Use a stock widget if there is one. Check that it, and each method called, exists in the pinned bindings (`cargo doc`).
- **Measure, then ask.** Where something the core decides depends on a size or a position, measure it and call the core's rule: where a dragged part lands (`LayoutState::landing_in_column`), a dock size (`DockSizes::kept`), how an open column shares its length (`share_length`), a typed zoom (`ZoomChange::typed`). A control that acts comes from the core like a menu item: its icon, name, keys, and the command it sends or the size it asks the interface to measure first (`Ask`).
- Change widgets in place. Rebuild them only when what they are built from has changed: a rebuild closes open menus and loses the focus. The dock puts the focus back after one (`Dock::focus` and `Dock::grab`).

## Looks

- **Colors come from the design tokens, sizes from libadwaita.** Lines, shadows and corners are libadwaita's: use its style classes (`card`, `toolbar`, `linked`) instead of drawing them. A size that must line up with libadwaita's own controls is named once in `metrics.rs`, with where its stylesheet sets it. The dock's sizes are the core's (`DockSizes`). A new color is a role of every theme in `design/tokens/tokens.toml`, a tone of the palette, which `style.rs` maps onto libadwaita's variable; the core's tests check its contrast.
- **Each part takes libadwaita's surface for its role.** The header is the toolbar view's bar; the options and status bars stand on the window's ground with no background of their own; a panel takes `class::PANEL`, the sidebar's colors; the canvas takes `class::CANVAS`, the theme's surround. With transparency effects on, the backdrop draws the ground's, the header's and the panels' surfaces in libadwaita's colors, and over each the core's glass by that surface's share from the transparency tokens (`backdrop.rs`); their own widgets are clear then. Nothing is blurred in the interface, and no color is painted that is not a token.
- **Icons come from the project's set.** Add the drawing and its entry in `design/icons/manifest.toml`, run `cargo xtask icons`, and name it through `icon::named`.
- `css_classes` in a builder replaces the classes GTK gave the widget. Call `add_css_class` on a window, an icon button, or anything else that needs its own.
- The dock comes in reading order and GTK mirrors it, so no box sets a text direction; only the canvas does, as it never mirrors. What GTK leaves alone is mirrored by hand: the app's own layout managers, a popover's side (`Flank::toward_documents`), and positions given to the core (`from_start` in `dock.rs`).

## Before working around GTK

Read [pitfalls.md](pitfalls.md): GTK and libadwaita behavior that is easy to get wrong, from builder traps to drag and drop, scrolling and screenshots. Add to it when another turns up.

## Keyboard and accessibility

- **Every control has a name** (`Property::Label`), and a tooltip if it shows only an icon. When several have the same name, describe each with what it is for (`Property::Description`).
- **Every action works from the keyboard.** If it takes a drag, it also needs a way for the pointer without one. Menus that open on request use `context::opens`, which adds the menu keys.
- **Go through the window with the Tab key.** `grab_focus` working, or a widget being focusable, does not mean Tab stops there: it skips an empty `gtk::Box`. To list the stops, call `child_focus(gtk::DirectionType::TabForward)` on the window from temporary code until it comes round.
- **The document holds the keyboard.** A button on a bar or in a panel takes no focus when clicked (`focus_on_click(false)`), so Space and tool keys still reach the document, and Tab still stops on it. A press on the canvas focuses it, and a popover gives the focus back to where it was when it opened, not to its button as GTK 4 does (`return_focus_from_popovers` in `window.rs`); a popover holding a menu closes with it (`cascade-popdown`). The chrome covers the canvas's edges, so its focus ring is drawn on the surround, and only when a key brought the focus there.
- **A scroll area that takes the focus needs a name** and a role that can have one. If everything in it takes the focus itself, make the area not focusable.
- The focus is always visible, and nothing is shown by color alone.

## Look at it

Take a screenshot and look at it:

```sh
cargo xtask ui-shot --size 1280x900 --open <file> --arrange <steps>
```

It needs Podman, and shows nothing on the desktop. `--scale` sets the display's scale. The steps are in `STEPS` in `devtools.rs`; add one if the change cannot be reached otherwise. `set:<key>=<value>` sets a preference first, such as `set:appearance.theme=light` or `set:appearance.transparency=on`, `preferences:<category>` opens the preferences at a category's page, such as `preferences:tools`, and `right-to-left` turns the window around as a right-to-left language would. The font and the way it is drawn differ from a desktop's.

The pull request shows the window before and after the change. Build the app on `main` with `cargo build --locked --package photolith-gtk --features devtools`, copy `target/debug/photolith-gtk` where the next build leaves it alone, such as `target/before/`, and take the same shot with it through `--app`: the same size, file and steps. A close-up of the part that changed, cropped from both, shows the difference best.

To use the desktop instead, which shows a window for a moment, run the app with its own empty settings folders, so the user's own are neither read nor changed:

```sh
mkdir -p target/shot/config target/shot/state
XDG_CONFIG_HOME=$PWD/target/shot/config XDG_STATE_HOME=$PWD/target/shot/state \
  cargo run -p photolith-gtk --features devtools -- \
  --screenshot target/shot/window.png --size 1280x900
```

Look at a narrow window too. Check large text and a right-to-left language if the change could affect them; `LC_ALL=ar_AE.utf8 LANGUAGE=ar` gives the latter where that locale is installed.

**Never run `dbus-run-session` on a desktop.** It starts a second set of the desktop's services, which can unmount folders the first set provides and other apps use.

## What catches a missed step

| Missed | Caught by |
|---|---|
| A color, font or size written out where it is used | `cargo xtask literals`, part of the check |
| One that comes through a constant or a variable outside `metrics.rs` | **Nothing.** Look for it in the diff |
| A token in only one of `tokens.toml` and `appearance.rs` | `the_token_file_has_every_palette_accent_and_status` |
| Icons that were not made again | The check's `icons` step |
| A blurred, moved or stretched canvas | `cargo xtask exact-pixels`, and the `window` job in CI. If the default layout changes, check that `AREA` in `xtask/src/exact_pixels.rs` is still inside the canvas |
| A name, a Tab stop, visible focus, a way without a drag, or a good look | **Nothing.** Check them yourself |

When finished, say what was checked and what was not. Real key presses, pointer drags and screen readers can only be checked by hand.
