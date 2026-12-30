// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Preference, appearance, and platform environment handlers.

use super::Application;
use crate::appearance::{Contrast, Mode};
use crate::budget;
use crate::catalog::Catalog;
use crate::command::Environment;
use crate::preferences::{PreferenceValue, Refusal};
use crate::topics::{JobState, Rejection};

impl Application {
    pub(super) fn set_preference(
        &mut self,
        key: &str,
        value: PreferenceValue,
    ) -> Result<(), Rejection> {
        let key = key.to_owned();
        let changed = self
            .preferences
            .set(&key, value)
            .map_err(|refusal| match refusal {
                Refusal::UnknownKey => Rejection::UnknownPreference { key: key.clone() },
                Refusal::OutOfRange => Rejection::BadPreferenceValue { key: key.clone() },
            })?;
        if changed {
            self.budget
                .set_limit(budget::share(self.memory, self.preferences.memory_limit()));
            // the next frame trims the reduced levels to a lower limit's cap
            if let Some(open) = self.active.and_then(|active| self.find_mut(active)) {
                open.dirty = true;
            }
            self.publish_preferences();
            if key.starts_with("appearance.") {
                self.publish_appearance();
            }
            let save = self
                .preferences_saver
                .save(self.preferences.table(), &self.store);
            self.write(save);
        }
        Ok(())
    }

    pub(super) fn publish_preferences(&self) {
        self.board.publish_preferences(self.preferences.state(
            &self.catalog,
            &self.tokens,
            self.platform(),
        ));
    }

    pub(super) fn environment(&mut self, environment: &Environment) {
        if environment.direction != self.direction {
            self.direction = environment.direction;
            self.publish_layout();
        }
        let contrast = Contrast::from(environment);
        let mode_changed = environment.dark != self.platform_dark;
        if mode_changed || contrast != self.contrast {
            (self.platform_dark, self.contrast) = (environment.dark, contrast);
            self.publish_appearance();
        }
        if mode_changed {
            // Accent preview swatches depend on the resolved light/dark mode.
            self.publish_preferences();
        }
        if environment.languages == self.languages {
            return;
        }
        self.languages.clone_from(&environment.languages);
        let languages: Vec<&str> = self.languages.iter().map(String::as_str).collect();
        self.catalog = Catalog::new(&languages);
        for job in &mut self.jobs {
            job.entry.label = self.catalog.text(&job.label);
            let said = job.said.as_ref().map(|message| self.catalog.text(message));
            match (&mut job.entry.state, said) {
                (JobState::Preparing { stage } | JobState::Running { stage, .. }, Some(said)) => {
                    *stage = said;
                }
                (JobState::Failed { reason }, Some(said)) => *reason = said,
                _ => {}
            }
        }
        for (entry, message) in &mut self.notices {
            entry.text = self.catalog.text(message);
        }
        self.publish_documents();
        self.publish_jobs();
        self.publish_notices();
        self.publish_commands();
        self.publish_preferences();
        self.publish_layout();
        self.publish_tools();
        self.publish_window();
    }

    const fn platform(&self) -> Mode {
        if self.platform_dark {
            Mode::Dark
        } else {
            Mode::Light
        }
    }

    pub(super) fn publish_appearance(&self) {
        let state = self.tokens.state(
            &self.preferences.theme(),
            &self.preferences.accent(),
            self.platform(),
            self.contrast,
        );
        self.board.publish_appearance(state);
    }
}
