// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The menu bar and its shortcuts, built from the core's menus: one
//! application action per item, which sends what the item says.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use photolith::{Ask, Chord, MenuEntry, MenuItem, MenuNode, MenuState};

use crate::bridge;
use crate::window::choose_file;

pub(crate) struct Menu {
    bar: gtk::PopoverMenuBar,
    bar_model: gio::Menu,
    app: adw::Application,
    window: adw::ApplicationWindow,
    /// Every item as last published; actions look theirs up here.
    items: Rc<RefCell<Vec<MenuItem>>>,
    /// The ids and names the menus were built from.
    built: RefCell<Vec<(String, String)>>,
}

/// GTK's accelerator for `chord`.
pub(crate) fn accelerator(chord: &Chord) -> String {
    let mut accelerator = String::new();
    for (held, name) in [
        (chord.primary, "<Control>"),
        (chord.shift, "<Shift>"),
        (chord.alt, "<Alt>"),
    ] {
        if held {
            accelerator.push_str(name);
        }
    }
    accelerator.push_str(&chord.key);
    accelerator
}

impl Menu {
    pub(crate) fn new(app: &adw::Application, window: &adw::ApplicationWindow) -> Self {
        let bar_model = gio::Menu::new();
        let bar = gtk::PopoverMenuBar::from_model(Some(&bar_model));
        Self {
            bar,
            bar_model,
            app: app.clone(),
            window: window.clone(),
            items: Rc::default(),
            built: RefCell::default(),
        }
    }

    /// The menu bar, for the start of the header bar.
    pub(crate) fn bar(&self) -> &gtk::PopoverMenuBar {
        &self.bar
    }

    /// Brings the menus, their actions and shortcuts up to `state`.
    pub(crate) fn show(&self, state: &MenuState) {
        self.bar
            .update_property(&[gtk::accessible::Property::Label(state.name.as_str())]);
        let mut items = Vec::new();
        for menu in &state.bar {
            collect(menu, &mut items);
        }
        for item in &items {
            self.action(item);
        }
        // rebuilt only when it changed, so an open menu stays open
        let built: Vec<(String, String)> = state
            .bar
            .iter()
            .map(|menu| (menu.id.clone(), menu.name.as_str().to_owned()))
            .chain(
                items
                    .iter()
                    .map(|item| (item.id.clone(), item.name.as_str().to_owned())),
            )
            .collect();
        if *self.built.borrow() != built {
            self.bar_model.remove_all();
            for menu in &state.bar {
                self.bar_model
                    .append_submenu(Some(menu.name.as_str()), &model("app", &menu.sections));
            }
            self.built.replace(built);
        }
        self.items.replace(items);
    }

    /// The item's action, made on first sight; enabled, and on or off, as
    /// the core says.
    fn action(&self, item: &MenuItem) {
        let name = format!("app.{}", item.id);
        let action = self
            .app
            .lookup_action(&item.id)
            .and_downcast::<gio::SimpleAction>()
            .unwrap_or_else(|| {
                let action = match item.checked {
                    Some(on) => gio::SimpleAction::new_stateful(&item.id, None, &on.to_variant()),
                    None => gio::SimpleAction::new(&item.id, None),
                };
                let (items, window, id) =
                    (Rc::clone(&self.items), self.window.clone(), item.id.clone());
                action.connect_activate(move |_, _| {
                    let current = items.borrow().iter().find(|known| known.id == id).cloned();
                    match current {
                        Some(MenuItem {
                            ask: Some(Ask::FileToOpen),
                            ..
                        }) => choose_file(&window),
                        Some(MenuItem {
                            ask: Some(Ask::Preferences),
                            ..
                        }) => ActionGroupExt::activate_action(&window, "preferences", None),
                        Some(MenuItem {
                            command: Some(command),
                            ..
                        }) => bridge::send(command),
                        _ => {}
                    }
                });
                self.app.add_action(&action);
                let accelerators: Vec<String> = item.shortcuts.iter().map(accelerator).collect();
                let accelerators: Vec<&str> = accelerators.iter().map(String::as_str).collect();
                self.app.set_accels_for_action(&name, &accelerators);
                action
            });
        action.set_enabled(item.enabled);
        if let Some(on) = item.checked {
            action.set_state(&on.to_variant());
        }
    }
}

