// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dock: the documents, and around them columns of panels and tools.
//!
//! The core says what stands where, in reading order. The columns at each side stand in one of
//! libadwaita's sidebars, those above and below with the documents between the two; [`Split`] gives
//! each its room, and GTK mirrors the rest.

mod column;
mod drag;
mod group;
mod split;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use photolith::{
    ColumnEntry, ColumnId, DockItem, GroupEntry, GroupId, Holds, LayoutState, Panel, ToolsState,
};

use self::column::Column;
use self::drag::Drag;
use self::group::Group;
use self::split::{Role, Sizing, Split};
use crate::documents::Documents;
use crate::icon;
use crate::tools::ToolStrip;

/// The side of the documents a column stands on.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Side {
    #[default]
    Start,
    End,
    Top,
    Bottom,
}

impl Side {
    /// The way its columns run.
    fn runs(self) -> gtk::Orientation {
        match self {
            Self::Start | Self::End => gtk::Orientation::Vertical,
            Self::Top | Self::Bottom => gtk::Orientation::Horizontal,
        }
    }

    /// Its style class.
    fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    /// The way on the screen to the documents. GTK's popovers do not mirror theirs.
    fn toward_documents(self) -> gtk::PositionType {
        let mirrored = gtk::Widget::default_direction() == gtk::TextDirection::Rtl;
        match (self, mirrored) {
            (Self::Top, _) => gtk::PositionType::Bottom,
            (Self::Bottom, _) => gtk::PositionType::Top,
            (Self::Start, false) | (Self::End, true) => gtk::PositionType::Right,
            (Self::End, false) | (Self::Start, true) => gtk::PositionType::Left,
        }
    }
}

pub(crate) struct Dock {
    /// The window's content, under the mark of where a dragged part lands.
    over: gtk::Overlay,
    /// Everything between the window's bars and its foot.
    area: adw::OverlaySplitView,
    start: Split,
    end: Split,
    /// The documents, and the columns above and below them.
    middle: Split,
    documents: Documents,
    tools: ToolStrip,
    // Kept by what they show, so that a part that moves keeps its state.
    columns: RefCell<HashMap<ColumnId, Column>>,
    groups: RefCell<HashMap<GroupId, Group>>,
    panels: RefCell<HashMap<Panel, gtk::Widget>>,
    layout: RefCell<Arc<LayoutState>>,
    /// The way the parts were built to read.
    direction: Cell<gtk::TextDirection>,
    drag: Drag,
}

impl Dock {
    /// Puts the dock into the sidebars and the content of `start` and of `end`, which is within it,
    /// both in `over` in the `window`.
    pub(crate) fn new(
        window: &impl IsA<gtk::Window>,
        over: &gtk::Overlay,
        start: &adw::OverlaySplitView,
        end: &adw::OverlaySplitView,
    ) -> Rc<Self> {
        let middle = Split::middle();
        end.set_content(Some(&middle));
        let dock = Rc::new(Self {
            over: over.clone(),
            area: start.clone(),
            start: Split::side(Role::Start, start, &middle),
            end: Split::side(Role::End, end, &middle),
            middle,
            documents: Documents::default(),
            tools: ToolStrip::default(),
            columns: RefCell::default(),
            groups: RefCell::default(),
            panels: RefCell::default(),
            layout: RefCell::default(),
            direction: Cell::new(gtk::TextDirection::None),
            drag: Drag::default(),
        });
        dock.takes_drops(window.upcast_ref());
        dock
    }

    pub(crate) fn documents(&self) -> &Documents {
        &self.documents
    }

    pub(crate) fn show_tools(&self, state: &ToolsState) {
        self.tools.show(state);
    }

    pub(crate) fn show(self: &Rc<Self>, layout: &Arc<LayoutState>) {
        // GTK ends a drag whose source goes, so a change waits for its end.
        if self.drag.active() {
            return;
        }
        let old = self.layout.replace(Arc::clone(layout));
        let focus = self.over.root().and_then(|root| root.focus());
        let part = focus.as_ref().and_then(Self::part_at);
        let direction = gtk::Widget::default_direction();
        let turned = self.direction.replace(direction) != direction;
        if turned || old.words != layout.words {
            // Another language or way of reading changes every part.
            self.columns.take();
            self.groups.take();
            self.panels.take();
        }
        let side = |side, entries: &[ColumnEntry]| -> Vec<(gtk::Widget, Option<Box<Sizing>>)> {
            entries
                .iter()
                .map(|entry| self.column(side, entry))
                .collect()
        };
        let mut middle = side(Side::Top, &layout.top);
        middle.push((self.documents.clone().upcast(), None));
        middle.extend(side(Side::Bottom, &layout.bottom));
        let (start, end) = (
            side(Side::Start, &layout.start),
            side(Side::End, &layout.end),
        );
        self.middle.set_parts(middle);
        // Beside a column that lies above or below, separators part the sides from it, and the
        // border that libadwaita draws along a whole side is around the documents alone.
        let lies = !(layout.top.is_empty() && layout.bottom.is_empty());
        for (class, columns) in [
            ("parted-start", &layout.start),
            ("parted-end", &layout.end),
            ("parted-top", &layout.top),
            ("parted-bottom", &layout.bottom),
        ] {
            if lies && !columns.is_empty() {
                self.area.add_css_class(class);
            } else {
                self.area.remove_css_class(class);
            }
        }
        self.start.set_parts(start);
        self.end.set_parts(end);

        let columns = || {
            [&layout.start, &layout.end, &layout.top, &layout.bottom]
                .into_iter()
                .flatten()
        };
        self.columns
            .borrow_mut()
            .retain(|id, _| columns().any(|column| column.id == *id));
        self.groups
            .borrow_mut()
            .retain(|id, _| columns().flat_map(groups_of).any(|group| group.id == *id));
        self.panels.borrow_mut().retain(|panel, _| {
            let mut entries = layout.groups().flat_map(|group| &group.panels);
            entries.any(|entry| entry.panel == *panel)
        });
        if let Some(focus) = focus {
            self.return_focus(&focus, part);
        }
    }

