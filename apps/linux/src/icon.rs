// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The project's icons by their names in GTK.

/// Prefixed by `cargo xtask icons` to avoid colliding with system theme icons.
pub(crate) fn named(icon: &str) -> String {
    format!("photolith-{icon}-symbolic")
}

/// Shows `icon` in `image`, which would load the one it has anew.
pub(crate) fn show(image: &gtk::Image, icon: &str) {
    let name = named(icon);
    if image.icon_name().as_deref() != Some(name.as_str()) {
        image.set_icon_name(Some(&name));
    }
}
