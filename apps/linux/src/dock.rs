// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dock, built from libadwaita's own widgets as the core arranges it,
//! over the canvas around its clear part: at each side its columns,
//! standing side by side at the left and right, lying across one above the
//! other at the top and bottom. A column is one panel the whole length of
//! its side, its parts parted by separators: at its head the bar that folds
//! and drags it, then the tools and their foot; its groups, each its tabs
//! over the panel in front; or, folded, each group's icons. Rows of
//! controls and strips of icon buttons share one padding, so the buttons
//! are one size everywhere and a folded column is as wide as a row is high.
//! A strip of buttons too long for its column scrolls with no scroll bar,
//! which would lie over its buttons; libadwaita's undershoot shades an end
//! while more lies past it. Every change is a command: a click, a drag let
//! go over a place the core named, a resize let go. The core sends the
//! result.

mod drag;
mod resize;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use photolith::{
    ColumnEntry, ColumnId, Command, DockItem, DockLimits, DockPlace, DockWords, Flanks, Fold,
    GroupEntry, GroupId, Holds, Lanes, LayoutState, Panel, PanelEntry, Text,
};

use self::drag::{Drag, Look, Takes};
use self::resize::{Handle, Steps};
use crate::bridge;
use crate::context;
use crate::groups::GroupsLayout;
use crate::icon;
use crate::menu::PartMenu;
use crate::stage::{Column, Docks, Stage};
use crate::style::class;
use crate::tabs::Tabs;
use crate::toolstrip::ToolStrip;

/// The dock's sizes from the layout tokens, in pixels.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sizes {
    /// An open panel column's width, until the user gives it one.
    pub(crate) column: i32,
    /// A group's size along its column, and the height of a column lying
    /// across, until the user gives them one.
    pub(crate) group: i32,
    /// Between the parts of the chip a dragged panel shows.
    pub(crate) gap: i32,
    /// Around and between the controls of a row or a strip; also how far
    /// from a separator the pointer takes it, the empty space beside it.
    pub(crate) padding: i32,
    /// Depth of the strips along edges where a dragged item lands.
    pub(crate) zone: i32,
    /// The least a panel's tab is cut down to before it leaves the row.
    pub(crate) tab: i32,
}

/// A side of the documents, as the user sees it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flank {
    Left,
    Right,
    Top,
    Bottom,
}

impl Flank {
    /// The way its columns run: down at the left and right, across above
    /// and below the documents.
    fn runs(self) -> gtk::Orientation {
        match self {
            Self::Left | Self::Right => gtk::Orientation::Vertical,
            Self::Top | Self::Bottom => gtk::Orientation::Horizontal,
        }
    }

    /// Whether it comes after the documents in screen order, at their
    /// right or below them.
    fn after_documents(self) -> bool {
        matches!(self, Self::Right | Self::Bottom)
    }

    /// The way from it to the documents, for what opens from it.
    fn toward_documents(self) -> gtk::PositionType {
        match self {
            Self::Left => gtk::PositionType::Right,
            Self::Right => gtk::PositionType::Left,
            Self::Top => gtk::PositionType::Bottom,
            Self::Bottom => gtk::PositionType::Top,
        }
    }

    /// The chevrons pointing toward the documents, or toward the window's
    /// edge.
    fn chevrons(self, toward_documents: bool) -> &'static str {
        match (self, toward_documents) {
            (Self::Left, true) | (Self::Right, false) => "chevrons-right",
            (Self::Left, false) | (Self::Right, true) => "chevrons-left",
            (Self::Top, true) | (Self::Bottom, false) => "chevrons-down",
            (Self::Top, false) | (Self::Bottom, true) => "chevrons-up",
        }
    }
}

/// The other way.
fn across(orientation: gtk::Orientation) -> gtk::Orientation {
    match orientation {
        gtk::Orientation::Vertical => gtk::Orientation::Horizontal,
        _ => gtk::Orientation::Vertical,
    }
}

/// An edge of a widget, the screen's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Border {
    Top,
    Bottom,
    Left,
    Right,
}

impl Border {
    /// Where something kept to this edge aligns, in screen order.
    fn align(self) -> gtk::Align {
        match self {
            Self::Top | Self::Left => gtk::Align::Start,
            Self::Bottom | Self::Right => gtk::Align::End,
        }
    }
}

