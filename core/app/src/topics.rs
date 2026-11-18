// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The state the core publishes, shaped for display. A user interface
//! shows it as it is and decides nothing from it.

use serde::{Deserialize, Serialize};

use crate::command::{DocumentId, JobId};
use crate::preferences::PreferenceValue;
use crate::text::Text;

/// One kind of published state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Topic {
    /// The open documents: [`DocumentsState`].
    Documents,
    /// How each document is viewed: [`ViewState`].
    View,
    /// The work in progress: [`JobsState`].
    Jobs,
    /// What the user must be told: [`NoticesState`].
    Notices,
    /// The commands and whether each can be used now: [`CommandsState`].
    Commands,
    /// The preferences and their values: [`PreferencesState`].
    Preferences,
    /// Where everything is in the window: [`crate::LayoutState`].
    Layout,
    /// The look of the app: [`crate::AppearanceState`].
    Appearance,
}

/// The open documents, in the order of their tabs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DocumentsState {
    /// One entry per tab.
    pub documents: Vec<DocumentEntry>,
    /// The document whose tab is shown.
    pub active: Option<DocumentId>,
}

/// One open document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentEntry {
    /// The document.
    pub id: DocumentId,
    /// The name of its file, as the system shows it.
    pub name: String,
    /// The width of the canvas in pixels.
    pub width: u32,
    /// The height of the canvas in pixels.
    pub height: u32,
}

/// How the open documents are viewed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewState {
    /// One entry per open document, in the order of their tabs.
    pub views: Vec<ViewEntry>,
}

/// How one document is viewed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewEntry {
    /// The document.
    pub document: DocumentId,
    /// Device pixels per document pixel.
    pub zoom: f64,
}

/// The work in progress, and the jobs that ended most recently.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JobsState {
    /// The oldest first.
    pub jobs: Vec<JobEntry>,
}

/// What kind of work a job does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum JobKind {
    /// Opening a file.
    Open,
}

/// Where a job is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum JobState {
    /// Waiting for a worker.
    Queued,
    /// Getting ready, with no measure of how far it is yet.
    Preparing {
        /// What it does now.
        stage: Text,
    },
    /// Working.
    Running {
        /// What it does now.
        stage: Text,
        /// How much of the stage is done, from 0 to 1, when that is known.
        progress: Option<f64>,
    },
    /// Asked to stop, and stopping.
    Cancelling,
    /// Finished.
    Done,
    /// Ended without finishing.
    Failed {
        /// Why.
        reason: Text,
    },
    /// Stopped as asked.
    Cancelled,
}

impl Topic {
    /// Every topic.
    pub const ALL: [Self; 8] = [
        Self::Documents,
        Self::View,
        Self::Jobs,
        Self::Notices,
        Self::Commands,
        Self::Preferences,
        Self::Layout,
        Self::Appearance,
    ];
}

impl JobState {
    /// Whether the job has ended, one way or another.
    #[must_use]
    pub const fn ended(&self) -> bool {
        matches!(self, Self::Done | Self::Failed { .. } | Self::Cancelled)
    }
}

/// One job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobEntry {
    /// The job.
    pub id: JobId,
    /// What kind of work it does.
    pub kind: JobKind,
    /// What it does, for the user.
    pub label: Text,
    /// Where it is.
    pub state: JobState,
    /// The document it works on, once there is one.
    pub document: Option<DocumentId>,
    /// Whether it can be stopped now.
    pub cancellable: bool,
}

/// Names a notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NoticeId(pub u64);

/// What the user must be told, the most recent last. A user interface shows
/// each notice once, when it first sees its identifier.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticesState {
    /// The most recent notices.
    pub notices: Vec<NoticeEntry>,
}

/// One thing to tell the user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticeEntry {
    /// The notice.
    pub id: NoticeId,
    /// What to say.
    pub text: Text,
}

/// Every command, in a fixed order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandsState {
    /// One entry per command.
    pub commands: Vec<CommandEntry>,
}

/// One command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandEntry {
    /// The command's identifier, as in its serialized form.
    pub id: String,
    /// Its name, for menus and for accessibility.
    pub name: Text,
    /// Whether it can be used now.
    pub enabled: bool,
}

/// Every preference, in a fixed order, with its value now.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencesState {
    /// One entry per preference.
    pub preferences: Vec<PreferenceEntry>,
}

/// What values a preference takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "takes", rename_all = "kebab-case")]
pub enum PreferenceRange {
    /// One of these words.
    Choice {
        /// The words, in the order to offer them.
        choices: Vec<String>,
    },
    /// A whole number from `min` to `max`.
    Number {
        /// The smallest value.
        min: i64,
        /// The largest value.
        max: i64,
    },
}

/// One preference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferenceEntry {
    /// Its key, as `preference.set` takes it.
    pub key: String,
    /// Its name.
    pub label: Text,
    /// What it does.
    pub description: Text,
    /// What values it takes.
    pub range: PreferenceRange,
    /// Its value now.
    pub value: PreferenceValue,
}
