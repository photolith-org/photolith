// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Under the chrome: the documents, drawn as they are, or with transparency
//! effects on, blurred where the chrome lies over them and sharp in the
//! clear part. One drawing of the documents feeds both, so the blur runs on
//! without a seam under every part of the chrome; and GSK, which knows how
//! far a blur reaches, redraws it wherever the image changed. CSS
//! `backdrop-filter` does neither: each widget blurs only what lies under
//! itself, and GTK 4.24 redraws its blur offset by the widget's position,
//! which leaves trails as the image moves.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, graphene, gsk};

use crate::canvas::{narrow, rect};

/// The clear part of the canvas, in the backdrop's pixels, and the radius
/// of its corners at the top and at the foot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Clear {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) top: i32,
    pub(crate) bottom: i32,
}

impl Clear {
    /// Where the blur goes on a backdrop `width` by `height`: above and
    /// below the clear part whole across, so they hold its rounded corners,
    /// and beside it between them. Empty bands are left out.
    fn bands(self, width: i32, height: i32) -> Vec<[i32; 4]> {
        let (upper, lower) = (self.y + self.top, self.y + self.height - self.bottom);
        let between = (lower - upper).max(0);
        let right = self.x + self.width;
        [
            [0, 0, width, upper],
            [0, lower, width, height - lower],
            [0, upper, self.x, between],
            [right, upper, width - right, between],
        ]
        .into_iter()
        .filter(|[_, _, wide, high]| *wide > 0 && *high > 0)
        .collect()
    }

    /// The clear part with its rounded corners.
    fn rounded(self) -> gsk::RoundedRect {
        let corner = |radius: i32| {
            let radius = narrow(f64::from(radius));
            graphene::Size::new(radius, radius)
        };
        let bounds = rect(
            f64::from(self.x),
            f64::from(self.y),
            f64::from(self.width),
            f64::from(self.height),
        );
        gsk::RoundedRect::new(
            bounds,
            corner(self.top),
            corner(self.top),
            corner(self.bottom),
            corner(self.bottom),
        )
    }
}

mod imp {
    use std::cell::Cell;

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    use super::Clear;
    use crate::canvas::rect;

    #[derive(Default)]
    pub(crate) struct Backdrop {
        /// How far the blur reaches, as GSK takes it; none while the chrome
        /// is opaque.
        pub(super) blur: Cell<Option<f64>>,
        pub(super) clear: Cell<Clear>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Backdrop {
        const NAME: &'static str = "PhotolithBackdrop";
        type Type = super::Backdrop;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Backdrop {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Backdrop {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let Some(documents) = widget.first_child() else {
                return;
            };
            let Some(blur) = self.blur.get() else {
                widget.snapshot_child(&documents, snapshot);
                return;
            };
            let clear = self.clear.get();
            for [x, y, width, height] in clear.bands(widget.width(), widget.height()) {
                snapshot.push_clip(&rect(
                    f64::from(x),
                    f64::from(y),
                    f64::from(width),
                    f64::from(height),
                ));
                snapshot.push_blur(blur);
                widget.snapshot_child(&documents, snapshot);
                snapshot.pop();
                snapshot.pop();
            }
            snapshot.push_rounded_clip(&clear.rounded());
            widget.snapshot_child(&documents, snapshot);
            snapshot.pop();
        }
    }
}

glib::wrapper! {
    /// The documents under the chrome.
    pub(crate) struct Backdrop(ObjectSubclass<imp::Backdrop>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Backdrop {
    /// A backdrop drawing `documents`.
    pub(crate) fn new(documents: &impl IsA<gtk::Widget>) -> Self {
        let backdrop: Self = glib::Object::new();
        documents.set_parent(&backdrop);
        backdrop
    }

    /// Blurs the documents under the chrome by `blur`, the standard
    /// deviation in pixels, as CSS takes it; or not at all.
    pub(crate) fn set_blur(&self, blur: Option<u32>) {
        // GSK's radius is twice the standard deviation, as GTK passes a CSS
        // blur on
        let blur = blur.map(|deviation| 2.0 * f64::from(deviation));
        if self.imp().blur.replace(blur) != blur {
            self.queue_draw();
        }
    }

    /// Keeps the documents sharp in `clear`.
    pub(crate) fn set_clear(&self, clear: Clear) {
        if self.imp().clear.replace(clear) != clear {
            self.queue_draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Clear;

    #[test]
    fn the_blur_covers_all_but_the_clear_part_and_its_corners_once() {
        let clear = Clear {
            x: 50,
            y: 100,
            width: 300,
            height: 200,
            top: 0,
            bottom: 12,
        };
        let bands = clear.bands(400, 400);
        // every pixel outside the clear part's straight-sided inside lies
        // in exactly one band
        for y in 0..400 {
            for x in 0..400 {
                let inside = (50..350).contains(&x) && (100..288).contains(&y);
                let covering = bands
                    .iter()
                    .filter(|[bx, by, bw, bh]| {
                        (*bx..bx + bw).contains(&x) && (*by..by + bh).contains(&y)
                    })
                    .count();
                assert_eq!(covering, usize::from(!inside), "{x}, {y}");
            }
        }
    }

    #[test]
    fn a_clear_part_at_an_edge_leaves_no_empty_band() {
        let whole = Clear {
            x: 0,
            y: 0,
            width: 400,
            height: 400,
            top: 0,
            bottom: 0,
        };
        assert!(whole.bands(400, 400).is_empty());
    }
}