/// The edges at the two ends of something running `runs`.
fn ends(runs: gtk::Orientation) -> [Border; 2] {
    match runs {
        gtk::Orientation::Vertical => [Border::Top, Border::Bottom],
        _ => [Border::Left, Border::Right],
    }
}

/// The edges along the two sides of something running `runs`.
fn sides(runs: gtk::Orientation) -> [Border; 2] {
    ends(across(runs))
}

/// A built group, for changes that need no rebuild.
struct GroupView {
    tabs: Rc<Tabs>,
    pages: gtk::Stack,
    /// The tab in front, as last published.
    front: Rc<Cell<Panel>>,
    collapsed: Rc<Cell<bool>>,
    /// The whole group, to find the focus in.
    widget: gtk::Box,
    /// The button that opens the menu of the panel in front.
    button: gtk::MenuButton,
    menu: PartMenu,
    /// Its column's layout and its place there, for its size.
    place: (GroupsLayout, usize),
    /// The separator after it that resizes it, but after the last group.
    handle: Option<gtk::Separator>,
}

/// A built open column, for its size and which group fills it.
struct ColumnView {
    widget: gtk::Overlay,
    /// The handle that resizes it.
    handle: gtk::Widget,
    layout: GroupsLayout,
    runs: gtk::Orientation,
}

/// A panel in a folded column: the icon that opens it, and the menu in
/// its popover.
struct IconView {
    button: gtk::MenuButton,
    menu: PartMenu,
}

/// A column's bar: the button at its end, and the menu that opens there.
struct BarView {
    button: gtk::Button,
    menu: PartMenu,
}

/// The part of the dock the keyboard is on, which a rebuild keeps it on.
#[derive(Clone, Copy)]
enum Focus {
    Panel(Panel),
    Column(ColumnId),
}

pub(crate) struct Dock {
    /// Where the columns stand, around the documents.
    stage: Rc<Stage>,
    tools: Rc<ToolStrip>,
    /// Each panel's content, kept while the dock is rebuilt around it.
    contents: RefCell<HashMap<Panel, Content>>,
    /// What the last rebuild showed, without what changes in place.
    built: RefCell<Option<(LayoutState, Sizes)>>,
    groups: RefCell<HashMap<GroupId, GroupView>>,
    columns: RefCell<HashMap<ColumnId, ColumnView>>,
    icons: RefCell<HashMap<Panel, IconView>>,
    bars: RefCell<HashMap<ColumnId, BarView>>,
    drag: Rc<Drag>,
}

impl Dock {
    /// A dock standing its columns on `stage`, holding `tools` in its
    /// tools column.
    pub(crate) fn new(stage: Rc<Stage>, tools: Rc<ToolStrip>) -> Self {
        Self {
            stage,
            tools,
            contents: RefCell::default(),
            built: RefCell::default(),
            groups: RefCell::default(),
            columns: RefCell::default(),
            icons: RefCell::default(),
            bars: RefCell::default(),
            drag: Rc::default(),
        }
    }

    /// Shows the dock as `layout` has it. Fronts, collapses, sizes and
    /// menus change in place; anything else rebuilds it and puts the focus
    /// back on the part it was on.
    pub(crate) fn show(&self, layout: &LayoutState, sizes: Sizes) {
        let shape = (shape(layout), sizes);
        if self.built.borrow().as_ref() != Some(&shape) {
            let focus = self.focus();
            self.rebuild(layout, sizes);
            self.built.replace(Some(shape));
            if let Some(focus) = focus {
                self.grab(focus);
            }
        }
        for column in all_columns(layout) {
            if let Some(bar) = self.bars.borrow().get(&column.id) {
                bar.menu.show(&column.menu);
            }
            let Holds::Panels { size, groups, .. } = &column.holds else {
                continue;
            };
            for panel in groups.iter().flat_map(|group| &group.panels) {
                if let Some(icon) = self.icons.borrow().get(&panel.panel) {
                    icon.menu.show(&panel.menu);
                }
            }
            if let Some(view) = self.columns.borrow().get(&column.id) {
                // lying across, a column is as thick as a group is long
                match view.runs {
                    gtk::Orientation::Vertical => view
                        .widget
                        .set_width_request(size.map_or(sizes.column, pixels)),
                    _ => view
                        .widget
                        .set_height_request(size.map_or(sizes.group, pixels)),
                }
                // by the first panel it shows
                if let Some(first) = groups.first().and_then(front) {
                    describe(&view.handle, &first.name);
                }
                let filler = groups.iter().position(|group| group.fills);
                view.layout.set_filler(filler.map(place_of_group));
            }
            for group in groups {
                if let Some(view) = self.groups.borrow().get(&group.id) {
                    view.update(group, sizes);
                }
            }
        }
    }

