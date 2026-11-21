// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The options bar across the window: the tool in use, whose options come
//! with the tools.

use adw::prelude::*;
use photolith::ToolsState;

use crate::icon;
use crate::style::class;

pub(crate) struct OptionsBar {
    widget: gtk::Box,
    tool: gtk::Image,
    name: gtk::Label,
}

impl OptionsBar {
    pub(crate) fn new() -> Self {
        let tool = gtk::Image::new();
        let name = gtk::Label::builder().css_classes(["heading"]).build();
        // a compact bar under the header, its controls lined up with the
        // header's
        let widget = gtk::Box::builder()
            .css_classes(["toolbar", class::COMPACT_BAR])
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .build();
        widget.append(&tool);
        widget.append(&name);
        Self { widget, tool, name }
    }

    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.widget
    }

    /// Shows the tool in use.
    pub(crate) fn show_tool(&self, state: &ToolsState) {
        let active = state
            .slots
            .iter()
            .flat_map(|slot| &slot.tools)
            .find(|entry| Some(entry.tool) == state.active);
        self.tool
            .set_icon_name(active.map(|entry| icon::named(&entry.icon)).as_deref());
        self.name
            .set_label(active.map_or("", |entry| entry.name.as_str()));
    }
}
