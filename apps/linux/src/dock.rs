// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dock, built from libadwaita's own widgets as the core arranges it.
//! Each side of the documents that has columns gets one island holding
//! them, a line between each two: standing side by side at the left and
//! right, lying across one above the other at the top and bottom. A column
//! holds the tools, panel groups with their tabs over the panel in front,
//! or a strip of icons. Every change is a command: a click, a drag let go
//! over a place the core named, a resize let go. The core sends the result.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use photolith::{
    ColumnEntry, ColumnId, Command, DockItem, DockLimits, DockPlace, DockWords, Flanks, Fold,
    GroupEntry, GroupId, Holds, Lanes, LayoutState, Panel, PanelEntry, Text,
};

use crate::bridge;
use crate::groups::GroupsLayout;
use crate::icon;
use crate::stage::{Docks, Stage};
use crate::style::class;
use crate::toolstrip::ToolStrip;

/// The dock's sizes from the layout tokens, in pixels.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sizes {
    /// An open panel column's width, until the user gives it one.
    pub(crate) column: i32,
    /// A group's size along its column, and the height of a column lying
    /// across, until the user gives them one.
    pub(crate) group: i32,
    /// Space between neighbors.
    pub(crate) gap: i32,
    /// Depth of the strips along edges where a dragged item lands.
    pub(crate) zone: i32,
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

/// An edge of a widget.
#[derive(Clone, Copy)]
enum Border {
    Top,
    Bottom,
    Left,
    Right,
}

/// The edges of something running `runs`, along its sides and at its ends.
fn sides(runs: gtk::Orientation) -> [Border; 2] {
    match runs {
        gtk::Orientation::Vertical => [Border::Left, Border::Right],
        _ => [Border::Top, Border::Bottom],
    }
}

fn ends(runs: gtk::Orientation) -> [Border; 2] {
    sides(across(runs))
}

/// What a landing place takes.
#[derive(Clone, Copy)]
enum Takes {
    /// Anything: a place for a column.
    Anything,
    /// Panels and groups: a place in or between groups.
    Panels,
}

impl Takes {
    fn allows(self, item: DockItem) -> bool {
        match self {
            Self::Anything => true,
            Self::Panels => !matches!(item, DockItem::Column { .. }),
        }
    }
}

/// The drag in progress and the strips it lights up.
#[derive(Default)]
struct Drag {
    item: Cell<Option<DockItem>>,
    /// Strips along edges, targets only while something is dragged.
    zones: RefCell<Vec<(gtk::Widget, Takes)>>,
}

impl Drag {
    fn begin(&self, item: DockItem) {
        self.item.set(Some(item));
        for (zone, takes) in self.zones.borrow().iter() {
            zone.set_can_target(takes.allows(item));
        }
    }

    fn end(&self) {
        self.item.set(None);
        for (zone, _) in self.zones.borrow().iter() {
            zone.set_can_target(false);
        }
    }

    fn takes(&self, takes: Takes) -> bool {
        self.item.get().is_some_and(|item| takes.allows(item))
    }
}

/// A built group, for changes that need no rebuild.
struct GroupView {
    tabs: adw::ToggleGroup,
    pages: gtk::Stack,
    /// The tab in front, as last published.
    front: Rc<Cell<Panel>>,
    collapsed: Rc<Cell<bool>>,
    menu: gio::Menu,
    /// Its column's layout and its place there, for its size.
    place: Option<(GroupsLayout, usize)>,
    /// The handle after it that resizes it.
    handle: Option<gtk::Widget>,
}

/// A built open column, for its size and which group fills it.
struct ColumnView {
    widget: gtk::Widget,
    layout: GroupsLayout,
    runs: gtk::Orientation,
}

pub(crate) struct Dock {
    /// Where the islands stand, over the documents.
    stage: Rc<Stage>,
    tools: Rc<ToolStrip>,
    /// The strips along the documents' left, right, top and bottom, and
    /// where a column dropped on each goes.
    around: [(gtk::Widget, Rc<Cell<Option<DockPlace>>>); 4],
    /// Each panel's content, kept while the dock is rebuilt around it.
    contents: RefCell<HashMap<Panel, gtk::Widget>>,
    /// What the last rebuild showed, fronts, collapses and sizes left out.
    built: RefCell<Option<(LayoutState, Sizes)>>,
    groups: RefCell<HashMap<GroupId, GroupView>>,
    columns: RefCell<HashMap<ColumnId, ColumnView>>,
    drag: Rc<Drag>,
}

