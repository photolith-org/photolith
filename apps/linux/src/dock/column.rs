// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A dock column: the tools, open groups, or the icons of folded ones.

use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use photolith::{
    ColumnEntry, Command, DockItem, DockWords, Fold, GroupEntry, GroupId, Holds, Lanes, Panel,
    PanelEntry, Text,
};

use super::group::Group;
use super::split::{Sizing, Split, Turn};
use super::{Dock, Side, groups_of, within};
use crate::icon;
use crate::menu::PartMenu;
use crate::strip::{divider, scrolled};
use crate::tools::{Lie, ToolStrip};

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;
    use photolith::{ColumnId, Command};

    use super::{Body, Side};
    use crate::application::send;
    use crate::menu::PartMenu;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/org/photolith/editor/ui/dock-column.ui")]
    pub(crate) struct Column {
        /// Opens the column's menu wherever nothing in it has one of its own.
        #[template_child]
        pub(super) context: TemplateChild<gtk::PopoverBin>,
        #[template_child]
        pub(super) pane: TemplateChild<gtk::Box>,
        /// Moves the column when dragged, and brings it to its other form when pressed.
        #[template_child]
        pub(super) grip: TemplateChild<gtk::Button>,
        /// Part one that lies above or below the documents from the columns at their sides.
        pub(super) ends: OnceCell<[gtk::Separator; 2]>,
        pub(super) menu: PartMenu,
        pub(super) id: Cell<Option<ColumnId>>,
        pub(super) side: Cell<Side>,
        /// What brings it to its other form.
        pub(super) turn: RefCell<Option<Command>>,
        pub(super) body: RefCell<Option<Body>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Column {
        const NAME: &'static str = "PhotolithDockColumn";
        type Type = super::Column;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("dockcolumn");
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    // No `dispose_template`: `AdwBin` lets go of its child, which is one of the template's.
    impl ObjectImpl for Column {
        fn constructed(&self) {
            self.parent_constructed();
            self.menu.serve(&*self.context);
            self.grip.set_cursor_from_name(Some("grab"));
            self.grip.connect_clicked(glib::clone!(
                #[weak(rename_to = column)]
                self,
                move |_| column.turn.borrow().iter().cloned().for_each(send)
            ));
        }
    }

    impl WidgetImpl for Column {}
    impl BinImpl for Column {}
}

glib::wrapper! {
    pub(crate) struct Column(ObjectSubclass<imp::Column>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// What a column shows under its grip, built again when it takes another form.
pub(super) enum Body {
    Tools(ToolStrip, Lanes),
    Open(Split),
    Icons(Icons),
}

impl Body {
    fn fits(&self, entry: &ColumnEntry) -> bool {
        match (self, &entry.holds) {
            (Self::Tools(_, shown), Holds::Tools { lanes }) => shown == lanes,
            (Self::Open(_), Holds::Panels { fold, .. }) => *fold == Fold::Open,
            (Self::Icons(_), Holds::Panels { fold, .. }) => *fold == Fold::Icons,
            _ => false,
        }
    }
}

/// The folded groups: a strip of buttons that open their panels.
pub(super) struct Icons {
    strip: gtk::Box,
    /// Each group's buttons, as built from its panels.
    groups: RefCell<Vec<(GroupId, gtk::Box, Vec<IconView>)>>,
}

struct IconView {
    panel: Panel,
    /// Opens the panel's menu on its icon.
    widget: gtk::PopoverBin,
    button: gtk::MenuButton,
    /// Where the panel's content goes, and all around it in the popover.
    place: adw::Bin,
    body: gtk::Box,
    more: gtk::MenuButton,
    menu: PartMenu,
}

impl Column {
    pub(super) fn new(side: Side, entry: &ColumnEntry) -> Self {
        let column: Self = glib::Object::new();
        let imp = column.imp();
        imp.id.set(Some(entry.id));
        imp.side.set(side);
        imp.pane.set_orientation(side.runs());
        if side.runs() == gtk::Orientation::Horizontal {
            let line = || {
                gtk::Separator::builder()
                    .orientation(gtk::Orientation::Vertical)
                    .accessible_role(gtk::AccessibleRole::Presentation)
                    .build()
            };
            let ends = imp.ends.get_or_init(|| [line(), line()]);
            imp.pane.prepend(&ends[0]);
            ends[1].set_halign(gtk::Align::End);
        }
        column.add_css_class(side.name());
        column
    }

    pub(super) fn stands_at(&self, side: Side) -> bool {
        self.imp().side.get() == side
    }

    pub(super) fn show(&self, dock: &Dock, entry: &ColumnEntry) {
        let imp = self.imp();
        let side = imp.side.get();
        let name = gtk::accessible::Property::Label(entry.name.as_str());
        imp.pane.update_property(&[name]);
        let turn = &entry.turn;
        imp.turn.replace(Some(turn.command.clone()));
        imp.grip.set_tooltip_text(Some(turn.name.as_str()));
        imp.grip.update_property(&[
            gtk::accessible::Property::Label(turn.name.as_str()),
            gtk::accessible::Property::Description(told_by(entry).as_str()),
        ]);
        if let Some(model) = imp.menu.take(&entry.menu) {
            imp.context.set_menu_model(Some(&model));
            // A key opens it at the whole column, which leaves no room above or below.
            if side.runs() == gtk::Orientation::Vertical
                && let Some(menu) = imp.context.popover()
            {
                menu.set_position(side.toward_documents());
                menu.set_valign(gtk::Align::Start);
            }
        }
        let fits = |body: &Body| body.fits(entry);
        if !imp.body.borrow().as_ref().is_some_and(fits) {
            while let Some(old) = imp.grip.next_sibling() {
                imp.pane.remove(&old);
            }
            let body = body(dock, side, &imp.pane, entry);
            if let Some([_, end]) = imp.ends.get() {
                // Icons and tools leave the room behind them empty.
                end.set_hexpand(!matches!(body, Body::Open(_)));
                imp.pane.append(end);
            }
            imp.body.replace(Some(body));
        }
        let layout = dock.layout.borrow();
        if let Some([start, end]) = imp.ends.get() {
            start.set_visible(!layout.start.is_empty());
            end.set_visible(!layout.end.is_empty());
        }
        match &*imp.body.borrow() {
            Some(Body::Open(split)) => {
                split.set_parts(open_groups(dock, side, groups_of(entry)));
            }
            Some(Body::Icons(icons)) => icons.show(dock, side, groups_of(entry)),
            Some(Body::Tools(..)) | None => {}
        }
    }

    /// The part of the dock that a drag from the widget `picked` carries, and what shows it.
    pub(super) fn part(&self, picked: &gtk::Widget) -> Option<(DockItem, gtk::Widget)> {
        let imp = self.imp();
        if let Some(group) = picked.ancestor(Group::static_type()) {
            return group.downcast::<Group>().ok()?.part(picked);
        }
        // no part of it, but what is beside it
        let ends = imp.ends.get().into_iter().flatten();
        if ends
            .clone()
            .any(|end| picked == end.upcast_ref::<gtk::Widget>())
        {
            return None;
        }
        // the tools are pressed, and the lines size
        let own = [ToolStrip::static_type(), Split::static_type()]
            .into_iter()
            .find_map(|kind| picked.ancestor(kind));
        if own.is_some_and(|own| own.is_ancestor(self)) {
            return None;
        }
        if let Some((panel, icon)) = self.find_icon(|icon| within(picked, icon.widget.upcast_ref()))
        {
            return Some((DockItem::Panel { panel }, icon));
        }
        let column = imp.id.get()?;
        Some((DockItem::Column { column }, imp.pane.clone().upcast()))
    }

    /// The least room the column would take across its side in its other form.
    fn other_length(&self) -> i32 {
        let imp = self.imp();
        let across = match imp.side.get().runs() {
            gtk::Orientation::Vertical => gtk::Orientation::Horizontal,
            _ => gtk::Orientation::Vertical,
        };
        let least = |widget: &gtk::Widget| widget.measure(across, -1).0;
        let now = least(imp.pane.upcast_ref());
        match &*imp.body.borrow() {
            Some(Body::Tools(tools, Lanes::Two)) => now - tools.lane(across),
            Some(Body::Tools(tools, Lanes::One)) => now + tools.lane(across),
            Some(Body::Open(split)) => {
                let group = split.first_child().and_downcast::<Group>();
                let icon = group.map_or(0, |group| group.icon_width());
                now - least(split.upcast_ref()) + icon
            }
            Some(Body::Icons(icons)) => {
                let groups = icons.groups.borrow();
                let icons = groups.iter().flat_map(|(_, _, icons)| icons);
                let panels = icons.map(|icon| least(icon.body.upcast_ref()));
                panels.max().unwrap_or(now)
            }
            None => now,
        }
    }

    /// How the user sizes the column across its side.
    pub(super) fn sizing(&self, words: &DockWords, entry: &ColumnEntry) -> Box<Sizing> {
        let id = entry.id;
        let (size, open) = match entry.holds {
            Holds::Panels { size, fold, .. } => (size, fold == Fold::Open),
            Holds::Tools { .. } => (None, false),
        };
        let panels = matches!(entry.holds, Holds::Panels { .. });
        let column = self.downgrade();
        Box::new(Sizing {
            resize: panels.then(|| -> Box<dyn Fn(u16) -> Command> {
                Box::new(move |size| Command::DockResizeColumn { column: id, size })
            }),
            size: size.filter(|_| open),
            fixed: !open,
            turn: Some(Turn {
                length: Box::new(move || {
                    let column = column.upgrade();
                    column.map_or(0, |column| column.other_length())
                }),
                command: entry.turn.command.clone(),
            }),
            name: words.column_size.clone(),
            of: told_by(entry),
            larger: words.larger.clone(),
            smaller: words.smaller.clone(),
        })
    }

    pub(super) fn grip(&self) -> &gtk::Widget {
        self.imp().grip.upcast_ref()
    }

    /// The button of a folded panel.
    pub(super) fn icon(&self, panel: Panel) -> Option<gtk::Widget> {
        self.find_icon(|icon| icon.panel == panel)
            .map(|(_, button)| button)
    }

    /// The part of the dock that `widget` is in: a folded panel, or the column.
    pub(super) fn item_at(&self, widget: &gtk::Widget) -> Option<DockItem> {
        let icon = self.find_icon(|icon| within(widget, icon.button.upcast_ref()));
        if let Some((panel, _)) = icon {
            return Some(DockItem::Panel { panel });
        }
        let column = self.imp().id.get()?;
        Some(DockItem::Column { column })
    }

    fn find_icon(&self, wanted: impl Fn(&IconView) -> bool) -> Option<(Panel, gtk::Widget)> {
        let body = self.imp().body.borrow();
        let Some(Body::Icons(icons)) = &*body else {
            return None;
        };
        let groups = icons.groups.borrow();
        let mut icons = groups.iter().flat_map(|(_, _, icons)| icons);
        let icon = icons.find(|icon| wanted(icon))?;
        Some((icon.panel, icon.button.clone().upcast()))
    }

    /// The groups shown and their widgets, for where a dragged part can land.
    pub(super) fn icon_groups(&self) -> Vec<(GroupId, gtk::Widget)> {
        let body = self.imp().body.borrow();
        let Some(Body::Icons(icons)) = &*body else {
            return Vec::new();
        };
        let groups = icons.groups.borrow();
        groups
            .iter()
            .map(|(id, buttons, _)| (*id, buttons.clone().upcast()))
            .collect()
    }
}

/// What `entry` holds, put into `pane` in the form it has.
fn body(dock: &Dock, side: Side, pane: &gtk::Box, entry: &ColumnEntry) -> Body {
    let runs = side.runs();
    match entry.holds {
        Holds::Tools { lanes } => {
            let tools = &dock.tools;
            tools.lay(Lie {
                lanes,
                runs,
                opens: side.toward_documents(),
            });
            if let Some(old) = tools.parent().and_downcast::<gtk::Box>() {
                old.remove(tools);
            }
            pane.append(tools);
            Body::Tools(tools.clone(), lanes)
        }
        Holds::Panels {
            fold: Fold::Open, ..
        } => {
            let split = Split::new(runs);
            pane.append(&split);
            Body::Open(split)
        }
        Holds::Panels {
            fold: Fold::Icons, ..
        } => {
            let strip = gtk::Box::new(runs, 0);
            pane.append(&scrolled(&strip, runs));
            Body::Icons(Icons {
                strip,
                groups: RefCell::default(),
            })
        }
    }
}

/// What tells a column from the others: its first panel, or the tools.
fn told_by(entry: &ColumnEntry) -> Text {
    let first = groups_of(entry).first().map(front_name);
    first.unwrap_or_else(|| entry.name.clone())
}

/// The groups of an open column. The last that is not collapsed takes what the others leave.
fn open_groups(
    dock: &Dock,
    side: Side,
    groups: &[GroupEntry],
) -> Vec<(gtk::Widget, Option<Box<Sizing>>)> {
    let words = dock.layout.borrow().words.clone();
    let filler = groups.iter().rposition(|group| !group.collapsed);
    let part = |(index, entry): (usize, &GroupEntry)| {
        let group = dock.group(entry.id);
        group.show(dock, entry);
        let id = entry.id;
        let weak = group.downgrade();
        let sizing = Sizing {
            resize: Some(Box::new(move |size| Command::DockResizeGroup {
                group: id,
                size,
            })),
            size: entry.size.filter(|_| !entry.collapsed),
            fixed: entry.collapsed,
            // Across the window a group's tabs alone take no less room than the group.
            turn: (side.runs() == gtk::Orientation::Vertical).then(|| Turn {
                length: Box::new(move || weak.upgrade().map_or(0, |group| group.other_height())),
                command: entry.turn.clone(),
            }),
            name: words.group_size.clone(),
            of: front_name(entry),
            larger: words.larger.clone(),
            smaller: words.smaller.clone(),
        };
        let sizing = (Some(index) != filler).then(|| Box::new(sizing));
        (group.upcast(), sizing)
    };
    groups.iter().enumerate().map(part).collect()
}

fn front_name(group: &GroupEntry) -> Text {
    let mut panels = group.panels.iter();
    let front = panels.find(|panel| panel.panel == group.front);
    front.map(|panel| panel.name.clone()).unwrap_or_default()
}

impl Icons {
    fn show(&self, dock: &Dock, side: Side, entries: &[GroupEntry]) {
        let mut groups = self.groups.borrow_mut();
        let panels =
            |group: &GroupEntry| (group.id, group.panels.iter().map(|it| it.panel).collect());
        let built: Vec<(GroupId, Vec<_>)> = groups
            .iter()
            .map(|(id, _, icons)| (*id, icons.iter().map(|icon| icon.panel).collect()))
            .collect();
        if built != entries.iter().map(panels).collect::<Vec<_>>() {
            while let Some(child) = self.strip.first_child() {
                self.strip.remove(&child);
            }
            groups.clear();
            for (index, entry) in entries.iter().enumerate() {
                if index > 0 {
                    self.strip.append(&divider(side.runs()));
                }
                let buttons = gtk::Box::new(side.runs(), 0);
                buttons.add_css_class("strip");
                let views = entry.panels.iter().map(|panel| {
                    let icon = panel_button(&dock.layout.borrow().words.menu, side, panel);
                    buttons.append(&icon.widget);
                    icon
                });
                let views = views.collect();
                self.strip.append(&buttons);
                groups.push((entry.id, buttons, views));
            }
        }
        for ((.., views), entry) in groups.iter().zip(entries) {
            for (view, panel) in views.iter().zip(&entry.panels) {
                dock.show_panel(view.panel, &view.place);
                if let Some(model) = view.menu.take(&panel.menu) {
                    view.widget.set_menu_model(Some(&model));
                    view.more.set_menu_model(Some(&model));
                }
            }
        }
    }
}

/// The button of a folded panel, which opens it beside the column.
fn panel_button(menu: &Text, side: Side, panel: &PanelEntry) -> IconView {
    let name = panel.name.as_str();
    let title = gtk::Label::builder()
        .label(name)
        .css_classes(["heading"])
        .xalign(0.0)
        .hexpand(true)
        .build();
    let more = menu_button(menu, &panel.name);
    let head = gtk::Box::default();
    head.append(&title);
    head.append(&more);
    let place = adw::Bin::builder().css_classes(["panel"]).build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.add_css_class("panel-popover");
    body.append(&head);
    body.append(&place);
    // It closes with the menu inside it: an open popover takes every key once the focus leaves it.
    let popover = gtk::Popover::builder()
        .child(&body)
        .cascade_popdown(true)
        .build();
    let button = gtk::MenuButton::builder()
        .icon_name(icon::named(&panel.icon))
        .tooltip_text(name)
        .popover(&popover)
        .css_classes(["flat"])
        .focus_on_click(false)
        .build();
    // Set by the button to below it.
    popover.set_position(side.toward_documents());
    popover.update_relation(&[gtk::accessible::Relation::LabelledBy(&[title.upcast_ref()])]);
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    let widget = gtk::PopoverBin::builder()
        .child(&button)
        .handle_input(true)
        .build();
    IconView {
        panel: panel.panel,
        menu: PartMenu::new(&widget),
        widget,
        button,
        place,
        body,
        more,
    }
}

/// A button for the menu of a panel, described by its name.
fn menu_button(name: &Text, panel: &Text) -> gtk::MenuButton {
    let button = gtk::MenuButton::builder()
        .icon_name(icon::named("ellipsis-vertical"))
        .tooltip_text(name.as_str())
        .css_classes(["flat"])
        .focus_on_click(false)
        .build();
    button.update_property(&[
        gtk::accessible::Property::Label(name.as_str()),
        gtk::accessible::Property::Description(panel.as_str()),
    ]);
    button
}
