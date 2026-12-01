// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The preferences: one table defines each, and only values that differ
//! from the default are stored.

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::appearance::{Colors, Mode, Tokens, Transparency};
use crate::catalog::Catalog;
use crate::text::Message;
use crate::topics::{
    ColorEntry, PreferenceCategory, PreferenceEntry, PreferenceRange, PreferencesState,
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

/// One value to choose from, with its name for the user.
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
enum Kind {
    /// One of `among`.
    Color {
        among: Colors,
        default: &'static str,
    },
    /// A whole number from `min` to `max`.
    Number { min: i64, max: i64, default: i64 },
    /// On or off.
    Switch { default: bool },
}

/// What explains a preference to the user.
#[derive(Clone, Copy)]
enum Explained {
    /// Its name says it all.
    ByName,
    /// Its description, shown under its name.
    ByDescription,
}

/// One preference.
struct Preference {
    /// Its key in the file: the area, a dot, then the name in the area.
    key: &'static str,
    kind: Kind,
    label: Message,
    /// One short sentence.
    description: Message,
    explained: Explained,
}

/// A category of preferences, one entry of a preferences window's sidebar.
struct Category {
    id: &'static str,
    name: Message,
    /// Its icon in the project's set.
    icon: &'static str,
    /// Its preferences, in groups of those that belong together.
    groups: &'static [&'static [Preference]],
}

/// Every preference, where a preferences window shows it. Adding one means
/// adding its entry in its place; the window and the export are made from
/// this table.
static CATEGORIES: [Category; 2] = [
    Category {
        id: "appearance",
        name: Message::PreferenceCategoryAppearance {},
        icon: "palette",
        groups: &[
            &[
                Preference {
                    key: "appearance.theme",
                    kind: Kind::Color {
                        among: Colors::Themes,
                        default: "dark",
                    },
                    label: Message::PreferenceTheme {},
                    description: Message::PreferenceThemeAbout {},
                    explained: Explained::ByName,
                },
                Preference {
                    key: "appearance.accent",
                    kind: Kind::Color {
                        among: Colors::Accents,
                        default: "system",
                    },
                    label: Message::PreferenceAccent {},
                    description: Message::PreferenceAccentAbout {},
                    explained: Explained::ByName,
                },
            ],
            &[Preference {
                key: "appearance.transparency",
                kind: Kind::Switch { default: false },
                label: Message::PreferenceTransparency {},
                description: Message::PreferenceTransparencyAbout {},
                explained: Explained::ByDescription,
            }],
        ],
    },
    Category {
        id: "memory",
        name: Message::PreferenceCategoryMemory {},
        icon: "memory-stick",
        groups: &[&[Preference {
            key: "memory.limit",
            kind: Kind::Number {
                min: 10,
                max: 90,
                default: 75,
            },
            label: Message::PreferenceMemoryLimit {},
            description: Message::PreferenceMemoryLimitAbout {},
            explained: Explained::ByDescription,
        }]],
    },
];

/// Every preference, in the table's order.
fn every() -> impl Iterator<Item = &'static Preference> {
    CATEGORIES
        .iter()
        .flat_map(|category| category.groups)
        .copied()
        .flatten()
}

/// Why a preference could not be set.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    UnknownKey,
    OutOfRange,
}

fn find(key: &str) -> Option<&'static Preference> {
    every().find(|preference| preference.key == key)
}

/// The area and the name of `key`.
fn split(key: &str) -> (&str, &str) {
    key.split_once('.').unwrap_or(("", key))
}

impl Preference {
    fn default(&self) -> PreferenceValue {
        match self.kind {
            Kind::Color { default, .. } => PreferenceValue::Choice(default.to_owned()),
            Kind::Number { default, .. } => PreferenceValue::Number(default),
            Kind::Switch { default } => PreferenceValue::Switch(default),
        }
    }

