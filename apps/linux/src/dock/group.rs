// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! An open group of panels: a row of tabs over the panel in front.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, graphene};
use photolith::{Command, DockItem, DockWords, GroupEntry, GroupId, Panel, PanelEntry, TabGap};

use super::{Dock, within};
use crate::application::send;
use crate::menu::PartMenu;

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;
    use photolith::{Command, GroupId, Panel};

    use super::TabView;
    use crate::application::send;
    use crate::menu::PartMenu;
    use crate::strip::let_scroll;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/org/photolith/editor/ui/dock-group.ui")]
    pub(crate) struct Group {
        #[template_child]
        pub(super) head: TemplateChild<gtk::Box>,
        /// The part of the head the tabs scroll in.
        #[template_child]
        pub(super) row: TemplateChild<gtk::ScrolledWindow>,
        #[template_child]
        pub(super) tabs: TemplateChild<gtk::Box>,
        #[template_child]
        pub(super) more: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub(super) place: TemplateChild<adw::Bin>,
        pub(super) menu: PartMenu,
        pub(super) id: Cell<Option<GroupId>>,
        pub(super) front: Cell<Option<Panel>>,
        pub(super) built: RefCell<Vec<TabView>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Group {
        const NAME: &'static str = "PhotolithDockGroup";
        type Type = super::Group;
        type ParentType = gtk::Box;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("dockgroup");
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for Group {
        fn constructed(&self) {
            self.parent_constructed();
            let_scroll(&self.row, gtk::Orientation::Horizontal);
            self.menu.serve(&*self.more);
            let twice = gtk::GestureClick::new();
            twice.connect_pressed(glib::clone!(
                #[weak(rename_to = group)]
                self,
                move |_, presses, _, _| {
                    if let Some(id) = group.id.get().filter(|_| presses == 2) {
                        send(Command::DockCollapse {
                            group: id,
                            collapsed: group.place.is_visible(),
                        });
                    }
                }
            ));
            self.head.add_controller(twice);
        }

        fn dispose(&self) {
            self.dispose_template();
        }
    }

    impl WidgetImpl for Group {}
    impl BoxImpl for Group {}
}

glib::wrapper! {
    pub(crate) struct Group(ObjectSubclass<imp::Group>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

pub(super) struct TabView {
    panel: Panel,
    /// Opens the panel's menu on its tab.
    widget: gtk::PopoverBin,
    tab: gtk::ToggleButton,
    menu: PartMenu,
}

impl Group {
    pub(super) fn new(words: &DockWords, id: GroupId) -> Self {
        let group: Self = glib::Object::new();
        let imp = group.imp();
        imp.id.set(Some(id));
        let label = |text| [gtk::accessible::Property::Label(text)];
        imp.tabs.update_property(&label(words.tabs.as_str()));
        imp.more.update_property(&label(words.menu.as_str()));
        imp.more.set_tooltip_text(Some(words.menu.as_str()));
        group
    }

    /// The panel whose tab holds `widget`, or the one in front for the rest of the group.
    pub(super) fn panel_at(&self, widget: &gtk::Widget) -> Option<Panel> {
        let built = self.imp().built.borrow();
        let mut tabs = built.iter();
        let tab = tabs.find(|view| within(widget, view.widget.upcast_ref()));
        tab.map(|view| view.panel).or(self.imp().front.get())
    }

    pub(super) fn tab(&self, panel: Panel) -> Option<gtk::Widget> {
        let built = self.imp().built.borrow();
        let tab = built.iter().find(|view| view.panel == panel)?;
        Some(tab.tab.clone().upcast())
    }

    /// The part that a drag from the widget `picked` carries, and what shows it: a tab its panel,
    /// the rest of the head the group.
    pub(super) fn part(&self, picked: &gtk::Widget) -> Option<(DockItem, gtk::Widget)> {
        let imp = self.imp();
        if !within(picked, imp.head.upcast_ref()) {
            return None;
        }
        let built = imp.built.borrow();
        let mut tabs = built.iter();
        if let Some(view) = tabs.find(|view| within(picked, view.widget.upcast_ref())) {
            let item = DockItem::Panel { panel: view.panel };
            return Some((item, view.tab.clone().upcast()));
        }
        let group = imp.id.get()?;
        Some((DockItem::Group { group }, imp.head.clone().upcast()))
    }

    /// The least height the group would have with its panel, if it shows its tabs alone, or with
    /// those alone.
    pub(super) fn other_height(&self) -> i32 {
        let imp = self.imp();
        let least = |widget: &gtk::Widget| widget.measure(gtk::Orientation::Vertical, -1).0;
        let head = least(imp.head.upcast_ref());
        match imp.place.child() {
            Some(panel) if !imp.place.is_visible() => head + least(&panel),
            _ => head,
        }
    }

    /// The least width of the button of its menu, which is that of every icon's.
    pub(super) fn icon_width(&self) -> i32 {
        let more = &self.imp().more;
        more.measure(gtk::Orientation::Horizontal, -1).0
    }

    pub(super) fn show(&self, dock: &Dock, entry: &GroupEntry) {
        let imp = self.imp();
        imp.front.set(Some(entry.front));
        self.set_tabs(&entry.panels);
        for (view, panel) in imp.built.borrow().iter().zip(&entry.panels) {
            let front = view.panel == entry.front;
            view.tab.set_active(front);
            view.tab
                .update_state(&[gtk::accessible::State::Selected(Some(front))]);
            if let Some(model) = view.menu.take(&panel.menu) {
                view.widget.set_menu_model(Some(&model));
            }
        }
        if let Some(front) = entry.panels.iter().find(|panel| panel.panel == entry.front) {
            if let Some(model) = imp.menu.take(&front.menu) {
                imp.more.set_menu_model(Some(&model));
            }
            let name = front.name.as_str();
            imp.more
                .update_property(&[gtk::accessible::Property::Description(name)]);
            imp.place
                .update_property(&[gtk::accessible::Property::Label(name)]);
        }
        imp.place.set_visible(!entry.collapsed);
        dock.show_panel(entry.front, &imp.place);
    }

    /// Has a tab for each of `panels`, in their order. One it has already stays, and so the focus.
    fn set_tabs(&self, panels: &[PanelEntry]) {
        let imp = self.imp();
        let wanted = panels.iter().map(|entry| entry.panel);
        if imp.built.borrow().iter().map(|view| view.panel).eq(wanted) {
            return;
        }
        let mut old = imp.built.take();
        let mut built: Vec<TabView> = Vec::new();
        for entry in panels {
            let view = if let Some(at) = old.iter().position(|view| view.panel == entry.panel) {
                old.swap_remove(at)
            } else {
                let view = self.tab_view(entry);
                let other = built.first().or(old.first());
                view.tab.set_group(other.map(|other| &other.tab));
                imp.tabs.append(&view.widget);
                view
            };
            let before = built.last().map(|before| &before.widget);
            imp.tabs.reorder_child_after(&view.widget, before);
            built.push(view);
        }
        for gone in old {
            imp.tabs.remove(&gone.widget);
        }
        imp.built.replace(built);
    }

    fn tab_view(&self, entry: &PanelEntry) -> TabView {
        let tab = gtk::ToggleButton::builder()
            .label(entry.name.as_str())
            .accessible_role(gtk::AccessibleRole::Tab)
            .focus_on_click(false)
            .build();
        tab.add_css_class("flat");
        tab.add_css_class("tab");
        let controls = [self.imp().place.upcast_ref()];
        tab.update_relation(&[gtk::accessible::Relation::Controls(&controls)]);
        let panel = entry.panel;
        tab.connect_clicked(move |_| send(Command::DockSelect { panel }));
        // The tab in front comes into view, however it got there.
        tab.connect_active_notify(|tab| {
            let viewport = tab.ancestor(gtk::Viewport::static_type());
            if let Some(viewport) = viewport.and_downcast::<gtk::Viewport>()
                && tab.is_active()
            {
                viewport.scroll_to(tab, None);
            }
        });
        let widget = gtk::PopoverBin::builder()
            .child(&tab)
            .handle_input(true)
            .build();
        TabView {
            panel,
            menu: PartMenu::new(&widget),
            widget,
            tab,
        }
    }

    /// The head's bounds in `area`, and where a tab can go among those in view, counted from the
    /// left.
    pub(super) fn row(&self, area: &gtk::Widget) -> Option<(graphene::Rect, Vec<TabGap>)> {
        let imp = self.imp();
        let rtl = imp.tabs.direction() == gtk::TextDirection::Rtl;
        let built = imp.built.borrow();
        let bounds = built.iter().map(|view| view.tab.compute_bounds(area));
        let bounds = bounds.collect::<Option<Vec<graphene::Rect>>>()?;
        let edge = |bounds: &graphene::Rect, leading: bool| {
            f64::from(if leading == rtl {
                bounds.x() + bounds.width()
            } else {
                bounds.x()
            })
        };
        let before = bounds.iter().enumerate().map(|(index, tab)| TabGap {
            index,
            x: edge(tab, true),
        });
        let after = bounds.last().map(|tab| TabGap {
            index: bounds.len(),
            x: edge(tab, false),
        });
        let seen = imp.row.compute_bounds(area)?;
        let seen = f64::from(seen.x())..=f64::from(seen.x() + seen.width());
        let gaps = before.chain(after).filter(|gap| seen.contains(&gap.x));
        Some((imp.head.compute_bounds(area)?, gaps.collect()))
    }
}
