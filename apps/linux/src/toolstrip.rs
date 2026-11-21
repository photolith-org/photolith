// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tool strip as the core publishes it: one button per slot showing
//! the slot's front tool, marked in the corner when the slot holds more,
//! in one lane or two, running down or across as its column does; under
//! them the colors, quick mask and screen mode. A secondary click or a long
//! press lists the slot's tools. Choosing a tool is a command; the strip
//! shows the result.

use std::cell::{Cell, RefCell};

use adw::prelude::*;
use photolith::{Command, ControlEntry, Lanes, SlotEntry, ToolEntry, ToolsState};

use crate::bridge;
use crate::colors;
use crate::icon;

pub(crate) struct ToolStrip {
    widget: gtk::ScrolledWindow,
    grid: gtk::Grid,
    /// The tools as last published.
    state: RefCell<ToolsState>,
    lanes: Cell<Lanes>,
    /// The way its column runs.
    runs: Cell<gtk::Orientation>,
    /// Pixels between an icon and its name in the lists.
    gap: Cell<i32>,
}

impl ToolStrip {
    pub(crate) fn new() -> Self {
        let grid = gtk::Grid::builder().css_classes(["toolbar"]).build();
        // as long as its tools; a short window scrolls it rather than
        // cutting it
        let widget = gtk::ScrolledWindow::builder()
            .propagate_natural_width(true)
            .propagate_natural_height(true)
            .child(&grid)
            .build();
        Self {
            widget,
            grid,
            state: RefCell::default(),
            lanes: Cell::new(Lanes::One),
            runs: Cell::new(gtk::Orientation::Vertical),
            gap: Cell::new(0),
        }
    }

    pub(crate) fn widget(&self) -> &gtk::ScrolledWindow {
        &self.widget
    }

    /// Shows the tools as `state` has them, `gap` pixels between an icon
    /// and its name in the lists.
    pub(crate) fn show(&self, state: &ToolsState, gap: i32) {
        self.state.replace(state.clone());
        self.gap.set(gap);
        self.rebuild();
    }

    /// Stands the buttons in `lanes`, running down or across as `runs`.
    pub(crate) fn arrange(&self, lanes: Lanes, runs: gtk::Orientation) {
        let (vertical, horizontal) = match runs {
            gtk::Orientation::Vertical => (gtk::PolicyType::Automatic, gtk::PolicyType::Never),
            _ => (gtk::PolicyType::Never, gtk::PolicyType::Automatic),
        };
        self.widget.set_policy(horizontal, vertical);
        if self.lanes.replace(lanes) != lanes || self.runs.replace(runs) != runs {
            self.rebuild();
        }
    }

    fn rebuild(&self) {
        while let Some(child) = self.grid.first_child() {
            self.grid.remove(&child);
        }
        let lanes = match self.lanes.get() {
            Lanes::One => 1,
            Lanes::Two => 2,
        };
        let runs = self.runs.get();
        // the lanes share the strip's thickness; along it each step takes
        // what it needs, so the colors keep their own size
        self.grid
            .set_column_homogeneous(runs == gtk::Orientation::Vertical);
        self.grid
            .set_row_homogeneous(runs == gtk::Orientation::Horizontal);
        let put = |widget: &gtk::Widget, lane: i32, step: i32, wide: i32| match runs {
            gtk::Orientation::Vertical => self.grid.attach(widget, lane, step, wide, 1),
            _ => self.grid.attach(widget, step, lane, 1, wide),
        };
        let (state, gap) = (self.state.borrow(), self.gap.get());
        // lane by lane, along the way the column runs
        let mut index = 0;
        for slot in &state.slots {
            let button = slot_button(slot, &state, gap);
            put(&button, index % lanes, index / lanes, 1);
            index += 1;
        }
        let colors_at = (index + lanes - 1) / lanes;
        put(&colors::colors(&state.foot, runs), 0, colors_at, lanes);
        let modes = [&state.foot.quick_mask, &state.foot.screen_mode];
        for (index, control) in (0..).zip(modes) {
            let step = colors_at + 1 + index / lanes;
            put(&control_button(control, gap), index % lanes, step, 1);
        }
    }
}

/// A slot's button: its front tool, pressed while that tool is in use.
fn slot_button(slot: &SlotEntry, state: &ToolsState, gap: i32) -> gtk::Widget {
    let Some(front) = slot.tools.iter().find(|tool| tool.tool == slot.front) else {
        return gtk::Box::new(gtk::Orientation::Vertical, 0).upcast();
    };
    let face = gtk::Overlay::builder()
        .child(&face(&icon(front), gap))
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
        let list = tool_list(slot, gap);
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

/// `icon` with room around it, so a slot's corner mark sits outside its
/// drawing and every button of the strip is the same size.
fn face(icon: &str, gap: i32) -> gtk::Image {
    let image = gtk::Image::from_icon_name(icon);
    let room = gap / 2;
    image.set_margin_start(room);
    image.set_margin_end(room);
    image.set_margin_top(room);
    image.set_margin_bottom(room);
    image
}

/// A button under the tools that is not a tool: quick mask, screen mode.
fn control_button(entry: &ControlEntry, gap: i32) -> gtk::Widget {
    let button = gtk::Button::builder()
        .child(&face(&icon::named(&entry.icon), gap))
        .css_classes(["flat"])
        .tooltip_text(entry.tooltip.as_str())
        .sensitive(entry.available)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
    button.upcast()
}

/// A popover listing a slot's tools with their keys; a gated one is shown
/// but cannot be chosen.
fn tool_list(slot: &SlotEntry, gap: i32) -> gtk::Popover {
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let popover = gtk::Popover::builder()
        .child(&rows)
        .position(gtk::PositionType::Right)
        .css_classes(["menu"])
        .build();
    for entry in &slot.tools {
        rows.append(&tool_row(entry, &popover, gap));
    }
    popover
}

fn tool_row(entry: &ToolEntry, popover: &gtk::Popover, gap: i32) -> gtk::Button {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, gap);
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
