# An interface measures, then asks the core's rules

Status: accepted

Some of what the core decides (decision 0009) depends on sizes and positions that only a toolkit knows. For these the facade offers rules: pure functions of published state and of what an interface measured, plain data in and out, with no state and no callbacks that carry logic:

- where a dragged dock part lands and the mark that shows it, from the measured shape of the dock (`LayoutState::landing`, in `core/app/src/layout/landing.rs`);
- whether a dock part that is resized turns into its other form (`turns`, in `core/app/src/layout.rs`);
- which preferences a search finds (`PreferencesState::search`, in `core/app/src/topics.rs`);
- a typed zoom (`ZoomChange::typed`, in `core/app/src/command.rs`);
- whether the document answers a key, so that no widget around it takes the key as well (`KeyPress::answered_by_document`, in `core/app/src/keymap.rs`);
- which layers of a canvas frame a presenter draws and which textures it makes first, from the grids it drew last and a lookup of the textures it holds (`Frame::shown`, `Frame::order`, `Frame::whole`, in `core/render/src/frame.rs`).

Controls that act are published like menu items: their icon, name, state and the command they send, on the page shown without a document too.

## Why

A shared rule written in one toolkit's code would be written again, slightly differently, in the next.

## Consequences

- The icons of fixed controls, such as a group's menu button, are named in the interface until a second interface needs them.