impl Dock {
    /// A dock standing its islands on `stage`, holding `tools` in its tools
    /// column.
    pub(crate) fn new(stage: Rc<Stage>, tools: Rc<ToolStrip>) -> Self {
        let drag = Rc::new(Drag::default());
        let around = [Border::Left, Border::Right, Border::Top, Border::Bottom].map(|border| {
            let place = Rc::new(Cell::new(None));
            let strip = strip(border);
            let landing = Rc::clone(&place);
            land(&strip, &drag, Takes::Anything, move |_, _| landing.get());
            (strip.upcast::<gtk::Widget>(), place)
        });
        Self {
            stage,
            tools,
            around,
            contents: RefCell::default(),
            built: RefCell::default(),
            groups: RefCell::default(),
            columns: RefCell::default(),
            drag,
        }
    }

    /// Shows the dock as `layout` has it. Fronts, collapses and sizes
    /// change in place, so focus stays; anything else rebuilds it.
    pub(crate) fn show(&self, layout: &LayoutState, sizes: Sizes) {
        let shape = (shape(layout), sizes);
        if self.built.borrow().as_ref() != Some(&shape) {
            self.rebuild(layout, sizes);
            self.built.replace(Some(shape));
        }
        for column in all_columns(layout) {
            let Holds::Panels { size, groups, .. } = &column.holds else {
                continue;
            };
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
                let filler = groups.iter().position(|group| group.fills);
                view.layout.set_filler(filler.map(place_of_group));
            }
            for group in groups {
                if let Some(view) = self.groups.borrow().get(&group.id) {
                    view.update(group, &layout.words, sizes);
                }
            }
        }
    }

    fn rebuild(&self, layout: &LayoutState, sizes: Sizes) {
        // what outlives the rebuild leaves its old place first
        detach(self.tools.widget());
        for content in self.contents.borrow().values() {
            detach(content);
        }
        self.groups.borrow_mut().clear();
        self.columns.borrow_mut().clear();
        self.drag.end();
        let places = [
            layout.around.left,
            layout.around.right,
            layout.around.top,
            layout.around.bottom,
        ];
        let mut zones = Vec::new();
        for ((strip, place), at) in self.around.iter().zip(places) {
            strip.set_size_request(sizes.zone, sizes.zone);
            place.set(Some(at));
            zones.push((strip.clone(), Takes::Anything));
        }
        self.drag.zones.replace(zones);

        let build = Build {
            dock: self,
            words: &layout.words,
            limits: layout.limits,
            sizes,
        };
        self.stage.set_docks(Docks {
            left: build.side(&layout.left, Flank::Left),
            right: build.side(&layout.right, Flank::Right),
            top: build.side(&layout.top, Flank::Top),
            bottom: build.side(&layout.bottom, Flank::Bottom),
            around: self.around.iter().map(|(strip, _)| strip.clone()).collect(),
        });
    }

    /// The content of `panel`, made on first sight; it scrolls in a group
    /// too small for it, as a panel's list does.
    fn content(&self, panel: &PanelEntry, unavailable: &Text) -> gtk::Widget {
        let mut contents = self.contents.borrow_mut();
        let content = contents.entry(panel.panel).or_insert_with(|| {
            gtk::ScrolledWindow::builder()
                .child(&adw::StatusPage::builder().css_classes(["compact"]).build())
                .vexpand(true)
                .hexpand(true)
                .build()
                .upcast()
        });
        // none is built yet, so each says so
        let page = content
            .downcast_ref::<gtk::ScrolledWindow>()
            .and_then(gtk::ScrolledWindow::child)
            .and_then(|viewport| viewport.first_child())
            .and_downcast::<adw::StatusPage>();
        if let Some(page) = page {
            page.set_icon_name(Some(&icon(panel)));
            page.set_description(Some(unavailable.as_str()));
        }
        content.clone()
    }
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

/// A column as built, for what stands beside it.
struct Built {
    id: ColumnId,
    widget: gtk::Overlay,
    /// Whether it shows its panels, and so can be resized.
    open: bool,
}

/// What a drag shows under the pointer.
enum Look {
    /// Nothing: a column, whose landing strips show where it goes.
    Bare,
    /// A small card with the icons and the name of what moves.
    Chip { icons: Vec<String>, name: String },
}

/// What a rebuild needs at hand.
struct Build<'a> {
    dock: &'a Dock,
    words: &'a DockWords,
    limits: DockLimits,
    sizes: Sizes,
}

