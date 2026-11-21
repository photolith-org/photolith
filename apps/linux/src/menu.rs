// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The menu bar, the same menus folded into one button for a narrow
//! window, and their shortcuts, built from the core's menus: one
//! application action per item, which sends what the item says.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use photolith::{Ask, Chord, MenuEntry, MenuItem, MenuNode, MenuState};

use crate::bridge;
use crate::icon;
use crate::window::choose_file;

pub(crate) struct Menu {
    bar: gtk::PopoverMenuBar,
    bar_model: gio::Menu,
    /// Holds the bar's menus where the bar does not fit.
    button: gtk::MenuButton,
    folded_model: gio::Menu,
    app: adw::Application,
    window: adw::ApplicationWindow,
    /// Every item as last published; actions look theirs up here.
    items: Rc<RefCell<Vec<MenuItem>>>,
    /// The ids and names the menus were built from.
    built: RefCell<Vec<(String, String)>>,
}

/// GTK's accelerator for `chord`.
fn accelerator(chord: &Chord) -> String {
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
        let folded_model = gio::Menu::new();
        let button = gtk::MenuButton::builder()
            .menu_model(&folded_model)
            .primary(true)
            .icon_name(icon::named("menu"))
            .build();
        Self {
            bar,
            bar_model,
            button,
            folded_model,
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

    /// The button the bar folds into.
    pub(crate) fn button(&self) -> &gtk::MenuButton {
        &self.button
    }

    /// Brings the menus, their actions and shortcuts up to `state`. Says
    /// whether the menus themselves changed, which changes the bar's width.
    pub(crate) fn show(&self, state: &MenuState) -> bool {
        self.button.set_tooltip_text(Some(state.name.as_str()));
        self.button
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
        let changed = *self.built.borrow() != built;
        if changed {
            self.bar_model.remove_all();
            self.folded_model.remove_all();
            for menu in &state.bar {
                let model = model(&menu.sections);
                self.bar_model
                    .append_submenu(Some(menu.name.as_str()), &model);
                self.folded_model
                    .append_submenu(Some(menu.name.as_str()), &model);
            }
            self.built.replace(built);
        }
        self.items.replace(items);
        changed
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

/// GTK's menu model for `sections`, each item naming its app action.
pub(crate) fn model(sections: &[Vec<MenuNode>]) -> gio::Menu {
    let built = gio::Menu::new();
    for section in sections {
        let part = gio::Menu::new();
        for node in section {
            match node {
                MenuNode::Item(item) => {
                    part.append(Some(item.name.as_str()), Some(&format!("app.{}", item.id)));
                }
                MenuNode::Menu(menu) => {
                    part.append_submenu(Some(menu.name.as_str()), &model(&menu.sections));
                }
            }
        }
        built.append_section(None, &part);
    }
    built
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
