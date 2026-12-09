// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Foreground and background color swatches with swap and reset buttons.

use adw::prelude::*;
use gtk::{gdk, glib};
use photolith::{Foot, SwatchEntry};

use crate::style::class;
use crate::toolstrip::control_button;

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
        /// Total side is 2.5x corner size: two 1.5x swatches overlapping by 0.5x.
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
            let (left, top) = ((width - side) / 2, (height - side) / 2);
            let swatch = side - corner;
            // the mirror image in right-to-left text: the foreground in the top right corner
            let mirrored = widget.direction() == gtk::TextDirection::Rtl;
            let mut children =
                std::iter::successors(widget.first_child(), gtk::Widget::next_sibling);
            let mut place = |across: i32, down: i32, size: i32| {
                let across = if mirrored {
                    side - across - size
                } else {
                    across
                };
                if let Some(child) = children.next() {
                    let area = gtk::Allocation::new(left + across, top + down, size, size);
                    child.size_allocate(&area, -1);
                }
            };
            // Child order, with each child's corner in left-to-right: background, foreground,
            // swap (top-right), reset (bottom-left).
            place(corner, corner, swatch);
            place(0, 0, swatch);
            place(swatch, 0, corner);
            place(0, swatch, corner);
        }
    }

    fn side(widget: &gtk::Widget) -> i32 {
        corner(widget) * 5 / 2
    }

    /// Corner size is the largest dimension of the swap and reset buttons (children 3 and 4).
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
    pub(crate) struct ColorsLayout(ObjectSubclass<imp::ColorsLayout>)
        @extends gtk::LayoutManager;
}

pub(crate) fn colors(foot: &Foot) -> gtk::Widget {
    let layout: ColorsLayout = glib::Object::new();
    let colors = gtk::Box::builder().layout_manager(&layout).build();
    colors.append(&swatch(&foot.background));
    colors.append(&swatch(&foot.foreground));
    for corner in [&foot.swap, &foot.reset] {
        let button = control_button(corner);
        button.add_css_class(class::TIGHT);
        colors.append(&button);
    }
    colors.upcast()
}

/// 1x1 solid color picture framed for contrast and clipped by `shape`.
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

fn swatch(entry: &SwatchEntry) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&block(entry.srgb, class::SWATCH))
        .css_classes(["flat", class::TIGHT])
        .tooltip_text(entry.tooltip.as_str())
        .sensitive(entry.available)
        .focus_on_click(false)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
    button
}
