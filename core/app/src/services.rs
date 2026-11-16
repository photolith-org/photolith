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

    /// The name to show for `file`.
    fn name(&self, file: &FileToken) -> String;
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
