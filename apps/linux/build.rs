// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compiles the app's resources: its icons, stylesheet and templates.

fn main() {
    glib_build_tools::compile_resources(
        &["data/icons", "../../design/logo"],
        "data/icons.gresource.xml",
        "icons.gresource",
    );
    glib_build_tools::compile_resources(&["data"], "data/ui.gresource.xml", "ui.gresource");
}
