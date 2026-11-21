// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Moving the dock's pieces by dragging them: a panel by its tab or icon, a
//! group by its head, a column by its bar. While something is dragged,
//! strips along the edges where it can land light up as the pointer passes
//! over them; letting go over one sends the move to the core, which names
//! every place.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};
use photolith::{Command, DockItem, DockPlace};

use super::Border;
use crate::bridge;
use crate::style::class;

/// What a landing place takes.
#[derive(Clone, Copy)]
pub(super) enum Takes {
    /// Anything: a place for a column.
    Anything,
    /// Panels and groups: a place in or between groups.
    Panels,
}

impl Takes {
    fn allows(self, item: DockItem) -> bool {
        match self {
            Self::Anything => true,
            Self::Panels => !matches!(item, DockItem::Column { .. }),
        }
    }
}

/// What a drag shows under the pointer.
pub(super) enum Look {
    /// Nothing: a column, whose landing strips show where it goes.
    Bare,
    /// A small panel with the icons and the name of what moves.
    Chip { icons: Vec<String>, name: String },
}

/// The drag in progress and the strips it lights up.
#[derive(Default)]
pub(super) struct Drag {
    item: Cell<Option<DockItem>>,
    /// Strips along edges, targets only while something is dragged.
    zones: RefCell<Vec<(gtk::Widget, Takes)>>,
    /// Between the parts of a chip, in pixels.
    gap: Rc<Cell<i32>>,
}

impl Drag {
    fn begin(&self, item: DockItem) {
        self.item.set(Some(item));
        for (zone, takes) in self.zones.borrow().iter() {
            zone.set_can_target(takes.allows(item));
        }
    }

    fn end(&self) {
        self.item.set(None);
        for (zone, _) in self.zones.borrow().iter() {
            zone.set_can_target(false);
        }
    }

    fn takes(&self, takes: Takes) -> bool {
        self.item.get().is_some_and(|item| takes.allows(item))
    }

    /// Starts over for a rebuild, which makes new strips: ends any drag,
    /// forgets the strips, and stands a chip's parts `gap` pixels apart.
    pub(super) fn reset(&self, gap: i32) {
        self.end();
        self.zones.borrow_mut().clear();
        self.gap.set(gap);
    }

    /// A strip `depth` deep along `border` of what it lies over, which
    /// takes a dragged item to `place`.
    pub(super) fn zone(
        self: &Rc<Self>,
        border: Border,
        depth: i32,
        takes: Takes,
        place: DockPlace,
    ) -> gtk::Widget {
        let strip = strip(border);
        strip.set_size_request(depth, depth);
        self.land(&strip, takes, move |_, _| Some(place));
        self.zones
            .borrow_mut()
            .push((strip.clone().upcast(), takes));
        strip.upcast()
    }

    /// Lets a dragged item land on `area` while `takes` allows it, at the
    /// place `place` finds for the pointer.
    pub(super) fn land(
        self: &Rc<Self>,
        area: &impl IsA<gtk::Widget>,
        takes: Takes,
        place: impl Fn(f64, f64) -> Option<DockPlace> + 'static,
    ) {
        let target =
            gtk::DropTarget::new(glib::BoxedAnyObject::static_type(), gdk::DragAction::MOVE);
        let dragging = Rc::clone(self);
        target.connect_accept(move |_, _| dragging.takes(takes));
        target.connect_drop(move |_, value, x, y| {
            let Ok(carried) = value.get::<glib::BoxedAnyObject>() else {
                return false;
            };
            let Ok(item) = carried.try_borrow::<DockItem>().map(|item| *item) else {
                return false;
            };
            let Some(to) = place(x, y) else {
                return false;
            };
            bridge::send(Command::DockMove { item, to });
            true
        });
        area.add_controller(target);
    }

    /// Lets `handle` be dragged, carrying what `picked` finds under the
    /// press, which says how it looks while it moves.
    pub(super) fn carry(
        self: &Rc<Self>,
        handle: &impl IsA<gtk::Widget>,
        picked: impl Fn(f64, f64) -> Option<(DockItem, Look)> + 'static,
    ) {
        let source = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        let drag = Rc::clone(self);
        let looks = Rc::new(RefCell::new(None));
        let showing = Rc::clone(&looks);
        source.connect_prepare(move |source, x, y| {
            let (item, look) = picked(x, y)?;
            match look {
                Look::Bare => source.set_icon(Some(&gdk::Paintable::new_empty(0, 0)), 0, 0),
                Look::Chip { .. } => source.set_icon(None::<&gdk::Paintable>, 0, 0),
            }
            showing.replace(Some(look));
            drag.begin(item);
            Some(gdk::ContentProvider::for_value(
                &glib::BoxedAnyObject::new(item).to_value(),
            ))
        });
        let gap = Rc::clone(&self.gap);
        source.connect_drag_begin(move |_, drag| {
            if let Some(Look::Chip { icons, name }) = looks.take() {
                gtk::DragIcon::for_drag(drag).set_child(Some(&chip(&icons, &name, gap.get())));
            }
        });
        let drag = Rc::clone(self);
        source.connect_drag_end(move |_, _, _| drag.end());
        handle.add_controller(source);
    }
}

/// The panel a dragged panel or group shows: its icons and a name.
fn chip(icons: &[String], name: &str, gap: i32) -> gtk::Box {
    let chip = gtk::Box::builder()
        .css_classes(["card", class::SOLID, class::ROW])
        .spacing(gap)
        .build();
    for icon in icons {
        chip.append(&gtk::Image::from_icon_name(icon));
    }
    chip.append(&gtk::Label::new(Some(name)));
    chip
}

/// A strip along `border`, showing a line there while something dragged
/// over it would land; a target only while a drag is on. Its border is the
/// screen's, as the core names places, whatever the language's direction.
fn strip(border: Border) -> gtk::Box {
    let line = gtk::Box::builder().css_classes([class::DROP_LINE]).build();
    let strip = gtk::Box::builder()
        .css_classes([class::DROP_ZONE])
        .can_target(false)
        .build();
    for part in [&strip, &line] {
        part.set_direction(gtk::TextDirection::Ltr);
    }
    let at = border.align();
    match border {
        Border::Top | Border::Bottom => {
            strip.set_valign(at);
            line.set_valign(at);
            line.set_hexpand(true);
        }
        Border::Left | Border::Right => {
            strip.set_halign(at);
            strip.set_orientation(gtk::Orientation::Vertical);
            line.set_halign(at);
            line.set_vexpand(true);
        }
    }
    strip.append(&line);
    strip
}
