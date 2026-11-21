// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Resizing the dock: an open column from the gap along its documents
//! side, where the stage lays its handle, a group from the separator after
//! it. The size follows the pointer
//! while the drag lasts and goes to the core as a command when it is let
//! go, within the core's limits and what the window has room for.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use photolith::{ColumnId, Command, GroupId};

use super::{Flank, across, pixels};
use crate::bridge;
use crate::groups::GroupsLayout;

/// The handle that resizes `column` across, between `limits`, for the
/// gap on its documents side.
pub(super) fn column(
    column: &gtk::Overlay,
    id: ColumnId,
    flank: Flank,
    limits: [u32; 2],
) -> gtk::Widget {
    let runs = flank.runs();
    let way = across(runs);
    let strip = gtk::Box::new(way, 0);
    strip.set_cursor_from_name(Some(match runs {
        gtk::Orientation::Vertical => "col-resize",
        _ => "row-resize",
    }));
    let resize = gtk::GestureDrag::new();
    // the size at the press, the most the window can give it, and where
    // the pointer was
    let start = Rc::new(Cell::new((0, 0, 0.0)));
    let (measured, from) = (column.clone(), Rc::clone(&start));
    resize.connect_drag_begin(move |drag, _, _| {
        // as far as the window can give before the documents' least
        let room = measured.root().map_or(0, |root| {
            let (least, ..) = root.measure(way, -1);
            (thickness(&root, runs) - least).max(0)
        });
        let size = thickness(&measured, runs);
        let at = pointer(drag, 0.0, 0.0, way).unwrap_or_default();
        from.set((size, size + room, at));
    });
    let [least, most] = limits.map(pixels);
    let sign = if flank.after_documents() { -1.0 } else { 1.0 };
    let sized = move |drag: &gtk::GestureDrag, dx: f64, dy: f64| {
        let (size, room, at) = start.get();
        let moved = pointer(drag, dx, dy, way).map_or(0.0, |now| now - at);
        whole(f64::from(size) + sign * moved).clamp(least, most.min(room).max(least))
    };
    let (resized, size) = (column.clone(), sized.clone());
    resize.connect_drag_update(move |drag, dx, dy| match runs {
        gtk::Orientation::Vertical => resized.set_width_request(size(drag, dx, dy)),
        _ => resized.set_height_request(size(drag, dx, dy)),
    });
    resize.connect_drag_end(move |drag, dx, dy| {
        let size = u32::try_from(sized(drag, dx, dy)).unwrap_or_default();
        bridge::send(Command::DockResizeColumn { column: id, size });
    });
    strip.add_controller(resize);
    strip.upcast()
}

/// The separator after a group, which resizes it against the groups after
/// it while it can be targeted.
pub(super) struct Handle {
    pub(super) group: GroupId,
    /// The group's place among the column body's children.
    pub(super) place: usize,
    pub(super) line: gtk::Separator,
}

