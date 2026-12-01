// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's settings files: readable TOML with a version, migrated on
//! reading, and keys this build does not know kept as they are.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use toml::{Table, Value};

use crate::services::{Place, Store};
use crate::workspace;

/// One kind of settings file.
pub(crate) struct FileKind {
    /// The file's name in its place.
    pub(crate) name: &'static str,
    pub(crate) place: Place,
    /// Each turns the table of one version into the next: the first turns
    /// version 1 into 2, and so on. The current version is one more than
    /// their number.
    pub(crate) migrations: &'static [fn(&mut Table)],
    /// Fails, saying why, for a table of the current version that cannot be
    /// used, which makes the file a damaged one.
    pub(crate) check: fn(&Table) -> Result<(), String>,
}

impl FileKind {
    pub(crate) fn version(&self) -> i64 {
        i64::try_from(self.migrations.len()).map_or(i64::MAX, |count| count + 1)
    }
}

/// The preferences: choices the user made.
pub(crate) static PREFERENCES_FILE: FileKind = FileKind {
    name: "settings.toml",
    place: Place::Config,
    migrations: &[],
    // a value that is not valid reads as its default
    check: |_| Ok(()),
};

/// Where the tools and panels stand. Anything new it can name, such as a
/// panel, raises its version, so that an older build leaves it alone.
pub(crate) static WORKSPACE_FILE: FileKind = FileKind {
    name: "workspace.toml",
    place: Place::Config,
    migrations: &[],
    check: workspace::file::check,
};

/// What describes this machine: the sizes of the dock's parts.
pub(crate) static STATE_FILE: FileKind = FileKind {
    name: "state.toml",
    place: Place::State,
    migrations: &[],
    // a size that is not valid is left out
    check: |_| Ok(()),
};

/// The key that holds a file's version.
const VERSION: &str = "version";

/// What was found when a settings file was read.
#[derive(Debug, PartialEq)]
pub(crate) enum Found {
    /// No file yet.
    Nothing,
    /// A file this build understands, migrated to the current version.
    Current,
    /// A file written by a newer build. It is read as far as it can be and
    /// never written, so that the newer build finds it as it left it.
    Newer,
    /// A file that could not be understood. It was kept under the name
    /// given, and defaults are used.
    Damaged { kept: String },
    /// A file that could not be read at all. It is not written, so that
    /// nothing is lost.
    Unreadable,
}

impl Found {
    /// Whether the file may be written.
    const fn writable(&self) -> bool {
        matches!(self, Self::Nothing | Self::Current | Self::Damaged { .. })
    }
}

/// Keeps the writes of one file in order.
#[derive(Default)]
struct Saves {
    /// The number of the latest save asked for.
    latest: AtomicU64,
    /// Held while a save writes.
    writing: Mutex<()>,
}

/// The work of writing a file, for a worker. Fails with a description for
/// the log.
pub(crate) type Save = Box<dyn FnOnce() -> Result<(), String> + Send>;

/// Decides when one settings file is written.
pub(crate) struct Saver {
    kind: &'static FileKind,
    writable: bool,
    /// What the file holds once the saves asked for are done; none when
    /// this build did not understand it.
    text: Option<String>,
    saves: Arc<Saves>,
}

impl Saver {
    /// For the file of `kind`, after reading gave `table` and `found`.
    pub(crate) fn new(kind: &'static FileKind, table: &Table, found: &Found) -> Self {
        let understood = matches!(found, Found::Nothing | Found::Current);
        Self {
            kind,
            writable: found.writable(),
            text: understood.then(|| render(kind, table)),
            saves: Arc::default(),
        }
    }

    /// The work of writing `table` to `store`; none when the file holds it
    /// already or must not be written. Saves end in the order they were
    /// asked for: one that a newer one has overtaken writes nothing.
    pub(crate) fn save(&mut self, table: &Table, store: &Arc<dyn Store>) -> Option<Save> {
        let text = render(self.kind, table);
        if !self.writable || self.text.as_ref() == Some(&text) {
            return None;
        }
        self.text = Some(text.clone());
        let ticket = self.saves.latest.fetch_add(1, Ordering::AcqRel) + 1;
        let (kind, saves, store) = (self.kind, Arc::clone(&self.saves), Arc::clone(store));
        Some(Box::new(move || {
            let _writing = saves.writing.lock().unwrap_or_else(PoisonError::into_inner);
            if saves.latest.load(Ordering::Acquire) != ticket {
                return Ok(());
            }
            store.replace(kind.place, kind.name, text.as_bytes())
        }))
    }
}

