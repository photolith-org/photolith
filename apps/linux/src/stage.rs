// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The stage: the documents across the whole window, under the window's
//! bars too, and over them the panels: the dock's columns and the
//! documents' tab row. What is left in the middle is the clear part of the
//! canvas, joined to the tab row above it as a panel's body is to its head.
//! The surround tints everything around the clear part in the window's
//! tone and rounds its free corners; with transparency effects on, a share
//! of it over the image blurred (`backdrop.rs`).
//!
//! The bars across the window are the toolbar view's; the stage keeps
//! clear of them by their heights. The sides at the window's left and
//! right run between the bars; the sides above and below the documents and
//! the tabs run between them. One gap parts every panel from its neighbors,
//! the bars and the window's edges, the stage's alone. An open column's
//! handle lies in the gap on its documents side. The tabs and the clear
//! part are one panel, so no gap parts them. The core gives every side in
//! screen order, so nothing here mirrors.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

use crate::backdrop::Backdrop;
use crate::style::class;

/// What the chrome covers of the documents, in logical pixels from the
/// stage's edges: the strips around the clear part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Covers {
    pub(crate) top: i32,
    pub(crate) bottom: i32,
    pub(crate) left: i32,
    pub(crate) right: i32,
}

/// The stage's lasting pieces.
pub(crate) struct Pieces {
    /// Under everything: the documents' canvases or the empty page.
    pub(crate) documents: gtk::Widget,
    /// The document tabs, the head of the clear part.
    pub(crate) tabs: gtk::Widget,
}

/// How far the bars across the window reach in from its top and its foot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Bars {
    pub(crate) top: i32,
    pub(crate) bottom: i32,
}

/// A dock column, and the handle that resizes it if it is open, which the
/// stage lays in the gap on its documents side.
pub(crate) struct Column {
    pub(crate) widget: gtk::Widget,
    pub(crate) handle: Option<gtk::Widget>,
}

/// The dock's columns at each side of the documents, in screen order: left
/// to right, top to bottom; and the strips along the clear part's left,
/// right, top and bottom where a dragged column lands.
#[derive(Default)]
pub(crate) struct Docks {
    pub(crate) left: Vec<Column>,
    pub(crate) right: Vec<Column>,
    pub(crate) top: Vec<Column>,
    pub(crate) bottom: Vec<Column>,
    pub(crate) around: Vec<gtk::Widget>,
}

impl Docks {
    /// The columns of every side and their handles, without the strips.
    fn widgets(&self) -> impl Iterator<Item = &gtk::Widget> {
        self.left
            .iter()
            .chain(&self.right)
            .chain(&self.top)
            .chain(&self.bottom)
            .flat_map(|column| std::iter::once(&column.widget).chain(&column.handle))
    }
}

/// What the stage draws itself, under the chrome.
struct Ground {
    /// The documents, blurred under the chrome when transparency effects
    /// are on.
    backdrop: Backdrop,
    /// Over the clear part, tinting everything around it.
    surround: gtk::Widget,
}

mod imp {
    use super::{Bars, Cell, Column, Covers, Docks, Ground, Pieces, Rc, RefCell};
    use crate::backdrop::Clear;
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    /// Told the covers after they change, outside the allocation.
    pub(super) type Listener = Rc<dyn Fn(Covers)>;