/// Lets the separators of `body`, an open column's groups laid out by
/// `layout`, be dragged between `limits`. A separator is a line, so the
/// pointer takes it within `reach` pixels of either side, as GTK's paned
/// takes its handle; anywhere else the press goes on to the groups.
pub(super) fn groups(
    body: &gtk::Box,
    layout: &GroupsLayout,
    handles: Vec<Handle>,
    limits: [u32; 2],
    reach: i32,
) {
    let runs = layout.along();
    let cursor = match runs {
        gtk::Orientation::Vertical => "row-resize",
        _ => "col-resize",
    };
    // the group before the separator the pointer at x, y takes, and its
    // place in the column
    let near = {
        let body = body.clone();
        let reach = f64::from(reach);
        Rc::new(move |x: f64, y: f64| {
            let at = match runs {
                gtk::Orientation::Vertical => y,
                _ => x,
            };
            handles
                .iter()
                .find(|handle| {
                    handle.line.can_target()
                        && handle.line.compute_bounds(&body).is_some_and(|bounds| {
                            let (start, size) = match runs {
                                gtk::Orientation::Vertical => (bounds.y(), bounds.height()),
                                _ => (bounds.x(), bounds.width()),
                            };
                            let (start, size) = (f64::from(start), f64::from(size));
                            at >= start - reach && at <= start + size + reach
                        })
                })
                .map(|handle| (handle.group, handle.place))
        })
    };
    let hover = gtk::EventControllerMotion::new();
    let (shown, finds) = (body.clone(), Rc::clone(&near));
    hover.connect_motion(move |_, x, y| {
        shown.set_cursor_from_name(finds(x, y).map(|_| cursor));
    });
    let shown = body.clone();
    hover.connect_leave(move |_| shown.set_cursor(None::<&gtk::gdk::Cursor>));
    body.add_controller(hover);

    let resize = gtk::GestureDrag::new();
    resize.set_propagation_phase(gtk::PropagationPhase::Capture);
    let start: Rc<Cell<Option<Press>>> = Rc::default();
    let (holder, measured, from) = (body.clone(), layout.clone(), Rc::clone(&start));
    resize.connect_drag_begin(move |drag, x, y| {
        let Some((group, place)) = near(x, y) else {
            drag.set_state(gtk::EventSequenceState::Denied);
            return;
        };
        drag.set_state(gtk::EventSequenceState::Claimed);
        let size = std::iter::successors(holder.first_child(), gtk::Widget::next_sibling)
            .nth(place)
            .map_or(0, |widget| thickness(&widget, across(runs)));
        // as far as the space after it can give, the others untouched
        let room = measured.room_for(holder.upcast_ref(), place);
        from.set(Some(Press {
            group,
            place,
            size,
            most: size + room,
            at: pointer(drag, 0.0, 0.0, runs).unwrap_or_default(),
        }));
    });
    let [least, most] = limits.map(pixels);
    let ended = Rc::clone(&start);
    let sized = move |drag: &gtk::GestureDrag, dx: f64, dy: f64| {
        let press = start.get()?;
        let moved = pointer(drag, dx, dy, runs).map_or(0.0, |now| now - press.at);
        let size =
            whole(f64::from(press.size) + moved).clamp(least, most.min(press.most).max(least));
        Some((press, size))
    };
    let (resized, size) = (layout.clone(), sized.clone());
    resize.connect_drag_update(move |drag, dx, dy| {
        if let Some((press, size)) = size(drag, dx, dy) {
            resized.set_size(press.place, Some(size));
        }
    });
    resize.connect_drag_end(move |drag, dx, dy| {
        if let Some((press, size)) = sized(drag, dx, dy) {
            let size = u32::try_from(size).unwrap_or_default();
            bridge::send(Command::DockResizeGroup {
                group: press.group,
                size,
            });
        }
        ended.set(None);
    });
    body.add_controller(resize);
}

/// A separator pressed: the group before it and its place in the column,
/// its size then, the most it can grow to without the others giving up
/// size, and where the pointer was.
#[derive(Clone, Copy)]
struct Press {
    group: GroupId,
    place: usize,
    size: i32,
    most: i32,
    at: f64,
}

/// How thick `widget` is across a column running `runs`.
fn thickness(widget: &impl IsA<gtk::Widget>, runs: gtk::Orientation) -> i32 {
    match runs {
        gtk::Orientation::Vertical => widget.width(),
        _ => widget.height(),
    }
}

/// Where the pointer of `drag` is along `way` in the window, `dx` and `dy`
/// from where it was pressed. GTK gives a drag's offsets from the pressed
/// widget, which moves when it resizes what it is beside; counted in the
/// window, the size follows the pointer steadily.
fn pointer(drag: &gtk::GestureDrag, dx: f64, dy: f64, way: gtk::Orientation) -> Option<f64> {
    let handle = drag.widget()?;
    let root = handle.root()?;
    let (x, y) = drag.start_point()?;
    let point = gtk::graphene::Point::new(narrow(x + dx), narrow(y + dy));
    let point = handle.compute_point(&root, &point)?;
    Some(f64::from(match way {
        gtk::Orientation::Horizontal => point.x(),
        _ => point.y(),
    }))
}

/// A pointer position as GSK takes it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "pointer positions are far inside f32's range"
)]
fn narrow(position: f64) -> f32 {
    position as f32
}

/// A whole pixel for a position or size.
#[expect(
    clippy::cast_possible_truncation,
    reason = "positions and sizes in a window are far inside i32's range"
)]
fn whole(position: f64) -> i32 {
    position.round() as i32
}
