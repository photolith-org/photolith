// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Menu bar, part context menus, and `GAction` bindings driven by core menu state.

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
    items: Rc<RefCell<Vec<MenuItem>>>,
    built: RefCell<Vec<(String, String)>>,
}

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

    pub(crate) fn bar(&self) -> &gtk::PopoverMenuBar {
        &self.bar
    }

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
        // Rebuild the menu model only on structural/label changes so open menus stay open.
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

pub(crate) fn item(state: &MenuState, id: &str) -> Option<MenuItem> {
    let mut items = Vec::new();
    for menu in &state.bar {
        collect(menu, &mut items);
    }
    items.into_iter().find(|item| item.id == id)
}

fn collect(menu: &MenuEntry, items: &mut Vec<MenuItem>) {
    for node in menu.sections.iter().flatten() {
        match node {
            MenuNode::Item(item) => items.push(item.clone()),
            MenuNode::Menu(menu) => collect(menu, items),
        }
    }
}

pub(crate) fn model(group: &str, sections: &[Vec<MenuNode>]) -> gio::Menu {
    let built = gio::Menu::new();
    fill(&built, group, sections);
    built
}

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

/// Per-widget menu whose actions are scoped to `from` so parts can share action IDs.
pub(crate) struct PartMenu {
    model: gio::Menu,
    from: gtk::Widget,
    shown: RefCell<Vec<Vec<MenuNode>>>,
}

impl PartMenu {
    const GROUP: &'static str = "part";

    pub(crate) fn new(from: &impl IsA<gtk::Widget>) -> Self {
        Self {
            model: gio::Menu::new(),
            from: from.clone().upcast(),
            shown: RefCell::default(),
        }
    }

    pub(crate) fn model(&self) -> &gio::Menu {
        &self.model
    }

    pub(crate) fn show(&self, sections: &[Vec<MenuNode>]) {
        // Skip unchanged updates so open menus stay open.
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
    use std::sync::Arc;

    use gtk::gdk;
    use photolith::memory::{ManualClock, MemoryFiles, MemoryStore};
    use photolith::{App, Chord, Environment, Setup, Step};

    use super::{accelerator, collect};

    /// GTK drops every shortcut of an action when one of them names no key.
    #[test]
    fn every_shortcut_the_core_publishes_names_a_gdk_key() {
        let (app, mut stepper) = App::stepped(Setup {
            files: Arc::new(MemoryFiles::default()),
            store: Arc::new(MemoryStore::default()),
            clock: Arc::new(ManualClock::default()),
            memory: 1 << 30,
            environment: Environment::default(),
            log: "/logs/photolith.log".to_owned(),
            signal: Arc::new(|_| {}),
        });
        while stepper.step() == Step::Worked {}
        let mut items = Vec::new();
        for menu in &app.board().menu().state.bar {
            collect(menu, &mut items);
        }
        let keys: Vec<String> = items
            .into_iter()
            .flat_map(|item| item.shortcuts)
            .map(|chord| chord.key)
            .collect();
        assert!(keys.iter().any(|key| key == "KP_Add"));
        let unknown: Vec<&String> = keys
            .iter()
            .filter(|key| gdk::Key::from_name(key.as_str()).is_none())
            .collect();
        assert!(unknown.is_empty(), "{unknown:?}");
    }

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
