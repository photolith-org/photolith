// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Window stage layout: full-window document backdrop underneath top/bottom
//! bars, dock columns, document tabs, and the drag drop mark.
//!
//! GTK mirrors no layout of the app's own: `sides` puts the start columns at the right in
//! right-to-left text.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

use crate::backdrop::{Backdrop, Glass};
use crate::canvas::Canvas;
use crate::style::class;

/// Logical-pixel chrome insets from the stage edges around the clear canvas area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Covers {
    pub(crate) top: i32,
    pub(crate) bottom: i32,
    pub(crate) left: i32,
    pub(crate) right: i32,
}

pub(crate) struct Pieces {
    pub(crate) documents: gtk::Widget,
    pub(crate) tabs: gtk::Widget,
    pub(crate) mark: gtk::Widget,
}

#[derive(Default)]
pub(crate) struct Bars {
    pub(crate) top: Vec<gtk::Widget>,
    pub(crate) bottom: Vec<gtk::Widget>,
}

pub(crate) struct Column {
    pub(crate) widget: gtk::Widget,
    pub(crate) handle: Option<gtk::Widget>,
}

#[derive(Default)]
pub(crate) struct Docks {
    pub(crate) start: Vec<Column>,
    pub(crate) end: Vec<Column>,
    pub(crate) top: Vec<Column>,
    pub(crate) bottom: Vec<Column>,
}

impl Docks {
    fn widgets(&self) -> impl Iterator<Item = &gtk::Widget> {
        self.start
            .iter()
            .chain(&self.end)
            .chain(&self.top)
            .chain(&self.bottom)
            .flat_map(|column| std::iter::once(&column.widget).chain(&column.handle))
    }
}

struct Ground {
    backdrop: Backdrop,
    surround: gtk::Widget,
    /// The shown canvas, which draws its focus ring on the surround.
    ringed: RefCell<Option<Canvas>>,
}

impl Ground {
    /// Has `canvas`, and no other, draw its focus ring on the surround.
    fn ring(&self, canvas: Option<&Canvas>) {
        if let Some(old) = self.ringed.replace(canvas.cloned()) {
            old.ring_on(None);
        }
        if let Some(canvas) = canvas {
            canvas.ring_on(Some(&self.surround));
        }
    }
}

mod imp {
    use super::{Bars, Cell, Column, Covers, Docks, Ground, Pieces, Rc, RefCell};
    use crate::backdrop::{Area, Chrome};
    use crate::metrics::{CARD_RADIUS, GAP};
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    pub(super) type Listener = Rc<dyn Fn(Covers)>;

    #[derive(Default)]
    pub(crate) struct StageLayout {
        pub(super) pieces: RefCell<Option<(Pieces, Ground)>>,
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

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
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
            let mut panels = Vec::new();
            let [left, right, mut upper, lower] =
                place_docks(&docks, widget.direction(), width, (start, end), &mut panels);
            let wide = (right - left).max(0);
            // Document tabs supply the top rounded corners when visible.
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
        fn least(&self, orientation: gtk::Orientation) -> i32 {
            if self.pieces.borrow().is_none() {
                return 0;
            }
            let (bars, docks) = (self.bars.borrow(), self.docks.borrow());
            let least = |piece: &gtk::Widget| least(piece, orientation, -1);
            if orientation == gtk::Orientation::Horizontal {
                let bars = shown(&bars.top).chain(shown(&bars.bottom));
                let bars = bars.map(least).max().unwrap_or(0);
                self.row(None).max(bars)
            } else {
                let sides = columns(&docks.start).chain(columns(&docks.end));
                let sides = sides.map(|side| least(&side.widget)).max().unwrap_or(0);
                self.above_and_below() + sides.max(self.stack(None))
            }
        }

        /// Least width of the row across the stage: its gaps, the side columns but `without`,
        /// each with its gap, and the widest of what stands between them.
        fn row(&self, without: Option<&gtk::Widget>) -> i32 {
            let (pieces, docks) = (self.pieces.borrow(), self.docks.borrow());
            let least = |piece: &gtk::Widget| least(piece, gtk::Orientation::Horizontal, -1);
            let sides: i32 = columns(&docks.start)
                .chain(columns(&docks.end))
                .filter(|side| Some(&side.widget) != without)
                .map(|side| least(&side.widget) + GAP)
                .sum();
            let between = columns(&docks.top)
                .chain(columns(&docks.bottom))
                .map(|column| &column.widget)
                .chain(tabs(pieces.as_ref()))
                .map(least)
                .max()
                .unwrap_or(0);
            2 * GAP + sides + between
        }

        /// Least height of what stands between the side columns: the columns above and below
        /// the documents but `without`, each with its gap, and the document tabs.
        fn stack(&self, without: Option<&gtk::Widget>) -> i32 {
            let (pieces, docks) = (self.pieces.borrow(), self.docks.borrow());
            let least = |piece: &gtk::Widget| least(piece, gtk::Orientation::Vertical, -1);
            let gapped: i32 = columns(&docks.top)
                .chain(columns(&docks.bottom))
                .filter(|column| Some(&column.widget) != without)
                .map(|column| least(&column.widget) + GAP)
                .sum();
            gapped + tabs(pieces.as_ref()).map_or(0, least)
        }

        /// Height of the header and the bars, with a gap at each end that has no bar.
        fn above_and_below(&self) -> i32 {
            let bars = self.bars.borrow();
            let high: i32 = shown(&bars.top)
                .chain(shown(&bars.bottom))
                .map(|bar| natural(bar, gtk::Orientation::Vertical, -1))
                .sum();
            self.header.get() + high + beside(&bars.top) + beside(&bars.bottom)
        }

