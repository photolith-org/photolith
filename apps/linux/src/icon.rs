// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Names of the project's icons as GTK finds them in the app's resources.

/// The GTK name of `icon` from the project's set. Prefixed as `cargo xtask
/// icons` writes them, so a name the system's theme also has still shows
/// ours.
pub(crate) fn named(icon: &str) -> String {
    format!("photolith-{icon}-symbolic")
}
