// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The stage: the documents across the whole window under its bars, and
//! the dock and the documents' own bars floating over them as islands, a
//! gap apart. The dock's sides at the window's left and right run its full
//! height; those above and below the documents run between them; the
//! documents' tabs and status sit in what is left. No container spans the
//! gaps, so the canvas there takes the pointer as anywhere else.

use std::cell::{Cell, RefCell};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use photolith::Side;

/// What the islands keep covered of the documents, in logical pixels from
/// the stage's edges: the strips around the clear part, where a fit keeps
/// the image, and the status's line along the foot of the space between
/// the docks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Covers {
    pub(crate) top: i32,
    pub(crate) bottom: i32,
    pub(crate) left: i32,
    pub(crate) right: i32,
    /// Where the status ends along its line; the clear part's left when
    /// the status is at the top.
    pub(crate) status_end: i32,
    /// How far the status's line lies from the stage's foot: above the
    /// docks below the documents.
    pub(crate) status_line: i32,
}

/// The stage's islands besides the dock.
pub(crate) struct Islands {
    pub(crate) documents: gtk::Widget,
    pub(crate) tabs: gtk::Widget,
    pub(crate) status: gtk::Widget,
}

/// The dock's pieces at each side of the documents, in screen order: left
/// to right, top to bottom. Each is an island, or the gap or handle between
/// an island and the documents.
#[derive(Default)]
pub(crate) struct Docks {
    pub(crate) left: Vec<gtk::Widget>,
    pub(crate) right: Vec<gtk::Widget>,
    pub(crate) top: Vec<gtk::Widget>,
    pub(crate) bottom: Vec<gtk::Widget>,
    /// The strips along the documents' left, right, top and bottom where a
    /// dragged column lands.
    pub(crate) around: Vec<gtk::Widget>,
}

impl Docks {
    fn all(&self) -> impl Iterator<Item = &gtk::Widget> {
        self.left
            .iter()
            .chain(&self.right)
            .chain(&self.top)
            .chain(&self.bottom)
            .chain(&self.around)
    }
}

mod imp {
    use super::{Cell, Docks, Islands, RefCell};
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    #[derive(Default)]
    pub(crate) struct StageLayout {
        pub(super) islands: RefCell<Option<Islands>>,
        pub(super) docks: RefCell<Docks>,
        pub(super) gap: Cell<i32>,
        /// The status at the documents' top, under the tabs, rather than
        /// at their foot.
        pub(super) status_above: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for StageLayout {
        const NAME: &'static str = "PhotolithStageLayout";
        type Type = super::StageLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for StageLayout {}

    impl LayoutManagerImpl for StageLayout {
        fn measure(
            &self,
            _widget: &gtk::Widget,
            orientation: gtk::Orientation,
            _for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let least = self.least(orientation);
            (least, least, -1, -1)
        }

        fn allocate(&self, _widget: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let gap = self.gap.get();
            let islands = self.islands.borrow();
            let Some(islands) = islands.as_ref() else {
                return;
            };
            let docks = self.docks.borrow();
            place(&islands.documents, 0, 0, width, height);
            // the sides run the window's height, gap to gap
            let (top, foot) = (gap, height - gap);
            let tall = (foot - top).max(0);
            let mut left = gap;
            for piece in shown(&docks.left) {
                let wide = natural(piece, gtk::Orientation::Horizontal, -1);
                place(piece, left, top, wide, tall);
                left += wide;
            }
            let mut right = width - gap;
            for piece in shown(&docks.right).rev() {
                let wide = natural(piece, gtk::Orientation::Horizontal, -1);
                right -= wide;
                place(piece, right, top, wide, tall);
            }
            // above and below the documents, between the sides
            let wide = (right - left).max(0);
            let mut upper = top;
            for piece in shown(&docks.top) {
                let high = natural(piece, gtk::Orientation::Vertical, wide);
                place(piece, left, upper, wide, high);
                upper += high;
            }
            let mut lower = foot;
            for piece in shown(&docks.bottom).rev() {
                let high = natural(piece, gtk::Orientation::Vertical, wide);
                lower -= high;
                place(piece, left, lower, wide, high);
            }
            let mut below_tabs = upper;
            if islands.tabs.should_layout() {
                let high = natural(&islands.tabs, gtk::Orientation::Vertical, wide);
                place(&islands.tabs, left, upper, wide, high);
                below_tabs += high + gap;
            }
            if islands.status.should_layout() {
                let across = natural(&islands.status, gtk::Orientation::Horizontal, -1).min(wide);
                let high = natural(&islands.status, gtk::Orientation::Vertical, across);
                let y = if self.status_above.get() {
                    below_tabs
                } else {
                    lower - high
                };
                place(&islands.status, left, y, across, high);
            }
            // the documents' own sides, where a dragged column lands
            let clear = (lower - upper).max(0);
            for (index, strip) in docks.around.iter().enumerate() {
                let zone_wide = natural(strip, gtk::Orientation::Horizontal, -1);
                let zone_high = natural(strip, gtk::Orientation::Vertical, -1);
                match index {
                    0 => place(strip, left, upper, zone_wide, clear),
                    1 => place(strip, right - zone_wide, upper, zone_wide, clear),
                    2 => place(strip, left, upper, wide, zone_high),
                    _ => place(strip, left, lower - zone_high, wide, zone_high),
                }
            }
        }
    }

    impl StageLayout {
        /// The least the stage can be: the sides and what lies between
        /// them, the documents under it all.
        fn least(&self, orientation: gtk::Orientation) -> i32 {
            let gap = self.gap.get();
            let islands = self.islands.borrow();
            let Some(islands) = islands.as_ref() else {
                return 0;
            };
            let docks = self.docks.borrow();
            let documents = least(&islands.documents, orientation);
            let middle = [&islands.tabs, &islands.status]
                .into_iter()
                .filter(|island| island.should_layout());
            let sides = shown(&docks.left).chain(shown(&docks.right));
            let rows = shown(&docks.top).chain(shown(&docks.bottom));
            let needed = if orientation == gtk::Orientation::Horizontal {
                let sides: i32 = sides.map(|piece| natural(piece, orientation, -1)).sum();
                let between = middle
                    .chain(rows)
                    .map(|island| least(island, orientation))
                    .max()
                    .unwrap_or(0);
                sides + between
            } else {
                let sides = sides.map(|piece| least(piece, orientation)).max();
                let between: i32 = middle
                    .chain(rows)
                    .map(|island| least(island, orientation))
                    .sum();
                sides.unwrap_or(0).max(between)
            };
            (2 * gap + needed).max(documents)
        }
    }

    fn shown(pieces: &[gtk::Widget]) -> impl DoubleEndedIterator<Item = &gtk::Widget> {
        pieces.iter().filter(|piece| piece.should_layout())
    }

    fn place(widget: &gtk::Widget, x: i32, y: i32, width: i32, height: i32) {
        if widget.should_layout() {
            widget.size_allocate(&gtk::Allocation::new(x, y, width, height), -1);
        }
    }

    fn least(widget: &gtk::Widget, orientation: gtk::Orientation) -> i32 {
        widget.measure(orientation, -1).0
    }

    pub(super) fn natural(
        widget: &gtk::Widget,
        orientation: gtk::Orientation,
        for_size: i32,
    ) -> i32 {
        let (min, nat, _, _) = widget.measure(orientation, for_size);
        nat.max(min)
    }
}

glib::wrapper! {
    /// Lays out the stage: documents under, islands over.
    pub(crate) struct StageLayout(ObjectSubclass<imp::StageLayout>)
        @extends gtk::LayoutManager;
}

/// The documents with the islands over them.
pub(crate) struct Stage {
    widget: gtk::Box,
    layout: StageLayout,
}

impl Stage {
    /// A stage of `islands`, the documents under the rest.
    pub(crate) fn new(islands: Islands) -> Self {
        let layout: StageLayout = glib::Object::new();
        let widget = gtk::Box::builder().hexpand(true).vexpand(true).build();
        widget.set_layout_manager(Some(layout.clone()));
        for island in [&islands.documents, &islands.tabs, &islands.status] {
            widget.append(island);
        }
        layout.imp().islands.replace(Some(islands));
        Self { widget, layout }
    }

    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.widget
    }

