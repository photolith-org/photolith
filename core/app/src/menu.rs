// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The menu and its shortcuts, as data: each item says what to send now,
//! so a UI only builds its own native menu from it and sends.

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::command::{Command, DocumentId, ZoomChange};
use crate::text::{Message, Text};

/// A key combination. `key` uses the common key names: `o`, `plus`,
/// `equal`, `minus`, `0`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chord {
    /// Control, or Command where that is the platform's primary modifier.
    pub primary: bool,
    /// Shift.
    pub shift: bool,
    /// Alt, or Option.
    pub alt: bool,
    /// The key.
    pub key: String,
}

/// Something an item needs from the user before its command can be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ask {
    /// A file to open; then send `document.open` with it.
    FileToOpen,
}

/// The menu, in sections.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MenuState {
    /// The menu's own name, for its button.
    pub name: Text,
    /// Groups of items, in order.
    pub sections: Vec<Vec<MenuItem>>,
}

/// One menu item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuItem {
    /// Stable, for the UI's own action names.
    pub id: String,
    /// What it says.
    pub name: Text,
    /// Its shortcuts, the first one shown.
    pub shortcuts: Vec<Chord>,
    /// Whether it can be used now.
    pub enabled: bool,
    /// What to send when it is chosen, when nothing must be asked first.
    pub command: Option<Command>,
    /// What to ask the user first, instead.
    pub ask: Option<Ask>,
}

/// What an item does.
#[derive(Clone, Copy)]
enum Does {
    Open,
    Close,
    ZoomIn,
    ZoomOut,
    Fit,
    ActualSize,
}

impl Does {
    /// The command for the document shown, if it needs one and there is one.
    fn command(self, active: Option<DocumentId>) -> Option<Command> {
        let document = active?;
        // keyboard zoom keeps the view's center where it is
        let zoom = |change| Command::ViewZoom {
            document,
            change,
            anchor: None,
        };
        Some(match self {
            Self::Open => return None,
            Self::Close => Command::DocumentClose { document },
            Self::ZoomIn => zoom(ZoomChange::StepIn),
            Self::ZoomOut => zoom(ZoomChange::StepOut),
            Self::Fit => Command::ViewFit { document },
            Self::ActualSize => Command::ViewActualSize { document },
        })
    }
}

/// One menu row: id, name, shortcut keys (each with the primary modifier),
/// what it does. The shortcuts are the usual ones of image editors.
type Row = (&'static str, Message, &'static [&'static str], Does);

/// Opening and closing.
const FILE: &[Row] = &[
    ("open", Message::MenuOpen {}, &["o"], Does::Open),
    ("close", Message::MenuClose {}, &["w"], Does::Close),
];

/// The zoom commands, also offered by the status bar's zoom control.
const ZOOM: &[Row] = &[
    (
        "zoom-in",
        Message::MenuZoomIn {},
        &["plus", "equal"],
        Does::ZoomIn,
    ),
    (
        "zoom-out",
        Message::MenuZoomOut {},
        &["minus"],
        Does::ZoomOut,
    ),
    ("fit", Message::MenuFit {}, &["0"], Does::Fit),
    (
        "actual-size",
        Message::MenuActualSize {},
        &["1"],
        Does::ActualSize,
    ),
];

/// The menu's sections, in order. Adding an item means adding its row.
const MENU: [&[Row]; 2] = [FILE, ZOOM];

/// The menu with `active` as the document shown.
pub(crate) fn menu(active: Option<DocumentId>, catalog: &Catalog) -> MenuState {
    MenuState {
        name: catalog.text(&Message::MenuMain {}),
        sections: MENU
            .iter()
            .map(|section| items(section, active, catalog))
            .collect(),
    }
}

/// The zoom items with `active` as the document shown.
pub(crate) fn zoom_items(active: Option<DocumentId>, catalog: &Catalog) -> Vec<MenuItem> {
    items(ZOOM, active, catalog)
}

fn items(section: &[Row], active: Option<DocumentId>, catalog: &Catalog) -> Vec<MenuItem> {
    section
        .iter()
        .map(|(id, name, shortcuts, does)| {
            let ask = matches!(does, Does::Open).then_some(Ask::FileToOpen);
            let command = does.command(active);
            MenuItem {
                id: (*id).to_owned(),
                name: catalog.text(name),
                shortcuts: shortcuts
                    .iter()
                    .map(|key| Chord {
                        primary: true,
                        shift: false,
                        alt: false,
                        key: (*key).to_owned(),
                    })
                    .collect(),
                enabled: ask.is_some() || command.is_some(),
                command,
                ask,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Ask, menu};
    use crate::catalog::Catalog;
    use crate::command::{Command, DocumentId, ZoomChange};

    #[test]
    fn with_nothing_open_only_open_is_enabled_and_it_asks_for_a_file() {
        let state = menu(None, &Catalog::new(&[]));
        let items: Vec<_> = state.sections.iter().flatten().collect();
        assert_eq!(items[0].ask, Some(Ask::FileToOpen));
        assert!(items[0].enabled);
        assert!(
            items
                .iter()
                .skip(1)
                .all(|item| !item.enabled && item.command.is_none())
        );
    }

    #[test]
    fn items_carry_the_command_for_the_document_shown() {
        let state = menu(Some(DocumentId(4)), &Catalog::new(&[]));
        let zoom_in = state.sections[1]
            .iter()
            .find(|item| item.id == "zoom-in")
            .unwrap();
        assert_eq!(
            zoom_in.command,
            Some(Command::ViewZoom {
                document: DocumentId(4),
                change: ZoomChange::StepIn,
                anchor: None,
            })
        );
        assert_eq!(zoom_in.shortcuts.len(), 2);
        assert_eq!(zoom_in.name.as_str(), "Zoom In");
    }

    #[test]
    fn no_two_items_share_a_shortcut_or_an_id() {
        let state = menu(None, &Catalog::new(&[]));
        let items: Vec<_> = state.sections.iter().flatten().collect();
        let mut ids: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
        let mut chords: Vec<_> = items
            .iter()
            .flat_map(|item| item.shortcuts.clone())
            .map(|chord| format!("{chord:?}"))
            .collect();
        let (id_count, chord_count) = (ids.len(), chords.len());
        ids.sort_unstable();
        ids.dedup();
        chords.sort();
        chords.dedup();
        assert_eq!((ids.len(), chords.len()), (id_count, chord_count));
    }
}
