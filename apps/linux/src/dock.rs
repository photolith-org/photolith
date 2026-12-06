// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dock: the core's columns of panels, built from libadwaita's widgets.
//! Columns stand at the left and right of the documents and lie across
//! above and below them. Each is one panel along its side: the bar that
//! folds and drags it, then the tools, its groups of panels, or when folded
//! their icons, parted by separators. Every button is one size, so a folded
//! column is as wide as a row is high. A strip too long for its column
//! scrolls without a scroll bar, which would cover its buttons;
//! libadwaita's undershoot shades the end. Every change goes to the core as
//! a command, and the core sends the result.

mod drag;
mod resize;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::graphene;
use photolith::{
    Bounds, ColumnBounds, ColumnEntry, ColumnId, ColumnShape, Command, DockItem, DockLimits,
    DockWords, DropSizes, Fold, GroupEntry, GroupId, GroupShape, Holds, Lanes, LayoutState, Panel,
    PanelEntry, StageShape, TabGap, TabRow, Text, Toggle,
};

use self::drag::Drag;
pub(crate) use self::drag::Mark;
use self::resize::{Handle, Steps};
use crate::bridge;
use crate::canvas::narrow;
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
    /// How deep the bands reach where a dragged part lands beside a column
    /// or between groups.
    pub(crate) zone: i32,
    /// How thick the line is that shows where a dragged part lands.
    pub(crate) line: i32,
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
}

/// The other way.
fn across(orientation: gtk::Orientation) -> gtk::Orientation {
    match orientation {
        gtk::Orientation::Vertical => gtk::Orientation::Horizontal,
        _ => gtk::Orientation::Vertical,
    }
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
    /// Each column as last built, for the stage's drop targets to measure.
    placed: Rc<RefCell<Vec<(ColumnId, gtk::Widget)>>>,
}

impl Dock {
    /// A dock standing its columns on `stage`, holding `tools` in its
    /// tools column.
    pub(crate) fn new(stage: Rc<Stage>, tools: Rc<ToolStrip>, mark: Mark) -> Self {
        let dock = Self {
            stage,
            tools,
            contents: RefCell::default(),
            built: RefCell::default(),
            groups: RefCell::default(),
            columns: RefCell::default(),
            icons: RefCell::default(),
            bars: RefCell::default(),
            drag: Rc::new(Drag::new(mark)),
            placed: Rc::default(),
        };
        for area in dock.stage.under_pointer() {
            dock.on_stage(&area);
        }
        dock
    }

    /// Lets a part land on `area`, which lies on the stage outside the
    /// columns, where the stage's rule says: against the documents, their
    /// tabs too, or beside a column from the gap next to it. Measured in
    /// the stage's pixels, so every such area answers alike.
    fn on_stage(&self, area: &impl IsA<gtk::Widget>) {
        area.add_css_class(class::DROP_AREA);
        let (stage, placed) = (Rc::clone(&self.stage), Rc::clone(&self.placed));
        self.drag.target(
            area,
            self.stage.widget(),
            move |layout, _, sizes, pointer| {
                let space = stage.widget();
                let columns = placed
                    .borrow()
                    .iter()
                    .filter_map(|(column, widget)| {
                        Some(ColumnBounds {
                            column: *column,
                            bounds: measured(widget.compute_bounds(space)?),
                        })
                    })
                    .collect();
                let shape = StageShape {
                    documents: measured(stage.documents()),
                    columns,
                };
                layout.landing_on_stage(&shape, sizes, pointer)
            },
        );
    }

    /// Calls `settled` once a drag has ended and GTK is done with it; the
    /// dock waits for that to show what changed meanwhile.
    pub(crate) fn connect_settled(&self, settled: impl Fn() + 'static) {
        self.drag.connect_settled(settled);
    }

