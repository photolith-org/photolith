// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The preferences window, made from the core's list of preferences: a sidebar of categories, which
//! the search narrows, and the category's page.

use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use photolith::{
    ColorEntry, ColorLook, Command, PreferenceEntry, PreferenceRange, PreferenceValue,
    PreferencesState, Text,
};

use crate::application::{read, send};
use crate::menu::with_access;
use crate::{color, icon};

/// The size of GNOME's own settings.
const SIZE: (i32, i32) = (980, 640);
/// Small enough for the narrowest screens the guidelines name.
const LEAST: (i32, i32) = (360, 294);

mod imp {
    use std::cell::RefCell;

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::{gdk, glib};

    use super::Row;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/org/photolith/editor/ui/preferences.ui")]
    pub(crate) struct Preferences {
        #[template_child]
        pub(super) split: TemplateChild<adw::NavigationSplitView>,
        #[template_child]
        pub(super) sidebar_page: TemplateChild<adw::NavigationPage>,
        #[template_child]
        pub(super) search: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub(super) entry: TemplateChild<gtk::SearchEntry>,
        #[template_child]
        pub(super) sidebar: TemplateChild<adw::Sidebar>,
        #[template_child]
        pub(super) nothing: TemplateChild<adw::StatusPage>,
        #[template_child]
        pub(super) page: TemplateChild<adw::NavigationPage>,
        #[template_child]
        pub(super) pages: TemplateChild<gtk::Stack>,
        pub(super) rows: RefCell<Vec<Row>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Preferences {
        const NAME: &'static str = "PhotolithPreferences";
        type Type = super::Preferences;
        type ParentType = adw::Window;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            let (none, ctrl) = (gdk::ModifierType::empty(), gdk::ModifierType::CONTROL_MASK);
            class.add_binding_action(gdk::Key::w, ctrl, "window.close");
            class.add_binding(gdk::Key::Escape, none, |window| {
                let search = &window.imp().search;
                if search.is_active() {
                    search.set_active(false);
                } else {
                    window.close();
                }
                glib::Propagation::Stop
            });
            class.add_binding(gdk::Key::f, ctrl, |window| {
                window.imp().search.set_active(true);
                glib::Propagation::Stop
            });
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for Preferences {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().connect();
        }

        fn dispose(&self) {
            self.dispose_template();
        }
    }

    impl WidgetImpl for Preferences {}
    impl WindowImpl for Preferences {}
    impl AdwWindowImpl for Preferences {}
}

glib::wrapper! {
    pub(crate) struct Preferences(ObjectSubclass<imp::Preferences>)
        @extends adw::Window, gtk::Window, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Native,
                    gtk::Root, gtk::ShortcutManager;
}

/// A preference's control, which follows its value.
enum Row {
    Colors(Vec<Choice>),
    Number(adw::SpinRow),
    Switch(adw::SwitchRow),
}

/// A color or a theme to choose, on a button that shows it.
struct Choice {
    id: String,
    button: gtk::ToggleButton,
    shown: RefCell<Option<ColorLook>>,
}

impl Preferences {
    pub(crate) fn new(parent: &impl IsA<gtk::Window>) -> Self {
        let window: Self = glib::Object::builder()
            .property("application", parent.as_ref().application())
            .property("transient-for", parent)
            .property("destroy-with-parent", true)
            .build();
        window.set_default_size(SIZE.0, SIZE.1);
        window.set_size_request(LEAST.0, LEAST.1);
        read(|board| {
            let state = board.preferences().state;
            window.build(&state);
            window.show(&state);
        });
        window
    }