    #[derive(Default)]
    pub(crate) struct StageLayout {
        pub(super) pieces: RefCell<Option<(Pieces, Ground)>>,
        pub(super) bars: Cell<Bars>,
        pub(super) docks: RefCell<Docks>,
        /// Between panels, and between a panel and a bar or the window's
        /// edge.
        pub(super) gap: Cell<i32>,
        /// The radius of the clear part's corners.
        pub(super) corner: Cell<i32>,
        pub(super) covers: Cell<Covers>,
        pub(super) listener: RefCell<Option<Listener>>,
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
            let pieces = self.pieces.borrow();
            let Some((pieces, ground)) = pieces.as_ref() else {
                return;
            };
            let (bars, docks) = (self.bars.get(), self.docks.borrow());
            let gap = self.gap.get();
            place(ground.backdrop.upcast_ref(), 0, 0, width, height);
            // the sides run between the bars; across, a column takes its
            // least size, which is what it was given or what its content
            // cannot do without
            let (start, end) = (bars.top + gap, height - bars.bottom - gap);
            let (y, tall) = (start, (end - start).max(0));
            let mut left = gap;
            for column in columns(&docks.left) {
                let wide = least(&column.widget, gtk::Orientation::Horizontal, -1);
                place(&column.widget, left, y, wide, tall);
                left += wide;
                column.place_handle(left, y, gap, tall);
                left += gap;
            }
            let mut right = width - gap;
            for column in columns(&docks.right).rev() {
                let wide = least(&column.widget, gtk::Orientation::Horizontal, -1);
                right -= wide;
                place(&column.widget, right, y, wide, tall);
                right -= gap;
                column.place_handle(right, y, gap, tall);
            }
            // between the sides: the sides above and below the documents,
            // the tabs, the clear part
            let wide = (right - left).max(0);
            let (mut upper, mut lower) = (start, end);
            for column in columns(&docks.top) {
                let high = least(&column.widget, gtk::Orientation::Vertical, wide);
                place(&column.widget, left, upper, wide, high);
                upper += high;
                column.place_handle(left, upper, wide, gap);
                upper += gap;
            }
            for column in columns(&docks.bottom).rev() {
                let high = least(&column.widget, gtk::Orientation::Vertical, wide);
                lower -= high;
                place(&column.widget, left, lower, wide, high);
                lower -= gap;
                column.place_handle(left, lower, wide, gap);
            }
            let corner = self.corner.get();
            // the tabs head the clear part, which rounds only its foot then
            let mut top = corner;
            if pieces.tabs.should_layout() {
                let high = natural(&pieces.tabs, gtk::Orientation::Vertical, wide);
                place(&pieces.tabs, left, upper, wide, high);
                upper += high;
                top = 0;
            }
            let clear = (lower - upper).max(0);
            place(&ground.surround, left, upper, wide, clear);
            ground.backdrop.set_clear(Clear {
                x: left,
                y: upper,
                width: wide,
                height: clear,
                top,
                bottom: corner,
            });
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
            self.tell(Covers {
                top: upper,
                bottom: height - lower,
                left,
                right: width - right,
            });
        }
    }

    impl StageLayout {
        /// The least the stage can be: the bars, the sides and what lies
        /// between them, with the gaps.
        fn least(&self, orientation: gtk::Orientation) -> i32 {
            let pieces = self.pieces.borrow();
            let Some((pieces, _)) = pieces.as_ref() else {
                return 0;
            };
            let (bars, docks) = (self.bars.get(), self.docks.borrow());
            let gap = self.gap.get();
            let sides = columns(&docks.left)
                .chain(columns(&docks.right))
                .map(|column| &column.widget);
            // what lies between the sides, a gap after each but the tabs
            let gapped = columns(&docks.top)
                .chain(columns(&docks.bottom))
                .map(|column| &column.widget);
            let tabs = pieces.tabs.should_layout().then_some(&pieces.tabs);
            let least = |piece: &gtk::Widget| least(piece, orientation, -1);
            if orientation == gtk::Orientation::Horizontal {
                let sides: i32 = sides.map(|side| least(side) + gap).sum();
                let between = gapped.chain(tabs).map(least).max().unwrap_or(0);
                2 * gap + sides + between
            } else {
                let sides = sides.map(least).max().unwrap_or(0);
                let between =
                    gapped.map(|piece| least(piece) + gap).sum::<i32>() + tabs.map_or(0, least);
                bars.top + bars.bottom + 2 * gap + sides.max(between)
            }
        }

        /// Keeps `covers` and tells the listener when they changed, once
        /// the allocation is over: what it changes must not resize anything
        /// during one.
        fn tell(&self, covers: Covers) {
            if self.covers.replace(covers) == covers {
                return;
            }
            if let Some(listener) = self.listener.borrow().clone() {
                glib::idle_add_local_once(move || listener(covers));
            }
        }
    }

    fn columns(columns: &[Column]) -> impl DoubleEndedIterator<Item = &Column> {
        columns
            .iter()
            .filter(|column| column.widget.should_layout())
    }

    impl Column {
        /// Lays the handle, if any, in the gap at `x`, `y`.
        fn place_handle(&self, x: i32, y: i32, width: i32, height: i32) {
            if let Some(handle) = &self.handle {
                place(handle, x, y, width, height);
            }
        }
    }

    fn place(widget: &gtk::Widget, x: i32, y: i32, width: i32, height: i32) {
        if widget.should_layout() {
            widget.size_allocate(&gtk::Allocation::new(x, y, width, height), -1);
        }
    }

    fn least(widget: &gtk::Widget, orientation: gtk::Orientation, for_size: i32) -> i32 {
        widget.measure(orientation, for_size).0
    }

    fn natural(widget: &gtk::Widget, orientation: gtk::Orientation, for_size: i32) -> i32 {
        let (min, nat, _, _) = widget.measure(orientation, for_size);
        nat.max(min)
    }
}

