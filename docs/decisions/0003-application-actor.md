# One application actor, split by area into child modules

Status: accepted

The application's actor is one type. `core/app/src/application.rs` keeps its inputs, its state and the types it holds, construction, command dispatch, ids, notices and rejections, saving, the commands and the menu. Child modules each hold one area as an `impl Application` block: `documents.rs` (opening as a job, switching, closing, the documents and status topics), `views.rs` (zoom, panning, input on a view, tiles), `preferences.rs` (preferences, appearance, the environment) and `dock.rs` (the workspace and the tools).

## Why

The actor's state has one owner by design. Separate structs would need the whole state passed around or shared; child modules split the code without splitting the owner.

## Consequences

- The data types stay in the parent, so their fields stay private; a method another area calls is `pub(super)`.
- A new area gets its own child module.
