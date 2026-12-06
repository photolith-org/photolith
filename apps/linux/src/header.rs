// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The header bar: the menu bar at its start and the app's name in the
//! middle, as a desktop app's title bar has them.

use crate::menu::Menu;

pub(crate) struct Header {
    widget: adw::HeaderBar,
    title: adw::WindowTitle,
}

impl Header {
    pub(crate) fn new(menu: &Menu) -> Self {
        let title = adw::WindowTitle::new("", "");
        let widget = adw::HeaderBar::builder().title_widget(&title).build();
        widget.pack_start(menu.bar());
        Self { widget, title }
    }

    pub(crate) fn widget(&self) -> &adw::HeaderBar {
        &self.widget
    }

    /// Shows the app's name.
    pub(crate) fn set_title(&self, name: &str) {
        self.title.set_title(name);
    }
}