glib::wrapper! {
    /// Lays out the stage: documents under, chrome over.
    pub(crate) struct StageLayout(ObjectSubclass<imp::StageLayout>)
        @extends gtk::LayoutManager;
}

/// The documents with the chrome over them.
pub(crate) struct Stage {
    widget: gtk::Box,
    layout: StageLayout,
}

impl Stage {
    /// A stage of `pieces`, the documents under the rest.
    pub(crate) fn new(pieces: Pieces) -> Self {
        let layout: StageLayout = glib::Object::new();
        let widget = gtk::Box::builder()
            .hexpand(true)
            .vexpand(true)
            .layout_manager(&layout)
            .build();
        let ground = Ground {
            backdrop: Backdrop::new(&pieces.documents),
            surround: drawn(class::SURROUND),
        };
        widget.append(&ground.backdrop);
        widget.append(&ground.surround);
        widget.append(&pieces.tabs);
        // with the tabs as its head, the clear part rounds only its foot
        let surround = ground.surround.clone();
        let joined = move |tabs: &gtk::Widget| {
            if tabs.is_visible() {
                surround.add_css_class(class::BELOW_TABS);
            } else {
                surround.remove_css_class(class::BELOW_TABS);
            }
        };
        joined(&pieces.tabs);
        pieces.tabs.connect_visible_notify(joined);
        layout.imp().pieces.replace(Some((pieces, ground)));
        Self { widget, layout }
    }

    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.widget
    }

    /// Calls `listener` with what the chrome covers whenever that changes.
    pub(crate) fn connect_covers(&self, listener: impl Fn(Covers) + 'static) {
        self.layout.imp().listener.replace(Some(Rc::new(listener)));
    }

    /// What the chrome covers now.
    pub(crate) fn covers(&self) -> Covers {
        self.layout.imp().covers.get()
    }

    /// Stands the pieces `gap` apart.
    pub(crate) fn set_gap(&self, gap: i32) {
        if self.layout.imp().gap.replace(gap) != gap {
            self.layout.layout_changed();
        }
    }

    /// Rounds the clear part's corners by `corner`.
    pub(crate) fn set_corner(&self, corner: i32) {
        if self.layout.imp().corner.replace(corner) != corner {
            self.layout.layout_changed();
        }
    }

    /// Blurs the image under the chrome by `blur`, as
    /// [`Backdrop::set_blur`] takes it; or not at all.
    pub(crate) fn set_blur(&self, blur: Option<u32>) {
        if let Some((_, ground)) = self.layout.imp().pieces.borrow().as_ref() {
            ground.backdrop.set_blur(blur);
        }
    }

    /// Keeps clear of the bars across the window.
    pub(crate) fn set_bars(&self, bars: Bars) {
        if self.layout.imp().bars.replace(bars) != bars {
            self.layout.layout_changed();
        }
    }

    /// Stands the dock's columns around the documents.
    pub(crate) fn set_docks(&self, docks: Docks) {
        let imp = self.layout.imp();
        let old = imp.docks.take();
        for widget in old.widgets().chain(&old.around) {
            self.take_out(widget);
        }
        for widget in docks.widgets() {
            self.widget.append(widget);
        }
        // the strips come last, so they lie over everything during a drag
        for strip in &docks.around {
            self.widget.append(strip);
        }
        imp.docks.replace(docks);
        self.layout.layout_changed();
    }

    fn take_out(&self, widget: &gtk::Widget) {
        if widget.parent().as_ref() == Some(self.widget.upcast_ref()) {
            self.widget.remove(widget);
        }
    }
}

/// A piece the stylesheet draws, which the pointer passes through.
fn drawn(style: &str) -> gtk::Widget {
    gtk::Box::builder()
        .css_classes([style])
        .can_target(false)
        .build()
        .upcast()
}
