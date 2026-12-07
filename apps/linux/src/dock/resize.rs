// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dock column and group resize handles (pointer drag, keyboard steps, and
//! context menu).

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio};
use photolith::{
    Ask, ColumnEntry, Command, DockSizes, DockWords, GroupId, MenuNode, Resizable, SizeChange,
    Text, Way,
};

use super::{Flank, across, pixels};
use crate::bridge;
use crate::canvas::narrow;
use crate::context;
use crate::groups::GroupsLayout;
use crate::menu;
use crate::metrics::PADDING;
use crate::style::class;

const ACTIONS: &str = "handle";

pub(super) struct Steps {
    actions: gio::SimpleActionGroup,
    menu: gtk::PopoverMenu,
    ways: Vec<(String, Way)>,
}

impl Steps {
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

    fn connect(&self, change: impl Fn(Way) + Clone + 'static) {
        for (id, way) in &self.ways {
            let action = gio::SimpleAction::new(id, None);
            let (change, way) = (change.clone(), *way);
            action.connect_activate(move |_, _| change(way));
            self.actions.add_action(&action);
        }
    }
}

/// Window space beyond every part's minimum, across a column that runs `runs`.
fn free_room(column: &gtk::Overlay, runs: gtk::Orientation) -> i32 {
    column.root().map_or(0, |root| {
        let (least, ..) = root.measure(across(runs), -1);
        (thickness(&root, runs) - least).max(0)
    })
}

/// Current column thickness and max size before encroaching on the window's minimum size.
fn column_room(column: &gtk::Overlay, runs: gtk::Orientation) -> (i32, i32) {
    let size = thickness(column, runs);
    (size, size + free_room(column, runs))
}

/// Largest thickness the column fits now. Its minimum and the window's free room are both
/// measured, not allocated, so the sum holds while the window has yet to lay out a step.
fn column_most(column: &gtk::Overlay, runs: gtk::Orientation) -> u32 {
    let (least, ..) = column.measure(across(runs), -1);
    u32::try_from(least + free_room(column, runs)).unwrap_or_default()
}

/// Current group length and max size available from trailing space and filler slack.
fn group_room(body: &gtk::Box, layout: &GroupsLayout, place: usize) -> (i32, i32) {
    let size = std::iter::successors(body.first_child(), gtk::Widget::next_sibling)
        .nth(place)
        .map_or(0, |widget| thickness(&widget, across(layout.along())));
    (size, size + layout.room_for(body.upcast_ref(), place))
}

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
    // DrawingArea can accept keyboard focus directly; a gtk::Box delegates Tab to children.
    let strip = gtk::DrawingArea::builder()
        .accessible_role(gtk::AccessibleRole::Separator)
        .build();
    strip.set_cursor_from_name(Some(match runs {
        gtk::Orientation::Vertical => "col-resize",
        _ => "row-resize",
    }));
    let resize = gtk::GestureDrag::new();
    // (initial_size, max_size, initial_window_pointer)
    let start = Rc::new(Cell::new((0, 0, 0.0)));
    let (measured, from) = (column.downgrade(), Rc::clone(&start));
    resize.connect_drag_begin(move |drag, _, _| {
        let Some(measured) = measured.upgrade() else {
            return;
        };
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
    let (resized, size) = (column.downgrade(), size_at.clone());
    resize.connect_drag_update(move |drag, dx, dy| {
        let Some(resized) = resized.upgrade() else {
            return;
        };
        match runs {
            gtk::Orientation::Vertical => resized.set_width_request(size(drag, dx, dy)),
            _ => resized.set_height_request(size(drag, dx, dy)),
        }
    });
    resize.connect_drag_end(move |drag, dx, dy| {
        let size = u32::try_from(size_at(drag, dx, dy)).unwrap_or_default();
        bridge::send(Command::DockResizeColumn {
            column: id,
            change: SizeChange::To { size },
        });
    });
    strip.add_controller(resize);
    let stepped = column.downgrade();
    Steps::new(&strip, &words.column_size, &entry.resize).connect(move |way| {
        if let Some(column) = stepped.upgrade() {
            let most = column_most(&column, runs);
            bridge::send(Command::DockResizeColumn {
                column: id,
                change: SizeChange::Step { way, most },
            });
        }
    });
    strip.upcast()
}

pub(super) struct Handle {
    pub(super) group: GroupId,
    pub(super) place: usize,
    pub(super) line: gtk::Separator,
    pub(super) steps: Steps,
}

fn group_steps(body: &gtk::Box, layout: &GroupsLayout, handles: &[Handle]) {
    for handle in handles {
        let (holder, measured) = (body.downgrade(), layout.downgrade());
        let (group, place) = (handle.group, handle.place);
        handle.steps.connect(move |way| {
            if let (Some(body), Some(layout)) = (holder.upgrade(), measured.upgrade()) {
                // Size and room come from one layout, so their sum holds until the next.
                let (_, most) = group_room(&body, &layout, place);
                let most = u32::try_from(most).unwrap_or_default();
                bridge::send(Command::DockResizeGroup {
                    group,
                    change: SizeChange::Step { way, most },
                });
            }
        });
    }
}

type Taken = (GroupId, usize, gtk::PopoverMenu);

/// Hit-tests group separators within `PADDING` px so thin lines remain easy to grab.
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

pub(super) fn groups(
    body: &gtk::Box,
    layout: &GroupsLayout,
    handles: Vec<Handle>,
    sizes: DockSizes,
) {
    let runs = layout.along();
    group_steps(body, layout, &handles);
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
                change: SizeChange::To { size },
            });
        }
        ended.set(None);
    });
    body.add_controller(resize);

    // Match the separator's expanded drag hit zone for secondary clicks.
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

#[derive(Clone, Copy)]
struct Press {
    group: GroupId,
    place: usize,
    size: i32,
    most: i32,
    at: f64,
}

fn thickness(widget: &impl IsA<gtk::Widget>, runs: gtk::Orientation) -> i32 {
    match runs {
        gtk::Orientation::Vertical => widget.width(),
        _ => widget.height(),
    }
}

/// Translates drag position into window coordinates so resizing a handle's
/// neighbor does not shift the drag origin.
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

#[expect(
    clippy::cast_possible_truncation,
    reason = "positions and sizes in a window are far inside i32's range"
)]
fn whole(position: f64) -> i32 {
    position.round() as i32
}
