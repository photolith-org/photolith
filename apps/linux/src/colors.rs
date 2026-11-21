// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The colors under the tools, as image editors stand them: the foreground
//! swatch at the top left, the background swatch behind it toward the
//! bottom right, the button that swaps them in the corner above and the one
//! that resets them in the corner below, all in a square as wide as the
//! strip gives.

use std::cell::Cell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib};
use photolith::{ControlEntry, Foot, SwatchEntry};

use crate::icon;
use crate::style::class;

mod imp {
    use super::Cell;
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    pub(crate) struct ColorsLayout {
        /// The way the strip runs; the square is as long as the strip is
        /// thick, up to its natural size.
        pub(super) runs: Cell<gtk::Orientation>,
    }

    impl Default for ColorsLayout {
        fn default() -> Self {
            Self {
                runs: Cell::new(gtk::Orientation::Vertical),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ColorsLayout {
        const NAME: &'static str = "PhotolithColorsLayout";
        type Type = super::ColorsLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for ColorsLayout {}

    impl LayoutManagerImpl for ColorsLayout {
        fn request_mode(&self, _widget: &gtk::Widget) -> gtk::SizeRequestMode {
            match self.runs.get() {
                gtk::Orientation::Vertical => gtk::SizeRequestMode::HeightForWidth,
                _ => gtk::SizeRequestMode::WidthForHeight,
            }
        }

        /// Across the strip, room for both corner buttons, so the square
        /// never widens it; along it, as long as it is given across, up to
        /// three corners.
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let corner = corner(widget);
            let least = 2 * corner;
            if orientation == self.runs.get() && for_size >= 0 {
                let side = for_size.clamp(least, 3 * corner);
                (least, side, -1, -1)
            } else {
                (least, least, -1, -1)
            }
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let corner = corner(widget);
            let side = width.min(height);
            let (x, y) = ((width - side) / 2, (height - side) / 2);
            let swatch = side - corner;
            let mut children =
                std::iter::successors(widget.first_child(), gtk::Widget::next_sibling);
            let mut place = |x: i32, y: i32, size: i32| {
                if let Some(child) = children.next() {
                    child.size_allocate(&gtk::Allocation::new(x, y, size, size), -1);
                }
            };
            // in order: behind, in front, swap above, reset below
            place(x + corner, y + corner, swatch);
            place(x, y, swatch);
            place(x + swatch, y, corner);
            place(x, y + swatch, corner);
        }
    }

    /// The size of a corner: the larger of the two buttons there, either
    /// way, as they are the third and fourth children.
    fn corner(widget: &gtk::Widget) -> i32 {
        std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
            .skip(2)
            .flat_map(|button| {
                [gtk::Orientation::Horizontal, gtk::Orientation::Vertical]
                    .map(|way| button.measure(way, -1).1)
            })
            .max()
            .unwrap_or_default()
    }
}

glib::wrapper! {
    /// Lays out the colors: two swatches corner to corner, a small button
    /// in each free corner.
    pub(crate) struct ColorsLayout(ObjectSubclass<imp::ColorsLayout>)
        @extends gtk::LayoutManager;
}

/// The colors of `foot` in a strip running `runs`.
pub(crate) fn colors(foot: &Foot, runs: gtk::Orientation) -> gtk::Widget {
    let layout: ColorsLayout = glib::Object::new();
    layout.imp().runs.set(runs);
    let colors = gtk::Box::builder().layout_manager(&layout).build();
    colors.append(&swatch(&foot.background));
    colors.append(&swatch(&foot.foreground));
    colors.append(&corner_button(&foot.swap));
    colors.append(&corner_button(&foot.reset));
    colors.upcast()
}

/// A swatch: a button filled with its color, framed so white and black
/// both read on any palette.
fn swatch(entry: &SwatchEntry) -> gtk::Button {
    let texture = gdk::MemoryTexture::new(
        1,
        1,
        gdk::MemoryFormat::R8g8b8,
        &glib::Bytes::from(&entry.srgb),
        entry.srgb.len(),
    );
    let fill = gtk::Picture::builder()
        .paintable(&texture)
        .content_fit(gtk::ContentFit::Fill)
        .can_shrink(true)
        .css_classes(["frame"])
        .build();
    let button = gtk::Button::builder()
        .child(&fill)
        .css_classes(["flat", class::TIGHT])
        .tooltip_text(entry.tooltip.as_str())
        .sensitive(entry.available)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
    button
}

/// A small icon button for a corner of the swatches.
fn corner_button(entry: &ControlEntry) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon::named(&entry.icon))
        .css_classes(["flat", class::TIGHT])
        .tooltip_text(entry.tooltip.as_str())
        .sensitive(entry.available)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
    button
}
