// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Versioned TOML settings persistence with schema migration and unknown-key preservation.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use toml::{Table, Value};

use crate::services::{Place, Store};
use crate::topics::WindowGeometry;
use crate::workspace;

pub(crate) struct FileKind {
    pub(crate) name: &'static str,
    pub(crate) place: Place,
    /// Ordered version steps: index `i` migrates version `i + 1` to `i + 2`;
    /// current version is `migrations.len() + 1`.
    pub(crate) migrations: &'static [fn(&mut Table)],
    pub(crate) check: fn(&Table) -> Result<(), String>,
}

impl FileKind {
    pub(crate) fn version(&self) -> i64 {
        i64::try_from(self.migrations.len()).map_or(i64::MAX, |count| count + 1)
    }
}

pub(crate) static PREFERENCES_FILE: FileKind = FileKind {
    name: "settings.toml",
    place: Place::Config,
    migrations: &[],
    // Invalid preference values fall back to defaults instead of invalidating the file.
    check: |_| Ok(()),
};

/// Bump version whenever new identifiers (e.g. panels) are added so older builds leave it untouched.
pub(crate) static WORKSPACE_FILE: FileKind = FileKind {
    name: "workspace.toml",
    place: Place::Config,
    migrations: &[],
    check: workspace::file::check,
};

pub(crate) static STATE_FILE: FileKind = FileKind {
    name: "state.toml",
    place: Place::State,
    migrations: &[],
    // Invalid stored dimensions are ignored on load.
    check: |_| Ok(()),
};

const VERSION: &str = "version";
const WINDOW: &str = "window";
const WINDOW_WIDTH: &str = "width";
const WINDOW_HEIGHT: &str = "height";
const WINDOW_MAXIMIZED: &str = "maximized";

/// Reads stored `[window]` geometry from `state.toml`, falling back to defaults for missing or
/// invalid fields.
pub(crate) fn read_window(table: &Table) -> WindowGeometry {
    let default = WindowGeometry::default();
    let Some(window) = table.get(WINDOW).and_then(Value::as_table) else {
        return default;
    };
    let dimension = |key, fallback| {
        window
            .get(key)
            .and_then(Value::as_integer)
            .and_then(|value| u16::try_from(value).ok())
            .filter(|&value| value > 0)
            .unwrap_or(fallback)
    };
    let maximized = window
        .get(WINDOW_MAXIMIZED)
        .and_then(Value::as_bool)
        .unwrap_or(default.maximized);
    WindowGeometry {
        width: dimension(WINDOW_WIDTH, default.width),
        height: dimension(WINDOW_HEIGHT, default.height),
        maximized,
    }
}

/// Writes non-default `[window]` geometry fields into `state.toml`, preserving unknown keys.
pub(crate) fn write_window(geometry: WindowGeometry, table: &mut Table) {
    let default = WindowGeometry::default();
    let mut window = match table.remove(WINDOW) {
        Some(Value::Table(window)) => window,
        _ => Table::new(),
    };
    let size = |length| Value::Integer(i64::from(length));
    let fields = |of: WindowGeometry| {
        [
            (WINDOW_WIDTH, size(of.width)),
            (WINDOW_HEIGHT, size(of.height)),
            (WINDOW_MAXIMIZED, Value::Boolean(of.maximized)),
        ]
    };
    for ((key, value), (_, usual)) in fields(geometry).into_iter().zip(fields(default)) {
        if value == usual {
            window.remove(key);
        } else {
            window.insert(key.to_owned(), value);
        }
    }
    if !window.is_empty() {
        table.insert(WINDOW.to_owned(), Value::Table(window));
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Found {
    Nothing,
    Current,
    /// Written by a newer build: read best-effort, never overwritten.
    Newer,
    /// Corrupt file backed up to `kept`; defaults active and overwritable.
    Damaged {
        kept: String,
    },
    /// Read failed: never overwritten to avoid data loss.
    Unreadable,
}

impl Found {
    const fn writable(&self) -> bool {
        matches!(self, Self::Nothing | Self::Current | Self::Damaged { .. })
    }
}

#[derive(Default)]
struct Saves {
    latest: AtomicU64,
    writing: Mutex<()>,
}

pub(crate) type Save = Box<dyn FnOnce() -> Result<(), String> + Send>;

/// Deduplicates and serializes background writes for one settings file.
pub(crate) struct Saver {
    kind: &'static FileKind,
    writable: bool,
    text: Option<String>,
    saves: Arc<Saves>,
}

impl Saver {
    pub(crate) fn new(kind: &'static FileKind, table: &Table, found: &Found) -> Self {
        let understood = matches!(found, Found::Nothing | Found::Current);
        Self {
            kind,
            writable: found.writable(),
            text: understood.then(|| render(kind, table)),
            saves: Arc::default(),
        }
    }

    /// Returns a write task if content changed and writes are allowed; superseded tasks no-op.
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

    use super::{FileKind, Found, Saver, load, read_window, render, write_window};
    use crate::memory::MemoryStore;
    use crate::services::{Place, Store};
    use crate::topics::WindowGeometry;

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

    #[test]
    fn window_geometry_persists_only_non_default_fields_and_ignores_invalid_values() {
        let mut table = Table::new();
        assert_eq!(read_window(&table), WindowGeometry::default());

        let custom = WindowGeometry {
            width: 1440,
            height: 900,
            maximized: true,
        };
        write_window(custom, &mut table);
        assert_eq!(read_window(&table), custom);
        assert_eq!(
            render(&super::STATE_FILE, &table),
            "version = 1\n\n[window]\nheight = 900\nmaximized = true\nwidth = 1440\n"
        );

        // resetting back to defaults clears the written keys while keeping unknown ones
        table["window"]
            .as_table_mut()
            .unwrap()
            .insert("future".to_owned(), Value::Boolean(true));
        write_window(WindowGeometry::default(), &mut table);
        assert_eq!(
            render(&super::STATE_FILE, &table),
            "version = 1\n\n[window]\nfuture = true\n"
        );

        let broken: Table =
            toml::from_str("[window]\nwidth = 0\nheight = \"tall\"\nmaximized = 1\n").unwrap();
        assert_eq!(read_window(&broken), WindowGeometry::default());
    }
}
