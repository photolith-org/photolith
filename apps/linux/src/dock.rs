// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The panel dock, built from libadwaita's own widgets as the core arranges
//! it: columns of panel groups, each group's tabs over the panel in front.
//! A column folded to icons opens each panel in a popover beside it.

use std::cell::RefCell;

use adw::prelude::*;
use photolith::{ColumnEntry, Fold, GroupEntry, LayoutState, PanelEntry, Side};

pub(crate) struct Dock {
    widget: gtk::Box,
    /// The parts as wide as they ask: folded columns and separators.
    natural: RefCell<Vec<gtk::Widget>>,
    /// How many columns are open.
    open: RefCell<i32>,
}

impl Dock {
    pub(crate) fn new() -> Self {
        let widget = gtk::Box::builder()
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        // the core already ordered the columns for the writing direction
        widget.set_direction(gtk::TextDirection::Ltr);
        Self {
            widget,
            natural: RefCell::default(),
            open: RefCell::default(),
        }
    }

    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.widget
    }

    /// Rebuilds the columns as `layout` has them, on `side` of the
    /// documents, at `sizes`.
    pub(crate) fn show(&self, layout: &LayoutState, side: Side, sizes: Sizes) {
        while let Some(child) = self.widget.first_child() {
            self.widget.remove(&child);
        }
        let mut natural: Vec<gtk::Widget> = Vec::new();
        let mut open = 0;
        // columns are listed from the documents outward
        let toward_documents = match side {
            Side::Left => gtk::PositionType::Right,
            _ => gtk::PositionType::Left,
        };
        let columns: Vec<&ColumnEntry> = match side {
            Side::Left => layout.dock.iter().rev().collect(),
            _ => layout.dock.iter().collect(),
        };
        for (index, column) in columns.into_iter().enumerate() {
            if index > 0 {
                let separator = gtk::Separator::new(gtk::Orientation::Vertical);
                self.widget.append(&separator);
                natural.push(separator.upcast());
            }
            match column.fold {
                Fold::Open => {
                    open += 1;
                    self.widget
                        .append(&open_column(&column.groups, &layout.unavailable, sizes));
                }
                Fold::Icons => {
                    let strip = icon_column(&column.groups, layout, sizes, toward_documents);
                    self.widget.append(&strip);
                    natural.push(strip.upcast());
                }
            }
        }
        self.natural.replace(natural);
        self.open.replace(open);
    }

    /// The width the dock takes: each open column `width`, each folded one
    /// as wide as its icons. Measured once the dock is in the window.
    pub(crate) fn width(&self, width: i32) -> i32 {
        let natural: i32 = self
            .natural
            .borrow()
            .iter()
            .map(|part| part.measure(gtk::Orientation::Horizontal, -1).1)
            .sum();
        *self.open.borrow() * width + natural
    }
}

/// The dock's sizes from the layout tokens, in pixels.
#[derive(Clone, Copy)]
pub(crate) struct Sizes {
    /// The width of an open column, and of a panel opened from an icon.
    pub(crate) width: i32,
    /// The starting height of each group but a column's lowest.
    pub(crate) group_height: i32,
}

/// Groups stacked in panes, so their heights can be changed; the lowest
/// takes what the window gains, as the layers group should.
fn open_column(groups: &[GroupEntry], unavailable: &photolith::Text, sizes: Sizes) -> gtk::Widget {
    let mut below: Option<gtk::Widget> = None;
    for group in groups.iter().rev() {
        let widget = tab_group(group, unavailable);
        below = Some(match below {
            None => widget,
            Some(below) => gtk::Paned::builder()
                .orientation(gtk::Orientation::Vertical)
                .start_child(&widget)
                .end_child(&below)
                .position(sizes.group_height)
                .resize_start_child(false)
                .shrink_start_child(false)
                .shrink_end_child(false)
                .build()
                .upcast(),
        });
    }
    let column = below.unwrap_or_else(|| gtk::Box::new(gtk::Orientation::Vertical, 0).upcast());
    column.set_width_request(sizes.width);
    column
}

/// One group: GTK's own tabbed container, its tabs over the panel in front.
fn tab_group(group: &GroupEntry, unavailable: &photolith::Text) -> gtk::Widget {
    let tabs = gtk::Notebook::builder()
        .scrollable(true)
        .show_border(false)
        .vexpand(true)
        .build();
    for panel in &group.panels {
        let tab = gtk::Label::new(Some(panel.name.as_str()));
        let page = tabs.append_page(&content(panel, unavailable), Some(&tab));
        if panel.panel == group.front {
            tabs.set_current_page(Some(page));
        }
    }
    tabs.upcast()
}

/// A folded column: each panel's icon, opening the panel beside the column.
fn icon_column(
    groups: &[GroupEntry],
    layout: &LayoutState,
    sizes: Sizes,
    toward: gtk::PositionType,
) -> gtk::Box {
    let strip = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["toolbar"])
        .build();
    for (index, group) in groups.iter().enumerate() {
        if index > 0 {
            strip.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        for panel in &group.panels {
            let heading = gtk::Label::builder()
                .label(panel.name.as_str())
                .css_classes(["heading"])
                .build();
            let body = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .width_request(sizes.width)
                .height_request(sizes.group_height)
                .build();
            body.append(&heading);
            body.append(&content(panel, &layout.unavailable));
            let popover = gtk::Popover::builder()
                .child(&body)
                .position(toward)
                .build();
            let button = gtk::MenuButton::builder()
                .icon_name(icon(panel))
                .tooltip_text(panel.name.as_str())
                .popover(&popover)
                .build();
            button.update_property(&[gtk::accessible::Property::Label(panel.name.as_str())]);
            strip.append(&button);
        }
    }
    strip
}

/// What a panel shows. None is built yet, so each says so.
fn content(panel: &PanelEntry, unavailable: &photolith::Text) -> gtk::Widget {
    adw::StatusPage::builder()
        .icon_name(icon(panel))
        .description(unavailable.as_str())
        .css_classes(["compact"])
        .vexpand(true)
        .build()
        .upcast()
}

/// The panel's icon from the app's bundled set.
fn icon(panel: &PanelEntry) -> String {
    format!("{}-symbolic", panel.icon)
}
