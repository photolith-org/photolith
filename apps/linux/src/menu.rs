// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Menus made from the core's: the menu bar, and those of the dock's parts.

use std::cell::RefCell;

use adw::prelude::*;
use gtk::gio;
use photolith::{Ask, Chord, Key, MenuItem, MenuNode, MenuState, Text};

use crate::application::send;
use crate::window::Window;

/// The prefixes of the actions of the menu bar's items, on the window, and of a part's, on the
/// part. Both have a "close", and the nearer of two actions with one name hides the other.
const BAR: &str = "menu";
const PART: &str = "part";
const TAB: &str = "tab-menu";

/// GDK's names of the punctuation that shortcuts use.
const PUNCTUATION: [(char, &str); 10] = [
    ('+', "plus"),
    ('-', "minus"),
    ('=', "equal"),
    (',', "comma"),
    (';', "semicolon"),
    ('\'', "apostrophe"),
    ('/', "slash"),
    ('?', "question"),
    ('[', "bracketleft"),
    (']', "bracketright"),
];

/// The items of a menu as actions, which change in place so that it stays open.
#[derive(Default)]
struct Items {
    actions: gio::SimpleActionGroup,
    window: gtk::glib::WeakRef<Window>,
    shown: RefCell<Vec<MenuItem>>,
}

impl Items {
    fn serve(&self, on: &impl IsA<gtk::Widget>, prefix: &str) {
        on.insert_action_group(prefix, Some(&self.actions));
    }

    /// Takes on `items`; `true` if the menu needs a new model, as an item came, went or got another
    /// name. A model changed in place would leave the pages of its submenus behind in GTK's popover.
    fn take(&self, items: Vec<MenuItem>) -> bool {
        let old = self.shown.replace(items);
        let items = self.shown.borrow();
        for item in items.iter().filter(|item| !old.contains(item)) {
            self.actions.add_action(&self.action(item));
        }
        for gone in old
            .iter()
            .filter(|gone| !items.iter().any(|item| item.id == gone.id))
        {
            self.actions.remove_action(&gone.id);
        }
        !read_alike(&old, &items)
    }

    fn action(&self, item: &MenuItem) -> gio::SimpleAction {
        let action = match item.checked {
            Some(on) => gio::SimpleAction::new_stateful(&item.id, None, &on.to_variant()),
            None => gio::SimpleAction::new(&item.id, None),
        };
        action.set_enabled(item.enabled);
        let (window, ask, command) = (self.window.clone(), item.ask, item.command.clone());
        action.connect_activate(move |_, _| match (ask, window.upgrade()) {
            (Some(Ask::FilesToOpen), Some(window)) => window.choose_files(),
            (Some(Ask::Preferences), Some(window)) => window.show_preferences(),
            (Some(Ask::About), Some(window)) => window.show_about(),
            (Some(Ask::Quit), Some(window)) => window.close(),
            _ => command.iter().cloned().for_each(send),
        });
        action
    }
}

/// The app's menu bar. Its actions are the window's, so the empty page's button and the zoom's
/// menu use them too.
pub(crate) struct MenuBar {
    bar: gtk::PopoverMenuBar,
    items: Items,
}

impl MenuBar {
    pub(crate) fn new(window: &Window, bar: &gtk::PopoverMenuBar) -> Self {
        let items = Items::default();
        items.serve(window, BAR);
        items.window.set(Some(window));
        Self {
            bar: bar.clone(),
            items,
        }
    }

    /// Lets the keys that quit the app do so in `other`, one more window of it.
    pub(crate) fn serve_quit(&self, other: &impl IsA<gtk::Widget>) {
        let quit = gio::SimpleActionGroup::new();
        let items = self.items.shown.borrow();
        for item in items.iter().filter(|item| item.ask == Some(Ask::Quit)) {
            quit.add_action(&self.items.action(item));
        }
        other.insert_action_group(BAR, Some(&quit));
    }

