// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tool strip: a button for each slot, with its other tools in a list, and the colors and modes
//! at its foot.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use photolith::{
    Command, ControlEntry, Lanes, SlotEntry, SwatchEntry, Tool, ToolColors, ToolEntry, ToolsState,
};

use crate::application::{read, send};
use crate::strip::scrolled;
use crate::{color, icon, menu};

use self::imp::Slot;

/// How the strip lies in the dock.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lie {
    pub(crate) lanes: Lanes,
    pub(crate) runs: gtk::Orientation,
    /// The side its lists open on.
    pub(crate) opens: gtk::PositionType,
}

impl Default for Lie {
    fn default() -> Self {
        Self {
            lanes: Lanes::One,
            runs: gtk::Orientation::Vertical,
            opens: gtk::PositionType::Right,
        }
    }
}

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;
    use photolith::ToolsState;

    use super::Lie;

    #[derive(Default)]
    pub(crate) struct ToolStrip {
        pub(super) state: RefCell<ToolsState>,
        pub(super) lie: Cell<Lie>,
        /// Changed in place when another tool comes to the front.
        pub(super) slots: RefCell<Vec<Slot>>,
    }

    pub(crate) struct Slot {
        pub(super) button: gtk::ToggleButton,
        /// Shows the tool in front.
        pub(super) image: gtk::Image,
        /// Its tools in its list, if it has several.
        pub(super) rows: Vec<gtk::ToggleButton>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ToolStrip {
        const NAME: &'static str = "PhotolithToolStrip";
        type Type = super::ToolStrip;
        type ParentType = gtk::Box;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("toolstrip");
        }
    }

    impl ObjectImpl for ToolStrip {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().add_css_class("strip");
        }
    }

    impl WidgetImpl for ToolStrip {}
    impl BoxImpl for ToolStrip {}
}

