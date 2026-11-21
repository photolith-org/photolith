// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The header bar: the menu bar and the app's name, centered. When the
//! window is too narrow for the menus beside a centered name, the bar
//! folds into one menu button. Two header bars, one shown at a time, so the
//! wide one can always be measured.

use adw::prelude::*;

use crate::menu::Menu;

pub(crate) struct Header {
    widget: adw::BreakpointBin,
    wide: adw::HeaderBar,
    narrow: adw::HeaderBar,
    titles: [adw::WindowTitle; 2],
    fold: adw::Breakpoint,
}

impl Header {
    pub(crate) fn new(menu: &Menu) -> Self {
        let titles = [adw::WindowTitle::new("", ""), adw::WindowTitle::new("", "")];
        // the name stays in the middle; the bar folds before pushing it
        let wide = adw::HeaderBar::builder()
            .title_widget(&titles[0])
            .centering_policy(adw::CenteringPolicy::Strict)
            .build();
        wide.pack_start(menu.bar());
        let narrow = adw::HeaderBar::builder().title_widget(&titles[1]).build();
        narrow.pack_start(menu.button());
        let pages = gtk::Stack::builder().hhomogeneous(false).build();
        pages.add_child(&wide);
        pages.add_child(&narrow);
        let widget = adw::BreakpointBin::builder().child(&pages).build();
        let fold = adw::Breakpoint::new(narrower_than(0));
        fold.add_setter(&pages, "visible-child", Some(&narrow.to_value()));
        widget.add_breakpoint(fold.clone());
        Self {
            widget,
            wide,
            narrow,
            titles,
            fold,
        }
    }

    pub(crate) fn widget(&self) -> &adw::BreakpointBin {
        &self.widget
    }

    /// Shows the app's name.
    pub(crate) fn set_title(&self, name: &str) {
        for title in &self.titles {
            title.set_title(name);
        }
        self.fit();
    }

    /// Folds the bar where the wide header no longer fits at its natural
    /// width, which keeps the name centered; call when the menus or the
    /// name changed.
    pub(crate) fn fit(&self) {
        let (_, needed, _, _) = self.wide.measure(gtk::Orientation::Horizontal, -1);
        self.fold.set_condition(Some(&narrower_than(needed)));
        // the narrow header always fits; the bin may be as small as it
        let (width, _, _, _) = self.narrow.measure(gtk::Orientation::Horizontal, -1);
        let (height, _, _, _) = self.narrow.measure(gtk::Orientation::Vertical, -1);
        self.widget.set_width_request(width);
        self.widget.set_height_request(height);
    }
}

/// The condition for a width under `width` pixels.
fn narrower_than(width: i32) -> adw::BreakpointCondition {
    adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        f64::from(width - 1),
        adw::LengthUnit::Px,
    )
}
