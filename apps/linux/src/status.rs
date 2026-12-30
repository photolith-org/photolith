// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The status bar: the zoom and the size of the document in front.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use photolith::{Command, MenuItem, StatusState, TypedZoom, ZoomChange, ZoomEntry};

use crate::application::send;
use crate::menu;

mod imp {
    use std::cell::RefCell;

    use adw::subclass::prelude::*;
    use gtk::glib;
    use photolith::ZoomEntry;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/org/photolith/editor/ui/status-bar.ui")]
    pub(crate) struct StatusBar {
        #[template_child]
        pub(super) zoom: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub(super) percent: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) menu: TemplateChild<gtk::Popover>,
        #[template_child]
        pub(super) field: TemplateChild<gtk::Entry>,
        #[template_child]
        pub(super) presets: TemplateChild<gtk::Box>,
        #[template_child]
        pub(super) size: TemplateChild<gtk::Label>,
        pub(super) shown: RefCell<Option<ZoomEntry>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for StatusBar {
        const NAME: &'static str = "PhotolithStatusBar";
        type Type = super::StatusBar;
        type ParentType = gtk::Box;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("documentstatus");
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for StatusBar {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().connect();
        }

        fn dispose(&self) {
            self.dispose_template();
        }
    }

    impl WidgetImpl for StatusBar {}
    impl BoxImpl for StatusBar {}
}

glib::wrapper! {
    pub(crate) struct StatusBar(ObjectSubclass<imp::StatusBar>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl StatusBar {
    fn connect(&self) {
        let imp = self.imp();
        // Ready to type in, as Builder's field for a line.
        imp.menu.connect_map(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_| {
                bar.write_zoom();
                bar.imp().field.grab_focus();
            }
        ));
        imp.field.connect_activate(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |field| {
                if bar.apply() {
                    bar.imp().menu.popdown();
                } else {
                    field.error_bell();
                    bar.write_zoom();
                }
            }
        ));
    }

    /// Zooms to what was typed; `false` if that is no zoom.
    fn apply(&self) -> bool {
        let imp = self.imp();
        let shown = imp.shown.borrow();
        let Some(zoom) = shown.as_ref() else {
            return true;
        };
        match ZoomChange::typed(&imp.field.text(), zoom.percent.as_str()) {
            TypedZoom::Invalid => return false,
            TypedZoom::Change { change } => send(Command::ViewZoom {
                document: zoom.document,
                change,
                anchor: None,
            }),
            TypedZoom::Unchanged => {}
        }
        true
    }

    fn write_zoom(&self) {
        let imp = self.imp();
        if let Some(zoom) = imp.shown.borrow().as_ref() {
            imp.field.set_text(zoom.percent.as_str());
            imp.field.select_region(0, -1);
        }
    }

    pub(crate) fn show(&self, state: &StatusState) {
        self.update_property(&[gtk::accessible::Property::Label(state.name.as_str())]);
        let imp = self.imp();
        let document = |zoom: &ZoomEntry| zoom.document;
        let before = imp.shown.borrow().as_ref().map(document);
        // What is typed was meant for the document before.
        if before != state.zoom.as_ref().map(document) {
            imp.menu.popdown();
            imp.shown.take();
        }
        imp.zoom.set_visible(state.zoom.is_some());
        if let Some(zoom) = &state.zoom {
            self.show_zoom(zoom);
        }
        let size = state.size.as_ref();
        let size = size.map_or("", |size| size.as_str());
        imp.size.set_label(size);
    }

    fn show_zoom(&self, zoom: &ZoomEntry) {
        let imp = self.imp();
        let old = imp.shown.replace(Some(zoom.clone()));
        // Unless something else was typed.
        if old
            .as_ref()
            .is_some_and(|old| imp.field.text() == old.percent.as_str())
        {
            self.write_zoom();
        }
        imp.percent.set_label(zoom.percent.as_str());
        let name = zoom.name.as_str();
        imp.zoom.set_tooltip_text(Some(name));
        imp.zoom.update_property(&[
            gtk::accessible::Property::Label(name),
            gtk::accessible::Property::Description(zoom.percent.as_str()),
        ]);
        let label = gtk::accessible::Property::Label(name);
        imp.field.update_property(&[label]);
        if old.is_none_or(|old| !menu::read_alike(&old.items, &zoom.items)) {
            while let Some(preset) = imp.presets.first_child() {
                imp.presets.remove(&preset);
            }
            for item in &zoom.items {
                imp.presets.append(&preset(item, &imp.menu));
            }
        }
    }
}

/// A button that reads and does what `item` does in the menu bar.
fn preset(item: &MenuItem, menu: &gtk::Popover) -> gtk::Button {
    let keys = item.shortcuts.first().and_then(menu::keys);
    let button = gtk::Button::builder()
        .child(&menu::line(&item.name, keys.as_deref()))
        .action_name(menu::bar_action(item))
        .css_classes(["flat"])
        .build();
    button.connect_clicked(glib::clone!(
        #[weak]
        menu,
        move |_| menu.popdown()
    ));
    button
}