    pub(crate) fn show(&self, state: &MenuState) {
        let name = gtk::accessible::Property::Label(state.name.as_str());
        self.bar.update_property(&[name]);
        let menus: Vec<MenuNode> = state.menus.iter().cloned().map(MenuNode::Menu).collect();
        if !self
            .items
            .take(menus.iter().flat_map(MenuNode::items).cloned().collect())
        {
            return;
        }
        let model = gio::Menu::new();
        append(&model, BAR, &menus);
        self.bar.set_menu_model(Some(&model));
        let window = self.items.window.upgrade();
        let Some(app) = window.and_then(|window| window.application()) else {
            return;
        };
        for item in self.items.shown.borrow().iter() {
            let keys: Vec<_> = item.shortcuts.iter().filter_map(accelerator).collect();
            let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
            app.set_accels_for_action(&action_name(BAR, item), &keys);
        }
    }
}

/// The menu of a part of the dock, whose actions reach no further than the widget it is on.
#[derive(Default)]
pub(crate) struct PartMenu(Items);

impl PartMenu {
    pub(crate) fn new(on: &impl IsA<gtk::Widget>) -> Self {
        let menu = Self::default();
        menu.serve(on);
        menu
    }

    pub(crate) fn serve(&self, on: &impl IsA<gtk::Widget>) {
        self.0.serve(on, PART);
    }

    /// Takes on the core's `sections`; a model for the menu to show, if it needs a new one.
    pub(crate) fn take(&self, sections: &[Vec<MenuNode>]) -> Option<gio::Menu> {
        let items = sections.iter().flatten().flat_map(MenuNode::items);
        self.0.take(items.cloned().collect()).then(|| {
            let model = gio::Menu::new();
            append_sections(&model, PART, sections);
            model
        })
    }
}

/// The menu of the tabs, which keeps the model it was first given and changes in place.
#[derive(Default)]
pub(crate) struct KeptMenu {
    items: Items,
    model: gio::Menu,
}

impl KeptMenu {
    pub(crate) fn serve(&self, window: &impl IsA<gtk::Window>) {
        self.items.serve(window.upcast_ref(), TAB);
    }

    pub(crate) fn model(&self) -> &gio::Menu {
        &self.model
    }

    pub(crate) fn show(&self, items: Vec<MenuItem>) {
        if self.items.take(items.clone()) {
            fill(&self.model, TAB, items);
        }
    }
}

/// The name of the window's action for one of the menu bar's items, for other controls that do
/// the same.
pub(crate) fn bar_action(item: &MenuItem) -> String {
    action_name(BAR, item)
}

fn action_name(prefix: &str, item: &MenuItem) -> String {
    format!("{prefix}.{}", item.id)
}

fn fill(model: &gio::Menu, prefix: &str, items: Vec<MenuItem>) {
    let items: Vec<MenuNode> = items.into_iter().map(MenuNode::Item).collect();
    model.remove_all();
    append(model, prefix, &items);
}

/// Whether a menu of the one reads as a menu of the other. What else they say is their actions'.
pub(crate) fn read_alike(one: &[MenuItem], other: &[MenuItem]) -> bool {
    let read = |item: &MenuItem| (item.id.clone(), item.name.clone(), item.access);
    one.iter().map(read).eq(other.iter().map(read))
}

fn append_sections(model: &gio::Menu, prefix: &str, sections: &[Vec<MenuNode>]) {
    for section in sections {
        let part = gio::Menu::new();
        append(&part, prefix, section);
        model.append_section(None, &part);
    }
}

fn append(model: &gio::Menu, prefix: &str, nodes: &[MenuNode]) {
    for node in nodes {
        match node {
            MenuNode::Item(item) => {
                let name = with_access(&item.name, item.access);
                model.append(Some(&name), Some(&action_name(prefix, item)));
            }
            MenuNode::Menu(menu) => {
                let submenu = gio::Menu::new();
                append_sections(&submenu, prefix, &menu.sections);
                model.append_submenu(Some(&with_access(&menu.name, menu.access)), &submenu);
            }
        }
    }
}