    /// The part the keyboard focus is on.
    fn focus(&self) -> Option<Focus> {
        let focus = self.tools.slots().root()?.focus()?;
        let on = |widget: &gtk::Widget| focus == *widget || focus.is_ancestor(widget);
        let group = self
            .groups
            .borrow()
            .values()
            .find(|view| on(view.widget.upcast_ref()))
            .map(|view| Focus::Panel(view.front.get()));
        let icon = || {
            let icons = self.icons.borrow();
            let (panel, _) = icons
                .iter()
                .find(|(_, view)| on(view.button.upcast_ref()))?;
            Some(Focus::Panel(*panel))
        };
        let bar = || {
            let bars = self.bars.borrow();
            let (column, _) = bars.iter().find(|(_, view)| on(view.button.upcast_ref()))?;
            Some(Focus::Column(*column))
        };
        group.or_else(icon).or_else(bar)
    }

    /// Puts the keyboard focus on `part`, if it is still in the dock: on
    /// the button its menu opens from.
    fn grab(&self, part: Focus) {
        match part {
            Focus::Panel(panel) => {
                let groups = self.groups.borrow();
                if let Some(view) = groups.values().find(|view| view.tabs.holds(panel)) {
                    view.button.grab_focus();
                } else if let Some(view) = self.icons.borrow().get(&panel) {
                    view.button.grab_focus();
                }
            }
            Focus::Column(column) => {
                if let Some(view) = self.bars.borrow().get(&column) {
                    view.button.grab_focus();
                }
            }
        }
    }

    fn rebuild(&self, layout: &LayoutState, sizes: Sizes) {
        // what outlives the rebuild leaves its old place first
        detach(self.tools.slots());
        detach(self.tools.foot());
        for content in self.contents.borrow().values() {
            detach(&content.widget);
        }
        self.groups.borrow_mut().clear();
        self.columns.borrow_mut().clear();
        self.icons.borrow_mut().clear();
        self.bars.borrow_mut().clear();
        self.drag.reset(sizes.gap);
        let build = Build {
            dock: self,
            words: &layout.words,
            limits: layout.limits,
            sizes,
        };
        // along the clear part, for a column dropped beside the documents
        let around = [
            (Border::Left, layout.around.left),
            (Border::Right, layout.around.right),
            (Border::Top, layout.around.top),
            (Border::Bottom, layout.around.bottom),
        ]
        .map(|(border, place)| build.zone(border, place, Takes::Anything));
        self.stage.set_docks(Docks {
            left: build.side(&layout.left, Flank::Left),
            right: build.side(&layout.right, Flank::Right),
            top: build.side(&layout.top, Flank::Top),
            bottom: build.side(&layout.bottom, Flank::Bottom),
            around: around.into(),
        });
    }

    /// The content of `panel`, made on first sight; it scrolls in a group
    /// too small for it, as a panel's list does.
    fn content(&self, panel: &PanelEntry, unavailable: &Text) -> gtk::Widget {
        let mut contents = self.contents.borrow_mut();
        let content = contents.entry(panel.panel).or_insert_with(|| {
            // what it scrolls in is named, its own scroller is not
            let note = adw::StatusPage::builder()
                .css_classes(["compact"])
                .can_focus(false)
                .build();
            let widget = gtk::ScrolledWindow::builder()
                .child(&note)
                .vexpand(true)
                .hexpand(true)
                .accessible_role(gtk::AccessibleRole::Group)
                .build();
            Content { widget, note }
        });
        let name = gtk::accessible::Property::Label(panel.name.as_str());
        content.widget.update_property(&[name]);
        // none is built yet, so each says so
        content.note.set_description(Some(unavailable.as_str()));
        content.widget.clone().upcast()
    }
}

