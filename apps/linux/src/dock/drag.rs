// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Moving the dock's parts by dragging them: a panel by its tab or icon, a
//! group by its head, a column by its bar. Every part shows the same chip
//! under the pointer. Each column, and the documents, is one drop target:
//! it asks `places` where the part would land, one mark shows that place,
//! and letting go sends the move to the core, which names every place.
//! The dock is not rebuilt while a drag is on, so what started it stays
//! until GTK has finished with it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use photolith::{Command, DockItem, DockPlace};

use super::places::Rect;
use crate::bridge;
use crate::canvas::{narrow, rect};
use crate::style::class;

/// What a drag shows under the pointer: the icons and the name of what
/// moves.
pub(super) struct Chip {
    pub(super) icons: Vec<String>,
    pub(super) name: String,
}

/// What is dragged, and whether it goes only where a column goes.
#[derive(Clone, Copy)]
pub(super) struct Carried {
    pub(super) item: DockItem,
    pub(super) column_only: bool,
}

/// How the mark shows a place, in the pixels of the area that found it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Shown {
    /// A line where the part goes: beside, between.
    Line(Rect),
    /// A ring around the group the part goes into.
    Ring(Rect),
}

/// The drag in progress, the mark it shows, and what waits for its end.
pub(super) struct Drag {
    carried: Cell<Option<Carried>>,
    mark: Mark,
    /// Between the parts of a chip, in pixels.
    gap: Cell<i32>,
    /// Called once a drag has ended.
    settled: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Drag {
    /// A drag that shows its places with `mark`.
    pub(super) fn new(mark: Mark) -> Self {
        Self {
            carried: Cell::new(None),
            mark,
            gap: Cell::new(0),
            settled: RefCell::default(),
        }
    }

    /// Whether a drag is on.
    pub(super) fn active(&self) -> bool {
        self.carried.get().is_some()
    }

    /// Calls `settled` after every drag, once GTK is done with it.
    pub(super) fn connect_settled(&self, settled: impl Fn() + 'static) {
        self.settled.replace(Some(Rc::new(settled)));
    }

    /// Stands a chip's parts `gap` pixels apart.
    pub(super) fn set_gap(&self, gap: i32) {
        self.gap.set(gap);
    }

    /// Draws the mark's lines `line` pixels thick.
    pub(super) fn set_line(&self, line: i32) {
        self.mark.set_line(line);
    }

    fn end(&self) {
        self.carried.set(None);
        self.mark.show(None);
        if let Some(settled) = self.settled.borrow().clone() {
            glib::idle_add_local_once(move || settled());
        }
    }

    /// Lets a part land on `area` at the place `find` names for the pointer
    /// there, given what is carried, shown as `find` says.
    pub(super) fn target(
        self: &Rc<Self>,
        area: &impl IsA<gtk::Widget>,
        find: impl Fn(Carried, f64, f64) -> Option<(DockPlace, Shown)> + 'static,
    ) {
        let target =
            gtk::DropTarget::new(glib::BoxedAnyObject::static_type(), gdk::DragAction::MOVE);
        let find = Rc::new(find);
        let drag = Rc::clone(self);
        target.connect_accept(move |_, _| drag.active());
        let (drag, finds, from) = (Rc::clone(self), Rc::clone(&find), area.clone().upcast());
        target.connect_motion(move |_, x, y| {
            let found = drag.carried.get().and_then(|carried| finds(carried, x, y));
            drag.mark
                .show(found.map(|(_, shown)| (shown, from.clone())));
            if found.is_some() {
                gdk::DragAction::MOVE
            } else {
                gdk::DragAction::empty()
            }
        });
        let drag = Rc::clone(self);
        target.connect_leave(move |_| drag.mark.show(None));
        let drag = Rc::clone(self);
        target.connect_drop(move |_, _, x, y| {
            let Some(carried) = drag.carried.get() else {
                return false;
            };
            let Some((to, _)) = find(carried, x, y) else {
                return false;
            };
            drag.mark.show(None);
            bridge::send(Command::DockMove {
                item: carried.item,
                to,
            });
            true
        });
        area.add_controller(target);
    }

    /// Lets `handle` be dragged, carrying what `picked` finds under the
    /// press, with the chip it shows.
    pub(super) fn carry(
        self: &Rc<Self>,
        handle: &impl IsA<gtk::Widget>,
        picked: impl Fn(f64, f64) -> Option<(Carried, Chip)> + 'static,
    ) {
        let source = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        let drag = Rc::clone(self);
        let chips = Rc::new(RefCell::new(None));
        let shown = Rc::clone(&chips);
        source.connect_prepare(move |_, x, y| {
            let (carried, chip) = picked(x, y)?;
            shown.replace(Some(chip));
            drag.carried.set(Some(carried));
            Some(gdk::ContentProvider::for_value(
                &glib::BoxedAnyObject::new(carried.item).to_value(),
            ))
        });
        let drag = Rc::clone(self);
        // the default icon is a picture of the handle; the chip replaces it
        source.connect_drag_begin(move |source, started| {
            source.set_icon(None::<&gdk::Paintable>, 0, 0);
            if let Some(Chip { icons, name }) = chips.take() {
                let chip = chip(&icons, &name, drag.gap.get());
                // the pointer on the first icon, whatever the chip's length
                let middle = chip.measure(gtk::Orientation::Vertical, -1).1 / 2;
                gtk::DragIcon::for_drag(started).set_child(Some(&chip));
                started.set_hotspot(middle, middle);
            }
        });
        let drag = Rc::clone(self);
        source.connect_drag_end(move |_, _, _| drag.end());
        handle.add_controller(source);
    }
}

/// The chip a drag shows: a panel's icons and a name in a small panel of
/// its own.
fn chip(icons: &[String], name: &str, gap: i32) -> gtk::Box {
    let chip = gtk::Box::builder()
        .css_classes([class::CHIP, class::ROW])
        .spacing(gap)
        .build();
    for icon in icons {
        chip.append(&gtk::Image::from_icon_name(icon));
    }
    chip.append(&gtk::Label::new(Some(name)));
    chip
}

mod imp {
    use std::cell::Cell;

