// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Preference schema and sparse TOML storage (only non-default values are written).

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::appearance::{Colors, Mode, Tokens};
use crate::catalog::Catalog;
use crate::input::Wheel;
use crate::menu::give_access;
use crate::text::{Message, Text};
use crate::toolbox::TOOLS_ICON;
use crate::topics::{
    ColorEntry, ColorLook, PreferenceCategory, PreferenceEntry, PreferenceRange, PreferencesSearch,
    PreferencesState,
};

/// Typed preference value carried by [`crate::Command::PreferenceSet`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PreferenceValue {
    /// Integer value.
    Number(i64),
    /// String choice identifier.
    Choice(String),
    /// Boolean toggle.
    Switch(bool),
}

pub(crate) struct Choice {
    pub(crate) id: &'static str,
    name: Message,
}

impl Choice {
    pub(crate) const fn new(id: &'static str, name: Message) -> Self {
        Self { id, name }
    }
}

enum Kind {
    Color {
        among: Colors,
        default: &'static str,
    },
    Number {
        min: i64,
        max: i64,
        default: i64,
    },
    Switch {
        default: bool,
    },
}

struct Preference {
    /// Dot-separated `<section>.<name>` key in settings.toml.
    key: &'static str,
    kind: Kind,
    label: Message,
    /// What it does, where the label does not say it.
    description: Option<Message>,
}

struct Category {
    id: &'static str,
    name: Message,
    icon: &'static str,
    groups: &'static [&'static [Preference]],
}

/// Single source of truth for preferences UI layout, validation, and settings.toml keys.
static CATEGORIES: [Category; 3] = [
    Category {
        id: "appearance",
        name: Message::PreferenceCategoryAppearance {},
        icon: "palette",
        groups: &[
            &[Preference {
                key: "appearance.theme",
                kind: Kind::Color {
                    among: Colors::Themes,
                    default: "dark",
                },
                label: Message::PreferenceTheme {},
                description: None,
            }],
            &[Preference {
                key: "appearance.accent",
                kind: Kind::Color {
                    among: Colors::Accents,
                    default: "system",
                },
                label: Message::PreferenceAccent {},
                description: None,
            }],
        ],
    },
    // where the leading editors keep the wheel's role
    Category {
        id: "tools",
        name: Message::PreferenceCategoryTools {},
        icon: TOOLS_ICON,
        groups: &[&[Preference {
            key: "tools.wheel-zoom",
            kind: Kind::Switch { default: false },
            label: Message::PreferenceWheelZoom {},
            description: Some(Message::PreferenceWheelZoomAbout {}),
        }]],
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
            description: Some(Message::PreferenceMemoryLimitAbout {}),
        }]],
    },
];

fn every() -> impl Iterator<Item = &'static Preference> {
    CATEGORIES
        .iter()
        .flat_map(|category| category.groups)
        .copied()
        .flatten()
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    UnknownKey,
    OutOfRange,
}

/// The names that `entry` shows by its controls, with the places of their access letters.
fn lettered(entry: &mut PreferenceEntry) -> Vec<(&Text, &mut Option<usize>)> {
    match &mut entry.range {
        PreferenceRange::Color { colors } => {
            let shown = |color: &&mut ColorEntry| matches!(color.look, ColorLook::Windows(_));
            let shown = colors.iter_mut().filter(shown);
            shown
                .map(|color| (&color.name, &mut color.access))
                .collect()
        }
        _ => vec![(&entry.label, &mut entry.access)],
    }
}

fn find(key: &str) -> Option<&'static Preference> {
    every().find(|preference| preference.key == key)
}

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

/// Retains unknown TOML keys from other versions for round-trip preservation.
#[derive(Debug, Default)]
pub(crate) struct Preferences {
    table: Table,
}

impl Preferences {
    pub(crate) const fn from_table(table: Table) -> Self {
        Self { table }
    }

    pub(crate) const fn table(&self) -> &Table {
        &self.table
    }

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

