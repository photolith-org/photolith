# The lint set: Clippy's pedantic group, without exclusions

Status: accepted

Clippy's `all` and `pedantic` groups, plus `cognitive_complexity`, are warnings, and the check denies warnings. These restriction lints are denied: `dbg_macro`, `expect_used`, `print_stderr`, `print_stdout`, `todo`, `unwrap_used`; tests may unwrap and expect. `unsafe_code` is forbidden until a crate is designated for it, and `missing_docs` is on. A function takes at most five arguments.

## Why

Choosing exclusions before code shows a lint to be noise would be guessing.

## Consequences

- A pedantic lint is excluded only by a decision that gives the reason, once real code shows it is noise.
- A crate inherits all the workspace's lints or none, and `forbid` cannot be relaxed by an attribute. When the first crate is designated for `unsafe`, the workspace level becomes `deny`, with `#![forbid(unsafe_code)]` in every other crate.