    use adw::subclass::prelude::*;
    use gtk::glib;

    use super::Shown;

    #[derive(Default)]
    pub(crate) struct Mark {
        /// What it shows, in its own pixels.
        pub(super) shown: Cell<Option<Shown>>,
        /// How thick its lines are.
        pub(super) line: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Mark {
        const NAME: &'static str = "PhotolithDropMark";
        type Type = super::Mark;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Mark {}

    impl WidgetImpl for Mark {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.obj().draw(snapshot);
        }
    }
}

glib::wrapper! {
    /// The one mark that shows where a dragged part would land, over
    /// everything the dock and the documents hold.
    pub(crate) struct Mark(ObjectSubclass<imp::Mark>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Mark {
    /// A mark drawing lines `line` pixels thick, in the accent as the
    /// stylesheet's `color`, letting the pointer through.
    pub(crate) fn new() -> Self {
        let mark: Self = glib::Object::builder()
            .property("can-target", false)
            .build();
        mark.add_css_class(class::DROP_MARK);
        mark
    }

    pub(crate) fn set_line(&self, line: i32) {
        self.imp().line.set(f64::from(line));
    }

    /// Shows the place `shown` in the pixels of `from`, or nothing.
    fn show(&self, shown: Option<(Shown, gtk::Widget)>) {
        let here = shown.and_then(|(shown, from)| {
            let moved = |rect: Rect| {
                let corner = graphene::Point::new(narrow(rect.x), narrow(rect.y));
                let corner = from.compute_point(self, &corner)?;
                Some(Rect {
                    x: f64::from(corner.x()),
                    y: f64::from(corner.y()),
                    ..rect
                })
            };
            match shown {
                Shown::Line(rect) => moved(rect).map(Shown::Line),
                Shown::Ring(rect) => moved(rect).map(Shown::Ring),
            }
        });
        if self.imp().shown.replace(here) != here {
            self.queue_draw();
        }
    }

    fn draw(&self, snapshot: &gtk::Snapshot) {
        let line = self.imp().line.get();
        let color = self.color();
        let rounded = |area: Rect, radius: f64| {
            let corner = graphene::Size::new(narrow(radius), narrow(radius));
            let bounds = rect(area.x, area.y, area.width, area.height);
            gsk::RoundedRect::new(bounds, corner, corner, corner, corner)
        };
        match self.imp().shown.get() {
            Some(Shown::Line(area)) => {
                snapshot.push_rounded_clip(&rounded(area, line / 2.0));
                snapshot.append_color(&color, &rect(area.x, area.y, area.width, area.height));
                snapshot.pop();
            }
            Some(Shown::Ring(area)) => {
                let width = narrow(line);
                snapshot.append_border(
                    &rounded(area, line),
                    &[width; 4],
                    &[color, color, color, color],
                );
            }
            None => {}
        }
    }
}

impl Default for Mark {
    fn default() -> Self {
        Self::new()
    }
}
