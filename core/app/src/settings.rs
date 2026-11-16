// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's settings files: readable TOML with a version, migrated on
//! reading, and keys this build does not know kept as they are.

use toml::{Table, Value};

use crate::services::{Place, Store};

/// One kind of settings file.
pub(crate) struct FileKind {
    /// The file's name in its place.
    pub(crate) name: &'static str,
    pub(crate) place: Place,
    /// Each turns the table of one version into the next: the first turns
    /// version 1 into 2, and so on. The current version is one more than
    /// their number.
    pub(crate) migrations: &'static [fn(&mut Table)],
}

impl FileKind {
    pub(crate) fn version(&self) -> i64 {
        i64::try_from(self.migrations.len()).map_or(i64::MAX, |count| count + 1)
    }
}

/// The preferences: choices the user made.
pub(crate) const PREFERENCES_FILE: FileKind = FileKind {
    name: "settings.toml",
    place: Place::Config,
    migrations: &[],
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
    pub(crate) const fn writable(&self) -> bool {
        matches!(self, Self::Nothing | Self::Current | Self::Damaged { .. })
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
    use toml::{Table, Value};

    use super::{FileKind, Found, load, render};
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

    const TWO: FileKind = FileKind {
        name: "test.toml",
        place: Place::Config,
        migrations: &[rename_zoom],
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

    #[test]
    fn an_empty_table_is_just_the_version() {
        assert_eq!(render(&TWO, &Table::new()), "version = 2\n");
    }
}