impl Build<'_> {
    /// The pieces of one side of the dock, in screen order: one island
    /// holding its columns, a line between each two, and the gap between
    /// the island and the documents. A column is resized at its documents
    /// side: the line there, or that gap for the innermost.
    fn side(&self, columns: &[ColumnEntry], flank: Flank) -> Vec<gtk::Widget> {
        if columns.is_empty() {
            return Vec::new();
        }
        let island = gtk::Box::builder()
            .orientation(across(flank.runs()))
            .css_classes(["card", class::FLOATING])
            .overflow(gtk::Overflow::Hidden)
            .build();
        let built: Vec<Built> = columns
            .iter()
            .map(|entry| self.column(entry, flank))
            .collect();
        let after = flank.after_documents();
        let last = built.len() - 1;
        for (index, column) in built.iter().enumerate() {
            if after && index > 0 {
                island.append(&self.edge(column, flank, true));
            }
            island.append(&column.widget);
            if !after && index < last {
                island.append(&self.edge(column, flank, true));
            }
        }
        let inner = self.edge(&built[if after { 0 } else { last }], flank, false);
        if after {
            vec![inner, island.upcast()]
        } else {
            vec![island.upcast(), inner]
        }
    }

    /// A column, with strips along its sides for columns dropped beside it.
    fn column(&self, entry: &ColumnEntry, flank: Flank) -> Built {
        let (content, layout) = match &entry.holds {
            Holds::Tools { lanes } => (self.tools(entry.id, *lanes, flank), None),
            Holds::Panels {
                fold: Fold::Open,
                groups,
                ..
            } => {
                let (content, layout) = self.open(entry.id, groups, flank);
                (content, Some(layout))
            }
            Holds::Panels {
                fold: Fold::Icons,
                groups,
                ..
            } => (self.icons(entry.id, groups, flank), None),
        };
        let column = gtk::Overlay::builder()
            .child(&content)
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        column.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
        let Flanks { before, after } = entry.flanks;
        for (border, place) in sides(flank.runs()).into_iter().zip([before, after]) {
            column.add_overlay(&self.strip(border, place, Takes::Anything));
        }
        let open = layout.is_some();
        if let Some(layout) = layout {
            let view = ColumnView {
                widget: column.clone().upcast(),
                layout,
                runs: flank.runs(),
            };
            self.dock.columns.borrow_mut().insert(entry.id, view);
        }
        Built {
            id: entry.id,
            widget: column,
            open,
        }
    }

    /// What stands at a column's documents side: a line `inside` the
    /// island, or the gap outside it; resizing the column when it is open.
    fn edge(&self, column: &Built, flank: Flank, inside: bool) -> gtk::Widget {
        let runs = flank.runs();
        let edge = gtk::Box::builder().orientation(runs).build();
        match runs {
            gtk::Orientation::Vertical => edge.set_width_request(self.sizes.gap),
            _ => edge.set_height_request(self.sizes.gap),
        }
        if inside {
            edge.append(&line(runs));
        }
        if column.open {
            self.resizes_column(&edge, column, flank);
        } else {
            // the canvas's pointer passes a plain gap
            edge.set_can_target(false);
        }
        edge.upcast()
    }

    /// The tools under a bar whose button stands them in one lane or two.
    fn tools(&self, id: ColumnId, lanes: Lanes, flank: Flank) -> gtk::Widget {
        let (tooltip, next, wide) = match lanes {
            Lanes::One => (&self.words.two_lanes, Lanes::Two, false),
            Lanes::Two => (&self.words.one_lane, Lanes::One, true),
        };
        let button = icon_button(flank.chevrons(lanes == Lanes::One), tooltip);
        button.connect_clicked(move |_| bridge::send(Command::DockLanes { lanes: next }));
        let tools = &self.dock.tools;
        tools.arrange(lanes, flank.runs());
        Self::stack(&self.bar(id, &button, flank, wide), tools.widget(), flank)
    }

    /// An open column: its bar, then its groups from its start, a line
    /// between each two; with the layout that shares out its length.
    fn open(
        &self,
        id: ColumnId,
        groups: &[GroupEntry],
        flank: Flank,
    ) -> (gtk::Widget, GroupsLayout) {
        let fold = icon_button(flank.chevrons(false), &self.words.fold);
        fold.connect_clicked(move |_| {
            bridge::send(Command::DockFold {
                column: id,
                fold: Fold::Icons,
            });
        });
        let runs = flank.runs();
        let layout = GroupsLayout::new(runs);
        let body = gtk::Box::builder().vexpand(true).hexpand(true).build();
        body.set_layout_manager(Some(layout.clone()));
        for (index, group) in groups.iter().enumerate() {
            let (widget, mut view) = self.group(id, index, group, runs);
            let place = place_of_group(index);
            body.append(&widget);
            if index + 1 < groups.len() {
                let handle = self.group_handle(group.id, &layout, &body, place);
                body.append(&handle);
                view.handle = Some(handle);
            }
            view.place = Some((layout.clone(), place));
            self.dock.groups.borrow_mut().insert(group.id, view);
        }
        let column = Self::stack(&self.bar(id, &fold, flank, true), &body, flank);
        (column, layout)
    }

    /// A column folded to icons: its bar, then each group's icons, each
    /// opening its panel toward the documents.
    fn icons(&self, id: ColumnId, groups: &[GroupEntry], flank: Flank) -> gtk::Widget {
        let unfold = icon_button(flank.chevrons(true), &self.words.unfold);
        unfold.connect_clicked(move |_| {
            bridge::send(Command::DockFold {
                column: id,
                fold: Fold::Open,
            });
        });
        let runs = flank.runs();
        let icons = gtk::Box::builder()
            .orientation(runs)
            .css_classes(["toolbar"])
            .build();
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                icons.append(&gtk::Separator::new(across(runs)));
            }
            icons.append(&self.icon_group(id, index, group, flank));
        }
        Self::stack(&self.bar(id, &unfold, flank, false), &icons, flank)
    }

    /// One group's icons, a place to drop panels into it, and strips at its
    /// ends for new groups.
    fn icon_group(
        &self,
        column: ColumnId,
        index: usize,
        group: &GroupEntry,
        flank: Flank,
    ) -> gtk::Widget {
        let icons = gtk::Box::builder().orientation(flank.runs()).build();
        for panel in &group.panels {
            let heading = gtk::Label::builder()
                .label(panel.name.as_str())
                .css_classes(["heading"])
                .xalign(0.0)
                .build();
            let body = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .width_request(self.sizes.column)
                .height_request(self.sizes.group)
                .build();
            body.append(&heading);
            body.append(&self.dock.content(panel, &self.words.unavailable));
            let popover = gtk::Popover::builder()
                .child(&body)
                .position(flank.toward_documents())
                .build();
            let button = gtk::MenuButton::builder()
                .child(&gtk::Image::from_icon_name(&icon(panel)))
                .tooltip_text(panel.name.as_str())
                .popover(&popover)
                .css_classes(["flat"])
                .build();
            button.update_property(&[gtk::accessible::Property::Label(panel.name.as_str())]);
            let item = DockItem::Panel { panel: panel.panel };
            let (look, name) = (icon(panel), panel.name.as_str().to_owned());
            self.carry(&button, move |_, _| {
                let look = Look::Chip {
                    icons: vec![look.clone()],
                    name: name.clone(),
                };
                Some((item, look))
            });
            icons.append(&button);
        }
        let (group, count) = (group.id, group.panels.len());
        land(&icons, &self.dock.drag, Takes::Panels, move |_, _| {
            Some(DockPlace::Tab {
                group,
                index: count,
            })
        });
        self.around(column, index, &icons, flank.runs())
    }

    /// One group: its tabs and menu over the panel in front.
    fn group(
        &self,
        column: ColumnId,
        index: usize,
        entry: &GroupEntry,
        runs: gtk::Orientation,
    ) -> (gtk::Widget, GroupView) {
        let (tabs, pages, labels) = self.tabs(entry);
        let front = Rc::new(Cell::new(entry.front));
        let collapsed = Rc::new(Cell::new(entry.collapsed));
        let menu = gio::Menu::new();
        let header = gtk::Box::builder().css_classes(["toolbar"]).build();
        header.append(&tabs);
        header.append(&self.group_menu(entry.id, &menu, &front, &collapsed));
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
        header.add_controller(twice);
        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        body.append(&header);
        body.append(&pages);

        // one drag source for the whole header, so one move starts one
        // drag: a tab carries its panel, anywhere else the whole group
        let (from, under) = (header.clone().upcast::<gtk::Widget>(), labels.clone());
        let looks: Vec<(Panel, String, String)> = entry
            .panels
            .iter()
            .map(|panel| (panel.panel, icon(panel), panel.name.as_str().to_owned()))
            .collect();
        let shown = Rc::clone(&front);
        self.carry(&header, move |x, y| {
            let look = |wanted: Panel| looks.iter().find(|(panel, _, _)| *panel == wanted);
            if let Some(panel) = tab_at(&from, &under, x, y) {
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
        let over = tabs.clone();
        land(&tabs, &self.dock.drag, Takes::Panels, move |x, _| {
            Some(DockPlace::Tab {
                group,
                index: tab_index(&over, &labels, x),
            })
        });
        let count = entry.panels.len();
        land(&body, &self.dock.drag, Takes::Panels, move |_, _| {
            Some(DockPlace::Tab {
                group,
                index: count,
            })
        });
        let widget = self.around(column, index, &body, runs);
        let order: Vec<Panel> = entry.panels.iter().map(|panel| panel.panel).collect();
        let shown = Rc::clone(&front);
        // connected once the front is set, so building sends nothing
        tabs.connect_active_notify(move |tabs| {
            let chosen = usize::try_from(tabs.active())
                .ok()
                .and_then(|index| order.get(index).copied());
            if let Some(panel) = chosen.filter(|panel| *panel != shown.get()) {
                bridge::send(Command::DockSelect { panel });
            }
        });
        let view = GroupView {
            tabs,
            pages,
            front,
            collapsed,
            menu,
            place: None,
            handle: None,
        };
        (widget, view)
    }

    /// A group's tabs, one per panel, and its pages, the front one shown.
    fn tabs(&self, entry: &GroupEntry) -> (adw::ToggleGroup, gtk::Stack, Vec<(Panel, gtk::Label)>) {
        let tabs = adw::ToggleGroup::builder()
            .css_classes(["flat", class::TABS])
            .can_shrink(true)
            .homogeneous(false)
            .halign(gtk::Align::Start)
            .hexpand(true)
            .build();
        let pages = gtk::Stack::builder().vexpand(true).build();
        let mut labels = Vec::new();
        for (page, panel) in entry.panels.iter().enumerate() {
            let label = gtk::Label::builder()
                .label(panel.name.as_str())
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            let toggle = adw::Toggle::new();
            toggle.set_child(Some(&label));
            toggle.set_tooltip(panel.name.as_str());
            tabs.add(toggle);
            pages.add_named(
                &self.dock.content(panel, &self.words.unavailable),
                Some(&page.to_string()),
            );
            labels.push((panel.panel, label));
        }
        if let Some(index) = entry
            .panels
            .iter()
            .position(|panel| panel.panel == entry.front)
        {
            tabs.set_active(u32::try_from(index).unwrap_or_default());
            pages.set_visible_child_name(&index.to_string());
        }
        (tabs, pages, labels)
    }

    /// The group's menu: close the panel in front or the whole group;
    /// collapse or expand it.
    fn group_menu(
        &self,
        group: GroupId,
        menu: &gio::Menu,
        front: &Rc<Cell<Panel>>,
        collapsed: &Rc<Cell<bool>>,
    ) -> gtk::MenuButton {
        let actions = gio::SimpleActionGroup::new();
        let close = gio::SimpleAction::new("close", None);
        let shown = Rc::clone(front);
        close.connect_activate(move |_, _| {
            bridge::send(Command::DockClose { panel: shown.get() });
        });
        actions.add_action(&close);
        let close_group = gio::SimpleAction::new("close-group", None);
        close_group.connect_activate(move |_, _| bridge::send(Command::DockCloseGroup { group }));
        actions.add_action(&close_group);
        let collapse = gio::SimpleAction::new("collapse", None);
        let state = Rc::clone(collapsed);
        collapse.connect_activate(move |_, _| {
            bridge::send(Command::DockCollapse {
                group,
                collapsed: !state.get(),
            });
        });
        actions.add_action(&collapse);
        fill_menu(menu, self.words, collapsed.get());
        let button = gtk::MenuButton::builder()
            .icon_name(icon::named("ellipsis-vertical"))
            .menu_model(menu)
            .tooltip_text(self.words.menu.as_str())
            .css_classes(["flat"])
            .build();
        button.update_property(&[gtk::accessible::Property::Label(self.words.menu.as_str())]);
        button.insert_action_group("group", Some(&actions));
        button
    }

    /// `content` with strips at its two ends along its column, for groups
    /// dropped before or after it.
    fn around(
        &self,
        column: ColumnId,
        index: usize,
        content: &impl IsA<gtk::Widget>,
        runs: gtk::Orientation,
    ) -> gtk::Widget {
        let around = gtk::Overlay::builder().child(content).build();
        for (border, at) in ends(runs).into_iter().zip([index, index + 1]) {
            let place = DockPlace::Group { column, index: at };
            around.add_overlay(&self.strip(border, place, Takes::Panels));
        }
        around.upcast()
    }

    /// The slim bar at a column's start, `button` at the window's edge;
    /// a `wide` column has room for the grip beside it. Dragging the bar
    /// moves the column.
    fn bar(&self, id: ColumnId, button: &gtk::Button, flank: Flank, wide: bool) -> gtk::Widget {
        let way = across(flank.runs());
        let bar = gtk::Box::builder()
            .orientation(way)
            .css_classes([class::SLIM])
            .build();
        if wide {
            let grip = match way {
                gtk::Orientation::Horizontal => "grip-horizontal",
                _ => "grip-vertical",
            };
            let grip = gtk::Image::builder()
                .icon_name(icon::named(grip))
                .css_classes(["dimmed"])
                .hexpand(way == gtk::Orientation::Horizontal)
                .vexpand(way == gtk::Orientation::Vertical)
                .build();
            // the button where it stood in a narrow column: at the edge
            if flank.after_documents() {
                bar.append(&grip);
                bar.append(button);
            } else {
                bar.append(button);
                bar.append(&grip);
            }
        } else {
            // centered along the bar only, so the bar keeps its slim size
            button.set_halign(gtk::Align::Center);
            button.set_valign(gtk::Align::Center);
            button.set_hexpand(way == gtk::Orientation::Horizontal);
            button.set_vexpand(way == gtk::Orientation::Vertical);
            bar.append(button);
        }
        // the strips show where a column lands; nothing follows the pointer
        self.carry(&bar, move |_, _| {
            Some((DockItem::Column { column: id }, Look::Bare))
        });
        bar.upcast()
    }

    /// `bar` at the start of `body`, along the way the column runs.
    fn stack(
        bar: &impl IsA<gtk::Widget>,
        body: &impl IsA<gtk::Widget>,
        flank: Flank,
    ) -> gtk::Widget {
        let stack = gtk::Box::builder().orientation(flank.runs()).build();
        stack.append(bar);
        stack.append(body);
        stack.upcast()
    }

    /// A strip along `border` that takes a dragged item to `place`.
    fn strip(&self, border: Border, place: DockPlace, takes: Takes) -> gtk::Widget {
        let strip = strip(border);
        strip.set_size_request(self.sizes.zone, self.sizes.zone);
        land(&strip, &self.dock.drag, takes, move |_, _| Some(place));
        self.dock
            .drag
            .zones
            .borrow_mut()
            .push((strip.clone().upcast(), takes));
        strip.upcast()
    }

    /// Lets `handle` be dragged, carrying what `picked` finds under the
    /// press, which says how it looks while it moves.
    fn carry(
        &self,
        handle: &impl IsA<gtk::Widget>,
        picked: impl Fn(f64, f64) -> Option<(DockItem, Look)> + 'static,
    ) {
        let source = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        let drag = Rc::clone(&self.dock.drag);
        let looks = Rc::new(RefCell::new(None));
        let showing = Rc::clone(&looks);
        source.connect_prepare(move |source, x, y| {
            let (item, look) = picked(x, y)?;
            match look {
                Look::Bare => source.set_icon(Some(&gdk::Paintable::new_empty(0, 0)), 0, 0),
                Look::Chip { .. } => source.set_icon(None::<&gdk::Paintable>, 0, 0),
            }
            showing.replace(Some(look));
            drag.begin(item);
            Some(gdk::ContentProvider::for_value(
                &glib::BoxedAnyObject::new(item).to_value(),
            ))
        });
        let gap = self.sizes.gap;
        source.connect_drag_begin(move |_, drag| {
            if let Some(Look::Chip { icons, name }) = looks.take() {
                gtk::DragIcon::for_drag(drag).set_child(Some(&chip(&icons, &name, gap)));
            }
        });
        let drag = Rc::clone(&self.dock.drag);
        source.connect_drag_end(move |_, _, _| drag.end());
        handle.add_controller(source);
    }

    /// Lets dragging `handle` resize `column` across, at its documents
    /// side.
    fn resizes_column(&self, handle: &gtk::Box, column: &Built, flank: Flank) {
        let runs = flank.runs();
        handle.set_cursor_from_name(Some(match runs {
            gtk::Orientation::Vertical => "col-resize",
            _ => "row-resize",
        }));
        let resize = gtk::GestureDrag::new();
        let start = Rc::new(Cell::new((0, 0)));
        let (measured, from) = (column.widget.clone(), Rc::clone(&start));
        resize.connect_drag_begin(move |_, _, _| {
            // as far as the window can give before the documents' least
            let room = measured.root().map_or(0, |root| {
                let way = across(runs);
                let (least, ..) = root.measure(way, -1);
                (thickness(&root, runs) - least).max(0)
            });
            let size = thickness(&measured, runs);
            from.set((size, size + room));
        });
        let [least, most] = self.limits.columns.map(pixels);
        let sign = if flank.after_documents() { -1.0 } else { 1.0 };
        let sized = move |dx: f64, dy: f64| {
            let moved = match runs {
                gtk::Orientation::Vertical => dx,
                _ => dy,
            };
            let (size, room) = start.get();
            whole(f64::from(size) + sign * moved).clamp(least, most.min(room).max(least))
        };
        let (resized, size) = (column.widget.clone(), sized.clone());
        resize.connect_drag_update(move |_, dx, dy| match runs {
            gtk::Orientation::Vertical => resized.set_width_request(size(dx, dy)),
            _ => resized.set_height_request(size(dx, dy)),
        });
        let id = column.id;
        resize.connect_drag_end(move |_, dx, dy| {
            let size = u32::try_from(sized(dx, dy)).unwrap_or_default();
            bridge::send(Command::DockResizeColumn { column: id, size });
        });
        handle.add_controller(resize);
    }

    /// The line after the group at `place` in `column` that resizes it
    /// against the groups after it.
    fn group_handle(
        &self,
        id: GroupId,
        layout: &GroupsLayout,
        column: &gtk::Box,
        place: usize,
    ) -> gtk::Widget {
        let runs = layout.along();
        // a line between the groups, a little thicker to grab
        let handle = gtk::Box::builder().orientation(across(runs)).build();
        match runs {
            gtk::Orientation::Vertical => handle.set_height_request(self.sizes.gap),
            _ => handle.set_width_request(self.sizes.gap),
        }
        handle.append(&line(across(runs)));
        handle.set_cursor_from_name(Some(match runs {
            gtk::Orientation::Vertical => "row-resize",
            _ => "col-resize",
        }));
        let resize = gtk::GestureDrag::new();
        let start = Rc::new(Cell::new((0, 0)));
        let (holder, measured, from) = (column.clone(), layout.clone(), Rc::clone(&start));
        resize.connect_drag_begin(move |_, _, _| {
            // as far as the space after it can give, the others untouched
            let group = holder.first_child().and_then(|first| {
                std::iter::successors(Some(first), gtk::Widget::next_sibling).nth(place)
            });
            let size = group.map_or(0, |group| length(&group, runs));
            from.set((size, size + measured.room_for(holder.upcast_ref(), place)));
        });
        let [least, most] = self.limits.groups.map(pixels);
        let sized = move |dx: f64, dy: f64| {
            let moved = match runs {
                gtk::Orientation::Vertical => dy,
                _ => dx,
            };
            let (size, room) = start.get();
            whole(f64::from(size) + moved).clamp(least, most.min(room).max(least))
        };
        let (resized, size) = (layout.clone(), sized.clone());
        resize.connect_drag_update(move |_, dx, dy| resized.set_size(place, Some(size(dx, dy))));
        resize.connect_drag_end(move |_, dx, dy| {
            let size = u32::try_from(sized(dx, dy)).unwrap_or_default();
            bridge::send(Command::DockResizeGroup { group: id, size });
        });
        handle.add_controller(resize);
        handle.upcast()
    }
}

impl GroupView {
    /// Brings the group to `entry`'s front, collapse and size.
    fn update(&self, entry: &GroupEntry, words: &DockWords, sizes: Sizes) {
        self.front.set(entry.front);
        self.collapsed.set(entry.collapsed);
        if let Some(index) = entry
            .panels
            .iter()
            .position(|panel| panel.panel == entry.front)
        {
            self.tabs
                .set_active(u32::try_from(index).unwrap_or_default());
            self.pages.set_visible_child_name(&index.to_string());
        }
        self.pages.set_visible(!entry.collapsed);
        // the group that fills, or one collapsed to its tabs, takes no
        // size of its own
        let own = !entry.fills && !entry.collapsed;
        if let Some((layout, place)) = &self.place {
            let size = entry.size.map_or(sizes.group, pixels);
            layout.set_size(*place, own.then_some(size));
        }
        if let Some(handle) = &self.handle {
            handle.set_can_target(own);
        }
        fill_menu(&self.menu, words, entry.collapsed);
    }
}

/// A group's place among its open column's children: each group but the
/// last has a handle after it.
fn place_of_group(index: usize) -> usize {
    index * 2
}

/// The group menu's items for a group that is `collapsed` or not.
fn fill_menu(menu: &gio::Menu, words: &DockWords, collapsed: bool) {
    menu.remove_all();
    let closing = gio::Menu::new();
    closing.append(Some(words.close.as_str()), Some("group.close"));
    closing.append(Some(words.close_group.as_str()), Some("group.close-group"));
    menu.append_section(None, &closing);
    let folding = gio::Menu::new();
    let fold = if collapsed {
        &words.expand
    } else {
        &words.collapse
    };
    folding.append(Some(fold.as_str()), Some("group.collapse"));
    menu.append_section(None, &folding);
}

/// The panel whose tab is at `x`, `y` in `within`.
fn tab_at(within: &gtk::Widget, labels: &[(Panel, gtk::Label)], x: f64, y: f64) -> Option<Panel> {
    let point = gtk::graphene::Point::new(narrow(x), narrow(y));
    labels.iter().find_map(|(panel, label)| {
        // the label's parent is the toggle around it
        let bounds = label.parent()?.compute_bounds(within)?;
        bounds.contains_point(&point).then_some(*panel)
    })
}

/// Where among `labels`' tabs a tab dropped at `x` goes: before the first
/// whose middle is past it.
fn tab_index(tabs: &adw::ToggleGroup, labels: &[(Panel, gtk::Label)], x: f64) -> usize {
    labels
        .iter()
        .filter_map(|(_, label)| label.parent()?.compute_bounds(tabs))
        .take_while(|bounds| f64::from(bounds.x() + bounds.width() / 2.0) < x)
        .count()
}

/// The card a dragged panel or group shows: its icons and a name, opaque
/// so it reads over anything.
fn chip(icons: &[String], name: &str, gap: i32) -> gtk::Box {
    let chip = gtk::Box::builder()
        .css_classes(["card", class::FLOATING, "toolbar"])
        .spacing(gap)
        .build();
    for icon in icons {
        chip.append(&gtk::Image::from_icon_name(icon));
    }
    chip.append(&gtk::Label::new(Some(name)));
    chip
}

/// A subtle line running `runs`, the length of what holds it and centered
/// across it.
fn line(runs: gtk::Orientation) -> gtk::Separator {
    let line = gtk::Separator::new(runs);
    if runs == gtk::Orientation::Vertical {
        line.set_halign(gtk::Align::Center);
        line.set_vexpand(true);
    } else {
        line.set_valign(gtk::Align::Center);
        line.set_hexpand(true);
    }
    line
}

/// A strip along `border`, showing a line there while something dragged
/// over it would land; a target only while a drag is on.
fn strip(border: Border) -> gtk::Box {
    let line = gtk::Box::builder().css_classes([class::DROP_LINE]).build();
    let strip = gtk::Box::builder()
        .css_classes([class::DROP_ZONE])
        .can_target(false)
        .build();
    let (start, end) = (gtk::Align::Start, gtk::Align::End);
    match border {
        Border::Top | Border::Bottom => {
            let at = if matches!(border, Border::Top) {
                start
            } else {
                end
            };
            strip.set_valign(at);
            line.set_valign(at);
            line.set_hexpand(true);
        }
        Border::Left | Border::Right => {
            let at = if matches!(border, Border::Left) {
                start
            } else {
                end
            };
            strip.set_halign(at);
            strip.set_orientation(gtk::Orientation::Vertical);
            line.set_halign(at);
            line.set_vexpand(true);
        }
    }
    strip.append(&line);
    strip
}

/// Lets a dragged dock item land on `area` while `takes` allows it, at the
/// place `place` finds for the pointer.
fn land(
    area: &impl IsA<gtk::Widget>,
    drag: &Rc<Drag>,
    takes: Takes,
    place: impl Fn(f64, f64) -> Option<DockPlace> + 'static,
) {
    let target = gtk::DropTarget::new(glib::BoxedAnyObject::static_type(), gdk::DragAction::MOVE);
    let dragging = Rc::clone(drag);
    target.connect_accept(move |_, _| dragging.takes(takes));
    target.connect_drop(move |_, value, x, y| {
        let Ok(carried) = value.get::<glib::BoxedAnyObject>() else {
            return false;
        };
        let Ok(item) = carried.try_borrow::<DockItem>().map(|item| *item) else {
            return false;
        };
        let Some(to) = place(x, y) else {
            return false;
        };
        bridge::send(Command::DockMove { item, to });
        true
    });
    area.add_controller(target);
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
    }
}

/// What a rebuild depends on: the layout without fronts, collapses and
/// sizes, which change in place.
fn shape(layout: &LayoutState) -> LayoutState {
    let mut shape = layout.clone();
    for column in shape
        .left
        .iter_mut()
        .chain(&mut shape.right)
        .chain(&mut shape.top)
        .chain(&mut shape.bottom)
    {
        if let Holds::Panels { size, groups, .. } = &mut column.holds {
            *size = None;
            for group in groups {
                group.front = Panel::Color;
                group.collapsed = false;
                group.size = None;
                group.fills = false;
            }
        }
    }
    shape
}

/// A flat icon button named for accessibility by its tooltip.
fn icon_button(name: &str, tooltip: &Text) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon::named(name))
        .tooltip_text(tooltip.as_str())
        .css_classes(["flat"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(tooltip.as_str())]);
    button
}

/// The panel's icon from the app's bundled set.
fn icon(panel: &PanelEntry) -> String {
    icon::named(&panel.icon)
}

/// How thick `widget` is across a column running `runs`.
fn thickness(widget: &impl IsA<gtk::Widget>, runs: gtk::Orientation) -> i32 {
    match runs {
        gtk::Orientation::Vertical => widget.width(),
        _ => widget.height(),
    }
}

/// How long `widget` is along a column running `runs`.
fn length(widget: &impl IsA<gtk::Widget>, runs: gtk::Orientation) -> i32 {
    thickness(widget, across(runs))
}

/// Pixels for a size the core gives in device-independent pixels.
fn pixels(size: u32) -> i32 {
    i32::try_from(size).unwrap_or(i32::MAX)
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