    /// Shows the dock as `layout` has it. Fronts, collapses, sizes and
    /// menus change in place; anything else rebuilds it and puts the focus
    /// back on the part it was on.
    pub(crate) fn show(&self, layout: &LayoutState, sizes: Sizes) {
        // what started a drag stays until the drag ends
        if self.drag.active() {
            return;
        }
        self.drag.set_layout(layout.clone());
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
        self.placed.borrow_mut().clear();
        let drops = DropSizes {
            zone: f64::from(sizes.zone),
            gap: f64::from(sizes.gap),
            line: f64::from(sizes.line),
        };
        self.drag.set_sizes(drops, sizes.gap, sizes.line);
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

/// A column's panel as built: its bar, which drags it, and what its drop
/// target measures.
struct Built {
    panel: gtk::Box,
    bar: gtk::Box,
    /// The layout that shares out an open column's length.
    layout: Option<GroupsLayout>,
    landings: Vec<Landing>,
}

/// One group of a column, as its drop target measures it.
struct Landing {
    group: GroupId,
    widget: gtk::Widget,
    /// The row of its tabs; none for a folded group's icons.
    head: Option<gtk::Widget>,
    tabs: Option<Rc<Tabs>>,
}

impl Build<'_> {
    /// One side of the dock: its columns in screen order.
    fn side(&self, columns: &[ColumnEntry], flank: Flank) -> Vec<Column> {
        columns
            .iter()
            .map(|entry| self.column(entry, flank))
            .collect()
    }

    /// A column: its panel, dragged by its bar, a drop target over all of
    /// it, and for an open one the handle that resizes it.
    fn column(&self, entry: &ColumnEntry, flank: Flank) -> Column {
        let built = match &entry.holds {
            Holds::Tools { lanes } => self.tools(entry, *lanes, flank),
            Holds::Panels { fold, groups, .. } => match fold {
                Fold::Open => self.open(entry, groups, flank),
                Fold::Icons => self.icons(entry, groups, flank),
            },
        };
        let column = gtk::Overlay::builder()
            .child(&built.panel)
            .accessible_role(gtk::AccessibleRole::Group)
            .css_classes([class::DROP_AREA])
            .build();
        column.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
        let item = DockItem::Column { column: entry.id };
        self.dock.drag.carry(&built.bar, move |_, _| Some(item));
        self.landing(&column, entry.id, built.landings);
        let widget: gtk::Widget = column.clone().upcast();
        self.dock.placed.borrow_mut().push((entry.id, widget));
        let handle = built.layout.map(|layout| {
            let handle = resize::column(&column, entry, flank, self.limits, self.words);
            // it lies in the gap beside the column, which takes a drop there
            self.dock.on_stage(&handle);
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

    /// The drop target over `column`, which measures it for the layout to
    /// say where a part lands: beside it, between its groups, among a
    /// group's tabs or into a group.
    fn landing(&self, column: &gtk::Overlay, id: ColumnId, landings: Vec<Landing>) {
        let target = ColumnTarget {
            id,
            area: column.clone().upcast(),
            landings,
        };
        self.dock
            .drag
            .target(column, column, move |layout, item, sizes, pointer| {
                layout.landing_in_column(item, &target.shape()?, sizes, pointer)
            });
    }

    /// The tools under a bar whose button stands them in one lane or two,
    /// then their foot, which stays whole while the slots scroll.
    fn tools(&self, column: &ColumnEntry, lanes: Lanes, flank: Flank) -> Built {
        let button = toggle(&column.toggle);
        let (tools, runs) = (&self.dock.tools, flank.runs());
        tools.arrange(lanes, runs);
        let bar = self.bar(column.id, &button, flank, lanes == Lanes::Two);
        let slots = scroller(tools.slots(), runs).upcast();
        let panel = panel(
            &[bar.clone().upcast(), slots, tools.foot().clone().upcast()],
            runs,
        );
        Built {
            panel,
            bar,
            layout: None,
            landings: Vec::new(),
        }
    }

    /// An open column: its bar, then its groups from its start, separators
    /// between them; with the layout that shares out its length.
    fn open(&self, column: &ColumnEntry, groups: &[GroupEntry], flank: Flank) -> Built {
        let fold = toggle(&column.toggle);
        let runs = flank.runs();
        let layout = GroupsLayout::new(runs);
        let body = gtk::Box::builder()
            .layout_manager(&layout)
            .vexpand(true)
            .hexpand(true)
            .build();
        let mut handles = Vec::new();
        let mut landings = Vec::new();
        for (index, entry) in groups.iter().enumerate() {
            let place = place_of_group(index);
            let (group, mut view, landing) = self.group(entry, (layout.clone(), place));
            body.append(&group);
            landings.push(landing);
            if index + 1 < groups.len() {
                let line = gtk::Separator::new(across(runs));
                body.append(&line);
                view.handle = Some(line.clone());
                let steps = Steps::new(&line, &self.words.group_size, &entry.resize);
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
        let bar = self.bar(column.id, &fold, flank, true);
        Built {
            panel: panel(&[bar.clone().upcast(), body.upcast()], runs),
            bar,
            layout: Some(layout),
            landings,
        }
    }

    /// A column folded to icons: its bar, then each group's icons, a
    /// separator between groups, each opening its panel toward the
    /// documents.
    fn icons(&self, column: &ColumnEntry, groups: &[GroupEntry], flank: Flank) -> Built {
        let unfold = toggle(&column.toggle);
        let runs = flank.runs();
        let icons = gtk::Box::new(runs, 0);
        icons.set_direction(gtk::TextDirection::Ltr);
        let mut landings = Vec::new();
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                icons.append(&gtk::Separator::new(across(runs)));
            }
            let (widget, landing) = self.icon_group(group, flank);
            icons.append(&widget);
            landings.push(landing);
        }
        let bar = self.bar(column.id, &unfold, flank, false);
        Built {
            panel: panel(
                &[bar.clone().upcast(), scroller(&icons, runs).upcast()],
                runs,
            ),
            bar,
            layout: None,
            landings,
        }
    }

    /// One group's icons, each opening its panel.
    fn icon_group(&self, group: &GroupEntry, flank: Flank) -> (gtk::Widget, Landing) {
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
            self.dock.drag.carry(&button, move |_, _| Some(item));
            icons.append(&button);
            let view = IconView { button, menu };
            self.dock.icons.borrow_mut().insert(panel.panel, view);
        }
        let landing = Landing {
            group: group.id,
            widget: icons.clone().upcast(),
            head: None,
            tabs: None,
        };
        (icons.upcast(), landing)
    }

    /// One group, at `place` in its column: its tabs and menu over the
    /// panel in front.
    fn group(
        &self,
        entry: &GroupEntry,
        place: (GroupsLayout, usize),
    ) -> (gtk::Box, GroupView, Landing) {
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
        self.dock.drag.carry(&head, move |x, y| {
            Some(match under.panel_at(&from, x, y) {
                Some(panel) => DockItem::Panel { panel },
                None => DockItem::Group { group },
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
        let landing = Landing {
            group,
            widget: widget.clone().upcast(),
            head: Some(head.upcast()),
            tabs: Some(Rc::clone(&tabs)),
        };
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
        (widget, view, landing)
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

    /// The bar at a column's head, `button` at the window's edge; a `wide`
    /// column has room for the grip at its other end.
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
}

/// A column as a drop target, which it measures at each move of the
/// pointer.
struct ColumnTarget {
    id: ColumnId,
    area: gtk::Widget,
    landings: Vec<Landing>,
}

impl ColumnTarget {
    /// The column and its groups as they stand now, in the column's pixels.
    fn shape(&self) -> Option<ColumnShape> {
        let bounds = |widget: &gtk::Widget| widget.compute_bounds(&self.area).map(measured);
        let groups = self
            .landings
            .iter()
            .map(|landing| {
                let tabs = match (&landing.head, &landing.tabs) {
                    (Some(head), Some(tabs)) => Some(TabRow {
                        bounds: bounds(head)?,
                        gaps: self.gaps(tabs)?,
                    }),
                    _ => None,
                };
                Some(GroupShape {
                    group: landing.group,
                    bounds: bounds(&landing.widget)?,
                    tabs,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(ColumnShape {
            column: self.id,
            width: f64::from(self.area.width()),
            height: f64::from(self.area.height()),
            groups,
        })
    }

    /// The gaps between `tabs`, moved into the column's pixels.
    fn gaps(&self, tabs: &Tabs) -> Option<Vec<TabGap>> {
        tabs.gaps()
            .into_iter()
            .map(|gap| {
                let at = graphene::Point::new(narrow(gap.x), 0.0);
                let at = tabs.widget().compute_point(&self.area, &at)?;
                Some(TabGap {
                    x: f64::from(at.x()),
                    ..gap
                })
            })
            .collect()
    }
}

/// A rectangle GSK measured, as the core takes it.
fn measured(bounds: graphene::Rect) -> Bounds {
    Bounds {
        x: f64::from(bounds.x()),
        y: f64::from(bounds.y()),
        width: f64::from(bounds.width()),
        height: f64::from(bounds.height()),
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
        .css_classes([class::PANEL])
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

/// The button at a column bar's outer end, as the core has it.
fn toggle(toggle: &Toggle) -> gtk::Button {
    let button = icon_button(&toggle.icon, &toggle.name);
    let command = toggle.command.clone();
    button.connect_clicked(move |_| bridge::send(command.clone()));
    button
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
