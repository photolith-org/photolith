// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Measures the core with `tools/bench`.

use crate::command::{self, Result};
use crate::sample;

/// Makes the large sample, so that it is always the current one, and
/// measures the core with it.
pub(crate) fn run() -> Result<()> {
    let image = sample::make("large-image")?;
    let package = ["--package", "photolith-bench", "--", &image];
    let args = [&["run", "--release", "--locked"], &package[..]].concat();
    command::run(command::cargo(), &args)
}
