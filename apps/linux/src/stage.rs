// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The stage: the documents across the whole window, under its header, and
//! the panels over them: the dock's columns and the document tabs. The
//! middle left clear shows the canvas, the tabs heading it as a bar heads a
//! panel. Around it lies the window's tone; with transparency effects the
//! backdrop draws the ground and the panels' surfaces, the image blurred
//! through them (`backdrop.rs`).
//!
//! The header is the toolbar view's; the stage keeps clear of it by its
//! height. The options and status bars lie on the ground, across the
//! window under the header and along its foot. One gap parts every panel
//! from its neighbors and the window's edges; beside a bar its own padding
//! makes that gap. An open column's resize handle lies in the gap. The
//! core gives every side in screen order, so nothing here mirrors.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

use crate::backdrop::{Backdrop, Glass};
use crate::canvas::Canvas;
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
    /// Over everything: what shows where a dragged part would land.
    pub(crate) mark: gtk::Widget,
}

/// The bars on the ground across the whole window: at the top from the
/// header down, at the foot from the work area down to the window's edge.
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
/// to right, top to bottom.
#[derive(Default)]
pub(crate) struct Docks {
    pub(crate) left: Vec<Column>,
    pub(crate) right: Vec<Column>,
    pub(crate) top: Vec<Column>,
    pub(crate) bottom: Vec<Column>,
}

impl Docks {
    /// The columns of every side and their handles.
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
    use crate::backdrop::{Area, Chrome};
    use crate::metrics::{CARD_RADIUS, GAP};
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    /// Told the covers after they change, outside the allocation.
    pub(super) type Listener = Rc<dyn Fn(Covers)>;