    fn accepts(&self, value: &PreferenceValue) -> bool {
        match (&self.kind, value) {
            (Kind::Color { among, .. }, PreferenceValue::Choice(id)) => {
                among.choices().iter().any(|offered| offered.id == id)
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

    /// Every preference with its value, by category, in the words of
    /// `catalog`. The colors offered look as `tokens` have them, accents in
    /// the shade for the mode in use; `platform` is the system's own mode.
    pub(crate) fn state(
        &self,
        catalog: &Catalog,
        tokens: &Tokens,
        platform: Mode,
    ) -> PreferencesState {
        let mode = tokens.mode(&self.theme(), platform);
        let categories = CATEGORIES
            .iter()
            .map(|category| PreferenceCategory {
                id: category.id.to_owned(),
                name: catalog.text(&category.name),
                icon: category.icon.to_owned(),
                groups: category
                    .groups
                    .iter()
                    .map(|group| {
                        group
                            .iter()
                            .map(|preference| self.entry(preference, catalog, tokens, mode))
                            .collect()
                    })
                    .collect(),
            })
            .collect();
        PreferencesState {
            title: catalog.text(&Message::PreferencesTitle {}),
            categories,
        }
    }

    fn entry(
        &self,
        preference: &Preference,
        catalog: &Catalog,
        tokens: &Tokens,
        mode: Mode,
    ) -> PreferenceEntry {
        PreferenceEntry {
            key: preference.key.to_owned(),
            label: catalog.text(&preference.label),
            description: match preference.explained {
                Explained::ByName => None,
                Explained::ByDescription => Some(catalog.text(&preference.description)),
            },
            range: match preference.kind {
                Kind::Color { among, .. } => PreferenceRange::Color {
                    colors: among
                        .choices()
                        .iter()
                        .map(|choice| ColorEntry {
                            id: choice.id.to_owned(),
                            name: catalog.text(&choice.name),
                            look: tokens.look(among, choice.id, mode),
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
    use std::collections::HashSet;

    use super::{
        CATEGORIES, Mode, PreferenceValue, Preferences, Refusal, Tokens, Transparency, every,
    };
    use crate::catalog::Catalog;
    use crate::settings::{PREFERENCES_FILE, render};
    use crate::topics::PreferencesState;

    fn number(value: i64) -> PreferenceValue {
        PreferenceValue::Number(value)
    }

    fn state() -> PreferencesState {
        Preferences::default().state(&Catalog::new(&[]), &Tokens::compiled(), Mode::Dark)
    }

    #[test]
    fn every_key_is_an_area_and_a_name_once_and_every_default_is_accepted() {
        let mut keys = HashSet::new();
        for preference in every() {
            let (area, name) = preference.key.split_once('.').unwrap();
            assert!(
                !area.is_empty() && !name.is_empty() && !name.contains('.'),
                "{}",
                preference.key
            );
            assert!(keys.insert(preference.key), "{} twice", preference.key);
            assert!(
                preference.accepts(&preference.default()),
                "{}",
                preference.key
            );
        }
    }

    #[test]
    fn the_window_lists_the_categories_with_their_preferences_in_groups() {
        let state = state();
        assert_eq!(state.title.as_str(), "Preferences");
        let shown: Vec<(&str, Vec<Vec<&str>>)> = state
            .categories
            .iter()
            .map(|category| {
                let groups = category
                    .groups
                    .iter()
                    .map(|group| group.iter().map(|entry| entry.key.as_str()).collect())
                    .collect();
                (category.name.as_str(), groups)
            })
            .collect();
        assert_eq!(
            shown,
            [
                (
                    "Appearance",
                    vec![
                        vec!["appearance.theme", "appearance.accent"],
                        vec!["appearance.transparency"]
                    ]
                ),
                ("Memory", vec![vec!["memory.limit"]]),
            ]
        );
    }

    #[test]
    fn only_a_preference_its_name_does_not_explain_shows_its_description() {
        let state = state();
        let described: Vec<&str> = state
            .entries()
            .filter(|entry| entry.description.is_some())
            .map(|entry| entry.key.as_str())
            .collect();
        assert_eq!(described, ["appearance.transparency", "memory.limit"]);
    }

    #[test]
    fn every_category_icon_is_in_the_projects_set() {
        let manifest: toml::Table = include_str!("../../../design/icons/manifest.toml")
            .parse()
            .unwrap();
        for category in &CATEGORIES {
            assert!(
                manifest["icons"].get(category.icon).is_some(),
                "{}",
                category.icon
            );
        }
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
