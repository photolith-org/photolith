// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Host-supplied platform service traits; the core performs no direct OS I/O.

use std::time::{Duration, Instant};

use crate::command::FileToken;

/// Host access to user-selected document files.
pub trait Files: Send + Sync {
    /// Reads all bytes of `file`. Invoked on a worker thread, never on the UI thread.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic message for logging on I/O failure.
    fn read(&self, file: &FileToken) -> Result<Vec<u8>, String>;

    /// Returns a display filename for `file` immediately without blocking on I/O.
    fn name(&self, file: &FileToken) -> String;
}

/// Storage directory category for application-managed files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Place {
    /// Portable user configuration (preferences, workspace, shortcuts).
    Config,
    /// Machine-local state (window and dock sizes, recent files).
    State,
    /// Application data (per-document metadata, presets).
    Data,
    /// Regenerable cache data.
    Cache,
}

/// Key-value file storage for application-managed files (flat filenames, no paths).
pub trait Store: Send + Sync {
    /// Reads `(place, name)`, returning `Ok(None)` if the file does not exist.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic message for logging on I/O failure.
    fn read(&self, place: Place, name: &str) -> Result<Option<Vec<u8>>, String>;

    /// Atomically replaces `(place, name)` with `content`.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic message for logging, leaving any prior file intact.
    fn replace(&self, place: Place, name: &str, content: &[u8]) -> Result<(), String>;
}

/// Append-only local log sink (never contains image content).
pub trait LogSink: Send + Sync {
    /// Appends one formatted log line without a trailing newline.
    fn append(&self, line: &str);
}

/// Monotonic time source.
pub trait Clock: Send + Sync {
    /// Elapsed monotonic duration since an arbitrary fixed origin.
    fn now(&self) -> Duration;
}

/// [`Clock`] backed by [`std::time::Instant`].
#[derive(Debug)]
pub struct SystemClock(Instant);

impl SystemClock {
    /// Creates a clock anchored at the current instant.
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
