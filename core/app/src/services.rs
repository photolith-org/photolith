// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the platform does for the core. The core never touches the system
//! directly; the user interface supplies these at start.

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
