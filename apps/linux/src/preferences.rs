// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The preferences window, made from the core's table: a group per area, a
//! row per preference, a choice as a combo row and a number as a spin row.
//! A change is sent as a command; the rows show what the core publishes
//! back.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use photolith::{Command, PreferenceEntry, PreferenceRange, PreferenceValue, PreferencesState};

use crate::bridge;

/// A row and what it sets.
struct Row {
    key: String,
    widget: Widget,
}

enum Widget {
    /// A choice, and the values in the order it lists them.
    Choice(adw::ComboRow, Vec<String>),
    Number(adw::SpinRow),
    Switch(adw::SwitchRow),
}

/// The window while it is shown.
struct Shown {
    dialog: adw::PreferencesDialog,
    rows: Vec<Row>,
}

#[derive(Default)]
pub(crate) struct Preferences {
    /// The preferences as last published; a row sends only what differs.
    state: Rc<RefCell<PreferencesState>>,
    shown: Rc<RefCell<Option<Shown>>>,
}

impl Preferences {
    /// Shows the window over `parent`.
    pub(crate) fn present(&self, parent: &impl IsA<gtk::Widget>) {
        if let Some(shown) = self.shown.borrow().as_ref() {
            shown.dialog.present(Some(parent));
            return;
        }
        let dialog = adw::PreferencesDialog::new();
        let rows = self.fill(&dialog);
        let shown = Rc::downgrade(&self.shown);
        dialog.connect_closed(move |_| {
            if let Some(shown) = shown.upgrade() {
                shown.replace(None);
            }
        });
        dialog.present(Some(parent));
        self.shown.replace(Some(Shown { dialog, rows }));
    }

    /// Brings the window, if shown, up to `state`: the values in place, so
    /// focus stays, or every row anew when the words changed.
    pub(crate) fn show(&self, state: &PreferencesState) {
        let words_changed = words(&self.state.borrow()) != words(state);
        self.state.replace(state.clone());
        let mut shown = self.shown.borrow_mut();
        let Some(shown) = shown.as_mut() else {
            return;
        };
        if words_changed {
            if let Some(page) = shown.dialog.visible_page() {
                shown.dialog.remove(&page);
            }
            shown.rows = self.fill(&shown.dialog);
            return;
        }
        for row in &shown.rows {
            let value = state
                .areas
                .iter()
                .flat_map(|area| &area.preferences)
                .find(|entry| entry.key == row.key)
                .map(|entry| &entry.value);
            match (&row.widget, value) {
                (Widget::Choice(combo, ids), Some(PreferenceValue::Choice(id))) => {
                    if let Some(index) = position(ids, id) {
                        combo.set_selected(index);
                    }
                }
                (Widget::Number(spin), Some(PreferenceValue::Number(number))) => {
                    spin.set_value(real(*number));
                }
                (Widget::Switch(switch), Some(PreferenceValue::Switch(on))) => {
                    switch.set_active(*on);
                }
                _ => {}
            }
        }
    }

    /// Puts the preferences as last published into `dialog`.
    fn fill(&self, dialog: &adw::PreferencesDialog) -> Vec<Row> {
        let state = self.state.borrow();
        dialog.set_title(state.title.as_str());
        let page = adw::PreferencesPage::new();
        let mut rows = Vec::new();
        for area in &state.areas {
            let group = adw::PreferencesGroup::builder()
                .title(area.name.as_str())
                .build();
            for entry in &area.preferences {
                let row = self.row(entry);
                match &row.widget {
                    Widget::Choice(combo, _) => group.add(combo),
                    Widget::Number(spin) => group.add(spin),
                    Widget::Switch(switch) => group.add(switch),
                }
                rows.push(row);
            }
            page.add(&group);
        }
        dialog.add(&page);
        rows
    }

    /// The row for `entry`, sending what the user sets in it.
    fn row(&self, entry: &PreferenceEntry) -> Row {
        let key = entry.key.clone();
        let widget = match (&entry.range, &entry.value) {
            (PreferenceRange::Choice { choices }, value) => {
                let names: Vec<&str> = choices.iter().map(|choice| choice.name.as_str()).collect();
                let ids: Vec<String> = choices.iter().map(|choice| choice.id.clone()).collect();
                let combo = adw::ComboRow::builder()
                    .title(entry.label.as_str())
                    .subtitle(entry.description.as_str())
                    .model(&gtk::StringList::new(&names))
                    .build();
                if let PreferenceValue::Choice(id) = value
                    && let Some(index) = position(&ids, id)
                {
                    combo.set_selected(index);
                }
                let (offered, sent, published) = (ids.clone(), key.clone(), Rc::clone(&self.state));
                combo.connect_selected_notify(move |combo| {
                    let chosen = usize::try_from(combo.selected())
                        .ok()
                        .and_then(|index| offered.get(index));
                    if let Some(id) = chosen {
                        set(&published, &sent, PreferenceValue::Choice(id.clone()));
                    }
                });
                Widget::Choice(combo, ids)
            }
            (PreferenceRange::Number { min, max }, value) => {
                let spin = adw::SpinRow::with_range(real(*min), real(*max), 1.0);
                spin.set_title(entry.label.as_str());
                spin.set_subtitle(entry.description.as_str());
                if let PreferenceValue::Number(number) = value {
                    spin.set_value(real(*number));
                }
                let (sent, published) = (key.clone(), Rc::clone(&self.state));
                spin.connect_value_notify(move |spin| {
                    let number = PreferenceValue::Number(whole(spin.value()));
                    set(&published, &sent, number);
                });
                Widget::Number(spin)
            }
            (PreferenceRange::Switch, value) => {
                let switch = adw::SwitchRow::builder()
                    .title(entry.label.as_str())
                    .subtitle(entry.description.as_str())
                    .active(*value == PreferenceValue::Switch(true))
                    .build();
                let (sent, published) = (key.clone(), Rc::clone(&self.state));
                switch.connect_active_notify(move |switch| {
                    set(
                        &published,
                        &sent,
                        PreferenceValue::Switch(switch.is_active()),
                    );
                });
                Widget::Switch(switch)
            }
        };
        Row { key, widget }
    }
}

/// Sends `value` for `key` unless it is what the core last published, as
/// when a row is brought up to date.
fn set(published: &RefCell<PreferencesState>, key: &str, value: PreferenceValue) {
    let unchanged = published
        .borrow()
        .areas
        .iter()
        .flat_map(|area| &area.preferences)
        .any(|entry| entry.key == key && entry.value == value);
    if !unchanged {
        bridge::send(Command::PreferenceSet {
            key: key.to_owned(),
            value,
        });
    }
}

/// `state` without its values: what a row's words and choices come from.
fn words(state: &PreferencesState) -> PreferencesState {
    let mut words = state.clone();
    for entry in words
        .areas
        .iter_mut()
        .flat_map(|area| &mut area.preferences)
    {
        entry.value = PreferenceValue::Number(0);
    }
    words
}

/// Where `id` is among `ids`, as a combo row counts.
fn position(ids: &[String], id: &str) -> Option<u32> {
    ids.iter()
        .position(|known| known == id)
        .and_then(|index| u32::try_from(index).ok())
}

/// A preference's whole number as a spin row holds it.
#[expect(
    clippy::cast_precision_loss,
    reason = "preference ranges are small whole numbers"
)]
fn real(number: i64) -> f64 {
    number as f64
}

/// A spin row's value as the whole number it shows.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a spin row holds a preference's small range"
)]
fn whole(value: f64) -> i64 {
    value.round() as i64
}