/// Reads the file of `kind`: its keys without the version, migrated to the
/// current version, and what was found.
pub(crate) fn load(store: &dyn Store, kind: &FileKind) -> (Table, Found) {
    let bytes = match store.read(kind.place, kind.name) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return (Table::new(), Found::Nothing),
        Err(detail) => {
            log::warn!("`{}` could not be read: {detail}", kind.name);
            return (Table::new(), Found::Unreadable);
        }
    };
    match parse(&bytes, kind) {
        Ok((table, found)) => (table, found),
        Err(detail) => {
            log::warn!("`{}` is damaged: {detail}", kind.name);
            let kept = format!("{}.damaged", kind.name);
            if let Err(detail) = store.replace(kind.place, &kept, &bytes) {
                log::warn!("the damaged `{}` could not be kept: {detail}", kind.name);
                return (Table::new(), Found::Unreadable);
            }
            (Table::new(), Found::Damaged { kept })
        }
    }
}

fn parse(bytes: &[u8], kind: &FileKind) -> Result<(Table, Found), String> {
    let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    let mut table: Table = toml::from_str(text).map_err(|error| error.to_string())?;
    let version = match table.remove(VERSION) {
        Some(Value::Integer(version)) if version >= 1 => version,
        Some(other) => return Err(format!("the version is `{other}`")),
        None => return Err("the version is missing".to_owned()),
    };
    if version > kind.version() {
        return Ok((table, Found::Newer));
    }
    let done = usize::try_from(version - 1).unwrap_or(usize::MAX);
    for migrate in kind.migrations.iter().skip(done) {
        migrate(&mut table);
    }
    (kind.check)(&table)?;
    Ok((table, Found::Current))
}

