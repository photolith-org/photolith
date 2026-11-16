// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The platform services kept in memory, for tests and for hosts that have
//! nothing better: everything is lost when the app ends.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::command::FileToken;
use crate::services::{Clock, Files, LogSink, Place, Store};

/// Files held in memory, named by their tokens. The name shown for a file
/// is the part of its token after the last `/`.
#[derive(Debug, Default)]
pub struct MemoryFiles(Mutex<HashMap<String, Vec<u8>>>);

impl MemoryFiles {
    /// Stores `content` under `token`, replacing what was there.
    pub fn insert(&self, token: &str, content: Vec<u8>) {
        let mut files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        files.insert(token.to_owned(), content);
    }
}

impl Files for MemoryFiles {
    fn read(&self, file: &FileToken) -> Result<Vec<u8>, String> {
        let files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        files
            .get(&file.0)
            .cloned()
            .ok_or_else(|| format!("there is no file `{}`", file.0))
    }

    fn name(&self, file: &FileToken) -> String {
        file.0.rsplit('/').next().unwrap_or_default().to_owned()
    }
}

/// The app's own files, held in memory.
#[derive(Debug, Default)]
pub struct MemoryStore(Mutex<BTreeMap<(Place, String), Vec<u8>>>);

impl Store for MemoryStore {
    fn read(&self, place: Place, name: &str) -> Result<Option<Vec<u8>>, String> {
        let files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(files.get(&(place, name.to_owned())).cloned())
    }

    fn replace(&self, place: Place, name: &str, content: &[u8]) -> Result<(), String> {
        let mut files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        files.insert((place, name.to_owned()), content.to_vec());
        Ok(())
    }
}

/// A clock that moves only when told to.
#[derive(Debug, Default)]
pub struct ManualClock(Mutex<Duration>);

impl ManualClock {
    /// Moves the clock forward by `step`.
    pub fn advance(&self, step: Duration) {
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *now += step;
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Duration {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Log lines kept in memory.
#[derive(Debug, Default)]
pub struct MemoryLog(Mutex<Vec<String>>);

impl MemoryLog {
    /// Every line so far.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl LogSink for MemoryLog {
    fn append(&self, line: &str) {
        let mut lines = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        lines.push(line.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{ManualClock, MemoryFiles, MemoryStore};
    use crate::command::FileToken;
    use crate::services::{Clock, Files, Place, Store};

    #[test]
    fn a_file_reads_back_and_is_named_by_the_end_of_its_token() {
        let files = MemoryFiles::default();
        files.insert("/pictures/sea.png", vec![1, 2]);
        let token = FileToken("/pictures/sea.png".to_owned());
        assert_eq!(files.read(&token), Ok(vec![1, 2]));
        assert_eq!(files.name(&token), "sea.png");
        assert!(files.read(&FileToken("/missing".to_owned())).is_err());
    }

    #[test]
    fn the_store_keeps_places_apart() {
        let store = MemoryStore::default();
        store.replace(Place::Config, "settings.toml", b"a").unwrap();
        store.replace(Place::State, "settings.toml", b"b").unwrap();
        assert_eq!(
            store.read(Place::Config, "settings.toml"),
            Ok(Some(b"a".to_vec()))
        );
        assert_eq!(
            store.read(Place::State, "settings.toml"),
            Ok(Some(b"b".to_vec()))
        );
        assert_eq!(store.read(Place::Cache, "settings.toml"), Ok(None));
    }

    #[test]
    fn a_manual_clock_moves_only_when_told() {
        let clock = ManualClock::default();
        assert_eq!(clock.now(), Duration::ZERO);
        clock.advance(Duration::from_millis(3));
        assert_eq!(clock.now(), Duration::from_millis(3));
    }
}
