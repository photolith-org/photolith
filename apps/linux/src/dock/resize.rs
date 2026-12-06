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
use photolith::{
    Ask, ColumnEntry, Command, DockSizes, DockWords, GroupId, MenuNode, Resizable, Text, Way,
};

use super::{Flank, across, pixels};
use crate::bridge;
use crate::canvas::narrow;
use crate::context;
use crate::groups::GroupsLayout;
use crate::menu;
use crate::metrics::PADDING;
use crate::style::class;

/// The group of a handle's actions.
const ACTIONS: &str = "handle";

/// The ways to move a handle without a drag, as the core's menu for it
/// says: by its keys while it has the focus, and from its menu.
pub(super) struct Steps {
    actions: gio::SimpleActionGroup,
    menu: gtk::PopoverMenu,
    /// Each item's action, and which way it moves the handle.
    ways: Vec<(String, Way)>,
}

impl Steps {
    /// For `handle`, named `name`, with the items and keys of `sections`.
    pub(super) fn new(
        handle: &impl IsA<gtk::Widget>,
        name: &Text,
        sections: &[Vec<MenuNode>],
    ) -> Self {
        let handle = handle.upcast_ref::<gtk::Widget>();
        handle.set_focusable(true);
        handle.add_css_class(class::HANDLE);
        handle.update_property(&[gtk::accessible::Property::Label(name.as_str())]);
        let actions = gio::SimpleActionGroup::new();
        handle.insert_action_group(ACTIONS, Some(&actions));
        let controller = gtk::ShortcutController::new();
        let mut ways = Vec::new();
        for node in sections.iter().flatten() {
            let MenuNode::Item(item) = node else {
                continue;
            };
            let Some(Ask::Resize { way, .. }) = item.ask else {
                continue;
            };
            let action = format!("{ACTIONS}.{}", item.id);
            for chord in &item.shortcuts {
                let trigger = gtk::ShortcutTrigger::parse_string(&menu::accelerator(chord));
                let named = gtk::NamedAction::new(&action);
                controller.add_shortcut(gtk::Shortcut::new(trigger, Some(named)));
            }
            ways.push((item.id.clone(), way));
        }
        handle.add_controller(controller);
        let menu = gtk::PopoverMenu::from_model(Some(&menu::model(ACTIONS, sections)));
        context::opens(&menu, handle, handle);
        Self {
            actions,
            menu,
            ways,
        }
    }

