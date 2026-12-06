// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the platform does for the core. The core never touches the system
//! directly; the user interface supplies these at start.

use std::time::{Duration, Instant};

use crate::command::FileToken;

/// Access to the files the user chose.
pub trait Files: Send + Sync {
    /// The whole content of `file`. Runs on a worker, never on the user
    /// interface's thread.
    ///
    /// # Errors
    ///
    /// Fails with a description for the log when the file cannot be read.
    fn read(&self, file: &FileToken) -> Result<Vec<u8>, String>;

    /// The name to show for `file`, at once: the core asks on the thread
    /// that handles every command, so this must not wait on a file system.
    fn name(&self, file: &FileToken) -> String;
}

/// Where the app keeps a file of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Place {
    /// Choices the user made: preferences and shortcuts.
    Config,
    /// What describes this machine: window sizes, recent files.
    State,
    /// What the app keeps for itself: per-document settings, later presets.
    Data,
    /// What can be made again at any time.
    Cache,
}

/// The app's own files, by place and name. Names are plain file names
/// without any directory, chosen by the core.
pub trait Store: Send + Sync {
    /// The content of the file, or `None` when there is no such file.
    ///
    /// # Errors
    ///
    /// Fails with a description for the log when the file exists but
    /// cannot be read.
    fn read(&self, place: Place, name: &str) -> Result<Option<Vec<u8>>, String>;

    /// Replaces the file as one step: afterwards it holds either the old
    /// content or the new, never a mix, even if the app stops midway.
    ///
    /// # Errors
    ///
    /// Fails with a description for the log; the old content is then
    /// unchanged.
    fn replace(&self, place: Place, name: &str, content: &[u8]) -> Result<(), String>;
}

/// Where the log goes. Lines are kept on this machine and hold no image
/// content.
pub trait LogSink: Send + Sync {
    /// Appends one finished line, without its line ending.
    fn append(&self, line: &str);
}

/// A clock that only moves forward.
pub trait Clock: Send + Sync {
    /// The time since some fixed moment, which never goes back.
    fn now(&self) -> Duration;
}

/// The monotonic clock of a system with the standard library's clock. A
/// host without one supplies its own [`Clock`].
#[derive(Debug)]
pub struct SystemClock(Instant);

impl SystemClock {
    /// A clock that starts now.
    #[must_use]
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}
