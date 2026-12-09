// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tool strip widget: tool slot buttons with grouped popovers and the color/mode footer.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use photolith::{Command, ControlEntry, Lanes, SlotEntry, Tool, ToolEntry, ToolsState};

use crate::bridge;
use crate::colors;
use crate::context;
use crate::icon;
use crate::metrics::{GAP, PADDING};
use crate::style::class;

/// A slot's button, updated in place on tool switches so focus and open popovers stay.
struct SlotView {
    button: gtk::ToggleButton,
    icon: gtk::Image,
    front: Rc<Cell<Tool>>,
    /// The list of the slot's tools, when it holds more than one.
    list: Option<gtk::Popover>,
}

pub(crate) struct ToolStrip {
    slots: gtk::Grid,
    foot: gtk::Grid,
    state: RefCell<ToolsState>,
    built: RefCell<Option<ToolsState>>,
    views: RefCell<Vec<SlotView>>,
    /// Lanes and the way the strip runs, as last laid out: one value, so both are recorded.
    arranged: Cell<(Lanes, gtk::Orientation)>,
    /// The side of its slot a list opens on, set in place so the slots outlast a move.
    opens: Cell<gtk::PositionType>,
}

impl ToolStrip {
    pub(crate) fn new() -> Self {
        let slots = gtk::Grid::builder()
            .css_classes([class::ROW])
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .build();
        let foot = gtk::Grid::builder().css_classes([class::ROW]).build();
        Self {
            slots,
            foot,
            state: RefCell::default(),
            built: RefCell::default(),
            views: RefCell::default(),
            arranged: Cell::new((Lanes::One, gtk::Orientation::Vertical)),
            opens: Cell::new(gtk::PositionType::Right),
        }
    }

    pub(crate) fn slots(&self) -> &gtk::Grid {
        &self.slots
    }

    pub(crate) fn foot(&self) -> &gtk::Grid {
        &self.foot
    }

    pub(crate) fn show(&self, state: &ToolsState) {
        self.state.replace(state.clone());
        if self.built.borrow().as_ref() != Some(&shape(state)) {
            self.rebuild();
        }
        self.sync();
    }

    /// Lays the strip out in `lanes` along `runs`, with each slot's list opening on the `opens`
    /// side of it.
    pub(crate) fn arrange(&self, lanes: Lanes, runs: gtk::Orientation, opens: gtk::PositionType) {
        let moved = self.opens.replace(opens) != opens;
        if self.arranged.replace((lanes, runs)) != (lanes, runs) {
            self.rebuild();
            self.sync();
        } else if moved {
            let views = self.views.borrow();
            for list in views.iter().filter_map(|view| view.list.as_ref()) {
                list.set_position(opens);
            }
        }
    }

    fn rebuild(&self) {
        let (lanes, runs) = self.arranged.get();
        let lanes = match lanes {
            Lanes::One => 1,
            Lanes::Two => 2,
        };
        let between = PADDING.unsigned_abs();
        for grid in [&self.slots, &self.foot] {
            while let Some(child) = grid.first_child() {
                grid.remove(&child);
            }
            grid.set_column_homogeneous(runs == gtk::Orientation::Vertical);
            grid.set_row_homogeneous(runs == gtk::Orientation::Horizontal);
            grid.set_row_spacing(between);
            grid.set_column_spacing(between);
        }
        let put = |grid: &gtk::Grid, widget: &gtk::Widget, lane, step, wide| match runs {
            gtk::Orientation::Vertical => grid.attach(widget, lane, step, wide, 1),
            _ => grid.attach(widget, step, lane, 1, wide),
        };
        let state = self.state.borrow();
        let views = (0..)
            .zip(&state.slots)
            .map(|(index, slot)| {
                let view = slot_view(slot, state.more.as_str(), self.opens.get());
                put(
                    &self.slots,
                    view.button.upcast_ref(),
                    index % lanes,
                    index / lanes,
                    1,
                );
                view
            })
            .collect();
        self.views.replace(views);
        let colors = colors::colors(&state.foot);
        put(&self.foot, &colors, 0, 0, lanes);
        let modes = [&state.foot.quick_mask, &state.foot.screen_mode];
        for (index, control) in (0..).zip(modes) {
            let button = control_button(control);
            put(
                &self.foot,
                button.upcast_ref(),
                index % lanes,
                1 + index / lanes,
                1,
            );
        }
        self.built.replace(Some(shape(&state)));
    }

