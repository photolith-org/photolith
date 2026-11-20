// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Bundles the app's icons, made by `cargo xtask icons`, into its resources.

fn main() {
    glib_build_tools::compile_resources(
        &["data/icons"],
        "data/icons.gresource.xml",
        "icons.gresource",
    );
}