glib::wrapper! {
    pub(crate) struct ToolStrip(ObjectSubclass<imp::ToolStrip>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Default for ToolStrip {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl ToolStrip {
    pub(crate) fn show(&self, state: &ToolsState) {
        let old = self.imp().state.replace(state.clone());
        if shape(&old) != shape(state) {
            self.build();
        }
        self.sync();
    }

    pub(crate) fn lay(&self, lie: Lie) {
        if self.imp().lie.replace(lie) != lie {
            self.build();
            self.sync();
        }
    }

    /// The room another row of buttons takes.
    pub(crate) fn lane(&self, across: gtk::Orientation) -> i32 {
        let slots = self.imp().slots.borrow();
        let button = slots.first();
        button.map_or(0, |slot| slot.button.measure(across, -1).0)
    }

    fn build(&self) {
        while let Some(child) = self.first_child() {
            self.remove(&child);
        }
        let state = self.imp().state.borrow();
        let Lie { lanes, runs, opens } = self.imp().lie.get();
        self.set_orientation(runs);
        let lanes = match lanes {
            Lanes::One => 1,
            Lanes::Two => 2,
        };
        let grid = || gtk::Grid::builder().css_classes(["strip"]).build();
        let put = |grid: &gtk::Grid, widget: &gtk::Widget, lane, step, wide| match runs {
            gtk::Orientation::Vertical => grid.attach(widget, lane, step, wide, 1),
            _ => grid.attach(widget, step, lane, 1, wide),
        };

        let slots = grid();
        slots.set_accessible_role(gtk::AccessibleRole::Toolbar);
        slots.update_property(&[gtk::accessible::Property::Label(state.name.as_str())]);
        let mut built: Vec<Slot> = Vec::new();
        for ((place, entry), index) in state.slots.iter().enumerate().zip(0..) {
            let (widget, slot) = slot_button(place, entry, state.more.as_str(), opens);
            slot.button
                .set_group(built.first().map(|first| &first.button));
            put(&slots, &widget, index % lanes, index / lanes, 1);
            built.push(slot);
        }
        self.imp().slots.replace(built);

        let foot = grid();
        put(&foot, &colors(&state), 0, 0, lanes);
        for (index, mode) in (0..).zip([&state.quick_mask, &state.screen_mode]) {
            let button = control(mode);
            put(
                &foot,
                button.upcast_ref(),
                index % lanes,
                1 + index / lanes,
                1,
            );
        }

        self.append(&scrolled(&slots, runs));
        self.append(&foot);
    }

    fn sync(&self) {
        let state = self.imp().state.borrow();
        for (slot, entry) in self.imp().slots.borrow().iter().zip(&state.slots) {
            for (row, tool) in slot.rows.iter().zip(&entry.tools) {
                row.set_active(tool.tool == entry.front);
            }
            let mut tools = entry.tools.iter();
            let Some(front) = tools.find(|tool| tool.tool == entry.front) else {
                continue;
            };
            icon::show(&slot.image, &front.icon);
            let button = &slot.button;
            button.set_active(state.active == Some(front.tool));
            button.set_tooltip_text(Some(front.tooltip.as_str()));
            button.set_sensitive(front.available);
            button.update_property(&[gtk::accessible::Property::Label(front.name.as_str())]);
        }
    }
}

/// What the strip is built from: all but the tool in use and each slot's front one.
fn shape(state: &ToolsState) -> ToolsState {
    let mut shape = state.clone();
    shape.active = None;
    for slot in &mut shape.slots {
        slot.front = Tool::Move;
    }
    shape
}

/// The widget of the slot at `place`, and what of it changes.
fn slot_button(
    place: usize,
    slot: &SlotEntry,
    more: &str,
    opens: gtk::PositionType,
) -> (gtk::Widget, Slot) {
    let image = gtk::Image::new();
    let face = gtk::Overlay::builder().child(&image).build();
    let button = gtk::ToggleButton::builder()
        .child(&face)
        .focus_on_click(false)
        .build();
    button.add_css_class("flat");
    button.add_css_class("image-button");
    button.connect_clicked(move |_| {
        let front = read(|board| {
            let slots = &board.tools().state.slots;
            slots.get(place).map(|slot| slot.front)
        });
        if let Some(tool) = front.flatten() {
            send(Command::ToolSelect { tool });
        }
    });
    if slot.tools.len() == 1 {
        let rows = Vec::new();
        return (
            button.clone().upcast(),
            Slot {
                button,
                image,
                rows,
            },
        );
    }
    let corner = gtk::Image::builder()
        .icon_name(icon::named("corner"))
        .halign(gtk::Align::End)
        .valign(gtk::Align::End)
        .can_target(false)
        .build();
    face.add_overlay(&corner);
    button.update_property(&[gtk::accessible::Property::Description(more)]);
    let (list, rows) = tool_list(slot, opens);
    let place = gtk::PopoverBin::builder()
        .child(&button)
        .popover(&list)
        .handle_input(true)
        .build();
    // The bin's own long press is for touch only; editors open the list with the pointer too.
    let hold = gtk::GestureLongPress::new();
    hold.connect_pressed(glib::clone!(
        #[weak]
        place,
        move |hold, _, _| {
            hold.set_state(gtk::EventSequenceState::Claimed);
            place.popup();
        }
    ));
    button.add_controller(hold);
    (
        place.upcast(),
        Slot {
            button,
            image,
            rows,
        },
    )
}

/// The tools of a slot and their rows. A `GtkPopoverMenu` shows no icons beside names.
fn tool_list(slot: &SlotEntry, opens: gtk::PositionType) -> (gtk::Popover, Vec<gtk::ToggleButton>) {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("menu-list");
    let popover = gtk::Popover::builder().child(&list).position(opens).build();
    popover.add_css_class("menu");
    // Beside the tool, not at the pointer, where the bin would put a context menu.
    popover.connect_show(|popover| popover.set_pointing_to(None));
    let mut rows: Vec<gtk::ToggleButton> = Vec::new();
    for entry in &slot.tools {
        let row = tool_row(entry, &popover);
        row.set_group(rows.first());
        list.append(&row);
        rows.push(row);
    }
    (popover, rows)
}

fn tool_row(entry: &ToolEntry, popover: &gtk::Popover) -> gtk::ToggleButton {
    let line = menu::line(&entry.name, entry.key.as_deref());
    line.prepend(&gtk::Image::from_icon_name(&icon::named(&entry.icon)));
    let row = gtk::ToggleButton::builder()
        .child(&line)
        .sensitive(entry.available)
        .tooltip_text(entry.tooltip.as_str())
        .build();
    row.add_css_class("flat");
    let tool = entry.tool;
    row.connect_clicked(glib::clone!(
        #[weak]
        popover,
        move |_| {
            popover.popdown();
            send(Command::ToolSelect { tool });
        }
    ));
    row
}

fn control(entry: &ControlEntry) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon::named(&entry.icon))
        .tooltip_text(entry.tooltip.as_str())
        .sensitive(entry.available)
        .focus_on_click(false)
        .build();
    // In the builder it would take the place of GTK's own class for icon buttons.
    button.add_css_class("flat");
    button.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
    button
}

/// The foreground color over the background's, with swap and reset in the corners they leave.
fn colors(state: &ToolsState) -> gtk::Widget {
    let colors = gtk::Overlay::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .css_classes(["tool-colors"])
        .build();
    let (start, end) = (gtk::Align::Start, gtk::Align::End);
    let put = |button: &gtk::Button, across, down| {
        button.set_halign(across);
        button.set_valign(down);
        colors.add_overlay(button);
    };
    let ToolColors {
        foreground,
        background,
        swap,
        reset,
    } = &state.colors;
    for (entry, corner) in [(background, end), (foreground, start)] {
        put(&swatch(entry), corner, corner);
    }
    put(&control(swap), end, start);
    put(&control(reset), start, end);
    colors.upcast()
}

fn swatch(entry: &SwatchEntry) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&color::tile(entry.srgb, "color-tile"))
        .css_classes(["flat", "swatch"])
        .tooltip_text(entry.tooltip.as_str())
        .sensitive(entry.available)
        .focus_on_click(false)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
    button
}