    /// Each slot's front tool: icon, name, tooltip, and whether it is in use or available.
    fn sync(&self) {
        let state = self.state.borrow();
        for (view, slot) in self.views.borrow().iter().zip(&state.slots) {
            let Some(front) = slot.tools.iter().find(|tool| tool.tool == slot.front) else {
                continue;
            };
            view.front.set(front.tool);
            view.icon.set_icon_name(Some(&icon(front)));
            view.button.set_active(state.active == Some(front.tool));
            view.button.set_tooltip_text(Some(front.tooltip.as_str()));
            view.button.set_sensitive(front.available);
            view.button
                .update_property(&[gtk::accessible::Property::Label(front.name.as_str())]);
        }
    }
}

/// `state` without what [`ToolStrip::sync`] changes in place: what a rebuild depends on.
fn shape(state: &ToolsState) -> ToolsState {
    let mut shape = state.clone();
    shape.active = None;
    for slot in &mut shape.slots {
        slot.front = Tool::Move;
    }
    shape
}

fn slot_view(slot: &SlotEntry, more: &str, opens: gtk::PositionType) -> SlotView {
    let image = gtk::Image::new();
    let face = gtk::Overlay::builder().child(&image).build();
    if slot.tools.len() > 1 {
        let corner = gtk::Image::from_icon_name(&icon::named("corner"));
        corner.set_halign(gtk::Align::End);
        corner.set_valign(gtk::Align::End);
        corner.set_can_target(false);
        face.add_overlay(&corner);
    }
    let button = gtk::ToggleButton::builder()
        .child(&face)
        .css_classes(["flat"])
        .focus_on_click(false)
        .build();
    // Added after setting the Overlay child so GTK styles the button as a square icon button.
    button.add_css_class("image-button");
    if slot.tools.len() > 1 {
        button.update_property(&[gtk::accessible::Property::Description(more)]);
    }
    let front = Rc::new(Cell::new(slot.front));
    let tool = Rc::clone(&front);
    button.connect_clicked(move |button| {
        // Revert local toggle; active state is driven solely by core updates.
        button.set_active(!button.is_active());
        bridge::send(Command::ToolSelect { tool: tool.get() });
    });
    let list = (slot.tools.len() > 1).then(|| {
        let list = tool_list(slot, opens);
        context::opens(&list, &button, &button);
        let hold = gtk::GestureLongPress::new();
        let shown = list.downgrade();
        hold.connect_pressed(move |_, _, _| {
            if let Some(list) = shown.upgrade() {
                list.popup();
            }
        });
        button.add_controller(hold);
        list
    });
    SlotView {
        button,
        icon: image,
        front,
        list,
    }
}

pub(crate) fn control_button(entry: &ControlEntry) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon::named(&entry.icon))
        .tooltip_text(entry.tooltip.as_str())
        .sensitive(entry.available)
        .focus_on_click(false)
        .build();
    // Added after build so `css_classes` does not overwrite GTK's `image-button` class.
    button.add_css_class("flat");
    button.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
    button
}

fn tool_list(slot: &SlotEntry, opens: gtk::PositionType) -> gtk::Popover {
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let popover = gtk::Popover::builder()
        .child(&rows)
        .position(opens)
        .css_classes(["menu"])
        .build();
    for entry in &slot.tools {
        rows.append(&tool_row(entry, &popover));
    }
    popover
}

fn tool_row(entry: &ToolEntry, popover: &gtk::Popover) -> gtk::Button {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
    line.append(&gtk::Image::from_icon_name(&icon(entry)));
    let name = gtk::Label::builder()
        .label(entry.name.as_str())
        .xalign(0.0)
        .hexpand(true)
        .build();
    line.append(&name);
    if let Some(key) = &entry.key {
        line.append(
            &gtk::Label::builder()
                .label(key)
                .css_classes(["dimmed"])
                .build(),
        );
    }
    let row = gtk::Button::builder()
        .child(&line)
        .css_classes(["flat"])
        .sensitive(entry.available)
        .tooltip_text(entry.tooltip.as_str())
        .build();
    // Weak ref avoids a cycle because `row` lives inside `popover`.
    let (tool, popover) = (entry.tool, popover.downgrade());
    row.connect_clicked(move |_| {
        if let Some(popover) = popover.upgrade() {
            popover.popdown();
        }
        bridge::send(Command::ToolSelect { tool });
    });
    row
}

fn icon(entry: &ToolEntry) -> String {
    icon::named(&entry.icon)
}