    pub(crate) fn state(
        &self,
        catalog: &Catalog,
        tokens: &Tokens,
        platform: Mode,
    ) -> PreferencesState {
        let mode = tokens.mode(&self.theme(), platform);
        let categories = CATEGORIES
            .iter()
            .map(|category| {
                let entries = |group: &&[Preference]| -> Vec<PreferenceEntry> {
                    let entries = group.iter();
                    entries
                        .map(|preference| self.entry(preference, catalog, tokens, mode))
                        .collect()
                };
                let mut groups: Vec<_> = category.groups.iter().map(entries).collect();
                give_access(groups.iter_mut().flatten().flat_map(lettered));
                PreferenceCategory {
                    id: category.id.to_owned(),
                    name: catalog.text(&category.name),
                    icon: category.icon.to_owned(),
                    groups,
                }
            })
            .collect();
        PreferencesState {
            title: catalog.text(&Message::PreferencesTitle {}),
            search: PreferencesSearch {
                button: catalog.text(&Message::PreferencesSearch {}),
                placeholder: catalog.text(&Message::PreferencesSearchPlaceholder {}),
                no_results: catalog.text(&Message::PreferencesNoResults {}),
                no_results_hint: catalog.text(&Message::PreferencesNoResultsHint {}),
            },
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
            access: match preference.kind {
                Kind::Color { .. } => None,
                _ => catalog.access(&preference.label),
            },
            description: preference
                .description
                .as_ref()
                .map(|description| catalog.text(description)),
            range: match preference.kind {
                Kind::Color { among, .. } => PreferenceRange::Color {
                    colors: among
                        .choices()
                        .iter()
                        .map(|choice| ColorEntry {
                            id: choice.id.to_owned(),
                            name: catalog.text(&choice.name),
                            access: catalog.access(&choice.name),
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

    pub(crate) fn theme(&self) -> String {
        self.choice("appearance.theme")
    }

    pub(crate) fn accent(&self) -> String {
        self.choice("appearance.accent")
    }

    pub(crate) fn wheel(&self) -> Wheel {
        match self.value("tools.wheel-zoom") {
            Some(PreferenceValue::Switch(true)) => Wheel::Zooms,
            _ => Wheel::Scrolls,
        }
    }

    fn choice(&self, key: &str) -> String {
        match self.value(key) {
            Some(PreferenceValue::Choice(choice)) => choice,
            _ => String::new(),
        }
    }

    pub(crate) fn memory_limit(&self) -> u32 {
        match self.value("memory.limit") {
            Some(PreferenceValue::Number(percent)) => u32::try_from(percent).unwrap_or(0),
            _ => 0,
        }
    }

    /// Returns `Ok(true)` if the effective value changed.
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

    use super::{CATEGORIES, Mode, PreferenceValue, Preferences, Refusal, Tokens, every, lettered};
    use crate::catalog::Catalog;
    use crate::input::Wheel;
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
                    vec![vec!["appearance.theme"], vec!["appearance.accent"]]
                ),
                ("Tools", vec![vec!["tools.wheel-zoom"]]),
                ("Memory", vec![vec!["memory.limit"]]),
            ]
        );
    }

    #[test]
    fn each_name_by_a_control_of_a_page_has_a_letter_of_its_own() {
        for category in &state().categories {
            let mut entries = category.groups.concat();
            let shown = entries.iter_mut().flat_map(lettered);
            let letters = shown.map(|(name, access)| {
                let letter = name.as_str().chars().nth(access.unwrap());
                letter.unwrap().to_ascii_lowercase()
            });
            let letters: Vec<char> = letters.collect();
            let distinct: std::collections::BTreeSet<_> = letters.iter().collect();
            assert_eq!(distinct.len(), letters.len(), "{letters:?}");
        }
    }

    #[test]
    fn only_a_preference_its_name_does_not_explain_shows_its_description() {
        let state = state();
        let described: Vec<&str> = state
            .entries()
            .filter(|entry| entry.description.is_some())
            .map(|entry| entry.key.as_str())
            .collect();
        assert_eq!(described, ["tools.wheel-zoom", "memory.limit"]);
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
        assert_eq!(preferences.wheel(), Wheel::Scrolls);
        let on = PreferenceValue::Switch(true);
        assert_eq!(preferences.set("tools.wheel-zoom", on), Ok(true));
        assert_eq!(
            render(&PREFERENCES_FILE, preferences.table()),
            "version = 1\n\n[tools]\nwheel-zoom = true\n"
        );
        assert_eq!(preferences.wheel(), Wheel::Zooms);
        assert_eq!(
            preferences.set("tools.wheel-zoom", number(1)),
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
    fn a_search_finds_categories_by_their_names_and_what_they_hold() {
        let state = state();
        let found = |sought: &str| -> Vec<(String, Option<String>)> {
            let found = state.search(sought).into_iter();
            found
                .map(|found| {
                    let name = state.categories[found.place].name.as_str().to_owned();
                    let preference = found.preference.map(|text| text.as_str().to_owned());
                    (name, preference)
                })
                .collect()
        };
        assert_eq!(found("").len(), state.categories.len());
        assert_eq!(found(" MEMORY "), [("Memory".to_owned(), None)]);
        assert_eq!(
            found("accent"),
            [("Appearance".to_owned(), Some("Accent Color".to_owned()))]
        );
        assert_eq!(found("no such words"), []);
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