/// A name as GTK reads it, with a line under the letter that chooses what it names.
pub(crate) fn with_access(name: &Text, access: Option<usize>) -> String {
    let marked = |(place, letter): (usize, char)| {
        let mark = (access == Some(place)).then_some('_');
        // a line of its own is written twice
        let own = (letter == '_').then_some('_');
        mark.into_iter().chain(own).chain([letter])
    };
    name.as_str().chars().enumerate().flat_map(marked).collect()
}

/// A name with its keys at the end, for a row of a menu that `GtkPopoverMenu` has none for.
pub(crate) fn line(name: &Text, keys: Option<&str>) -> gtk::Box {
    let line = gtk::Box::default();
    line.add_css_class("menu-line");
    let name = gtk::Label::builder()
        .label(name.as_str())
        .xalign(0.0)
        .hexpand(true)
        .build();
    line.append(&name);
    if let Some(keys) = keys {
        let keys = gtk::Label::builder().label(keys).css_classes(["dimmed"]);
        line.append(&keys.build());
    }
    line
}

/// The chord as GTK's menus show it.
pub(crate) fn keys(chord: &Chord) -> Option<gtk::glib::GString> {
    let (key, held) = gtk::accelerator_parse(accelerator(chord)?)?;
    Some(gtk::accelerator_get_label(key, held))
}

/// The chord in the form GTK's accelerators are written in.
fn accelerator(chord: &Chord) -> Option<String> {
    let key = match chord.key {
        Key::Typed(char) if char.is_ascii_alphanumeric() => char.to_string(),
        Key::Typed(char) => PUNCTUATION.iter().find(|(of, _)| *of == char)?.1.to_owned(),
        Key::Keypad('+') => "KP_Add".to_owned(),
        Key::Keypad('-') => "KP_Subtract".to_owned(),
        Key::Keypad(digit) => format!("KP_{digit}"),
        Key::Function(number) => format!("F{number}"),
    };
    let held = [
        (chord.primary, "<Control>"),
        (chord.shift, "<Shift>"),
        (chord.alt, "<Alt>"),
    ];
    let held = held.iter().filter(|(held, _)| *held);
    let held: String = held.map(|(_, name)| *name).collect();
    Some(held + &key)
}

#[cfg(test)]
mod tests {
    use gtk::gdk;
    use photolith::{Chord, Key, MenuEntry};

    use super::accelerator;
    use crate::application::tests::core;

    #[test]
    fn every_shortcut_the_core_publishes_has_a_gtk_accelerator() {
        let app = core();
        let menus = app.board().menu().state.menus.clone();
        let items = menus.iter().flat_map(MenuEntry::items);
        let shortcuts: Vec<Chord> = items.flat_map(|item| item.shortcuts.clone()).collect();
        assert!(shortcuts.len() > 40);
        for shortcut in shortcuts {
            let name = accelerator(&shortcut).unwrap();
            let (_, key) = name.rsplit_once('>').unwrap_or(("", &name));
            let key = gdk::Key::from_name(key).unwrap();
            if let Key::Typed(char) = shortcut.key {
                assert_eq!(key.to_unicode(), Some(char), "{name}");
            }
        }
    }

    #[test]
    fn a_chord_becomes_a_gtk_accelerator() {
        let name = |primary, shift, key| {
            let chord = Chord {
                primary,
                shift,
                alt: false,
                key,
            };
            accelerator(&chord).unwrap()
        };
        assert_eq!(name(true, false, Key::Typed('o')), "<Control>o");
        assert_eq!(name(true, true, Key::Typed('+')), "<Control><Shift>plus");
        assert_eq!(name(true, false, Key::Keypad('0')), "<Control>KP_0");
        assert_eq!(name(false, false, Key::Function(7)), "F7");
    }
}
