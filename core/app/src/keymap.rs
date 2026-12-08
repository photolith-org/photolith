// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Keys the document answers to that no menu item lists, as data.

use crate::command::{Command, Corner, DocumentId, StepSize, Toward};
use crate::input::{KeyPress, Modifiers, NamedKey};

/// What a key does to the active document's view.
#[derive(Clone, Copy)]
enum Does {
    Step(Toward, StepSize),
    Show(Corner),
}

const fn held(primary: bool, shift: bool) -> Modifiers {
    Modifiers {
        primary,
        shift,
        alt: false,
    }
}

/// The leading editors' page keys, Home and End (`docs/behavior.md` section 6): Ctrl turns a page
/// key's step sideways, and Shift makes it small.
const KEYS: [(NamedKey, Modifiers, Does); 10] = [
    (
        NamedKey::PageUp,
        held(false, false),
        Does::Step(Toward::Up, StepSize::Screenful),
    ),
    (
        NamedKey::PageDown,
        held(false, false),
        Does::Step(Toward::Down, StepSize::Screenful),
    ),
    (
        NamedKey::PageUp,
        held(false, true),
        Does::Step(Toward::Up, StepSize::Small),
    ),
    (
        NamedKey::PageDown,
        held(false, true),
        Does::Step(Toward::Down, StepSize::Small),
    ),
    (
        NamedKey::PageUp,
        held(true, false),
        Does::Step(Toward::Left, StepSize::Screenful),
    ),
    (
        NamedKey::PageDown,
        held(true, false),
        Does::Step(Toward::Right, StepSize::Screenful),
    ),
    (
        NamedKey::PageUp,
        held(true, true),
        Does::Step(Toward::Left, StepSize::Small),
    ),
    (
        NamedKey::PageDown,
        held(true, true),
        Does::Step(Toward::Right, StepSize::Small),
    ),
    (
        NamedKey::Home,
        held(false, false),
        Does::Show(Corner::TopLeft),
    ),
    (
        NamedKey::End,
        held(false, false),
        Does::Show(Corner::BottomRight),
    ),
];

impl KeyPress {
    /// Whether the document answers this key with a command of its own. While the document has
    /// the keyboard, an interface keeps such a key from the widgets around it.
    #[must_use]
    pub fn answered_by_document(&self) -> bool {
        does(self).is_some()
    }
}

fn does(pressed: &KeyPress) -> Option<Does> {
    let named = pressed.named?;
    KEYS.iter()
        .find(|(key, modifiers, _)| *key == named && *modifiers == pressed.modifiers)
        .map(|(.., does)| *does)
}

/// The command `pressed` sends to `document`, if its key and modifiers have one; a held key's
/// repeats send it again.
pub(crate) fn command(pressed: &KeyPress, document: DocumentId) -> Option<Command> {
    Some(match does(pressed)? {
        Does::Step(toward, size) => Command::ViewStep {
            document,
            toward,
            size,
        },
        Does::Show(corner) => Command::ViewCorner { document, corner },
    })
}

#[cfg(test)]
mod tests {
    use crate::input::{KeyLayout, KeyPress, Modifiers, NamedKey};

    fn press(named: Option<NamedKey>, primary: bool, shift: bool, alt: bool) -> KeyPress {
        KeyPress {
            typed: None,
            layout: KeyLayout::Latin,
            place: None,
            named,
            modifiers: Modifiers {
                primary,
                shift,
                alt,
            },
            repeated: false,
        }
    }

    #[test]
    fn the_document_answers_only_its_keys_with_their_exact_modifiers() {
        let page_down = Some(NamedKey::PageDown);
        let home = Some(NamedKey::Home);
        for (pressed, answered) in [
            (press(page_down, false, false, false), true),
            (press(page_down, true, true, false), true),
            (press(page_down, false, false, true), false),
            (press(home, false, false, false), true),
            (press(home, true, false, false), false),
            (press(None, false, false, false), false),
        ] {
            assert_eq!(pressed.answered_by_document(), answered, "{pressed:?}");
        }
    }
}
