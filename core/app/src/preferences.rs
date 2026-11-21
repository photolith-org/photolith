// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The preferences: one table defines each, and only values that differ
//! from the default are stored.

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::appearance::{ACCENTS, THEMES, Transparency};
use crate::catalog::Catalog;
use crate::text::Message;
use crate::topics::{
    ChoiceEntry, PreferenceArea, PreferenceEntry, PreferenceRange, PreferencesState,
};

/// A value of a preference, as a command carries it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PreferenceValue {
    /// A whole number.
    Number(i64),
    /// One of a fixed set of words.
    Choice(String),
    /// On or off.
    Switch(bool),
}

/// One value of a choice preference, with its name for the user.
pub(crate) struct Choice {
    pub(crate) id: &'static str,
    name: Message,
}

impl Choice {
    pub(crate) const fn new(id: &'static str, name: Message) -> Self {
        Self { id, name }
    }
}

/// What values a preference takes, and its default.
pub(crate) enum Kind {
    /// One of `choices`.
    Choice {
        choices: &'static [Choice],
        default: &'static str,
    },
    /// A whole number from `min` to `max`.
    Number { min: i64, max: i64, default: i64 },
    /// On or off.
    Switch { default: bool },
}

/// One preference.
pub(crate) struct Preference {
    /// Its key in the file: the area, a dot, then the name in the area.
    pub(crate) key: &'static str,
    pub(crate) kind: Kind,
    pub(crate) label: Message,
    pub(crate) description: Message,
}

/// Every preference. Adding one means adding its entry; the preferences
/// window and the export are made from this table.
pub(crate) static PREFERENCES: [Preference; 4] = [
    Preference {
        key: "appearance.theme",
        kind: Kind::Choice {
            choices: &THEMES,
            default: "dark",
        },
        label: Message::PreferenceTheme {},
        description: Message::PreferenceThemeAbout {},
    },
    Preference {
        key: "appearance.accent",
        kind: Kind::Choice {
            choices: &ACCENTS,
            default: "system",
        },
        label: Message::PreferenceAccent {},
        description: Message::PreferenceAccentAbout {},
    },
    Preference {
        key: "appearance.transparency",
        kind: Kind::Switch { default: false },
        label: Message::PreferenceTransparency {},
        description: Message::PreferenceTransparencyAbout {},
    },
    Preference {
        key: "memory.limit",
        kind: Kind::Number {
            min: 10,
            max: 90,
            default: 75,
        },
        label: Message::PreferenceMemoryLimit {},
        description: Message::PreferenceMemoryLimitAbout {},
    },
];

/// The areas, in the order a preferences window shows them: the part of a
/// key before its dot, and the area's name.
static AREAS: [(&str, Message); 2] = [
    ("appearance", Message::PreferenceAreaAppearance {}),
    ("memory", Message::PreferenceAreaMemory {}),
];

/// Why a preference could not be set.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    UnknownKey,
    OutOfRange,
}

fn find(key: &str) -> Option<&'static Preference> {
    PREFERENCES.iter().find(|preference| preference.key == key)
}

/// The area and the name of `key`.
fn split(key: &str) -> (&str, &str) {
    key.split_once('.').unwrap_or(("", key))
}

impl Preference {
    fn default(&self) -> PreferenceValue {
        match self.kind {
            Kind::Choice { default, .. } => PreferenceValue::Choice(default.to_owned()),
            Kind::Number { default, .. } => PreferenceValue::Number(default),
            Kind::Switch { default } => PreferenceValue::Switch(default),
        }
    }

    fn accepts(&self, value: &PreferenceValue) -> bool {
        match (&self.kind, value) {
            (Kind::Choice { choices, .. }, PreferenceValue::Choice(choice)) => {
                choices.iter().any(|offered| offered.id == choice)
            }
            (Kind::Number { min, max, .. }, PreferenceValue::Number(number)) => {
                (min..=max).contains(&number)
            }
            (Kind::Switch { .. }, PreferenceValue::Switch(_)) => true,
            _ => false,
        }
    }
}

fn from_toml(value: &Value) -> Option<PreferenceValue> {
    match value {
        Value::Integer(number) => Some(PreferenceValue::Number(*number)),
        Value::String(choice) => Some(PreferenceValue::Choice(choice.clone())),
        Value::Boolean(on) => Some(PreferenceValue::Switch(*on)),
        _ => None,
    }
}