/// A panel's content, kept while the dock is rebuilt around it.
struct Content {
    widget: gtk::ScrolledWindow,
    /// What it shows while the panel is not built.
    note: adw::StatusPage,
}

/// Every column of `layout`, at any side.
fn all_columns(layout: &LayoutState) -> impl Iterator<Item = &ColumnEntry> {
    layout
        .left
        .iter()
        .chain(&layout.right)
        .chain(&layout.top)
        .chain(&layout.bottom)
}

/// What a rebuild needs at hand.
struct Build<'a> {
    dock: &'a Dock,
    words: &'a DockWords,
    limits: DockLimits,
    sizes: Sizes,
}

impl Build<'_> {
    /// One side of the dock: its columns in screen order.
    fn side(&self, columns: &[ColumnEntry], flank: Flank) -> Vec<Column> {
        columns
            .iter()
            .map(|entry| self.column(entry, flank))
            .collect()
    }

    /// A column: its panel, strips along both sides for columns dropped
    /// beside it, and for an open one the handle that resizes it.
    fn column(&self, entry: &ColumnEntry, flank: Flank) -> Column {
        let (panel, layout) = match &entry.holds {
            Holds::Tools { lanes } => (self.tools(entry.id, *lanes, flank), None),
            Holds::Panels {
                fold: Fold::Open,
                groups,
                ..
            } => {
                let (panel, layout) = self.open(entry.id, groups, flank);
                (panel, Some(layout))
            }
            Holds::Panels {
                fold: Fold::Icons,
                groups,
                ..
            } => (self.icons(entry.id, groups, flank), None),
        };
        let column = gtk::Overlay::builder()
            .child(&panel)
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        column.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
        let Flanks { before, after } = entry.flanks;
        for (border, place) in sides(flank.runs()).into_iter().zip([before, after]) {
            column.add_overlay(&self.zone(border, place, Takes::Anything));
        }
        let handle = layout.map(|layout| {
            let handle = resize::column(&column, entry.id, flank, self.limits, self.words);
            let view = ColumnView {
                widget: column.clone(),
                handle: handle.clone(),
                layout,
                runs: flank.runs(),
            };
            self.dock.columns.borrow_mut().insert(entry.id, view);
            handle
        });
        Column {
            widget: column.upcast(),
            handle,
        }
    }

    /// The tools under a bar whose button stands them in one lane or two,
    /// then their foot, which stays whole while the slots scroll.
    fn tools(&self, id: ColumnId, lanes: Lanes, flank: Flank) -> gtk::Box {
        let (tooltip, next, wide) = match lanes {
            Lanes::One => (&self.words.two_lanes, Lanes::Two, false),
            Lanes::Two => (&self.words.one_lane, Lanes::One, true),
        };
        let button = icon_button(flank.chevrons(lanes == Lanes::One), tooltip);
        button.connect_clicked(move |_| bridge::send(Command::DockLanes { lanes: next }));
        let (tools, runs) = (&self.dock.tools, flank.runs());
        tools.arrange(lanes, runs);
        let bar = self.bar(id, &button, flank, wide).upcast();
        let slots = scroller(tools.slots(), runs).upcast();
        panel(&[bar, slots, tools.foot().clone().upcast()], runs)
    }

    /// An open column: its bar, then its groups from its start, separators
    /// between them; with the layout that shares out its length.
    fn open(&self, id: ColumnId, groups: &[GroupEntry], flank: Flank) -> (gtk::Box, GroupsLayout) {
        let fold = icon_button(flank.chevrons(false), &self.words.fold);
        fold.connect_clicked(move |_| {
            bridge::send(Command::DockFold {
                column: id,
                fold: Fold::Icons,
            });
        });
        let runs = flank.runs();
        let layout = GroupsLayout::new(runs);
        let body = gtk::Box::builder()
            .layout_manager(&layout)
            .vexpand(true)
            .hexpand(true)
            .build();
        let mut handles = Vec::new();
        for (index, entry) in groups.iter().enumerate() {
            let place = place_of_group(index);
            let (group, mut view) = self.group(entry, (layout.clone(), place));
            body.append(&self.around(&group, runs, group_places(id, index)));
            if index + 1 < groups.len() {
                let line = gtk::Separator::new(across(runs));
                body.append(&line);
                view.handle = Some(line.clone());
                let keys = resize::group_keys(runs);
                let steps = Steps::new(&line, &self.words.group_size, keys, self.words);
                handles.push(Handle {
                    group: entry.id,
                    place,
                    line,
                    steps,
                });
            }
            self.dock.groups.borrow_mut().insert(entry.id, view);
        }
        resize::groups(&body, &layout, handles, self.limits, self.sizes.padding);
        let bar = self.bar(id, &fold, flank, true).upcast();
        (panel(&[bar, body.upcast()], runs), layout)
    }

    /// A column folded to icons: its bar, then each group's icons, a
    /// separator between groups, each opening its panel toward the
    /// documents.
    fn icons(&self, id: ColumnId, groups: &[GroupEntry], flank: Flank) -> gtk::Box {
        let unfold = icon_button(flank.chevrons(true), &self.words.unfold);
        unfold.connect_clicked(move |_| {
            bridge::send(Command::DockFold {
                column: id,
                fold: Fold::Open,
            });
        });
        let runs = flank.runs();
        let icons = gtk::Box::new(runs, 0);
        icons.set_direction(gtk::TextDirection::Ltr);
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                icons.append(&gtk::Separator::new(across(runs)));
            }
            icons.append(&self.icon_group(id, index, group, flank));
        }
        let bar = self.bar(id, &unfold, flank, false).upcast();
        panel(&[bar, scroller(&icons, runs).upcast()], runs)
    }

    /// One group's icons, a place to drop panels into it, and strips at
    /// its ends for new groups.
    fn icon_group(
        &self,
        column: ColumnId,
        index: usize,
        group: &GroupEntry,
        flank: Flank,
    ) -> gtk::Widget {
        let icons = gtk::Box::builder()
            .orientation(flank.runs())
            .spacing(self.sizes.padding)
            .css_classes([class::ROW])
            .build();
        icons.set_direction(gtk::TextDirection::Ltr);
        for panel in &group.panels {
            let heading = gtk::Label::builder()
                .label(panel.name.as_str())
                .css_classes(["heading"])
                .xalign(0.0)
                .build();
            let (more, menu) = self.menu_button();
            describe(&more, &panel.name);
            heading.set_hexpand(true);
            let head = gtk::Box::builder().spacing(self.sizes.padding).build();
            head.append(&heading);
            head.append(&more);
            let body = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .width_request(self.sizes.column)
                .height_request(self.sizes.group)
                .build();
            body.append(&head);
            body.append(&self.dock.content(panel, &self.words.unavailable));
            let popover = gtk::Popover::builder()
                .child(&body)
                .position(flank.toward_documents())
                .build();
            let button = gtk::MenuButton::builder()
                .icon_name(icon(panel))
                .tooltip_text(panel.name.as_str())
                .popover(&popover)
                .css_classes(["flat"])
                .build();
            button.update_property(&[gtk::accessible::Property::Label(panel.name.as_str())]);
            let item = DockItem::Panel { panel: panel.panel };
            let (look, name) = (icon(panel), panel.name.as_str().to_owned());
            self.dock.drag.carry(&button, move |_, _| {
                let look = Look::Chip {
                    icons: vec![look.clone()],
                    name: name.clone(),
                };
                Some((item, look))
            });
            icons.append(&button);
            let view = IconView { button, menu };
            self.dock.icons.borrow_mut().insert(panel.panel, view);
        }
        let (group, count) = (group.id, group.panels.len());
        self.dock.drag.land(&icons, Takes::Panels, move |_, _| {
            Some(DockPlace::Tab {
                group,
                index: count,
            })
        });
        self.around(&icons, flank.runs(), group_places(column, index))
    }

    /// One group, at `place` in its column: its tabs and menu over the
    /// panel in front.
    fn group(&self, entry: &GroupEntry, place: (GroupsLayout, usize)) -> (gtk::Box, GroupView) {
        let more = self.words.more.as_str();
        let tabs = Tabs::new(&entry.panels, entry.front, self.sizes.tab, more);
        let pages = gtk::Stack::builder().vexpand(true).build();
        for (page, panel) in entry.panels.iter().enumerate() {
            let content = self.dock.content(panel, &self.words.unavailable);
            pages.add_named(&content, Some(&page.to_string()));
        }
        let front = Rc::new(Cell::new(entry.front));
        let collapsed = Rc::new(Cell::new(entry.collapsed));
        let (button, menu) = self.menu_button();
        let head = gtk::Box::builder()
            .spacing(self.sizes.padding)
            .css_classes([class::ROW])
            .build();
        head.append(tabs.widget());
        head.append(&button);
        let group = entry.id;
        let state = Rc::clone(&collapsed);
        let twice = gtk::GestureClick::new();
        twice.connect_pressed(move |_, presses, _, _| {
            if presses == 2 {
                bridge::send(Command::DockCollapse {
                    group,
                    collapsed: !state.get(),
                });
            }
        });
        head.add_controller(twice);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&head);
        widget.append(&pages);

        // one drag source for the whole head, so one move starts one drag:
        // a tab carries its panel, anywhere else the whole group
        let (from, under) = (head.clone().upcast::<gtk::Widget>(), Rc::clone(&tabs));
        let looks: Vec<(Panel, String, String)> = entry
            .panels
            .iter()
            .map(|panel| (panel.panel, icon(panel), panel.name.as_str().to_owned()))
            .collect();
        let shown = Rc::clone(&front);
        self.dock.drag.carry(&head, move |x, y| {
            let look = |wanted: Panel| looks.iter().find(|(panel, _, _)| *panel == wanted);
            if let Some(panel) = under.panel_at(&from, x, y) {
                let (_, icon, name) = look(panel)?;
                let icons = vec![icon.clone()];
                let name = name.clone();
                Some((DockItem::Panel { panel }, Look::Chip { icons, name }))
            } else {
                let (_, _, name) = look(shown.get())?;
                let icons = looks.iter().map(|(_, icon, _)| icon.clone()).collect();
                let name = name.clone();
                Some((DockItem::Group { group }, Look::Chip { icons, name }))
            }
        });
        let over = Rc::clone(&tabs);
        self.dock
            .drag
            .land(tabs.widget(), Takes::Panels, move |x, _| {
                Some(DockPlace::Tab {
                    group,
                    index: over.index_at(x),
                })
            });
        let count = entry.panels.len();
        self.dock.drag.land(&widget, Takes::Panels, move |_, _| {
            Some(DockPlace::Tab {
                group,
                index: count,
            })
        });
        let shown = Rc::clone(&front);
        let name = gtk::accessible::Property::Label(self.words.tabs.as_str());
        tabs.widget().update_property(&[name]);
        tabs.connect_chosen(move |panel| {
            if panel != shown.get() {
                bridge::send(Command::DockSelect { panel });
            }
        });
        let view = GroupView {
            tabs,
            pages,
            front,
            collapsed,
            widget: widget.clone(),
            button,
            menu,
            place,
            handle: None,
        };
        view.show_front(entry);
        (widget, view)
    }

    /// A button that opens a panel's menu, and the menu, still empty.
    fn menu_button(&self) -> (gtk::MenuButton, PartMenu) {
        let button = gtk::MenuButton::builder()
            .icon_name(icon::named("ellipsis-vertical"))
            .tooltip_text(self.words.menu.as_str())
            .css_classes(["flat"])
            .build();
        button.update_property(&[gtk::accessible::Property::Label(self.words.menu.as_str())]);
        let menu = PartMenu::new(&button);
        button.set_menu_model(Some(menu.model()));
        (button, menu)
    }

    /// `content`, a group in a column running `runs`, with strips at its
    /// two ends for groups dropped at `places`: before it and after it.
    fn around(
        &self,
        content: &impl IsA<gtk::Widget>,
        runs: gtk::Orientation,
        places: [DockPlace; 2],
    ) -> gtk::Widget {
        let around = gtk::Overlay::builder().child(content).build();
        for (border, place) in ends(runs).into_iter().zip(places) {
            around.add_overlay(&self.zone(border, place, Takes::Panels));
        }
        around.upcast()
    }

    /// The bar at a column's head, `button` at the window's edge; a `wide`
    /// column has room for the grip at its other end. Dragging the bar
    /// moves the column.
    fn bar(&self, id: ColumnId, button: &gtk::Button, flank: Flank, wide: bool) -> gtk::Box {
        let way = across(flank.runs());
        let bar = gtk::Box::builder()
            .orientation(way)
            .spacing(self.sizes.padding)
            .css_classes([class::ROW])
            .build();
        bar.set_direction(gtk::TextDirection::Ltr);
        if wide {
            let grip = match way {
                gtk::Orientation::Horizontal => "grip-horizontal",
                _ => "grip-vertical",
            };
            let grip = gtk::Image::builder()
                .icon_name(icon::named(grip))
                .css_classes(["dimmed", class::GRIP])
                .build();
            // the button where it stands in a narrow column, at the window's
            // edge, and the grip at the bar's other end
            let (first, last, toward): (&gtk::Widget, &gtk::Widget, _) = if flank.after_documents()
            {
                (grip.upcast_ref(), button.upcast_ref(), gtk::Align::Start)
            } else {
                (button.upcast_ref(), grip.upcast_ref(), gtk::Align::End)
            };
            if way == gtk::Orientation::Horizontal {
                grip.set_hexpand(true);
                grip.set_halign(toward);
            } else {
                grip.set_vexpand(true);
                grip.set_valign(toward);
            }
            bar.append(first);
            bar.append(last);
        } else {
            bar.append(button);
        }
        self.bar_menu(id, &bar, button, flank);
        // the strips show where a column lands; nothing follows the pointer
        self.dock.drag.carry(&bar, move |_, _| {
            Some((DockItem::Column { column: id }, Look::Bare))
        });
        bar
    }

    /// The menu of the column `id`, opened at `button` by a secondary
    /// click on its `bar`, or by the menu keys on the button.
    fn bar_menu(&self, id: ColumnId, bar: &gtk::Box, button: &gtk::Button, flank: Flank) {
        let menu = PartMenu::new(button);
        let popover = gtk::PopoverMenu::from_model(Some(menu.model()));
        popover.set_position(flank.toward_documents());
        context::opens(&popover, button, bar);
        let view = BarView {
            button: button.clone(),
            menu,
        };
        self.dock.bars.borrow_mut().insert(id, view);
    }

    /// A strip along `border` that takes a dragged item to `place`.
    fn zone(&self, border: Border, place: DockPlace, takes: Takes) -> gtk::Widget {
        self.dock.drag.zone(border, self.sizes.zone, takes, place)
    }
}

