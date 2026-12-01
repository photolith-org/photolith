// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Resizing the dock: an open column from the gap along its documents
//! side, where the stage lays its handle, a group from the separator after
//! it. The size follows the pointer while the drag lasts and goes to the
//! core as a command when it is let go. A handle also moves a step at a
//! time without a drag: by the arrow keys while it has the focus, and from
//! its menu. Either way the size stays within the core's limits and what
//! the window has room for.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio};
use photolith::{ColumnId, Command, DockLimits, DockWords, GroupId, Text};

use super::{Flank, across, pixels};
use crate::bridge;
use crate::context;
use crate::groups::GroupsLayout;
use crate::style::class;

/// The group of a handle's actions, and the actions.
const ACTIONS: &str = "handle";
const LARGER: &str = "larger";
const SMALLER: &str = "smaller";

/// The ways to move a handle without a drag: by the arrow keys while it
/// has the focus, and from its menu.
pub(super) struct Steps {
    actions: gio::SimpleActionGroup,
    menu: gtk::PopoverMenu,
}

impl Steps {
    /// For `handle`, named `name`, whose part the first of `keys` makes
    /// larger and the second smaller.
    pub(super) fn new(
        handle: &impl IsA<gtk::Widget>,
        name: &Text,
        keys: [gdk::Key; 2],
        words: &DockWords,
    ) -> Self {
        let handle = handle.upcast_ref::<gtk::Widget>();
        handle.set_focusable(true);
        handle.add_css_class(class::HANDLE);
        handle.update_property(&[gtk::accessible::Property::Label(name.as_str())]);
        let actions = gio::SimpleActionGroup::new();
        handle.insert_action_group(ACTIONS, Some(&actions));
        let model = gio::Menu::new();
        let controller = gtk::ShortcutController::new();
        let steps = [(LARGER, &words.larger), (SMALLER, &words.smaller)];
        for ((action, said), key) in steps.into_iter().zip(keys) {
            let name = format!("{ACTIONS}.{action}");
            model.append(Some(said.as_str()), Some(&name));
            controller.add_shortcut(gtk::Shortcut::new(
                Some(gtk::KeyvalTrigger::new(key, gdk::ModifierType::empty())),
                Some(gtk::NamedAction::new(&name)),
            ));
        }
        handle.add_controller(controller);
        let menu = gtk::PopoverMenu::from_model(Some(&model));
        context::opens(&menu, handle, handle);
        Self { actions, menu }
    }

    /// Calls `change` with 1 for a step larger and -1 for one smaller.
    fn connect(&self, change: impl Fn(i32) + Clone + 'static) {
        for (name, way) in [(LARGER, 1), (SMALLER, -1)] {
            let action = gio::SimpleAction::new(name, None);
            let change = change.clone();
            action.connect_activate(move |_, _| change(way));
            self.actions.add_action(&action);
        }
    }
}

/// `size` kept between `limits`, and to the `most` there is room for while
/// that is not under the least.
fn kept(size: i32, limits: [u32; 2], most: i32) -> i32 {
    let [least, limit] = limits.map(pixels);
    size.clamp(least, limit.min(most).max(least))
}

/// The size of `column`, which runs `runs`, across, and the most it can
/// grow to: as far as the window can give before the documents' least.
fn column_room(column: &gtk::Overlay, runs: gtk::Orientation) -> (i32, i32) {
    let room = column.root().map_or(0, |root| {
        let (least, ..) = root.measure(across(runs), -1);
        (thickness(&root, runs) - least).max(0)
    });
    let size = thickness(column, runs);
    (size, size + room)
}

/// The size along `body` of the group at `place` in it, and the most it
/// can grow to: as far as the space after it can give, the others
/// untouched.
fn group_room(body: &gtk::Box, layout: &GroupsLayout, place: usize) -> (i32, i32) {
    let size = std::iter::successors(body.first_child(), gtk::Widget::next_sibling)
        .nth(place)
        .map_or(0, |widget| thickness(&widget, across(layout.along())));
    (size, size + layout.room_for(body.upcast_ref(), place))
}