    fn connect(&self) {
        let imp = self.imp();
        imp.sidebar.connect_activated(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, index| window.go_to(index)
        ));
        imp.entry.connect_search_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |entry| window.search(&entry.text())
        ));
        imp.entry.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |entry| window.go_to_found(&entry.text())
        ));
        // An item without even an empty subtitle holds nothing of what is searched for.
        imp.sidebar.set_filter(Some(&gtk::CustomFilter::new(|item| {
            let item = item.downcast_ref::<adw::SidebarItem>();
            item.is_some_and(|item| item.subtitle().is_some())
        })));
    }

    /// Shows the page at `index` of the sidebar, also where the two take turns.
    fn go_to(&self, index: u32) {
        self.turn_to(index);
        self.imp().split.set_show_content(true);
    }

    /// Ends the search at the first category that holds what is `sought`, as GNOME's settings do.
    fn go_to_found(&self, sought: &str) {
        if sought.trim().is_empty() {
            return;
        }
        let found = read(|board| board.preferences().state.search(sought)).unwrap_or_default();
        let place = found
            .first()
            .and_then(|found| u32::try_from(found.place).ok());
        if let Some(index) = place {
            let imp = self.imp();
            imp.search.set_active(false);
            imp.sidebar.set_selected(index);
            imp.sidebar.grab_focus();
            self.go_to(index);
        }
    }

    /// Shows the page at `index` of the sidebar.
    fn turn_to(&self, index: u32) {
        let imp = self.imp();
        if let Some(item) = imp.sidebar.item(index) {
            imp.page.set_title(&item.title().unwrap_or_default());
            imp.pages.set_visible_child_name(&index.to_string());
        }
    }

    /// Shows the page of the category `id`.
    #[cfg(feature = "devtools")]
    pub(crate) fn turn_to_category(&self, id: &str) {
        let place = read(|board| {
            let state = board.preferences().state;
            state
                .categories
                .iter()
                .position(|category| category.id == id)
        });
        if let Some(index) = place.flatten().and_then(|place| u32::try_from(place).ok()) {
            self.imp().sidebar.set_selected(index);
            self.turn_to(index);
        }
    }

    /// Leaves the categories that hold what is searched for, each with the first preference that
    /// does under its name.
    fn search(&self, sought: &str) {
        let sidebar = &self.imp().sidebar;
        let found = read(|board| board.preferences().state.search(sought)).unwrap_or_default();
        for (place, index) in (0..sidebar.items().n_items()).enumerate() {
            let found = found.iter().find(|found| found.place == place);
            let under = found.map(|found| found.preference.as_ref().map_or("", Text::as_str));
            if let Some(item) = sidebar.item(index) {
                item.set_subtitle(under);
            }
        }
        if let Some(filter) = sidebar.filter() {
            filter.changed(gtk::FilterChange::Different);
        }
    }

    pub(crate) fn show(&self, state: &PreferencesState) {
        for (row, entry) in self.imp().rows.borrow().iter().zip(state.entries()) {
            row.show(entry);
        }
    }

    fn build(&self, state: &PreferencesState) {
        let imp = self.imp();
        let words = &state.search;
        self.set_title(Some(state.title.as_str()));
        imp.sidebar_page.set_title(state.title.as_str());
        imp.search.set_tooltip_text(Some(words.button.as_str()));
        let name = gtk::accessible::Property::Label(words.button.as_str());
        imp.search.update_property(&[name]);
        imp.entry
            .set_placeholder_text(Some(words.placeholder.as_str()));
        imp.nothing.set_title(words.no_results.as_str());
        imp.nothing
            .set_description(Some(words.no_results_hint.as_str()));

        let section = adw::SidebarSection::new();
        let mut rows = Vec::new();
        for (index, category) in state.categories.iter().enumerate() {
            let item = adw::SidebarItem::new(category.name.as_str());
            item.set_icon_name(Some(&icon::named(&category.icon)));
            section.append(item);
            let page = adw::PreferencesPage::new();
            for entries in &category.groups {
                page.add(&group(entries, &mut rows));
            }
            imp.pages.add_named(&page, Some(&index.to_string()));
        }
        imp.sidebar.append(section);
        imp.rows.replace(rows);
        self.turn_to(0);
        self.search("");
    }
}

/// A card of preferences, under the name of one that is chosen by its look, as nothing else in it
/// says so.
fn group(entries: &[PreferenceEntry], rows: &mut Vec<Row>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    for entry in entries {
        let (widget, row) = row(entry);
        if matches!(entry.range, PreferenceRange::Color { .. }) {
            group.set_title(entry.label.as_str());
        }
        group.add(&widget);
        rows.push(row);
    }
    group
}

fn row(entry: &PreferenceEntry) -> (adw::PreferencesRow, Row) {
    let key = entry.key.clone();
    match &entry.range {
        PreferenceRange::Color { colors } => {
            let (row, choices) = choice_row(entry, colors);
            (row, Row::Colors(choices))
        }
        PreferenceRange::Number { min, max } => {
            let row = adw::SpinRow::with_range(real(*min), real(*max), 1.0);
            row.set_numeric(true);
            name(&row, entry);
            row.connect_value_notify(move |row| {
                set(&key, PreferenceValue::Number(whole(row.value())));
            });
            (row.clone().upcast(), Row::Number(row))
        }
        PreferenceRange::Switch => {
            let row = adw::SwitchRow::new();
            name(&row, entry);
            row.connect_active_notify(move |row| {
                set(&key, PreferenceValue::Switch(row.is_active()));
            });
            (row.clone().upcast(), Row::Switch(row))
        }
    }
}