    /// Calls `change` with the way an item or a key moves the handle.
    fn connect(&self, change: impl Fn(Way) + Clone + 'static) {
        for (id, way) in &self.ways {
            let action = gio::SimpleAction::new(id, None);
            let (change, way) = (change.clone(), *way);
            action.connect_activate(move |_, _| change(way));
            self.actions.add_action(&action);
        }
    }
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

/// The handle that resizes `column` across, within `sizes`, for the gap on
/// its documents side.
pub(super) fn column(
    column: &gtk::Overlay,
    entry: &ColumnEntry,
    flank: Flank,
    sizes: DockSizes,
    words: &DockWords,
) -> gtk::Widget {
    let id = entry.id;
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
    let size_at = move |drag: &gtk::GestureDrag, dx: f64, dy: f64| {
        let (size, most, at) = start.get();
        let moved = pointer(drag, dx, dy, way).map_or(0.0, |now| now - at);
        let size = whole(f64::from(size) + sign * moved);
        pixels(sizes.kept(Resizable::Column, size, most))
    };
    let (resized, size) = (column.clone(), size_at.clone());
    resize.connect_drag_update(move |drag, dx, dy| match runs {
        gtk::Orientation::Vertical => resized.set_width_request(size(drag, dx, dy)),
        _ => resized.set_height_request(size(drag, dx, dy)),
    });
    resize.connect_drag_end(move |drag, dx, dy| {
        let size = u32::try_from(size_at(drag, dx, dy)).unwrap_or_default();
        bridge::send(Command::DockResizeColumn { column: id, size });
    });
    strip.add_controller(resize);
    let stepped = column.downgrade();
    Steps::new(&strip, &words.column_size, &entry.resize).connect(move |way| {
        if let Some(column) = stepped.upgrade() {
            let (size, most) = column_room(&column, runs);
            let size = sizes.stepped(Resizable::Column, size, way, most);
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

/// Lets the separators of `body`, laid out by `layout`, be moved a step at
/// a time within `sizes`.
fn group_steps(body: &gtk::Box, layout: &GroupsLayout, handles: &[Handle], sizes: DockSizes) {
    for handle in handles {
        let (holder, measured) = (body.downgrade(), layout.downgrade());
        let (group, place) = (handle.group, handle.place);
        handle.steps.connect(move |way| {
            if let (Some(body), Some(layout)) = (holder.upgrade(), measured.upgrade()) {
                let (size, most) = group_room(&body, &layout, place);
                let size = sizes.stepped(Resizable::Group, size, way, most);
                bridge::send(Command::DockResizeGroup { group, size });
            }
        });
    }
}

/// A separator the pointer takes: the group before it, that group's place
/// in the column, and the separator's menu.
type Taken = (GroupId, usize, gtk::PopoverMenu);

/// What the pointer at x, y in `body`, an open column's groups running
/// `runs`, takes of `handles`: the separator within the padding of it, as
/// GTK's paned takes its handle. The body weakly, as its handlers ask.
fn separator_at(
    body: &gtk::Box,
    handles: Vec<Handle>,
    runs: gtk::Orientation,
) -> impl Fn(f64, f64) -> Option<Taken> + 'static {
    let body = body.downgrade();
    let reach = f64::from(PADDING);
    move |x, y| {
        let body = body.upgrade()?;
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
    }
}

/// Shows the resize cursor over `body`, whose groups run `runs`, while the
/// pointer is where `near` takes a separator.
fn resize_cursor(
    body: &gtk::Box,
    runs: gtk::Orientation,
    near: Rc<impl Fn(f64, f64) -> Option<Taken> + 'static>,
) {
    let cursor = match runs {
        gtk::Orientation::Vertical => "row-resize",
        _ => "col-resize",
    };
    let hover = gtk::EventControllerMotion::new();
    hover.connect_motion(move |hover, x, y| {
        if let Some(body) = hover.widget() {
            body.set_cursor_from_name(near(x, y).map(|_| cursor));
        }
    });
    hover.connect_leave(|hover| {
        if let Some(body) = hover.widget() {
            body.set_cursor(None::<&gdk::Cursor>);
        }
    });
    body.add_controller(hover);
}

/// Lets the separators of `body`, an open column's groups laid out by
/// `layout`, be dragged or stepped within `sizes`; anywhere but on one the
/// press goes on to the groups.
pub(super) fn groups(
    body: &gtk::Box,
    layout: &GroupsLayout,
    handles: Vec<Handle>,
    sizes: DockSizes,
) {
    let runs = layout.along();
    group_steps(body, layout, &handles, sizes);
    let near = Rc::new(separator_at(body, handles, runs));
    resize_cursor(body, runs, Rc::clone(&near));

    let resize = gtk::GestureDrag::new();
    resize.set_propagation_phase(gtk::PropagationPhase::Capture);
    let start: Rc<Cell<Option<Press>>> = Rc::default();
    let (holder, measured, from) = (body.downgrade(), layout.clone(), Rc::clone(&start));
    let pressed = Rc::clone(&near);
    resize.connect_drag_begin(move |drag, x, y| {
        let Some((group, place, _)) = pressed(x, y) else {
            drag.set_state(gtk::EventSequenceState::Denied);
            return;
        };
        drag.set_state(gtk::EventSequenceState::Claimed);
        let Some(body) = holder.upgrade() else {
            return;
        };
        let (size, most) = group_room(&body, &measured, place);
        from.set(Some(Press {
            group,
            place,
            size,
            most,
            at: pointer(drag, 0.0, 0.0, runs).unwrap_or_default(),
        }));
    });
    let ended = Rc::clone(&start);
    let size_at = move |drag: &gtk::GestureDrag, dx: f64, dy: f64| {
        let press = start.get()?;
        let moved = pointer(drag, dx, dy, runs).map_or(0.0, |now| now - press.at);
        let size = whole(f64::from(press.size) + moved);
        Some((press, sizes.kept(Resizable::Group, size, press.most)))
    };
    let (resized, size) = (layout.clone(), size_at.clone());
    resize.connect_drag_update(move |drag, dx, dy| {
        if let Some((press, size)) = size(drag, dx, dy) {
            resized.set_size(press.place, Some(pixels(size)));
        }
    });
    resize.connect_drag_end(move |drag, dx, dy| {
        if let Some((press, size)) = size_at(drag, dx, dy) {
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

/// A whole pixel for a position or size.
#[expect(
    clippy::cast_possible_truncation,
    reason = "positions and sizes in a window are far inside i32's range"
)]
fn whole(position: f64) -> i32 {
    position.round() as i32
}
