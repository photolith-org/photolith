// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Window header bar holding the menu bar and app title.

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

    pub(crate) fn set_title(&self, name: &str) {
        self.title.set_title(name);
    }
}
