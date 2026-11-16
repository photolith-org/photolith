// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Commands, view state, actor, jobs, settings and translations.

mod actor;
mod app;
mod application;
mod board;
mod catalog;
mod command;
mod error;
mod open;
mod panics;
mod pool;
mod services;
mod text;
mod topics;

pub use actor::{Refused, Step};
pub use app::{App, Setup, Stepper};
pub use board::{Board, Change, Published, Signal};
pub use catalog::Catalog;
pub use command::{Command, DocumentId, FileToken, JobId, Position, ZoomChange};
pub use error::Error;
pub use panics::log_panics;
pub use services::{Clock, Files, SystemClock};
pub use text::{Bytes, Message, Text};
pub use topics::{
    CommandEntry, CommandsState, DocumentEntry, DocumentsState, JobEntry, JobKind, JobState,
    JobsState, NoticeEntry, NoticeId, NoticesState, Topic, ViewEntry, ViewState,
};
