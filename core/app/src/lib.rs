// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Commands, view state, actor, jobs, settings and translations.

mod catalog;
mod error;
mod text;

pub use catalog::Catalog;
pub use error::Error;
pub use text::{Bytes, Message, Text};
