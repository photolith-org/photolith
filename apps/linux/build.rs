// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Bundles the app's icons, made by `cargo xtask icons` and, for the app's
//! own, `cargo xtask logo`, into its resources.

fn main() {
    glib_build_tools::compile_resources(
        &["data/icons", "../../design/logo"],
        "data/icons.gresource.xml",
        "icons.gresource",
    );
}