impl GroupView {
    /// Brings the group to `entry`'s front, collapse and size.
    fn update(&self, entry: &GroupEntry, sizes: Sizes) {
        self.front.set(entry.front);
        self.collapsed.set(entry.collapsed);
        self.show_front(entry);
        self.pages.set_visible(!entry.collapsed);
        // the group that fills, or one collapsed to its tabs, takes no
        // size of its own
        let own = !entry.fills && !entry.collapsed;
        let (layout, place) = &self.place;
        let size = entry.size.map_or(sizes.group, pixels);
        layout.set_size(*place, own.then_some(size));
        if let Some(handle) = &self.handle {
            handle.set_can_target(own);
            handle.set_focusable(own);
        }
        if let Some(front) = front(entry) {
            self.menu.show(&front.menu);
            describe(&self.button, &front.name);
            if let Some(handle) = &self.handle {
                describe(handle, &front.name);
            }
        }
    }

    /// Brings `entry`'s front panel to the front: its tab and its page.
    fn show_front(&self, entry: &GroupEntry) {
        self.tabs.show_front(entry.front);
        if let Some(index) = entry
            .panels
            .iter()
            .position(|panel| panel.panel == entry.front)
        {
            self.pages.set_visible_child_name(&index.to_string());
        }
    }
}

