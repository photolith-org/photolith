// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Document backdrop and translucent chrome compositor.
//!
//! Composites the core's pre-blurred glass texture instead of running a
//! per-frame GSK blur or CSS `backdrop-filter` (which leaves trails on GTK 4.24).

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

use crate::canvas::{Canvas, narrow, rect};
use crate::style::class;

/// Pixel rectangle with top and bottom corner radii.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) top: i32,
    pub(crate) bottom: i32,
}

impl Area {
    /// Non-empty bands surrounding the clear area; top and bottom span full width
    /// to cover its rounded corners.
    fn bands(self, width: i32, height: i32) -> Vec<graphene::Rect> {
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
        .map(|[x, y, wide, high]| {
            rect(f64::from(x), f64::from(y), f64::from(wide), f64::from(high))
        })
        .collect()
    }

    fn rounded(self) -> gsk::RoundedRect {
        let corner = |radius: i32| {
            let radius = narrow(f64::from(radius));
            graphene::Size::new(radius, radius)
        };
        gsk::RoundedRect::new(
            self.rect(),
            corner(self.top),
            corner(self.top),
            corner(self.bottom),
            corner(self.bottom),
        )
    }

    fn rect(self) -> graphene::Rect {
        rect(
            f64::from(self.x),
            f64::from(self.y),
            f64::from(self.width),
            f64::from(self.height),
        )
    }
}

/// Glass tint coverage (0..=1): ground coverage, and header/panel coverage over the remainder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glass {
    pub(crate) ground: f32,
    pub(crate) surface: f32,
}

/// Chrome surface regions in backdrop pixels.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Chrome {
    pub(crate) header: i32,
    pub(crate) panels: Vec<Area>,
}

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    use super::{Area, Chrome, Glass};
    use crate::canvas::Canvas;

    #[derive(Default)]
    pub(crate) struct Backdrop {
        pub(super) glass: Cell<Option<Glass>>,
        pub(super) clear: Cell<Area>,
        pub(super) chrome: RefCell<Chrome>,
        pub(super) canvas: glib::WeakRef<Canvas>,
        /// Hidden widgets whose CSS `color` resolves libadwaita's ground, header, and panel colors.
        pub(super) colors: RefCell<Vec<gtk::Widget>>,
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
            match self.glass.get() {
                Some(glass) => widget.draw_glass(snapshot, &documents, glass),
                None => widget.snapshot_child(&documents, snapshot),
            }
        }
    }
}

glib::wrapper! {
    pub(crate) struct Backdrop(ObjectSubclass<imp::Backdrop>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Backdrop {
    pub(crate) fn new(documents: &impl IsA<gtk::Widget>) -> Self {
        let backdrop: Self = glib::Object::new();
        documents.set_parent(&backdrop);
        let colors = [class::GLASS_GROUND, class::GLASS_HEADER, class::GLASS_PANEL].map(|role| {
            let holder = gtk::Box::builder()
                .css_classes([role])
                .visible(false)
                .can_target(false)
                .build();
            holder.set_parent(&backdrop);
            holder.upcast::<gtk::Widget>()
        });
        backdrop.imp().colors.replace(colors.to_vec());
        backdrop
    }

    pub(crate) fn set_glass(&self, glass: Option<Glass>) {
        if self.imp().glass.replace(glass) != glass {
            self.queue_draw();
        }
    }

    pub(crate) fn set_clear(&self, clear: Area) {
        if self.imp().clear.replace(clear) != clear {
            self.queue_draw();
        }
    }

    pub(crate) fn set_chrome(&self, chrome: Chrome) {
        if *self.imp().chrome.borrow() != chrome {
            self.imp().chrome.replace(chrome);
            self.queue_draw();
        }
    }

    pub(crate) fn set_canvas(&self, canvas: Option<&Canvas>) {
        self.imp().canvas.set(canvas);
        self.queue_draw();
    }

    fn colors(&self) -> [gdk::RGBA; 3] {
        let holders = self.imp().colors.borrow();
        std::array::from_fn(|role| {
            holders
                .get(role)
                .map_or(gdk::RGBA::TRANSPARENT, gtk::Widget::color)
        })
    }

    fn glass(&self) -> Option<(gsk::RenderNode, graphene::Point)> {
        let canvas = self.imp().canvas.upgrade()?;
        let at = canvas.compute_point(self, &graphene::Point::zero())?;
        Some((canvas.glass()?, at))
    }

    fn draw_glass(&self, snapshot: &gtk::Snapshot, documents: &gtk::Widget, glass: Glass) {
        // Snapshot documents first so the canvas refreshes its glass node for this frame.
        let drawn = gtk::Snapshot::new();
        self.snapshot_child(documents, &drawn);
        let drawn = drawn.to_node();
        let clear = self.imp().clear.get();
        let chrome = self.imp().chrome.borrow();
        let header = Area {
            x: 0,
            y: 0,
            width: self.width(),
            height: chrome.header,
            top: 0,
            bottom: 0,
        };
        let [ground, top, panel] = self.colors();
        let through_ground = 1.0 - glass.ground;
        let through_surface = through_ground * (1.0 - glass.surface);
        let image = self.glass();
        // Skip surfaces outside the glass node's fade margin.
        let over = |area: gsk::RoundedRect, share: f32| {
            let Some((node, at)) = &image else {
                return;
            };
            let bounds = node.bounds();
            let reached = graphene::Rect::new(
                bounds.x() + at.x(),
                bounds.y() + at.y(),
                bounds.width(),
                bounds.height(),
            );
            if area.bounds().intersection(&reached).is_none() {
                return;
            }
            snapshot.push_rounded_clip(&area);
            snapshot.push_opacity(f64::from(share));
            snapshot.save();
            snapshot.translate(at);
            snapshot.append_node(node);
            snapshot.restore();
            snapshot.pop();
            snapshot.pop();
        };
        for band in clear.bands(self.width(), self.height()) {
            snapshot.append_color(&ground, &band);
            over(gsk::RoundedRect::from_rect(band, 0.0), through_ground);
        }
        for (area, color) in
            std::iter::once((header, top)).chain(chrome.panels.iter().map(|area| (*area, panel)))
        {
            snapshot.push_rounded_clip(&area.rounded());
            snapshot.append_color(&color, &area.rect());
            snapshot.pop();
            over(area.rounded(), through_surface);
        }
        if let Some(drawn) = drawn {
            snapshot.push_rounded_clip(&clear.rounded());
            snapshot.append_node(&drawn);
            snapshot.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Area;

    #[test]
    fn the_bands_cover_all_but_the_clear_part_and_its_corners_once() {
        let clear = Area {
            x: 50,
            y: 100,
            width: 300,
            height: 200,
            top: 0,
            bottom: 12,
        };
        let bands = clear.bands(400, 400);
        for y in 0..400_u16 {
            for x in 0..400_u16 {
                let inside = (50..350).contains(&x) && (100..288).contains(&y);
                let point = gtk::graphene::Point::new(f32::from(x) + 0.5, f32::from(y) + 0.5);
                let covering = bands
                    .iter()
                    .filter(|band| band.contains_point(&point))
                    .count();
                assert_eq!(covering, usize::from(!inside), "{x}, {y}");
            }
        }
    }

    #[test]
    fn a_clear_part_at_an_edge_leaves_no_empty_band() {
        let whole = Area {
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
