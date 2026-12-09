// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dock columns around the document stage (tools, open panel groups, and
//! icon-folded columns).

mod drag;
mod resize;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use gtk::{glib, graphene};
use photolith::{
    Bounds, ColumnBounds, ColumnEntry, ColumnId, ColumnShape, Command, Course, DockItem, DockSizes,
    DockWords, Fold, GroupEntry, GroupId, GroupShape, Holds, Lanes, LayoutState, Panel, PanelEntry,
    StageShape, TabGap, TabRow, Text, Toggle,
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
use crate::metrics::{GAP, PADDING};
use crate::stage::{Column, Docks, Stage};
use crate::style::class;
use crate::tabs::Tabs;
use crate::toolstrip::ToolStrip;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flank {
    Left,
    Right,
    Top,
    Bottom,
}

impl Flank {
    fn runs(self) -> gtk::Orientation {
        match self {
            Self::Left | Self::Right => gtk::Orientation::Vertical,
            Self::Top | Self::Bottom => gtk::Orientation::Horizontal,
        }
    }

    fn after_documents(self) -> bool {
        matches!(self, Self::Right | Self::Bottom)
    }

    fn toward_documents(self) -> gtk::PositionType {
        match self {
            Self::Left => gtk::PositionType::Right,
            Self::Right => gtk::PositionType::Left,
            Self::Top => gtk::PositionType::Bottom,
            Self::Bottom => gtk::PositionType::Top,
        }
    }
}

/// The direction of a column's own boxes, so its parts and groups follow its course.
fn direction(course: Course) -> gtk::TextDirection {
    match course {
        Course::Forward => gtk::TextDirection::Ltr,
        Course::Backward => gtk::TextDirection::Rtl,
    }
}

fn across(orientation: gtk::Orientation) -> gtk::Orientation {
    match orientation {
        gtk::Orientation::Vertical => gtk::Orientation::Horizontal,
        _ => gtk::Orientation::Vertical,
    }
}

struct GroupView {
    tabs: Rc<Tabs>,
    pages: gtk::Stack,
    front: Rc<Cell<Panel>>,
    collapsed: Rc<Cell<bool>>,
    widget: gtk::Box,
    button: gtk::MenuButton,
    menu: PartMenu,
    place: (GroupsLayout, usize),
    handle: Option<gtk::Separator>,
}

struct ColumnView {
    widget: gtk::Overlay,
    handle: gtk::Widget,
    layout: GroupsLayout,
    runs: gtk::Orientation,
}

struct IconView {
    button: gtk::MenuButton,
    menu: PartMenu,
}

struct BarView {
    button: gtk::Button,
    menu: PartMenu,
}

#[derive(Clone, Copy)]
enum Focus {
    Panel(Panel),
    Column(ColumnId),
}

pub(crate) struct Dock {
    stage: Rc<Stage>,
    tools: Rc<ToolStrip>,
    /// Retained across dock rebuilds so panel state survives layout changes.
    contents: RefCell<HashMap<Panel, Content>>,
    /// Normalized structural snapshot used to skip unnecessary rebuilds.
    built: RefCell<Option<LayoutState>>,
    groups: RefCell<HashMap<GroupId, GroupView>>,
    columns: RefCell<HashMap<ColumnId, ColumnView>>,
    icons: RefCell<HashMap<Panel, IconView>>,
    bars: RefCell<HashMap<ColumnId, BarView>>,
    drag: Rc<Drag>,
    placed: Rc<RefCell<Vec<(ColumnId, gtk::Widget)>>>,
}

impl Dock {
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

    /// Registers a non-column stage region as a drop target in stage coordinates.
    fn on_stage(&self, area: &impl IsA<gtk::Widget>) {
        area.add_css_class(class::DROP_AREA);
        // Weak ref avoids a cycle because `area` lives inside `self.stage`.
        let (stage, placed) = (Rc::downgrade(&self.stage), Rc::clone(&self.placed));
        self.drag
            .target(area, self.stage.widget(), move |layout, _, pointer| {
                let stage = stage.upgrade()?;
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
                layout.landing_on_stage(&shape, f64::from(GAP), pointer)
            });
    }

    pub(crate) fn connect_settled(&self, settled: impl Fn() + 'static) {
        self.drag.connect_settled(settled);
    }

    /// Structural changes rebuild and restore focus; fronts, collapses, sizes, and menus update in place.
    pub(crate) fn show(&self, layout: &Arc<LayoutState>) {
        // Defer rebuilds until drag ends so the drag source widget stays alive.
        if self.drag.active() {
            return;
        }
        self.drag.set_layout(Arc::clone(layout));
        let shape = shape(layout);
        if self.built.borrow().as_ref() != Some(&shape) {
            let focus = self.focus();
            self.rebuild(layout);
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
                match view.runs {
                    gtk::Orientation::Vertical => view.widget.set_width_request(pixels(*size)),
                    _ => view.widget.set_height_request(pixels(*size)),
                }
                if let Some(first) = groups.first().and_then(front) {
                    describe(&view.handle, &first.name);
                }
                let filler = groups.iter().position(|group| group.fills);
                view.layout.set_filler(filler.map(place_of_group));
            }
            for group in groups {
                if let Some(view) = self.groups.borrow().get(&group.id) {
                    view.update(group);
                }
            }
        }
    }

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

    fn rebuild(&self, layout: &LayoutState) {
        // Detach persistent widgets before their old containers are dropped.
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
        let build = Build {
            dock: self,
            words: &layout.words,
            sizes: layout.sizes,
        };
        self.stage.set_docks(Docks {
            left: build.side(&layout.left, Flank::Left),
            right: build.side(&layout.right, Flank::Right),
            top: build.side(&layout.top, Flank::Top),
            bottom: build.side(&layout.bottom, Flank::Bottom),
        });
    }

    fn content(&self, panel: &PanelEntry, unavailable: &Text) -> gtk::Widget {
        let mut contents = self.contents.borrow_mut();
        let content = contents.entry(panel.panel).or_insert_with(|| {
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
        content.note.set_description(Some(unavailable.as_str()));
        content.widget.clone().upcast()
    }
}

struct Content {
    widget: gtk::ScrolledWindow,
    note: adw::StatusPage,
}

fn all_columns(layout: &LayoutState) -> impl Iterator<Item = &ColumnEntry> {
    layout
        .left
        .iter()
        .chain(&layout.right)
        .chain(&layout.top)
        .chain(&layout.bottom)
}

struct Build<'a> {
    dock: &'a Dock,
    words: &'a DockWords,
    sizes: DockSizes,
}

struct Built {
    panel: gtk::Box,
    bar: gtk::Box,
    layout: Option<GroupsLayout>,
    landings: Vec<Landing>,
}

struct Landing {
    group: GroupId,
    widget: gtk::Widget,
    head: Option<gtk::Widget>,
    tabs: Option<Rc<Tabs>>,
}

impl Build<'_> {
    fn side(&self, columns: &[ColumnEntry], flank: Flank) -> Vec<Column> {
        columns
            .iter()
            .map(|entry| self.column(entry, flank))
            .collect()
    }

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
            let handle = resize::column(&column, entry, flank, self.sizes, self.words);
            // Resize handle sits in the inter-column gap, which is also a stage drop zone.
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

    fn landing(&self, column: &gtk::Overlay, id: ColumnId, landings: Vec<Landing>) {
        let target = ColumnTarget {
            id,
            area: column.upcast_ref::<gtk::Widget>().downgrade(),
            landings,
        };
        self.dock
            .drag
            .target(column, column, move |layout, item, pointer| {
                layout.landing_in_column(item, &target.shape()?, f64::from(GAP), pointer)
            });
    }

    fn tools(&self, column: &ColumnEntry, lanes: Lanes, flank: Flank) -> Built {
        let button = toggle(&column.toggle);
        let (tools, runs) = (&self.dock.tools, flank.runs());
        tools.arrange(lanes, runs, flank.toward_documents());
        let bar = self.bar(column.id, &button, flank, lanes == Lanes::Two);
        let slots = scroller(tools.slots(), runs).upcast();
        let panel = panel(
            &[bar.clone().upcast(), slots, tools.foot().clone().upcast()],
            runs,
            column.course,
        );
        Built {
            panel,
            bar,
            layout: None,
            landings: Vec::new(),
        }
    }

    fn open(&self, column: &ColumnEntry, groups: &[GroupEntry], flank: Flank) -> Built {
        let fold = toggle(&column.toggle);
        let runs = flank.runs();
        let layout = GroupsLayout::new(runs);
        let body = gtk::Box::builder()
            .layout_manager(&layout)
            .vexpand(true)
            .hexpand(true)
            .build();
        body.set_direction(direction(column.course));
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
        resize::groups(&body, &layout, handles, self.sizes);
        let bar = self.bar(column.id, &fold, flank, true);
        Built {
            panel: panel(&[bar.clone().upcast(), body.upcast()], runs, column.course),
            bar,
            layout: Some(layout),
            landings,
        }
    }

    fn icons(&self, column: &ColumnEntry, groups: &[GroupEntry], flank: Flank) -> Built {
        let unfold = toggle(&column.toggle);
        let runs = flank.runs();
        let icons = gtk::Box::new(runs, 0);
        icons.set_direction(direction(column.course));
        let mut landings = Vec::new();
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                icons.append(&gtk::Separator::new(across(runs)));
            }
            let (widget, landing) = self.icon_group(group, flank, column.course);
            icons.append(&widget);
            landings.push(landing);
        }
        let bar = self.bar(column.id, &unfold, flank, false);
        Built {
            panel: panel(
                &[bar.clone().upcast(), scroller(&icons, runs).upcast()],
                runs,
                column.course,
            ),
            bar,
            layout: None,
            landings,
        }
    }

    fn icon_group(
        &self,
        group: &GroupEntry,
        flank: Flank,
        course: Course,
    ) -> (gtk::Widget, Landing) {
        let icons = gtk::Box::builder()
            .orientation(flank.runs())
            .spacing(PADDING)
            .css_classes([class::ROW])
            .build();
        icons.set_direction(direction(course));
        for panel in &group.panels {
            let heading = gtk::Label::builder()
                .label(panel.name.as_str())
                .css_classes(["heading"])
                .xalign(0.0)
                .build();
            let (more, menu) = self.menu_button();
            describe(&more, &panel.name);
            heading.set_hexpand(true);
            let head = gtk::Box::builder().spacing(PADDING).build();
            head.append(&heading);
            head.append(&more);
            let body = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .width_request(pixels(self.sizes.column.start))
                .height_request(pixels(self.sizes.group.start))
                .build();
            body.append(&head);
            body.append(&self.dock.content(panel, &self.words.unavailable));
            // Closes with the panel's menu: GTK moves the focus to the icon button even if this stays
            // open, and an open popover takes every key while the focus is outside it.
            let popover = gtk::Popover::builder()
                .child(&body)
                .position(flank.toward_documents())
                .cascade_popdown(true)
                .build();
            let button = gtk::MenuButton::builder()
                .icon_name(icon(panel))
                .tooltip_text(panel.name.as_str())
                .popover(&popover)
                .css_classes(["flat"])
                .focus_on_click(false)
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

    fn group(
        &self,
        entry: &GroupEntry,
        place: (GroupsLayout, usize),
    ) -> (gtk::Box, GroupView, Landing) {
        let more = self.words.more.as_str();
        let tabs = Tabs::new(&entry.panels, entry.front, more);
        let pages = gtk::Stack::builder().vexpand(true).build();
        for (page, panel) in entry.panels.iter().enumerate() {
            let content = self.dock.content(panel, &self.words.unavailable);
            pages.add_named(&content, Some(&page.to_string()));
        }
        let front = Rc::new(Cell::new(entry.front));
        let collapsed = Rc::new(Cell::new(entry.collapsed));
        let (button, menu) = self.menu_button();
        let head = gtk::Box::builder()
            .spacing(PADDING)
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

        // Single drag source on `head`: hitting a tab drags that panel, empty space drags the group.
        let (from, under) = (
            head.upcast_ref::<gtk::Widget>().downgrade(),
            Rc::clone(&tabs),
        );
        self.dock.drag.carry(&head, move |x, y| {
            Some(match under.panel_at(&from.upgrade()?, x, y) {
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

    fn menu_button(&self) -> (gtk::MenuButton, PartMenu) {
        let button = gtk::MenuButton::builder()
            .icon_name(icon::named("ellipsis-vertical"))
            .tooltip_text(self.words.menu.as_str())
            .css_classes(["flat"])
            .focus_on_click(false)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(self.words.menu.as_str())]);
        let menu = PartMenu::new(&button);
        button.set_menu_model(Some(menu.model()));
        (button, menu)
    }

    fn bar(&self, id: ColumnId, button: &gtk::Button, flank: Flank, wide: bool) -> gtk::Box {
        let way = across(flank.runs());
        let bar = gtk::Box::builder()
            .orientation(way)
            .spacing(PADDING)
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
            // its alignment is a screen side, as the bar's order is; it does not take the bar's
            // direction by itself
            grip.set_direction(gtk::TextDirection::Ltr);
            // Keep the toggle button at the outer window edge and the drag grip opposite it.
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

struct ColumnTarget {
    id: ColumnId,
    /// Weak ref avoids a cycle because the `DropTarget` is attached to the column.
    area: glib::WeakRef<gtk::Widget>,
    landings: Vec<Landing>,
}

impl ColumnTarget {
    fn shape(&self) -> Option<ColumnShape> {
        let area = self.area.upgrade()?;
        let bounds = |widget: &gtk::Widget| widget.compute_bounds(&area).map(measured);
        let groups = self
            .landings
            .iter()
            .map(|landing| {
                let tabs = match (&landing.head, &landing.tabs) {
                    (Some(head), Some(tabs)) => Some(TabRow {
                        bounds: bounds(head)?,
                        gaps: Self::gaps(tabs, &area)?,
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
            width: f64::from(area.width()),
            height: f64::from(area.height()),
            groups,
        })
    }

    fn gaps(tabs: &Tabs, area: &gtk::Widget) -> Option<Vec<TabGap>> {
        tabs.gaps()
            .into_iter()
            .map(|gap| {
                let at = graphene::Point::new(narrow(gap.x), 0.0);
                let at = tabs.widget().compute_point(area, &at)?;
                Some(TabGap {
                    x: f64::from(at.x()),
                    ..gap
                })
            })
            .collect()
    }
}

fn measured(bounds: graphene::Rect) -> Bounds {
    Bounds {
        x: f64::from(bounds.x()),
        y: f64::from(bounds.y()),
        width: f64::from(bounds.width()),
        height: f64::from(bounds.height()),
    }
}

impl GroupView {
    fn update(&self, entry: &GroupEntry) {
        self.front.set(entry.front);
        self.collapsed.set(entry.collapsed);
        self.show_front(entry);
        self.pages.set_visible(!entry.collapsed);
        // Filler and collapsed groups take automatic layout sizing rather than an explicit length.
        let own = !entry.fills && !entry.collapsed;
        let (layout, place) = &self.place;
        layout.set_size(*place, own.then_some(pixels(entry.size)));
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

/// A column's card, holding `parts` from its start along the way its `course` runs.
fn panel(parts: &[gtk::Widget], runs: gtk::Orientation, course: Course) -> gtk::Box {
    // `.card` supplies libadwaita's surface edge (hairline/shadow, high-contrast ring).
    let panel = gtk::Box::builder()
        .orientation(runs)
        .css_classes([class::PANEL, "card"])
        .overflow(gtk::Overflow::Hidden)
        .build();
    panel.set_direction(direction(course));
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            panel.append(&gtk::Separator::new(across(runs)));
        }
        panel.append(part);
    }
    panel
}

/// Scrolls overflowing strips without visible scrollbars; undershoot shades signal overflow.
fn scroller(strip: &impl IsA<gtk::Widget>, runs: gtk::Orientation) -> gtk::ScrolledWindow {
    let (never, external) = (gtk::PolicyType::Never, gtk::PolicyType::External);
    let (across, along, ends) = if runs == gtk::Orientation::Vertical {
        (never, external, ["undershoot-top", "undershoot-bottom"])
    } else {
        (external, never, ["undershoot-start", "undershoot-end"])
    };
    let scroller = gtk::ScrolledWindow::builder()
        .child(strip)
        // Buttons receive focus directly and scroll into view.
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

/// Groups alternate with separator widgets in an open column.
fn place_of_group(index: usize) -> usize {
    index * 2
}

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

/// Strips fields that update in place (menus, fronts, collapses, sizes) to detect structural changes.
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
            *size = 0;
            for group in groups {
                for panel in &mut group.panels {
                    panel.menu = Vec::new();
                }
                group.front = Panel::Color;
                group.collapsed = false;
                group.size = 0;
                group.fills = false;
            }
        }
    }
    shape
}

fn describe(control: &impl IsA<gtk::Widget>, panel: &Text) {
    control
        .upcast_ref::<gtk::Widget>()
        .update_property(&[gtk::accessible::Property::Description(panel.as_str())]);
}

fn front(group: &GroupEntry) -> Option<&PanelEntry> {
    let mut panels = group.panels.iter();
    panels.find(|panel| panel.panel == group.front)
}

fn toggle(toggle: &Toggle) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon::named(&toggle.icon))
        .tooltip_text(toggle.name.as_str())
        .focus_on_click(false)
        .build();
    // Added after build so `css_classes` does not overwrite GTK's `image-button` class.
    button.add_css_class("flat");
    button.update_property(&[gtk::accessible::Property::Label(toggle.name.as_str())]);
    let command = toggle.command.clone();
    button.connect_clicked(move |_| bridge::send(command.clone()));
    button
}

fn icon(panel: &PanelEntry) -> String {
    icon::named(&panel.icon)
}

fn pixels(size: u32) -> i32 {
    i32::try_from(size).unwrap_or(i32::MAX)
}