    /// The part of the dock that `focus` is in: a panel, or the rest of a column.
    fn part_at(focus: &gtk::Widget) -> Option<DockItem> {
        if let Some(group) = focus.ancestor(Group::static_type()).and_downcast::<Group>() {
            let panel = group.panel_at(focus)?;
            return Some(DockItem::Panel { panel });
        }
        let column = focus.ancestor(Column::static_type());
        column.and_downcast::<Column>()?.item_at(focus)
    }

    /// Gives the keyboard back to `focus`, which gave it up if it was moved, or to where the `part`
    /// it was in has gone.
    fn return_focus(&self, focus: &gtk::Widget, part: Option<DockItem>) {
        let columns = self.columns.borrow();
        let groups = self.groups.borrow();
        let place = part.and_then(|part| match part {
            DockItem::Panel { panel } => {
                let mut groups = groups.values().filter(|group| group.root().is_some());
                let group =
                    groups.find_map(|group| Some((group.clone().upcast(), group.tab(panel)?)));
                group.or_else(|| {
                    let icon = columns.values().find_map(|column| column.icon(panel))?;
                    Some((icon.clone(), icon))
                })
            }
            DockItem::Column { column } => {
                let column = columns.get(&column)?;
                Some((column.clone().upcast(), column.grip().clone()))
            }
            DockItem::Group { .. } => None,
        });
        drop((columns, groups));
        let (holder, button) = place.unzip();
        let stays = focus.root().is_some() && holder.is_none_or(|holder| within(focus, &holder));
        let kept = stays && (focus.is_focus() || focus.grab_focus());
        if !kept && !button.is_some_and(|button| button.grab_focus()) {
            self.documents().take_keyboard();
        }
    }

    /// The widget of a column, made or brought up to date, and the room it takes.
    fn column(
        self: &Rc<Self>,
        side: Side,
        entry: &ColumnEntry,
    ) -> (gtk::Widget, Option<Box<Sizing>>) {
        let old = self.columns.borrow_mut().remove(&entry.id);
        let old = old.filter(|column| column.stands_at(side));
        let column = old.unwrap_or_else(|| {
            let column = Column::new(side, entry);
            drag::source(self, &column);
            column
        });
        column.show(self, entry);
        let sizing = column.sizing(&self.layout.borrow().words, entry);
        self.columns.borrow_mut().insert(entry.id, column.clone());
        (column.upcast(), Some(sizing))
    }

    fn group(&self, id: GroupId) -> Group {
        let mut groups = self.groups.borrow_mut();
        let group = groups
            .entry(id)
            .or_insert_with(|| Group::new(&self.layout.borrow().words, id));
        group.clone()
    }

    /// Puts the content of `panel` in `place`, out of wherever it was shown.
    fn show_panel(&self, panel: Panel, place: &adw::Bin) {
        let mut panels = self.panels.borrow_mut();
        let content = panels.entry(panel).or_insert_with(|| {
            // No panel is built yet; each says so.
            let layout = self.layout.borrow();
            let mut panels = layout.groups().flat_map(|group| &group.panels);
            let entry = panels.find(|entry| entry.panel == panel);
            let icon = entry.map(|entry| icon::named(&entry.icon));
            let icon = gtk::Image::builder()
                .icon_name(icon.unwrap_or_default())
                .icon_size(gtk::IconSize::Large)
                .css_classes(["dimmed"])
                .build();
            let label = gtk::Label::builder()
                .label(layout.words.unavailable.as_str())
                .wrap(true)
                .justify(gtk::Justification::Center)
                .css_classes(["dimmed", "caption"])
                .build();
            let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
            page.set_valign(gtk::Align::Center);
            page.add_css_class("placeholder");
            page.append(&icon);
            page.append(&label);
            page.upcast()
        });
        match content.parent().and_downcast::<adw::Bin>() {
            Some(held) if held == *place => return,
            Some(held) => held.set_child(None::<&gtk::Widget>),
            None => {}
        }
        place.set_child(Some(content));
    }
}

fn groups_of(column: &ColumnEntry) -> &[GroupEntry] {
    match &column.holds {
        Holds::Panels { groups, .. } => groups,
        Holds::Tools { .. } => &[],
    }
}

fn within(widget: &gtk::Widget, holder: &gtk::Widget) -> bool {
    widget == holder || widget.is_ancestor(holder)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a place in a window is far inside i32's range"
)]
fn pixels(length: f64) -> i32 {
    length.round() as i32
}
