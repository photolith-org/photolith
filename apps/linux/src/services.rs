// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Linux platform services for the core: GIO files, XDG storage, logging,
//! system memory, and GTK/libadwaita environment settings.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use adw::prelude::*;
use gtk::{gio, glib};
use photolith::{Direction, Environment, FileToken, Files, LogSink, Place, Store};

pub(crate) struct GioFiles;

impl Files for GioFiles {
    fn read(&self, file: &FileToken) -> Result<Vec<u8>, String> {
        let file = gio::File::for_uri(&file.0);
        let (bytes, _) = file
            .load_contents(gio::Cancellable::NONE)
            .map_err(|error| error.to_string())?;
        Ok(bytes.to_vec())
    }

    fn name(&self, file: &FileToken) -> String {
        // Derived purely from URI syntax so remote filesystems are never queried.
        let shown = gio::File::for_uri(&file.0).parse_name();
        shown
            .rsplit('/')
            .find(|part| !part.is_empty())
            .unwrap_or(&shown)
            .to_owned()
    }
}

fn directory(place: Place) -> PathBuf {
    let base = match place {
        Place::Config => glib::user_config_dir(),
        Place::State => state_home(),
        Place::Data => glib::user_data_dir(),
        Place::Cache => glib::user_cache_dir(),
    };
    base.join("photolith")
}

/// XDG Base Directory Spec `$XDG_STATE_HOME` fallback (`~/.local/state`); glib-rs lacks a wrapper.
fn state_home() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| glib::home_dir().join(".local").join("state"))
}

pub(crate) struct XdgStore;

impl Store for XdgStore {
    fn read(&self, place: Place, name: &str) -> Result<Option<Vec<u8>>, String> {
        match fs::read(directory(place).join(name)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn replace(&self, place: Place, name: &str, content: &[u8]) -> Result<(), String> {
        let folder = directory(place);
        fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        // Atomic write via GIO temp-file + rename.
        let file = gio::File::for_path(folder.join(name));
        file.replace_contents(
            content,
            None,
            false,
            gio::FileCreateFlags::NONE,
            gio::Cancellable::NONE,
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    }
}

pub(crate) struct LogFile(Mutex<File>);

impl LogFile {
    pub(crate) fn open() -> std::io::Result<(Self, String)> {
        let folder = directory(Place::State);
        fs::create_dir_all(&folder)?;
        let path = folder.join("photolith.log");
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok((Self(Mutex::new(file)), path.display().to_string()))
    }
}

impl LogSink for LogFile {
    fn append(&self, line: &str) {
        let mut file = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writeln!(file, "{line}");
    }
}

/// Mirrors GLib/GTK warnings and errors into the app log while preserving default output.
pub(crate) fn follow_toolkit_log() {
    glib::log_set_writer_func(|level, fields| {
        let level_said = match level {
            glib::LogLevel::Error | glib::LogLevel::Critical => Some(log::Level::Error),
            glib::LogLevel::Warning => Some(log::Level::Warn),
            _ => None,
        };
        if let Some(said) = level_said {
            let field = |key: &str| {
                fields
                    .iter()
                    .find(|field| field.key() == key)
                    .and_then(glib::LogField::value_str)
            };
            let domain = field("GLIB_DOMAIN").unwrap_or("GLib");
            let message = field("MESSAGE").unwrap_or_default();
            log::log!(target: "toolkit", said, "{domain}: {message}");
        }
        glib::log_writer_default(level, fields)
    });
}

/// Total physical RAM in bytes from `/proc/meminfo`.
pub(crate) fn memory() -> Option<u64> {
    let info = fs::read_to_string("/proc/meminfo").ok()?;
    let line = info.lines().find(|line| line.starts_with("MemTotal:"))?;
    let kibibytes: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    kibibytes.checked_mul(1024)
}

/// Converts POSIX locale names (e.g. `de_AT`) to BCP 47 tags; skips `C`, `POSIX`, encodings, and modifiers.
fn tag(name: &str) -> Option<String> {
    let plain = !name.contains(['.', '@']) && name != "C" && name != "POSIX";
    plain.then(|| name.replace('_', "-"))
}

/// GTK `gtk-xft-dpi` unit is 1/1024 DPI; 96 DPI is 1.0x text scale.
const NORMAL_XFT_DPI: f64 = 96.0 * 1024.0;

pub(crate) fn environment() -> Environment {
    let languages = glib::language_names()
        .iter()
        .filter_map(|name| tag(name))
        .collect();
    let direction = match gtk::Widget::default_direction() {
        gtk::TextDirection::Rtl => Direction::RightToLeft,
        _ => Direction::LeftToRight,
    };
    let style = adw::StyleManager::default();
    let settings = gtk::Settings::default();
    let reduced_motion = settings
        .as_ref()
        .is_some_and(|settings| !settings.is_gtk_enable_animations());
    let dpi = settings.as_ref().map_or(0, gtk::Settings::gtk_xft_dpi);
    let text_scale = if dpi > 0 {
        f64::from(dpi) / NORMAL_XFT_DPI
    } else {
        1.0
    };
    Environment {
        languages,
        direction,
        dark: style.is_dark(),
        high_contrast: style.is_high_contrast(),
        reduced_motion,
        text_scale,
    }
}

#[cfg(test)]
mod tests {
    use photolith::{FileToken, Files};

    use std::sync::{Mutex, PoisonError};

    use gtk::glib;

    use super::{GioFiles, follow_toolkit_log, tag};

    #[test]
    fn a_files_name_is_the_last_part_of_its_shown_name_asking_no_file_system() {
        let name = |uri: &str| GioFiles.name(&FileToken(uri.to_owned()));
        assert_eq!(
            name("file:///nowhere/at/all/sea%20view.png"),
            "sea view.png"
        );
        assert_eq!(
            name("sftp://example.invalid/pictures/cliff.psd"),
            "cliff.psd"
        );
    }

    #[test]
    fn the_toolkits_warnings_reach_the_log() {
        static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
        struct Seen;
        impl log::Log for Seen {
            fn enabled(&self, _: &log::Metadata<'_>) -> bool {
                true
            }
            fn log(&self, record: &log::Record<'_>) {
                let line = format!("{} {}", record.target(), record.args());
                SEEN.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(line);
            }
            fn flush(&self) {}
        }
        log::set_boxed_logger(Box::new(Seen)).unwrap();
        log::set_max_level(log::LevelFilter::Warn);
        follow_toolkit_log();
        glib::g_warning!("Gtk", "a widget went missing");
        let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(
            seen.iter()
                .any(|line| line == "toolkit Gtk: a widget went missing"),
            "{seen:?}"
        );
    }

    #[test]
    fn locale_names_become_language_tags() {
        assert_eq!(tag("de_AT"), Some("de-AT".to_owned()));
        assert_eq!(tag("de"), Some("de".to_owned()));
        assert_eq!(tag("de_AT.UTF-8"), None);
        assert_eq!(tag("sr_RS@latin"), None);
        assert_eq!(tag("C"), None);
    }
}