    #[derive(Default)]
    pub(crate) struct StageLayout {
        pub(super) pieces: RefCell<Option<(Pieces, Ground)>>,
        /// How far the header reaches down over the stage.
        pub(super) header: Cell<i32>,
        pub(super) bars: RefCell<Bars>,
        pub(super) docks: RefCell<Docks>,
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
            let (bars, docks) = (self.bars.borrow(), self.docks.borrow());
            place(ground.backdrop.upcast_ref(), 0, 0, width, height);
            let mut top = self.header.get();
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
            let (start, end) = (top + beside(&bars.top), foot - beside(&bars.bottom));
            // where each panel stands, for the backdrop to draw its surface
            let mut panels = Vec::new();
            let [left, right, mut upper, lower] =
                place_docks(&docks, width, (start, end), &mut panels);
            let wide = (right - left).max(0);
            // the clear part rounds as a panel does, and with the tabs as its
            // head only its foot
            let corner = CARD_RADIUS;
            let mut top = corner;
            if pieces.tabs.should_layout() {
                let high = natural(&pieces.tabs, gtk::Orientation::Vertical, wide);
                place(&pieces.tabs, left, upper, wide, high);
                panels.push(Area {
                    x: left,
                    y: upper,
                    width: wide,
                    height: high,
                    top: corner,
                    bottom: 0,
                });
                upper += high;
                top = 0;
            }
            let clear = (lower - upper).max(0);
            place(&ground.surround, left, upper, wide, clear);
            ground.backdrop.set_chrome(Chrome {
                header: self.header.get(),
                panels,
            });
            ground.backdrop.set_clear(Area {
                x: left,
                y: upper,
                width: wide,
                height: clear,
                top,
                bottom: corner,
            });
            place(&pieces.mark, 0, 0, width, height);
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
            let ends = beside(&bars.top) + beside(&bars.bottom);
            let shown_bars = shown(&bars.top).chain(shown(&bars.bottom));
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
                let sides: i32 = sides.map(|side| least(side) + GAP).sum();
                let between = gapped.chain(tabs).map(least).max().unwrap_or(0);
                let bars = shown_bars.map(least).max().unwrap_or(0);
                (2 * GAP + sides + between).max(bars)
            } else {
                let bars: i32 = shown_bars.map(|bar| natural(bar, orientation, -1)).sum();
                let sides = sides.map(least).max().unwrap_or(0);
                let between =
                    gapped.map(|piece| least(piece) + GAP).sum::<i32>() + tabs.map_or(0, least);
                self.header.get() + bars + ends + sides.max(between)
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

    /// Stands the dock's columns from `start` to `end` down a stage `width`
    /// wide, adding each to `panels`. The sides run between the bars, a gap
    /// from a bare edge; across, a column takes its least size, which is
    /// what it was given or what its content cannot do without. The columns
    /// above and below the documents run between the sides. What they leave:
    /// its left, right, top and foot.
    fn place_docks(
        docks: &Docks,
        width: i32,
        (start, end): (i32, i32),
        panels: &mut Vec<Area>,
    ) -> [i32; 4] {
        let tall = (end - start).max(0);
        let mut panel = |widget: &gtk::Widget, x, y, width, height| {
            place(widget, x, y, width, height);
            panels.push(Area {
                x,
                y,
                width,
                height,
                top: CARD_RADIUS,
                bottom: CARD_RADIUS,
            });
        };
        let mut left = GAP;
        for column in columns(&docks.left) {
            let wide = least(&column.widget, gtk::Orientation::Horizontal, -1);
            panel(&column.widget, left, start, wide, tall);
            left += wide;
            column.place_handle(left, start, GAP, tall);
            left += GAP;
        }
        let mut right = width - GAP;
        for column in columns(&docks.right).rev() {
            let wide = least(&column.widget, gtk::Orientation::Horizontal, -1);
            right -= wide;
            panel(&column.widget, right, start, wide, tall);
            right -= GAP;
            column.place_handle(right, start, GAP, tall);
        }
        let wide = (right - left).max(0);
        let (mut upper, mut lower) = (start, end);
        for column in columns(&docks.top) {
            let high = least(&column.widget, gtk::Orientation::Vertical, wide);
            panel(&column.widget, left, upper, wide, high);
            upper += high;
            column.place_handle(left, upper, wide, GAP);
            upper += GAP;
        }
        for column in columns(&docks.bottom).rev() {
            let high = least(&column.widget, gtk::Orientation::Vertical, wide);
            lower -= high;
            panel(&column.widget, left, lower, wide, high);
            lower -= GAP;
            column.place_handle(left, lower, wide, GAP);
        }
        [left, right, upper, lower]
    }

    fn shown(pieces: &[gtk::Widget]) -> impl DoubleEndedIterator<Item = &gtk::Widget> {
        pieces.iter().filter(|piece| piece.should_layout())
    }

    /// The space the stage leaves between the panels and `bars`: none, as
    /// a bar's own padding makes the gap, or the gap at a bare edge.
    fn beside(bars: &[gtk::Widget]) -> i32 {
        if shown(bars).next().is_some() { 0 } else { GAP }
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
        widget.append(&pieces.mark);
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

    /// What a drag can be over on the stage outside the columns and their
    /// handles: the backdrop, which lies under everything, and the
    /// documents' tabs. Neither holds a dock column.
    pub(crate) fn under_pointer(&self) -> Vec<gtk::Widget> {
        let pieces = self.layout.imp().pieces.borrow();
        let Some((pieces, ground)) = pieces.as_ref() else {
            return Vec::new();
        };
        vec![ground.backdrop.clone().upcast(), pieces.tabs.clone()]
    }

    /// All of the documents, their tabs and the canvas's clear part, in
    /// the stage's pixels.
    pub(crate) fn documents(&self) -> gtk::graphene::Rect {
        let covers = self.covers();
        let (width, height) = (self.widget.width(), self.widget.height());
        // the tabs head the clear part
        let head = self
            .layout
            .imp()
            .pieces
            .borrow()
            .as_ref()
            .map(|(pieces, _)| &pieces.tabs)
            .filter(|tabs| tabs.should_layout())
            .map_or(0, gtk::Widget::height);
        let top = covers.top - head;
        crate::canvas::rect(
            f64::from(covers.left),
            f64::from(top),
            f64::from(width - covers.left - covers.right),
            f64::from(height - top - covers.bottom),
        )
    }

    /// Calls `listener` with what the chrome covers whenever that changes.
    pub(crate) fn connect_covers(&self, listener: impl Fn(Covers) + 'static) {
        self.layout.imp().listener.replace(Some(Rc::new(listener)));
    }

    /// What the chrome covers now.
    pub(crate) fn covers(&self) -> Covers {
        self.layout.imp().covers.get()
    }

    /// Shows the image through the chrome as `glass` says, or keeps the
    /// chrome opaque.
    pub(crate) fn set_glass(&self, glass: Option<Glass>) {
        if let Some((_, ground)) = self.layout.imp().pieces.borrow().as_ref() {
            ground.backdrop.set_glass(glass);
        }
    }

    /// Shows the image of `canvas` through the chrome.
    pub(crate) fn set_canvas(&self, canvas: Option<&Canvas>) {
        if let Some((_, ground)) = self.layout.imp().pieces.borrow().as_ref() {
            ground.backdrop.set_canvas(canvas);
        }
    }

    /// Keeps clear of the header, `height` pixels high over the stage.
    pub(crate) fn set_header(&self, height: i32) {
        if self.layout.imp().header.replace(height) != height {
            self.layout.layout_changed();
        }
    }

    /// Stands `bars` across the window on the ground.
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
        self.restack();
        self.layout.layout_changed();
    }

    /// Stands the dock's columns around the documents.
    pub(crate) fn set_docks(&self, docks: Docks) {
        let imp = self.layout.imp();
        let old = imp.docks.take();
        for widget in old.widgets() {
            self.take_out(widget);
        }
        for widget in docks.widgets() {
            self.widget.append(widget);
        }
        imp.docks.replace(docks);
        self.restack();
        self.layout.layout_changed();
    }

    /// Orders the children as they are read and drawn: the documents and
    /// their ground, then from the top down the bars, the tabs and the
    /// panels, and the mark over everything.
    fn restack(&self) {
        let imp = self.layout.imp();
        let (pieces, bars, docks) = (imp.pieces.borrow(), imp.bars.borrow(), imp.docks.borrow());
        let Some((pieces, ground)) = pieces.as_ref() else {
            return;
        };
        let order = [ground.backdrop.upcast_ref(), &ground.surround]
            .into_iter()
            .chain(&bars.top)
            .chain([&pieces.tabs])
            .chain(docks.widgets())
            .chain(&bars.bottom)
            .chain([&pieces.mark]);
        let mut previous: Option<&gtk::Widget> = None;
        for widget in order {
            self.widget.reorder_child_after(widget, previous);
            previous = Some(widget);
        }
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
