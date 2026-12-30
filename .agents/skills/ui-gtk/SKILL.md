---
name: ui-gtk
description: Changes the Linux interface in apps/linux, built with GTK 4 and libadwaita, covering layout, styles, design tokens, icons, focus, keyboard use and accessibility, checked with screenshots. Use for any change to what the GTK window shows or how it responds.
---

# Change the GTK interface

The interface shows what the core publishes, the way libadwaita apps do, and sends commands. What has to be the same on every platform is decided in the core first and published; how GTK shows it is decided here (decision 0009).

## How it fits together

- `application.rs` holds the core and is the only way to it: `send`, `input` and `key` go in, `read` looks at what is published. `Window::update` (`window.rs`) gives each changed topic to the part that shows it, usually through its `show`.
- The comment at the top of each file says what it does. Read it before adding a file.
- **Start from the stock way.** Use a stock widget, its style classes and its behavior. Something of the app's own needs a reason the stock one cannot meet, written where it stands. Check that a widget, and each method called, exists in the pinned bindings (`cargo doc`).
- A part with a fixed structure is a template in `data/ui/`; one that the core's data shapes is built in code.
- **Measure, then ask.** Where something the core decides depends on a size or a position, measure it and call the core's rule: where a dragged part lands (`LayoutState::landing`), a typed zoom (`ZoomChange::typed`). A control that acts comes from the core like a menu item: its icon, name, keys, and the command it sends or the dialog it opens (`Ask`).
- Change widgets in place. Rebuild them only when what they are built from has changed: a rebuild closes open menus and loses the focus. The dock keeps each column, group and panel by its id and moves it whole.

## Looks

- **Look at GNOME's own apps first.** For a part that they have too (a header, a sidebar, tabs, preferences, controls over an image), take the widget and the layout they use. The window is a canvas in a frame of one surface (decision 0013): the dock's sides are libadwaita's sidebars, a line inside a panel, between columns or groups, stops short of its sides, and a panel's content stands on the column itself, without a card.
- **Colors come from the design tokens, sizes from libadwaita.** Lines, shadows, corners and spacing are libadwaita's: use its style classes (`toolbar`, `linked`, `flat`) before adding a rule. A length of the app's own goes in `data/style.css`, the only place for one, and no color goes there, only libadwaita's variables. `data/theme.css` makes all of those from the theme's few surfaces; a color that GTK alone needs is made there too. One that every platform needs is a role of every theme in `design/tokens/tokens.toml`, a tone of the palette; the core's tests check its contrast.
- **Icons come from the project's set.** Add the drawing and its entry in `design/icons/manifest.toml`, run `cargo xtask icons`, and name it through `icon::named`.
- `css_classes` in a builder replaces the classes GTK gave the widget. Call `add_css_class` on a window, an icon button, or anything else that needs its own.
- The dock comes in reading order and GTK mirrors it, so no box sets a text direction; only the canvas does, as it never mirrors. What GTK leaves alone is mirrored by hand: the app's own container (`dock/split.rs`), a popover's side (`Side::toward_documents`), and positions given to the core (`turned` in `dock/drag.rs`).

## A widget of the app's own

Build it as GNOME's apps build theirs; themes, screen readers and test tools rely on it. The stock structure around it comes first: a side panel is known by its `AdwOverlaySplitView`, the main content by its place directly under an `AdwToolbarView`, never by a name of the app's. Then a CSS name, a template for its fixed parts, an accessible role, class bindings and widget actions. When unsure, look up how one of those apps does the same thing.

## Before working around GTK

Read [pitfalls.md](pitfalls.md): GTK and libadwaita behavior that is easy to get wrong, from builder traps to drag and drop, scrolling and screenshots. Add to it when another turns up.

## Keyboard and accessibility

- **Every control has a name** (`Property::Label`), and a tooltip if it shows only an icon. When several have the same name, describe each with what it is for (`Property::Description`).
- **Every action works from the keyboard.** If it takes a drag, it also needs a way for the pointer without one. Popovers that open on request use a `GtkPopoverBin`, which adds the menu keys.
- **Go through the window with the Tab key.** `grab_focus` working, or a widget being focusable, does not mean Tab stops there: it skips an empty `gtk::Box`. To list the stops, call `child_focus(gtk::DirectionType::TabForward)` on the window from temporary code until it comes round.
- **The document holds the keyboard.** A button on a bar or in a panel takes no focus when clicked (`focus_on_click(false)`), so Space and tool keys still reach the document, and Tab still stops on it. A press on the canvas focuses it. After a menu closes, the focus returns to what had it before, not to the menu's button as GTK 4 does (`keep_keyboard_through_menus` in `window.rs`); a popover holding a menu closes with it (`cascade-popdown`). The canvas shows its focus only when Tab brought it there: a document that opens has the keyboard, and needs no ring to say so.
- **A scroll area that takes the focus needs a name** and a role that can have one. If everything in it takes the focus itself, make the area not focusable.
- The focus is always visible, and nothing is shown by color alone.

## Look at it

Take a screenshot and look at it:

```sh
cargo xtask ui-shot --size 1280x900 --open <file> --arrange <steps>
```

It needs Podman, and shows nothing on the desktop. `--scale` sets the display's scale. The steps are in `STEPS` in `devtools.rs`; add one if the change cannot be reached otherwise. `set:<key>=<value>` sets a preference first, such as `set:appearance.theme=light`, `preferences:<category>` opens the preferences at a category's page, such as `preferences:tools`, and `right-to-left` turns the window around as a right-to-left language would. The font and the way it is drawn differ from a desktop's.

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
| A color, font or size written out in code or a template, a color or font in the style sheet | `cargo xtask literals`, part of the check |
| One that comes through a constant or a variable, or a length in `style.css` libadwaita has a class for | **Nothing.** Look for it in the diff |
| A token in only one of `tokens.toml` and `appearance.rs` | `the_token_file_has_every_palette_accent_and_status` |
| Icons that were not made again | The check's `icons` step |
| A blurred, moved or stretched canvas | `cargo xtask exact-pixels`, and the `window` job in CI. If the default layout changes, check that `AREA` in `xtask/src/exact_pixels.rs` is still inside the canvas |
| A name, a Tab stop, visible focus, a way without a drag, or a good look | **Nothing.** Check them yourself |

When finished, say what was checked and what was not. Real key presses, pointer drags and screen readers can only be checked by hand.
