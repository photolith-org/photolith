// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The colors under the tools, as image editors stand them: the foreground
//! swatch at the top left, the background swatch behind it toward the
//! bottom right, the button that swaps them in the corner above and the one
//! that resets them in the corner below, all in a square of one size,
//! however the strip runs or however short it is.

use adw::prelude::*;
use gtk::{gdk, glib};
use photolith::{ControlEntry, Foot, SwatchEntry};

use crate::icon;
use crate::style::class;

mod imp {
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    #[derive(Default)]
    pub(crate) struct ColorsLayout;

    #[glib::object_subclass]
    impl ObjectSubclass for ColorsLayout {
        const NAME: &'static str = "PhotolithColorsLayout";
        type Type = super::ColorsLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for ColorsLayout {}

    impl LayoutManagerImpl for ColorsLayout {
        /// Either way, two and a half corners: each swatch a corner and a
        /// half, overlapping the other by half a corner.
        fn measure(
            &self,
            widget: &gtk::Widget,
            _orientation: gtk::Orientation,
            _for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let side = side(widget);
            (side, side, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let corner = corner(widget);
            let side = side(widget).min(width).min(height);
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

    fn side(widget: &gtk::Widget) -> i32 {
        corner(widget) * 5 / 2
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

/// The colors of `foot`.
pub(crate) fn colors(foot: &Foot) -> gtk::Widget {
    let layout: ColorsLayout = glib::Object::new();
    let colors = gtk::Box::builder().layout_manager(&layout).build();
    colors.append(&swatch(&foot.background));
    colors.append(&swatch(&foot.foreground));
    colors.append(&corner_button(&foot.swap));
    colors.append(&corner_button(&foot.reset));
    colors.upcast()
}

/// A block of the color `srgb`, framed so white and black both read on any
/// palette, and clipped to the corners the style class `shape` rounds.
pub(crate) fn block(srgb: [u8; 3], shape: &str) -> gtk::Picture {
    let texture = gdk::MemoryTexture::new(
        1,
        1,
        gdk::MemoryFormat::R8g8b8,
        &glib::Bytes::from(&srgb),
        srgb.len(),
    );
    gtk::Picture::builder()
        .paintable(&texture)
        .content_fit(gtk::ContentFit::Fill)
        .can_shrink(true)
        .css_classes(["frame", shape])
        .overflow(gtk::Overflow::Hidden)
        .build()
}

/// A swatch: a button filled with its color.
fn swatch(entry: &SwatchEntry) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&block(entry.srgb, class::SWATCH))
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
