// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The primary menu and its shortcuts, built from the core's menu: one
//! application action per item, which sends what the item says.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use photolith::{Ask, Chord, MenuItem, MenuState};

use crate::bridge;
use crate::window::choose_file;

pub(crate) struct Menu {
    button: gtk::MenuButton,
    model: gio::Menu,
    app: adw::Application,
    window: adw::ApplicationWindow,
    /// The items as last published; actions look theirs up here.
    items: Rc<RefCell<Vec<MenuItem>>>,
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
        let model = gio::Menu::new();
        let button = gtk::MenuButton::builder()
            .menu_model(&model)
            .primary(true)
            .icon_name("open-menu-symbolic")
            .build();
        Self {
            button,
            model,
            app: app.clone(),
            window: window.clone(),
            items: Rc::default(),
        }
    }

    pub(crate) fn button(&self) -> &gtk::MenuButton {
        &self.button
    }

    /// Rebuilds the menu, its actions and shortcuts from `state`.
    pub(crate) fn show(&self, state: &MenuState) {
        self.button.set_tooltip_text(Some(state.name.as_str()));
        self.button
            .update_property(&[gtk::accessible::Property::Label(state.name.as_str())]);
        self.model.remove_all();
        for section in &state.sections {
            let part = gio::Menu::new();
            for item in section {
                part.append(Some(item.name.as_str()), Some(&format!("app.{}", item.id)));
                self.action(item);
                let accelerators: Vec<String> = item.shortcuts.iter().map(accelerator).collect();
                let accelerators: Vec<&str> = accelerators.iter().map(String::as_str).collect();
                self.app
                    .set_accels_for_action(&format!("app.{}", item.id), &accelerators);
            }
            self.model.append_section(None, &part);
        }
        self.items
            .replace(state.sections.iter().flatten().cloned().collect());
    }

    /// The item's action, made on first sight; enabled as the core says.
    fn action(&self, item: &MenuItem) {
        let action = self
            .app
            .lookup_action(&item.id)
            .and_downcast::<gio::SimpleAction>()
            .unwrap_or_else(|| {
                let action = gio::SimpleAction::new(&item.id, None);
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
                            command: Some(command),
                            ..
                        }) => bridge::send(command),
                        _ => {}
                    }
                });
                self.app.add_action(&action);
                action
            });
        action.set_enabled(item.enabled);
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
        assert_eq!(accelerator(&chord(false, false, "0")), "0");
    }
}