/// The colors or themes side by side, in the middle, as GNOME's settings show them.
fn choice_row(
    entry: &PreferenceEntry,
    colors: &[ColorEntry],
) -> (adw::PreferencesRow, Vec<Choice>) {
    let offered = adw::WrapBox::builder().align(0.5).build();
    offered.add_css_class("choices");
    let mut choices: Vec<Choice> = Vec::new();
    for color in colors {
        let choice = Choice::new(&entry.key, color);
        let first = choices.first().map(|first| &first.button);
        choice.button.set_group(first);
        if matches!(color.look, ColorLook::Windows(_)) {
            let named = gtk::Box::new(gtk::Orientation::Vertical, 0);
            named.add_css_class("theme");
            let name = gtk::Label::with_mnemonic(&with_access(&color.name, color.access));
            name.set_mnemonic_widget(Some(&choice.button));
            let label = [gtk::accessible::Relation::LabelledBy(&[name.upcast_ref()])];
            choice.button.update_relation(&label);
            named.append(&choice.button);
            named.append(&name);
            offered.append(&named);
        } else {
            let name = color.name.as_str();
            choice.button.set_tooltip_text(Some(name));
            let label = gtk::accessible::Property::Label(name);
            choice.button.update_property(&[label]);
            offered.append(&choice.button);
        }
        choices.push(choice);
    }
    // The buttons take the focus, not the row.
    let row = adw::PreferencesRow::builder()
        .accessible_role(gtk::AccessibleRole::Group)
        .activatable(false)
        .focusable(false)
        .child(&offered)
        .build();
    row.update_property(&[gtk::accessible::Property::Label(entry.label.as_str())]);
    (row, choices)
}

impl Choice {
    fn new(key: &str, color: &ColorEntry) -> Self {
        let button = gtk::ToggleButton::new();
        button.add_css_class(match color.look {
            ColorLook::Windows(_) => "theme-button",
            _ => "accent-button",
        });
        let (key, id) = (key.to_owned(), color.id.clone());
        button.connect_active_notify(move |button| {
            if button.is_active() {
                set(&key, PreferenceValue::Choice(id.clone()));
            }
        });
        Self {
            id: color.id.clone(),
            button,
            shown: RefCell::default(),
        }
    }

    fn show(&self, look: &ColorLook) {
        if self.shown.borrow().as_ref() == Some(look) {
            return;
        }
        self.shown.replace(Some(look.clone()));
        match look {
            ColorLook::Windows(windows) => self.button.set_child(Some(&color::preview(windows))),
            ColorLook::Swatch(srgb) => {
                self.button
                    .set_child(Some(&color::tile(*srgb, "color-disc")));
            }
            ColorLook::Icon(name) => self.button.set_icon_name(&icon::named(name)),
        }
    }
}

impl Row {
    fn show(&self, entry: &PreferenceEntry) {
        match (self, &entry.range, &entry.value) {
            (
                Self::Colors(choices),
                PreferenceRange::Color { colors },
                PreferenceValue::Choice(chosen),
            ) => {
                for (choice, color) in choices.iter().zip(colors) {
                    choice.show(&color.look);
                    if choice.id == *chosen {
                        choice.button.set_active(true);
                    }
                }
            }
            (Self::Number(row), _, PreferenceValue::Number(number)) => row.set_value(real(*number)),
            (Self::Switch(row), _, PreferenceValue::Switch(on)) => row.set_active(*on),
            _ => {}
        }
    }
}

fn name(row: &impl IsA<adw::ActionRow>, entry: &PreferenceEntry) {
    let row = row.upcast_ref::<adw::ActionRow>();
    row.set_use_markup(false);
    row.set_use_underline(true);
    row.set_title(&with_access(&entry.label, entry.access));
    if let Some(description) = &entry.description {
        row.set_subtitle(description.as_str());
    }
}

/// Sends what the user set, and not what a row was given to show.
fn set(key: &str, value: PreferenceValue) {
    let held = read(|board| {
        let state = board.preferences().state;
        let held = state.entries().find(|entry| entry.key == key);
        held.map(|entry| entry.value.clone())
    });
    if held.flatten().as_ref() != Some(&value) {
        send(Command::PreferenceSet {
            key: key.to_owned(),
            value,
        });
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "preference ranges are small whole numbers"
)]
fn real(number: i64) -> f64 {
    number as f64
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a spin row holds a preference's small range"
)]
fn whole(value: f64) -> i64 {
    value.round() as i64
}
