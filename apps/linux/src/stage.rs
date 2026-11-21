// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The stage: the documents across the whole window, and over them the
//! window's chrome. Two materials make the chrome: the background, which
//! is the bars across the top and foot, the status bar and the gaps; and
//! the panels on it, opaque: the dock's columns and the documents' tab
//! row. What is left in the middle is the clear part of the canvas, joined
//! to the tab row above it as a panel's body is to its head. The surround
//! tints everything around the clear part and rounds its free corners;
//! with transparency effects on, four bands under the tint blur the image
//! there.
//!
//! The sides at the window's left and right run between the bars; the
//! status bar, the sides above and below the documents and the tabs run
//! between them. One gap parts every piece from its neighbors and from the
//! window's edges and bars, the stage's alone; an open column's handle
//! lies in the gap on its documents side. The tabs and the clear part are
//! one panel, so no gap parts them. The core gives every side in screen
//! order, so nothing here mirrors.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use photolith::Side;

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
    /// The status bar, at the top or foot of what lies between the sides.
    pub(crate) status: gtk::Widget,
}

/// The bars across the whole window: at the top from its edge down, at
/// the foot from the work area down.
#[derive(Default)]
pub(crate) struct Bars {
    pub(crate) top: Vec<gtk::Widget>,
    pub(crate) bottom: Vec<gtk::Widget>,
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
    /// Over the clear part, tinting everything around it.
    surround: gtk::Widget,
    /// Above, below, left and right of the clear part: blur the image
    /// under the tint when the stylesheet asks.
    bands: [gtk::Widget; 4],
}

mod imp {
    use super::{Bars, Cell, Column, Covers, Docks, Ground, Pieces, Rc, RefCell, Side};
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    /// Told the covers after they change, outside the allocation.
    pub(super) type Listener = Rc<dyn Fn(Covers)>;

    pub(crate) struct StageLayout {
        pub(super) pieces: RefCell<Option<(Pieces, Ground)>>,
        pub(super) bars: RefCell<Bars>,
        pub(super) docks: RefCell<Docks>,
        pub(super) status_side: Cell<Side>,
        /// Between panels and around them, in pixels.
        pub(super) gap: Cell<i32>,
        pub(super) covers: Cell<Covers>,
        pub(super) listener: RefCell<Option<Listener>>,
    }

    impl Default for StageLayout {
        fn default() -> Self {
            Self {
                pieces: RefCell::default(),
                bars: RefCell::default(),
                docks: RefCell::default(),
                status_side: Cell::new(Side::Bottom),
                gap: Cell::default(),
                covers: Cell::default(),
                listener: RefCell::default(),
            }
        }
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
            let (bars, docks) = (self.bars.borrow(), self.docks.borrow());
            let gap = self.gap.get();
            place(&pieces.documents, 0, 0, width, height);
            let mut top = 0;
            for bar in shown(&bars.top) {
                let high = natural(bar, gtk::Orientation::Vertical, width);
                place(bar, 0, top, width, high);
                top += high;
            }
            let mut foot = height;
            for bar in shown(&bars.bottom).rev() {
                let high = natural(bar, gtk::Orientation::Vertical, width);
                foot -= high;
                place(bar, 0, foot, width, high);
            }
            // the sides run between the bars; across, a column takes its
            // least size, which is what it was given or what its content
            // cannot do without
            let (y, tall) = (top + gap, (foot - top - 2 * gap).max(0));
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
            // between the sides: the status bar at the top or foot, the
            // sides above and below the documents, the tabs, the clear part
            let wide = (right - left).max(0);
            let (mut upper, mut lower) = (top + gap, foot - gap);
            if pieces.status.should_layout() {
                let high = natural(&pieces.status, gtk::Orientation::Vertical, wide);
                match self.status_side.get() {
                    Side::Top => {
                        place(&pieces.status, left, upper, wide, high);
                        upper += high + gap;
                    }
                    Side::Bottom => {
                        lower -= high;
                        place(&pieces.status, left, lower, wide, high);
                        lower -= gap;
                    }
                }
            }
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
            if pieces.tabs.should_layout() {
                let high = natural(&pieces.tabs, gtk::Orientation::Vertical, wide);
                place(&pieces.tabs, left, upper, wide, high);
                upper += high;
            }
            let clear = (lower - upper).max(0);
            place(&ground.surround, left, upper, wide, clear);
            let [above, below, before, after] = &ground.bands;
            place(above, 0, 0, width, upper);
            place(below, 0, lower, width, height - lower);
            place(before, 0, upper, left, clear);
            place(after, right, upper, width - right, clear);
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
            let (bars, docks) = (self.bars.borrow(), self.docks.borrow());
            let gap = self.gap.get();
            let bars = shown(&bars.top).chain(shown(&bars.bottom));
            let sides = columns(&docks.left)
                .chain(columns(&docks.right))
                .map(|column| &column.widget);
            // what lies between the sides, a gap after each but the tabs
            let status = pieces.status.should_layout().then_some(&pieces.status);
            let gapped = columns(&docks.top)
                .chain(columns(&docks.bottom))
                .map(|column| &column.widget)
                .chain(status);
            let tabs = pieces.tabs.should_layout().then_some(&pieces.tabs);
            let least = |piece: &gtk::Widget| least(piece, orientation, -1);
            if orientation == gtk::Orientation::Horizontal {
                let sides: i32 = sides.map(|side| least(side) + gap).sum();
                let between = gapped.chain(tabs).map(least).max().unwrap_or(0);
                let bars = bars.map(least).max().unwrap_or(0);
                (2 * gap + sides + between).max(bars)
            } else {
                let bars: i32 = bars.map(|bar| natural(bar, orientation, -1)).sum();
                let sides = sides.map(least).max().unwrap_or(0);
                let between =
                    gapped.map(|piece| least(piece) + gap).sum::<i32>() + tabs.map_or(0, least);
                bars + 2 * gap + sides.max(between)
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

    fn shown(pieces: &[gtk::Widget]) -> impl DoubleEndedIterator<Item = &gtk::Widget> {
        pieces.iter().filter(|piece| piece.should_layout())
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
            surround: drawn(class::SURROUND),
            bands: std::array::from_fn(|_| drawn(class::BACKDROP)),
        };
        widget.append(&pieces.documents);
        for band in &ground.bands {
            widget.append(band);
        }
        widget.append(&ground.surround);
        widget.append(&pieces.tabs);
        widget.append(&pieces.status);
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

    /// Parts the panels by `gap` pixels from each other and from the
    /// window's edges.
    pub(crate) fn set_gap(&self, gap: i32) {
        if self.layout.imp().gap.replace(gap) != gap {
            self.layout.layout_changed();
        }
    }

    /// Stands `bars` across the window.
    pub(crate) fn set_bars(&self, bars: Bars) {
        let imp = self.layout.imp();
        let old = imp.bars.take();
        for widget in old.top.iter().chain(&old.bottom) {
            self.take_out(widget);
        }
        for widget in bars.top.iter().chain(&bars.bottom) {
            self.widget.append(widget);
        }
        imp.bars.replace(bars);
        self.layout.layout_changed();
    }

    /// Puts the status bar at the top or foot of what lies between the
    /// sides.
    pub(crate) fn set_status_side(&self, side: Side) {
        if self.layout.imp().status_side.replace(side) != side {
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