    /// Puts the status along the documents' top or foot.
    pub(crate) fn set_status_side(&self, side: Side) {
        let above = side == Side::Top;
        if self.layout.imp().status_above.replace(above) != above {
            self.layout.layout_changed();
        }
    }

    /// Spaces the islands `gap` pixels apart and from the window's edges.
    pub(crate) fn set_gap(&self, gap: i32) {
        self.layout.imp().gap.set(gap);
        self.layout.layout_changed();
    }

    /// Stands the dock's pieces around the documents.
    pub(crate) fn set_docks(&self, docks: Docks) {
        let imp = self.layout.imp();
        for widget in imp.docks.take().all() {
            if widget.parent().as_ref() == Some(self.widget.upcast_ref()) {
                self.widget.remove(widget);
            }
        }
        // the strips come last, so they lie over everything during a drag
        for widget in docks.all() {
            self.widget.append(widget);
        }
        imp.docks.replace(docks);
        self.layout.layout_changed();
    }

    /// What the islands keep covered of the documents.
    pub(crate) fn covers(&self) -> Covers {
        let imp = self.layout.imp();
        let gap = imp.gap.get();
        let islands = imp.islands.borrow();
        let Some(islands) = islands.as_ref() else {
            return Covers::default();
        };
        let docks = imp.docks.borrow();
        let sum = |pieces: &[gtk::Widget], orientation| -> i32 {
            pieces
                .iter()
                .filter(|piece| piece.should_layout())
                .map(|piece| imp::natural(piece, orientation, -1))
                .sum()
        };
        let island = |widget: &gtk::Widget, orientation| {
            if widget.should_layout() {
                imp::natural(widget, orientation, -1) + gap
            } else {
                0
            }
        };
        let left = gap + sum(&docks.left, gtk::Orientation::Horizontal);
        let status_line = gap + sum(&docks.bottom, gtk::Orientation::Vertical);
        let status = island(&islands.status, gtk::Orientation::Vertical);
        let top = gap
            + sum(&docks.top, gtk::Orientation::Vertical)
            + island(&islands.tabs, gtk::Orientation::Vertical);
        let above = imp.status_above.get();
        Covers {
            top: if above { top + status } else { top },
            bottom: if above {
                status_line
            } else {
                status_line + status
            },
            left,
            right: gap + sum(&docks.right, gtk::Orientation::Horizontal),
            status_end: if above {
                left
            } else {
                left + island(&islands.status, gtk::Orientation::Horizontal)
            },
            status_line,
        }
    }
}