fn to_toml(value: PreferenceValue) -> Value {
    match value {
        PreferenceValue::Number(number) => Value::Integer(number),
        PreferenceValue::Choice(choice) => Value::String(choice),
        PreferenceValue::Switch(on) => Value::Boolean(on),
    }
}

/// The user's preferences, together with every key of the file that this
/// build does not know.
#[derive(Debug, Default)]
pub(crate) struct Preferences {
    table: Table,
}

impl Preferences {
    pub(crate) const fn from_table(table: Table) -> Self {
        Self { table }
    }

    /// Everything to write back, unknown keys included.
    pub(crate) const fn table(&self) -> &Table {
        &self.table
    }

    /// The value of `key`: the stored one when it is valid, else the
    /// default. `None` for a key no preference has.
    pub(crate) fn value(&self, key: &str) -> Option<PreferenceValue> {
        let preference = find(key)?;
        let (area, name) = split(key);
        let stored = self
            .table
            .get(area)
            .and_then(Value::as_table)
            .and_then(|area| area.get(name));
        let valid = stored
            .and_then(from_toml)
            .filter(|value| preference.accepts(value));
        Some(valid.unwrap_or_else(|| preference.default()))
    }

    /// Every preference with its value, by area, in the words of
    /// `catalog`.
    pub(crate) fn state(&self, catalog: &Catalog) -> PreferencesState {
        let areas = AREAS
            .iter()
            .map(|(area, name)| PreferenceArea {
                name: catalog.text(name),
                preferences: PREFERENCES
                    .iter()
                    .filter(|preference| split(preference.key).0 == *area)
                    .map(|preference| self.entry(preference, catalog))
                    .collect(),
            })
            .collect();
        PreferencesState {
            title: catalog.text(&Message::PreferencesTitle {}),
            areas,
        }
    }

    fn entry(&self, preference: &Preference, catalog: &Catalog) -> PreferenceEntry {
        PreferenceEntry {
            key: preference.key.to_owned(),
            label: catalog.text(&preference.label),
            description: catalog.text(&preference.description),
            range: match preference.kind {
                Kind::Choice { choices, .. } => PreferenceRange::Choice {
                    choices: choices
                        .iter()
                        .map(|choice| ChoiceEntry {
                            id: choice.id.to_owned(),
                            name: catalog.text(&choice.name),
                        })
                        .collect(),
                },
                Kind::Number { min, max, .. } => PreferenceRange::Number { min, max },
                Kind::Switch { .. } => PreferenceRange::Switch,
            },
            value: self
                .value(preference.key)
                .unwrap_or_else(|| preference.default()),
        }
    }

    /// The interface theme's id.
    pub(crate) fn theme(&self) -> String {
        self.choice("appearance.theme")
    }

    /// The accent's id.
    pub(crate) fn accent(&self) -> String {
        self.choice("appearance.accent")
    }

    /// Whether the bars and panels over the canvas let it show through.
    pub(crate) fn transparency(&self) -> Transparency {
        match self.value("appearance.transparency") {
            Some(PreferenceValue::Switch(true)) => Transparency::On,
            _ => Transparency::Off,
        }
    }

    fn choice(&self, key: &str) -> String {
        match self.value(key) {
            Some(PreferenceValue::Choice(choice)) => choice,
            _ => String::new(),
        }
    }

    /// The share of the machine's memory the app may use, in percent.
    pub(crate) fn memory_limit(&self) -> u32 {
        match self.value("memory.limit") {
            Some(PreferenceValue::Number(percent)) => u32::try_from(percent).unwrap_or(0),
            _ => 0,
        }
    }