/// The item `id` of the menu bar.
pub(crate) fn item(state: &MenuState, id: &str) -> Option<MenuItem> {
    let mut items = Vec::new();
    for menu in &state.bar {
        collect(menu, &mut items);
    }
    items.into_iter().find(|item| item.id == id)
}

/// Every item of `menu`, through its submenus.
fn collect(menu: &MenuEntry, items: &mut Vec<MenuItem>) {
    for node in menu.sections.iter().flatten() {
        match node {
            MenuNode::Item(item) => items.push(item.clone()),
            MenuNode::Menu(menu) => collect(menu, items),
        }
    }
}

/// GTK's menu model for `sections`, each item naming its action in `group`.
pub(crate) fn model(group: &str, sections: &[Vec<MenuNode>]) -> gio::Menu {
    let built = gio::Menu::new();
    fill(&built, group, sections);
    built
}

/// Puts `sections` in `built`, each item naming its action in `group`.
fn fill(built: &gio::Menu, group: &str, sections: &[Vec<MenuNode>]) {
    for section in sections {
        let part = gio::Menu::new();
        for node in section {
            match node {
                MenuNode::Item(item) => {
                    let action = format!("{group}.{}", item.id);
                    part.append(Some(item.name.as_str()), Some(&action));
                }
                MenuNode::Menu(menu) => {
                    part.append_submenu(Some(menu.name.as_str()), &model(group, &menu.sections));
                }
            }
        }
        built.append_section(None, &part);
    }
}

/// The menu of one part of the window. Its actions go on the widget it
/// opens from, so every part can have the same items.
pub(crate) struct PartMenu {
    model: gio::Menu,
    from: gtk::Widget,
    shown: RefCell<Vec<Vec<MenuNode>>>,
}

impl PartMenu {
    /// The name of the actions' group.
    const GROUP: &'static str = "part";

    /// An empty menu that opens from `from`.
    pub(crate) fn new(from: &impl IsA<gtk::Widget>) -> Self {
        Self {
            model: gio::Menu::new(),
            from: from.clone().upcast(),
            shown: RefCell::default(),
        }
    }

    /// The model, for the widget that shows the menu.
    pub(crate) fn model(&self) -> &gio::Menu {
        &self.model
    }

    /// Brings the menu up to `sections`.
    pub(crate) fn show(&self, sections: &[Vec<MenuNode>]) {
        // left alone while it is the same, so an open menu stays open
        if *self.shown.borrow() == sections {
            return;
        }
        let actions = gio::SimpleActionGroup::new();
        add_actions(&actions, sections);
        self.from.insert_action_group(Self::GROUP, Some(&actions));
        self.model.remove_all();
        fill(&self.model, Self::GROUP, sections);
        self.shown.replace(sections.to_vec());
    }
}

/// Adds an action to `actions` for each item of `sections`, through their
/// submenus, which sends the item's command.
fn add_actions(actions: &gio::SimpleActionGroup, sections: &[Vec<MenuNode>]) {
    for node in sections.iter().flatten() {
        match node {
            MenuNode::Item(item) => {
                let action = gio::SimpleAction::new(&item.id, None);
                action.set_enabled(item.enabled);
                let command = item.command.clone();
                action.connect_activate(move |_, _| {
                    if let Some(command) = command.clone() {
                        bridge::send(command);
                    }
                });
                actions.add_action(&action);
            }
            MenuNode::Menu(menu) => add_actions(actions, &menu.sections),
        }
    }
}

#[cfg(test)]
mod tests {
    use photolith::Chord;

    use super::accelerator;

    #[test]
    fn a_chord_becomes_a_gtk_accelerator() {
        let chord = |primary, shift, key: &str| Chord {
            primary,
            shift,
            alt: false,
            key: key.to_owned(),
        };
        assert_eq!(accelerator(&chord(true, false, "o")), "<Control>o");
        assert_eq!(
            accelerator(&chord(true, true, "plus")),
            "<Control><Shift>plus"
        );
        assert_eq!(accelerator(&chord(false, false, "F7")), "F7");
    }
}
