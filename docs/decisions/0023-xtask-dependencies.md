# The project's tooling is one xtask with few dependencies

Status: accepted

Every project command is `cargo xtask`. It uses the standard library, except for the icon pipeline's crates (`kurbo`, `i_overlay`, `roxmltree`) and `toml`, which are never dependencies of the app. Its `layering` command enforces the whole crate diagram from one table: a crate may depend only on what lies below it, and an interface crate only on the facade. `check --fast` leaves out the full build, the license audit and the portability check. `check --without-names` is the explicit way to run without the banned-names list, and it says so in its output.

## Why

- The tool that audits dependencies should need almost none to audit.
- A dependency in the wrong direction, such as the format crate using the document crate, is legal for cargo and would otherwise go unnoticed.
