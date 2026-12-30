// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Keys for the core: the tools' letters, and those the document answers itself.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};
use photolith::{KeyLayout, KeyPress, Modifiers, NamedKey};

use crate::application;
use crate::canvas::Canvas;

/// The letter rows of a US keyboard, each with its first XKB keycode (Linux
/// `input-event-codes.h` + 8).
const LETTER_KEYS: [(u32, &str); 3] = [(24, "QWERTYUIOP"), (38, "ASDFGHJKL"), (52, "ZXCVBNM")];

/// Forwards the keys no widget of `window` took, but not while a text field, a popover or a dialog
/// has the keyboard. A key the document answers goes to it only from the canvas, and no further, as
/// other widgets move with the page keys, Home and End too.
pub(crate) fn forwarded(window: &impl IsA<gtk::Window>) -> gtk::EventControllerKey {
    let keys = gtk::EventControllerKey::new();
    // GTK does not say that a press is a repeat.
    let down: Rc<RefCell<HashSet<u32>>> = Rc::default();
    let released = Rc::clone(&down);
    keys.connect_key_released(move |_, _, code, _| {
        released.borrow_mut().remove(&code);
    });
    // Releases over other windows do not arrive.
    let left = Rc::clone(&down);
    window.connect_is_active_notify(move |_| left.borrow_mut().clear());
    keys.connect_key_pressed(move |keys, key, code, held| {
        let Some(window) = keys.widget().and_downcast::<gtk::Window>() else {
            return glib::Propagation::Proceed;
        };
        let focus = RootExt::focus(&window);
        let taken = focus.as_ref().is_some_and(|focus| {
            focus.is::<gtk::Editable>()
                || focus.native().as_ref() != Some(window.upcast_ref())
                || focus.ancestor(adw::Dialog::static_type()).is_some()
        });
        let system = gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::HYPER_MASK
            | gdk::ModifierType::META_MASK;
        if taken || held.intersects(system) {
            return glib::Propagation::Proceed;
        }
        let pressed = KeyPress {
            typed: key.to_unicode(),
            layout: layout(&WidgetExt::display(&window), keys.group(), code),
            place: place(code),
            named: named(key),
            modifiers: modifiers(held),
            repeated: !down.borrow_mut().insert(code),
        };
        let documents = pressed.answered_by_document();
        if documents && !focus.is_some_and(|focus| focus.is::<Canvas>()) {
            return glib::Propagation::Proceed;
        }
        application::key(pressed);
        if documents {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    keys
}

pub(crate) fn modifiers(held: gdk::ModifierType) -> Modifiers {
    Modifiers {
        primary: held.contains(gdk::ModifierType::CONTROL_MASK),
        shift: held.contains(gdk::ModifierType::SHIFT_MASK),
        alt: held.contains(gdk::ModifierType::ALT_MASK),
    }
}

fn place(code: u32) -> Option<String> {
    LETTER_KEYS.iter().find_map(|(first, letters)| {
        let index = usize::try_from(code.checked_sub(*first)?).ok()?;
        let letter = letters.chars().nth(index)?;
        Some(format!("Key{letter}"))
    })
}

/// What the layout in use, `current`, is among the user's: one that types Latin letters, or else
/// what the first that does types for the key `code`.
fn layout(display: &gdk::Display, current: u32, code: u32) -> KeyLayout {
    let latin = display.map_keyval(gdk::Key::a).unwrap_or_default();
    let groups = || latin.iter().map(gdk::KeymapKey::group);
    if groups().any(|group| u32::try_from(group) == Ok(current)) {
        return KeyLayout::Latin;
    }
    let Some(first) = groups().min() else {
        return KeyLayout::Without;
    };
    let keys = display.map_keycode(code).unwrap_or_default();
    let mut unshifted = keys
        .iter()
        .filter(|(key, _)| key.group() == first && key.level() == 0);
    KeyLayout::Beside {
        typed: unshifted.next().and_then(|(_, key)| key.to_unicode()),
    }
}

fn named(key: gdk::Key) -> Option<NamedKey> {
    match key {
        gdk::Key::Page_Up | gdk::Key::KP_Page_Up => Some(NamedKey::PageUp),
        gdk::Key::Page_Down | gdk::Key::KP_Page_Down => Some(NamedKey::PageDown),
        gdk::Key::Home | gdk::Key::KP_Home => Some(NamedKey::Home),
        gdk::Key::End | gdk::Key::KP_End => Some(NamedKey::End),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use gtk::gdk;
    use photolith::NamedKey;

    use super::{named, place};

    #[test]
    fn the_page_keys_home_and_end_have_names_on_the_keypad_too() {
        for (key, name) in [
            (gdk::Key::Page_Up, Some(NamedKey::PageUp)),
            (gdk::Key::KP_Page_Up, Some(NamedKey::PageUp)),
            (gdk::Key::KP_Page_Down, Some(NamedKey::PageDown)),
            (gdk::Key::KP_Home, Some(NamedKey::Home)),
            (gdk::Key::KP_End, Some(NamedKey::End)),
            (gdk::Key::KP_9, None),
            (gdk::Key::Tab, None),
        ] {
            assert_eq!(named(key), name, "{key:?}");
        }
    }

    #[test]
    fn letter_keys_have_their_places_and_other_keys_none() {
        for (code, name) in [(24, "KeyQ"), (33, "KeyP"), (46, "KeyL"), (58, "KeyM")] {
            assert_eq!(place(code).as_deref(), Some(name));
        }
        for code in [0, 23, 34, 47, 59, u32::MAX] {
            assert_eq!(place(code), None, "{code}");
        }
    }
}