    /// Sets `key` to `value`. Returns whether anything changed.
    pub(crate) fn set(&mut self, key: &str, value: PreferenceValue) -> Result<bool, Refusal> {
        let preference = find(key).ok_or(Refusal::UnknownKey)?;
        if !preference.accepts(&value) {
            return Err(Refusal::OutOfRange);
        }
        if self.value(key).as_ref() == Some(&value) {
            return Ok(false);
        }
        let (area, name) = split(key);
        if value == preference.default() {
            if let Some(Value::Table(entries)) = self.table.get_mut(area) {
                entries.remove(name);
                if entries.is_empty() {
                    self.table.remove(area);
                }
            }
        } else {
            let entries = self
                .table
                .entry(area)
                .or_insert_with(|| Value::Table(Table::new()));
            if !entries.is_table() {
                *entries = Value::Table(Table::new());
            }
            if let Value::Table(entries) = entries {
                entries.insert(name.to_owned(), to_toml(value));
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::{AREAS, PREFERENCES, PreferenceValue, Preferences, Refusal, Transparency};
    use crate::catalog::Catalog;
    use crate::settings::{PREFERENCES_FILE, render};

    fn number(value: i64) -> PreferenceValue {
        PreferenceValue::Number(value)
    }

    #[test]
    fn every_key_is_a_known_area_and_a_name_and_every_default_is_accepted() {
        for preference in &PREFERENCES {
            let (area, name) = preference.key.split_once('.').unwrap();
            assert!(
                AREAS.iter().any(|(known, _)| *known == area)
                    && !name.is_empty()
                    && !name.contains('.'),
                "{}",
                preference.key
            );
            assert!(
                preference.accepts(&preference.default()),
                "{}",
                preference.key
            );
        }
    }

    #[test]
    fn the_window_shows_every_preference_once_in_its_area() {
        let state = Preferences::default().state(&Catalog::new(&[]));
        let names: Vec<&str> = state.areas.iter().map(|area| area.name.as_str()).collect();
        assert_eq!(names, ["Appearance", "Memory"]);
        let keys: Vec<&str> = state
            .areas
            .iter()
            .flat_map(|area| &area.preferences)
            .map(|entry| entry.key.as_str())
            .collect();
        let table: Vec<&str> = PREFERENCES
            .iter()
            .map(|preference| preference.key)
            .collect();
        assert_eq!(keys, table);
        assert_eq!(state.title.as_str(), "Preferences");
    }

    #[test]
    fn nothing_stored_means_the_default() {
        let preferences = Preferences::default();
        assert_eq!(preferences.value("memory.limit"), Some(number(75)));
        assert_eq!(
            preferences.value("appearance.theme"),
            Some(PreferenceValue::Choice("dark".to_owned()))
        );
        assert_eq!(preferences.value("memory.nothing"), None);
    }

    #[test]
    fn only_a_value_other_than_the_default_is_written() {
        let mut preferences = Preferences::default();
        assert_eq!(preferences.set("memory.limit", number(60)), Ok(true));
        assert_eq!(
            render(&PREFERENCES_FILE, preferences.table()),
            "version = 1\n\n[memory]\nlimit = 60\n"
        );
        assert_eq!(preferences.set("memory.limit", number(60)), Ok(false));
        assert_eq!(preferences.set("memory.limit", number(75)), Ok(true));
        assert_eq!(
            render(&PREFERENCES_FILE, preferences.table()),
            "version = 1\n"
        );
    }

    #[test]
    fn a_switch_is_stored_as_true_or_false() {
        let mut preferences = Preferences::default();
        assert_eq!(preferences.transparency(), Transparency::Off);
        let on = PreferenceValue::Switch(true);
        assert_eq!(preferences.set("appearance.transparency", on), Ok(true));
        assert_eq!(
            render(&PREFERENCES_FILE, preferences.table()),
            "version = 1\n\n[appearance]\ntransparency = true\n"
        );
        assert_eq!(preferences.transparency(), Transparency::On);
        assert_eq!(
            preferences.set("appearance.transparency", number(1)),
            Err(Refusal::OutOfRange)
        );
    }

    #[test]
    fn a_value_out_of_range_or_for_no_preference_is_refused() {
        let mut preferences = Preferences::default();
        assert_eq!(
            preferences.set("memory.limit", number(95)),
            Err(Refusal::OutOfRange)
        );
        assert_eq!(
            preferences.set("memory.limit", PreferenceValue::Choice("high".to_owned())),
            Err(Refusal::OutOfRange)
        );
        assert_eq!(
            preferences.set(
                "appearance.theme",
                PreferenceValue::Choice("neon".to_owned())
            ),
            Err(Refusal::OutOfRange)
        );
        assert_eq!(
            preferences.set("memory.speed", number(1)),
            Err(Refusal::UnknownKey)
        );
    }

    #[test]
    fn a_stored_value_that_is_not_valid_reads_as_the_default_and_is_kept() {
        let table = toml::from_str("[memory]\nlimit = 500\nfuture = true\n").unwrap();
        let mut preferences = Preferences::from_table(table);
        assert_eq!(preferences.value("memory.limit"), Some(number(75)));
        preferences.set("memory.limit", number(20)).unwrap();
        assert_eq!(
            render(&PREFERENCES_FILE, preferences.table()),
            "version = 1\n\n[memory]\nfuture = true\nlimit = 20\n"
        );
    }
}