/// The text of the file of `kind` holding `table`, version first.
pub(crate) fn render(kind: &FileKind, table: &Table) -> String {
    let mut whole = Table::new();
    whole.insert(VERSION.to_owned(), Value::Integer(kind.version()));
    let versioned = toml::to_string(&whole).unwrap_or_default();
    let rest = toml::to_string(table).unwrap_or_default();
    if rest.is_empty() {
        versioned
    } else {
        format!("{versioned}\n{rest}")
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use toml::{Table, Value};

    use super::{FileKind, Found, Saver, load, render};
    use crate::memory::MemoryStore;
    use crate::services::{Place, Store};

    /// Version 2 of a file renamed `zoom` to `view.zoom`.
    fn rename_zoom(table: &mut Table) {
        if let Some(zoom) = table.remove("zoom") {
            let mut view = Table::new();
            view.insert("zoom".to_owned(), zoom);
            table.insert("view".to_owned(), Value::Table(view));
        }
    }

    static TWO: FileKind = FileKind {
        name: "test.toml",
        place: Place::Config,
        migrations: &[rename_zoom],
        check: |table| match table.get("broken") {
            Some(_) => Err("it is broken".to_owned()),
            None => Ok(()),
        },
    };

    fn store_with(content: &str) -> MemoryStore {
        let store = MemoryStore::default();
        store
            .replace(Place::Config, "test.toml", content.as_bytes())
            .unwrap();
        store
    }

    #[test]
    fn no_file_gives_an_empty_table_that_may_be_written() {
        let (table, found) = load(&MemoryStore::default(), &TWO);
        assert!(table.is_empty());
        assert_eq!(found, Found::Nothing);
        assert!(found.writable());
    }

    #[test]
    fn an_older_file_is_migrated_and_keeps_what_this_build_does_not_know() {
        let store = store_with("version = 1\nzoom = 3\n\n[later]\nkey = \"kept\"\n");
        let (table, found) = load(&store, &TWO);
        assert_eq!(found, Found::Current);
        assert_eq!(
            render(&TWO, &table),
            "version = 2\n\n[later]\nkey = \"kept\"\n\n[view]\nzoom = 3\n"
        );
    }

    #[test]
    fn a_current_file_is_read_as_it_is() {
        let store = store_with("version = 2\n\n[view]\nzoom = 3\n");
        let (table, found) = load(&store, &TWO);
        assert_eq!(found, Found::Current);
        assert_eq!(table["view"]["zoom"], Value::Integer(3));
    }

    #[test]
    fn a_file_from_a_newer_build_is_read_and_never_written() {
        let store = store_with("version = 3\nzoom = 3\n");
        let (table, found) = load(&store, &TWO);
        assert_eq!(found, Found::Newer);
        assert!(!found.writable());
        // Not migrated: the newer build may mean something else by it.
        assert_eq!(table["zoom"], Value::Integer(3));
    }

    #[test]
    fn a_damaged_file_is_kept_aside_and_defaults_are_used() {
        for content in [
            "version = 1\nzoom = ",
            "zoom = 3\n",
            "version = \"one\"\n",
            "version = 0\n",
            "version = 2\nbroken = true\n",
        ] {
            let store = store_with(content);
            let (table, found) = load(&store, &TWO);
            assert!(table.is_empty(), "{content}");
            assert_eq!(
                found,
                Found::Damaged {
                    kept: "test.toml.damaged".to_owned()
                }
            );
            assert_eq!(
                store.read(Place::Config, "test.toml.damaged"),
                Ok(Some(content.as_bytes().to_vec()))
            );
        }
    }

    /// Reads the file in `store` and saves `table` over it; whether that
    /// was needed and allowed.
    fn saved(store: &Arc<dyn Store>, table: &Table) -> bool {
        let (read, found) = load(&**store, &TWO);
        let save = Saver::new(&TWO, &read, &found).save(table, store);
        let asked = save.is_some();
        if let Some(save) = save {
            save().unwrap();
        }
        asked
    }

    fn zoom(value: i64) -> Table {
        let mut table = Table::new();
        table.insert("zoom".to_owned(), Value::Integer(value));
        table
    }

    fn content(store: &Arc<dyn Store>) -> Option<String> {
        let bytes = store.read(Place::Config, "test.toml").unwrap()?;
        Some(String::from_utf8(bytes).unwrap())
    }

    #[test]
    fn only_a_change_is_saved() {
        let store: Arc<dyn Store> = Arc::new(MemoryStore::default());
        assert!(!saved(&store, &Table::new()));
        assert_eq!(content(&store), None);
        assert!(saved(&store, &zoom(3)));
        assert_eq!(content(&store).unwrap(), "version = 2\n\nzoom = 3\n");
        assert!(!saved(&store, &zoom(3)));
    }

    #[test]
    fn a_damaged_file_is_replaced_and_a_newer_one_never_is() {
        let store: Arc<dyn Store> = Arc::new(store_with("not a table"));
        assert!(saved(&store, &Table::new()));
        assert_eq!(content(&store).unwrap(), "version = 2\n");

        let newer = "version = 3\nzoom = 3\n";
        let store: Arc<dyn Store> = Arc::new(store_with(newer));
        assert!(!saved(&store, &zoom(4)));
        assert_eq!(content(&store).unwrap(), newer);
    }

    #[test]
    fn a_save_that_a_newer_one_overtook_writes_nothing() {
        let store: Arc<dyn Store> = Arc::new(MemoryStore::default());
        let mut saver = Saver::new(&TWO, &Table::new(), &Found::Nothing);
        let first = saver.save(&zoom(1), &store).unwrap();
        let second = saver.save(&zoom(2), &store).unwrap();
        second().unwrap();
        first().unwrap();
        assert_eq!(content(&store).unwrap(), "version = 2\n\nzoom = 2\n");
    }

    #[test]
    fn an_empty_table_is_just_the_version() {
        assert_eq!(render(&TWO, &Table::new()), "version = 2\n");
    }
}