/// The handle that resizes `column` across, within `limits`, for the gap
/// on its documents side.
pub(super) fn column(
    column: &gtk::Overlay,
    id: ColumnId,
    flank: Flank,
    limits: DockLimits,
    words: &DockWords,
) -> gtk::Widget {
    let runs = flank.runs();
    let way = across(runs);
    // draws nothing; a box would pass the Tab key on to its children, and
    // never take it
    let strip = gtk::DrawingArea::builder()
        .accessible_role(gtk::AccessibleRole::Separator)
        .build();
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
        let (size, most) = column_room(&measured, runs);
        let at = pointer(drag, 0.0, 0.0, way).unwrap_or_default();
        from.set((size, most, at));
    });
    let sign = if flank.after_documents() { -1.0 } else { 1.0 };
    let sized = move |drag: &gtk::GestureDrag, dx: f64, dy: f64| {
        let (size, most, at) = start.get();
        let moved = pointer(drag, dx, dy, way).map_or(0.0, |now| now - at);
        kept(whole(f64::from(size) + sign * moved), limits.columns, most)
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
    // the arrows move the handle the way they point
    let keys = match flank {
        Flank::Left => [gdk::Key::Right, gdk::Key::Left],
        Flank::Right => [gdk::Key::Left, gdk::Key::Right],
        Flank::Top => [gdk::Key::Down, gdk::Key::Up],
        Flank::Bottom => [gdk::Key::Up, gdk::Key::Down],
    };
    let stepped = column.downgrade();
    Steps::new(&strip, &words.column_size, keys, words).connect(move |way| {
        if let Some(column) = stepped.upgrade() {
            let (size, most) = column_room(&column, runs);
            let size = kept(size + way * pixels(limits.step), limits.columns, most);
            let size = u32::try_from(size).unwrap_or_default();
            bridge::send(Command::DockResizeColumn { column: id, size });
        }
    });
    strip.upcast()
}

/// The separator after a group, which resizes it against the groups after
/// it while it can be targeted.
pub(super) struct Handle {
    pub(super) group: GroupId,
    /// The group's place among the column body's children.
    pub(super) place: usize,
    pub(super) line: gtk::Separator,
    pub(super) steps: Steps,
}

/// The keys that move the separator after a group along a column running
/// `runs`: the one that makes the group larger, then smaller.
pub(super) fn group_keys(runs: gtk::Orientation) -> [gdk::Key; 2] {
    match runs {
        gtk::Orientation::Vertical => [gdk::Key::Down, gdk::Key::Up],
        _ => [gdk::Key::Right, gdk::Key::Left],
    }
}

/// Lets the separators of `body`, laid out by `layout`, be moved a step at
/// a time within `limits`.
fn group_steps(body: &gtk::Box, layout: &GroupsLayout, handles: &[Handle], limits: DockLimits) {
    for handle in handles {
        let (holder, measured) = (body.downgrade(), layout.downgrade());
        let (group, place) = (handle.group, handle.place);
        handle.steps.connect(move |way| {
            if let (Some(body), Some(layout)) = (holder.upgrade(), measured.upgrade()) {
                let (size, most) = group_room(&body, &layout, place);
                let size = kept(size + way * pixels(limits.step), limits.groups, most);
                let size = u32::try_from(size).unwrap_or_default();
                bridge::send(Command::DockResizeGroup { group, size });
            }
        });
    }
}

/// Lets the separators of `body`, an open column's groups laid out by
/// `layout`, be dragged or stepped within `limits`. A separator is a line, so the
/// pointer takes it within `reach` pixels of either side, as GTK's paned
/// takes its handle; anywhere else the press goes on to the groups.
pub(super) fn groups(
    body: &gtk::Box,
    layout: &GroupsLayout,
    handles: Vec<Handle>,
    limits: DockLimits,
    reach: i32,
) {
    let runs = layout.along();
    group_steps(body, layout, &handles, limits);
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
                .map(|handle| (handle.group, handle.place, handle.steps.menu.clone()))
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
    let pressed = Rc::clone(&near);
    resize.connect_drag_begin(move |drag, x, y| {
        let Some((group, place, _)) = pressed(x, y) else {
            drag.set_state(gtk::EventSequenceState::Denied);
            return;
        };
        drag.set_state(gtk::EventSequenceState::Claimed);
        let (size, most) = group_room(&holder, &measured, place);
        from.set(Some(Press {
            group,
            place,
            size,
            most,
            at: pointer(drag, 0.0, 0.0, runs).unwrap_or_default(),
        }));
    });
    let ended = Rc::clone(&start);
    let sized = move |drag: &gtk::GestureDrag, dx: f64, dy: f64| {
        let press = start.get()?;
        let moved = pointer(drag, dx, dy, runs).map_or(0.0, |now| now - press.at);
        let size = kept(
            whole(f64::from(press.size) + moved),
            limits.groups,
            press.most,
        );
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

    // the line is too thin to click, so its menu opens as far from it as a
    // drag starts
    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    click.connect_pressed(move |click, _, x, y| {
        if let Some((_, _, menu)) = near(x, y) {
            click.set_state(gtk::EventSequenceState::Claimed);
            menu.popup();
        }
    });
    body.add_controller(click);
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

#[cfg(test)]
mod tests {
    use super::kept;

    #[test]
    fn a_size_keeps_to_its_limits_and_to_the_room_there_is() {
        let limits = [100, 500];
        assert_eq!(kept(300, limits, 400), 300);
        assert_eq!(kept(450, limits, 400), 400);
        assert_eq!(kept(900, limits, 800), 500);
        assert_eq!(kept(20, limits, 400), 100);
        // with less room than the least, the least
        assert_eq!(kept(300, limits, 60), 100);
    }
}