/// A column's panel, running `runs`: `parts` from its head, a separator
/// between each. What the parts leave of its length stays empty at its end.
/// It keeps what it holds to its rounded corners, as every panel does: what
/// scrolls in it, the shade at a strip's end, a list's scroll bar.
fn panel(parts: &[gtk::Widget], runs: gtk::Orientation) -> gtk::Box {
    let panel = gtk::Box::builder()
        .orientation(runs)
        .css_classes(["card", class::SOLID])
        .overflow(gtk::Overflow::Hidden)
        .build();
    panel.set_direction(gtk::TextDirection::Ltr);
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            panel.append(&gtk::Separator::new(across(runs)));
        }
        panel.append(part);
    }
    panel
}

/// `strip`, buttons running `runs` with their padding, in a scroller as
/// long as the strip while its column has room. A shorter column scrolls it
/// along with no scroll bar, by wheel, touch or keyboard focus, and
/// libadwaita's undershoot shades each end while more lies past it.
fn scroller(strip: &impl IsA<gtk::Widget>, runs: gtk::Orientation) -> gtk::ScrolledWindow {
    let (never, external) = (gtk::PolicyType::Never, gtk::PolicyType::External);
    let (across, along, ends) = if runs == gtk::Orientation::Vertical {
        (never, external, ["undershoot-top", "undershoot-bottom"])
    } else {
        (external, never, ["undershoot-start", "undershoot-end"])
    };
    let scroller = gtk::ScrolledWindow::builder()
        .child(strip)
        // its buttons take the focus, and scroll it
        .focusable(false)
        .hscrollbar_policy(across)
        .vscrollbar_policy(along)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .build();
    for end in ends {
        scroller.add_css_class(end);
    }
    scroller
}

