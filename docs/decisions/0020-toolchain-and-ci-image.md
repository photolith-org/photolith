# A pinned host toolchain, and CI in a pinned image

Status: accepted

There is no development container. `rustup` installs Rust in the home folder, pinned by `rust-toolchain.toml`, together with its components and check targets. The distribution supplies the GTK 4 and libadwaita development packages. The toolchain is Rust 1.98.0, and the workspace's minimum Rust version is 1.98. Both rise only when the Flatpak SDK's Rust extension does. The Windows check target is `x86_64-pc-windows-msvc`.

CI runs the same check in an image and is the reference. The image is defined in `tools/ci/Containerfile`: Fedora pinned by digest, `rustup` pinned by checksum, the toolchain from `rust-toolchain.toml`, and the tools at the versions in `xtask`'s table, which a test keeps equal. It is published to the GitHub container registry under a tag that is a hash of its input files, and built only when that tag does not exist.

## Why

- The host's GTK matches the shipping runtime, and the language server and the app's window work directly, without wrappers.
- An image built once per definition gives every run the same tools.
- A minimum Rust version above the Flatpak SDK's would break the offline Flatpak build.

## Consequences

- Prefer pure-Rust dependencies, and no git dependencies.
- A check that passes locally and fails in CI is a local problem.
