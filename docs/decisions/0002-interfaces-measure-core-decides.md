# Interfaces measure; the core's rules decide

Status: accepted

Besides its entry points, the facade offers rules: pure functions of published state and of what an interface measured, plain data in and out, with no state and no callbacks that carry logic. Every interface calls the same code, so a drop, a size or a typed value comes out the same on every platform.

The rules, in `core/app/src/layout/` unless named otherwise:

- where a dragged dock part lands and the mark that shows it, from a measured column shape, the documents' bounds or the stage's shape (`LayoutState::landing_in_column`, `landing_by_documents`, `landing_on_stage`);
- what a drag shows (`LayoutState::chip`);
- a dock size kept to its limits and the room there is (`DockSizes::kept`);
- how a group's row of tabs fits its width (`tabs_width`, `fit_tabs`);
- how an open column shares its length (`share_length`);
- a typed zoom (`ZoomChange::typed`, in `core/app/src/command.rs`);
- whether the document answers a key, so that no widget around it takes the key as well (`KeyPress::answered_by_document`, in `core/app/src/keymap.rs`);
- which layers of a canvas frame a presenter draws and which textures it makes first, from the grids it drew last and a lookup of the textures it holds (`Frame::shown`, `Frame::order`, `Frame::whole`, in `core/render/src/frame.rs`).

Controls that act are published like menu items: each column's bar button (`toggle`: icon, name, command) and the menus of the resize handles (`resize`), whose items ask the interface to measure the largest size the part fits first. The command carries it with the step, and the core takes the step from the size it holds, so no step is lost while the window lays out.

## Why

Rules written in one toolkit's code would be written again, slightly differently, in the next. Measuring is the only thing that has to happen in the interface, because only the toolkit knows its widgets' sizes.

## Consequences

- An interface keeps only measuring, how a menu opens, and the icons of fixed controls; those icons become core data when the second interface needs them.
- GTK drop targets never nest: GTK hands each move of a drag to every target from the widget under the pointer up and takes the last answer, so an outer target would hide an inner one's mark.
