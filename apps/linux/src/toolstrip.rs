// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tool strip as the core publishes it, the content of the tools
//! column: its slots, one button per slot showing the slot's front tool,
//! marked in the corner when the slot holds more; and its foot: the colors,
//! quick mask and screen mode. Both stand in one lane or two, running down
//! or across as the column does; the dock stands them in the column. A
//! secondary click or a long press lists the slot's tools. Choosing a tool
//! is a command; the strip shows the result.

use std::cell::{Cell, RefCell};

use adw::prelude::*;
use photolith::{Command, ControlEntry, Lanes, SlotEntry, ToolEntry, ToolsState};

use crate::bridge;
use crate::colors;
use crate::icon;
use crate::style::class;

/// How far apart the strip stands things, in pixels.
#[derive(Clone, Copy, Default)]
pub(crate) struct Spacing {
    /// Between its buttons.
    pub(crate) buttons: i32,
    /// Between an icon and its name in the lists of a slot's tools.
    pub(crate) names: i32,
}

pub(crate) struct ToolStrip {
    slots: gtk::Grid,
    foot: gtk::Grid,
    /// The tools as last published.
    state: RefCell<ToolsState>,
    lanes: Cell<Lanes>,
    /// The way its column runs.
    runs: Cell<gtk::Orientation>,
    spacing: Cell<Spacing>,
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
            lanes: Cell::new(Lanes::One),
            runs: Cell::new(gtk::Orientation::Vertical),
            spacing: Cell::default(),
        }
    }

    /// The slots' buttons.
    pub(crate) fn slots(&self) -> &gtk::Grid {
        &self.slots
    }

    /// The colors, quick mask and screen mode.
    pub(crate) fn foot(&self) -> &gtk::Grid {
        &self.foot
    }

    /// Shows the tools as `state` has them, spaced by `spacing`.
    pub(crate) fn show(&self, state: &ToolsState, spacing: Spacing) {
        self.state.replace(state.clone());
        self.spacing.set(spacing);
        self.rebuild();
    }

    /// Stands the buttons in `lanes`, running down or across as `runs`.
    pub(crate) fn arrange(&self, lanes: Lanes, runs: gtk::Orientation) {
        if self.lanes.replace(lanes) != lanes || self.runs.replace(runs) != runs {
            self.rebuild();
        }
    }

    fn rebuild(&self) {
        let lanes = match self.lanes.get() {
            Lanes::One => 1,
            Lanes::Two => 2,
        };
        let (runs, spacing) = (self.runs.get(), self.spacing.get());
        for grid in [&self.slots, &self.foot] {
            while let Some(child) = grid.first_child() {
                grid.remove(&child);
            }
            // the lanes share the strip's thickness; along it each step
            // takes what it needs
            grid.set_column_homogeneous(runs == gtk::Orientation::Vertical);
            grid.set_row_homogeneous(runs == gtk::Orientation::Horizontal);
            let between = u32::try_from(spacing.buttons).unwrap_or_default();
            grid.set_row_spacing(between);
            grid.set_column_spacing(between);
        }
        let put = |grid: &gtk::Grid, widget: &gtk::Widget, lane, step, wide| match runs {
            gtk::Orientation::Vertical => grid.attach(widget, lane, step, wide, 1),
            _ => grid.attach(widget, step, lane, 1, wide),
        };
        let state = self.state.borrow();
        // lane by lane, along the way the column runs
        for (index, slot) in (0..).zip(&state.slots) {
            let button = slot_button(slot, &state, spacing.names);
            put(&self.slots, &button, index % lanes, index / lanes, 1);
        }
        let colors = colors::colors(&state.foot);
        put(&self.foot, &colors, 0, 0, lanes);
        let modes = [&state.foot.quick_mask, &state.foot.screen_mode];
        for (index, control) in (0..).zip(modes) {
            let button = control_button(control);
            put(&self.foot, &button, index % lanes, 1 + index / lanes, 1);
        }
    }
}

/// A slot's button: its front tool, pressed while that tool is in use; a
/// mark in its corner when the slot holds more. Square, as libadwaita's
/// icon buttons are, whatever it holds.
fn slot_button(slot: &SlotEntry, state: &ToolsState, names: i32) -> gtk::Widget {
    let Some(front) = slot.tools.iter().find(|tool| tool.tool == slot.front) else {
        return gtk::Box::new(gtk::Orientation::Vertical, 0).upcast();
    };
    let face = gtk::Overlay::builder()
        .child(&gtk::Image::from_icon_name(&icon(front)))
        .build();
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
        .active(state.active == Some(front.tool))
        .tooltip_text(front.tooltip.as_str())
        .sensitive(front.available)
        .build();
    // after the child, which sets the button's classes for what it holds
    button.add_css_class("image-button");
    button.update_property(&[gtk::accessible::Property::Label(front.name.as_str())]);
    if slot.tools.len() > 1 {
        button.update_property(&[gtk::accessible::Property::Description(state.more.as_str())]);
    }
    let tool = front.tool;
    button.connect_clicked(move |button| {
        // the core says which tool is in use; the press shows its answer
        button.set_active(!button.is_active());
        bridge::send(Command::ToolSelect { tool });
    });
    if slot.tools.len() > 1 {
        let list = tool_list(slot, names);
        list.set_parent(&button);
        let secondary = gtk::GestureClick::builder()
            .button(gtk::gdk::BUTTON_SECONDARY)
            .build();
        let shown = list.clone();
        secondary.connect_pressed(move |_, _, _, _| shown.popup());
        button.add_controller(secondary);
        let hold = gtk::GestureLongPress::new();
        let shown = list.clone();
        hold.connect_pressed(move |_, _, _| shown.popup());
        button.add_controller(hold);
        // the popover is the button's child only for placement
        button.connect_destroy(move |_| list.unparent());
    }
    button.upcast()
}

/// A button under the tools that is not a tool: quick mask, screen mode.
fn control_button(entry: &ControlEntry) -> gtk::Widget {
    let button = gtk::Button::builder()
        .icon_name(icon::named(&entry.icon))
        .tooltip_text(entry.tooltip.as_str())
        .sensitive(entry.available)
        .build();
    // added, as classes set in the builder would drop the one that makes
    // an icon button square
    button.add_css_class("flat");
    button.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
    button.upcast()
}

/// A popover listing a slot's tools with their keys; a gated one is shown
/// but cannot be chosen.
fn tool_list(slot: &SlotEntry, names: i32) -> gtk::Popover {
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let popover = gtk::Popover::builder()
        .child(&rows)
        .position(gtk::PositionType::Right)
        .css_classes(["menu"])
        .build();
    for entry in &slot.tools {
        rows.append(&tool_row(entry, &popover, names));
    }
    popover
}

fn tool_row(entry: &ToolEntry, popover: &gtk::Popover, names: i32) -> gtk::Button {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, names);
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
    let (tool, popover) = (entry.tool, popover.clone());
    row.connect_clicked(move |_| {
        popover.popdown();
        bridge::send(Command::ToolSelect { tool });
    });
    row
}

/// The tool's icon from the app's bundled set.
fn icon(entry: &ToolEntry) -> String {
    icon::named(&entry.icon)
}