/// A group's place among its open column's children: the separator after
/// each but the last.
fn place_of_group(index: usize) -> usize {
    index * 2
}

/// Where a group dropped before or after the group at `index` of `column`
/// goes.
fn group_places(column: ColumnId, index: usize) -> [DockPlace; 2] {
    [index, index + 1].map(|at| DockPlace::Group { column, index: at })
}

/// Takes a widget that outlives a rebuild out of its old place.
fn detach(widget: &impl IsA<gtk::Widget>) {
    let Some(parent) = widget.parent() else {
        return;
    };
    if let Some(pages) = parent.downcast_ref::<gtk::Stack>() {
        pages.remove(widget);
    } else if let Some(holder) = parent.downcast_ref::<gtk::Box>() {
        holder.remove(widget);
    } else if let Some(scrolled) = parent.downcast_ref::<gtk::Viewport>() {
        scrolled.set_child(None::<&gtk::Widget>);
    }
}

/// What a rebuild depends on: the layout without fronts, collapses, sizes
/// and menus, which change in place.
fn shape(layout: &LayoutState) -> LayoutState {
    let mut shape = layout.clone();
    for column in shape
        .left
        .iter_mut()
        .chain(&mut shape.right)
        .chain(&mut shape.top)
        .chain(&mut shape.bottom)
    {
        column.menu = Vec::new();
        if let Holds::Panels { size, groups, .. } = &mut column.holds {
            *size = None;
            for group in groups {
                for panel in &mut group.panels {
                    panel.menu = Vec::new();
                }
                group.front = Panel::Color;
                group.collapsed = false;
                group.size = None;
                group.fills = false;
            }
        }
    }
    shape
}

/// Says which panel `control` is for, as others have the same name.
fn describe(control: &impl IsA<gtk::Widget>, panel: &Text) {
    control
        .upcast_ref::<gtk::Widget>()
        .update_property(&[gtk::accessible::Property::Description(panel.as_str())]);
}

/// The panel in front of `group`.
fn front(group: &GroupEntry) -> Option<&PanelEntry> {
    let mut panels = group.panels.iter();
    panels.find(|panel| panel.panel == group.front)
}

/// A flat icon button named for accessibility by its tooltip.
fn icon_button(name: &str, tooltip: &Text) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon::named(name))
        .tooltip_text(tooltip.as_str())
        .build();
    // added, as classes set in the builder would drop the one that makes
    // an icon button square
    button.add_css_class("flat");
    button.update_property(&[gtk::accessible::Property::Label(tooltip.as_str())]);
    button
}

/// The panel's icon from the app's bundled set.
fn icon(panel: &PanelEntry) -> String {
    icon::named(&panel.icon)
}

/// Pixels for a size the core gives in device-independent pixels.
fn pixels(size: u32) -> i32 {
    i32::try_from(size).unwrap_or(i32::MAX)
}
