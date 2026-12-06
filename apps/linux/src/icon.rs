// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! GTK icon-name helper for bundled project icons.

/// Prefixed by `cargo xtask icons` to avoid colliding with system theme icons.
pub(crate) fn named(icon: &str) -> String {
    format!("photolith-{icon}-symbolic")
}
