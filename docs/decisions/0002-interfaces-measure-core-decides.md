# An interface measures, then asks the core's rules

Status: accepted

Some of what the core decides (decision 0009) depends on sizes and positions that only a toolkit knows. For these the facade offers rules: pure functions of published state and of what an interface measured, plain data in and out, with no state and no callbacks that carry logic. They are in `core/app/src/layout/` unless named otherwise:

- where a dragged dock part lands and the mark that shows it, from the measured shape of a column or of the stage (`LayoutState::landing_in_column`, `landing_on_stage`);
- what a drag shows (`LayoutState::chip`);
- a dock size kept to its limits and the room there is (`DockSizes::kept`);
- how an open column shares its length (`share_length`);
- a typed zoom (`ZoomChange::typed`, in `core/app/src/command.rs`);
- whether the document answers a key, so that no widget around it takes the key as well (`KeyPress::answered_by_document`, in `core/app/src/keymap.rs`);
- which layers of a canvas frame a presenter draws and which textures it makes first, from the grids it drew last and a lookup of the textures it holds (`Frame::shown`, `Frame::order`, `Frame::whole`, in `core/render/src/frame.rs`).

`tabs_width` and `fit_tabs` are helpers, not rules: they serve an interface whose tabs shorten and then move into a drop-down, and one that uses its toolkit's own tab control needs neither.

Controls that act are published like menu items: each column's bar button (`toggle`: icon, name, command) and the menus of the resize handles (`resize`), whose items ask the interface to measure the largest size the part fits first. The command carries it with the step, and the core takes the step from the size it holds, so no step is lost while the window lays out.

## Why

A shared rule written in one toolkit's code would be written again, slightly differently, in the next.

## Consequences

- The icons of fixed controls, such as a group's menu button, are named in the interface until a second interface needs them.