        /// Largest thickness `column` fits across a stage of `width` by `height`: the stage
        /// less the least of every other part along the column's way. The column's own size
        /// takes no part, so the figure holds while a new size of it is still to be laid out.
        pub(super) fn room_for(&self, column: &gtk::Widget, width: i32, height: i32) -> i32 {
            let docks = self.docks.borrow();
            let holds = |side: &[Column]| side.iter().any(|placed| placed.widget == *column);
            if holds(&docks.start) || holds(&docks.end) {
                width - self.row(Some(column)) - GAP
            } else if holds(&docks.top) || holds(&docks.bottom) {
                height - self.above_and_below() - self.stack(Some(column)) - GAP
            } else {
                0
            }
        }

        /// Notify via idle callback so listeners do not mutate layout during `size_allocate`.
        fn tell(&self, covers: Covers) {
            if self.covers.replace(covers) == covers {
                return;
            }
            if let Some(listener) = self.listener.borrow().clone() {
                glib::idle_add_local_once(move || listener(covers));
            }
        }
    }

    /// Allocates side then top/bottom dock columns; returns remaining `[left, right, top, bottom]`.
    fn place_docks(
        docks: &Docks,
        direction: gtk::TextDirection,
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
        let [at_left, at_right] = sides(docks, direction);
        let mut left = GAP;
        for column in at_left {
            let wide = least(&column.widget, gtk::Orientation::Horizontal, -1);
            panel(&column.widget, left, start, wide, tall);
            left += wide;
            column.place_handle(left, start, GAP, tall);
            left += GAP;
        }
        let mut right = width - GAP;
        for column in at_right {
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

    /// The columns at the window's left and at its right, each from the window's edge inward.
    fn sides(docks: &Docks, direction: gtk::TextDirection) -> [Vec<&Column>; 2] {
        let start = columns(&docks.start).collect();
        let end = columns(&docks.end).rev().collect();
        match direction {
            gtk::TextDirection::Rtl => [end, start],
            _ => [start, end],
        }
    }

    fn shown(pieces: &[gtk::Widget]) -> impl DoubleEndedIterator<Item = &gtk::Widget> {
        pieces.iter().filter(|piece| piece.should_layout())
    }

    /// Bars supply their own padding; bare window edges need an explicit GAP.
    fn beside(bars: &[gtk::Widget]) -> i32 {
        if shown(bars).next().is_some() { 0 } else { GAP }
    }

    fn columns(columns: &[Column]) -> impl DoubleEndedIterator<Item = &Column> {
        columns
            .iter()
            .filter(|column| column.widget.should_layout())
    }

    impl Column {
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

    /// The document tabs, where they are shown.
    fn tabs(pieces: Option<&(Pieces, Ground)>) -> Option<&gtk::Widget> {
        pieces
            .map(|(pieces, _)| &pieces.tabs)
            .filter(|tabs| tabs.should_layout())
    }

    fn natural(widget: &gtk::Widget, orientation: gtk::Orientation, for_size: i32) -> i32 {
        let (min, nat, _, _) = widget.measure(orientation, for_size);
        nat.max(min)
    }
}

glib::wrapper! {
    pub(crate) struct StageLayout(ObjectSubclass<imp::StageLayout>)
        @extends gtk::LayoutManager;
}

impl StageLayout {
    /// Largest thickness a dock `column` fits across its side of the stage that holds it, in
    /// pixels; it does not depend on the column's own size.
    pub(crate) fn room_for(&self, column: &gtk::Widget) -> i32 {
        let Some(stage) = column.parent() else {
            return 0;
        };
        self.imp().room_for(column, stage.width(), stage.height())
    }
}

pub(crate) struct Stage {
    widget: gtk::Box,
    layout: StageLayout,
}

impl Stage {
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
            ringed: RefCell::default(),
        };
        widget.append(&ground.backdrop);
        widget.append(&ground.surround);
        widget.append(&pieces.tabs);
        widget.append(&pieces.mark);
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

    /// Non-column stage targets for dock drops (neither contains any dock column).
    pub(crate) fn under_pointer(&self) -> Vec<gtk::Widget> {
        let pieces = self.layout.imp().pieces.borrow();
        let Some((pieces, ground)) = pieces.as_ref() else {
            return Vec::new();
        };
        vec![ground.backdrop.clone().upcast(), pieces.tabs.clone()]
    }

    /// Bounds of the document region (tabs + clear canvas) in stage pixels.
    pub(crate) fn documents(&self) -> gtk::graphene::Rect {
        let covers = self.covers();
        let (width, height) = (self.widget.width(), self.widget.height());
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

    pub(crate) fn connect_covers(&self, listener: impl Fn(Covers) + 'static) {
        self.layout.imp().listener.replace(Some(Rc::new(listener)));
    }

    pub(crate) fn covers(&self) -> Covers {
        self.layout.imp().covers.get()
    }

    pub(crate) fn set_glass(&self, glass: Option<Glass>) {
        if let Some((_, ground)) = self.layout.imp().pieces.borrow().as_ref() {
            ground.backdrop.set_glass(glass);
        }
    }

    pub(crate) fn set_canvas(&self, canvas: Option<&Canvas>) {
        if let Some((_, ground)) = self.layout.imp().pieces.borrow().as_ref() {
            ground.backdrop.set_canvas(canvas);
            ground.ring(canvas);
        }
    }

    pub(crate) fn set_header(&self, height: i32) {
        if self.layout.imp().header.replace(height) != height {
            self.layout.layout_changed();
        }
    }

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

    /// Z-order and focus order: backdrop/surround, top bars, tabs, docks, bottom bars, drop mark.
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

fn drawn(style: &str) -> gtk::Widget {
    gtk::Box::builder()
        .css_classes([style])
        .can_target(false)
        .build()
        .upcast()
}
