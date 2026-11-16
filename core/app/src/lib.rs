// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Commands, view state, actor, jobs, settings and translations.

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "nothing sends the actor an input until the commands exist"
    )
)]
mod actor;
mod catalog;
mod error;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "nothing catches a panic until the actor and the pool are in use"
    )
)]
mod panics;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "nothing is submitted to the pool until the jobs exist"
    )
)]
mod pool;
mod text;

pub use catalog::Catalog;
pub use error::Error;
pub use panics::log_panics;
pub use text::{Bytes, Message, Text};
