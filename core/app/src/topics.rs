// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The state the core publishes, shaped for display. A user interface
//! shows it as it is and decides nothing from it.

use serde::{Deserialize, Serialize};

use std::fmt;

use crate::command::{DocumentId, JobId, Ticket};
use crate::layout::Panel;
use crate::menu::MenuItem;
use crate::preferences::PreferenceValue;
use crate::text::Text;
use crate::toolbox::Tool;
use crate::workspace::{ColumnId, DockItem, DockPlace, GroupId};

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
    /// Commands the core turned down: [`RejectionsState`].
    Rejections,
    /// The menu and its shortcuts: [`crate::MenuState`].
    Menu,
    /// The status bar's texts: [`StatusState`].
    Status,
    /// The tool strip: [`crate::ToolsState`].
    Tools,
}

/// The open documents, in the order of their tabs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DocumentsState {
    /// One entry per tab.
    pub documents: Vec<DocumentEntry>,
    /// The document whose tab is shown.
    pub active: Option<DocumentId>,
    /// The window's title, naming the document shown, for the system's
    /// window lists.
    pub title: Text,
    /// The app's name, which the window's own header shows: the tabs
    /// already name the documents.
    pub app: Text,
    /// What the window shows with no document open.
    pub empty: EmptyState,
}

/// The window's empty state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmptyState {
    /// Its icon in the project's set.
    pub icon: String,
    /// The heading.
    pub title: Text,
    /// The line under it.
    pub hint: Text,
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
    /// Where the view stands across the canvas, for a scroll bar.
    pub across: ScrollSpan,
    /// Where it stands down the canvas.
    pub down: ScrollSpan,
}

/// Where a view stands over its canvas along one axis, as a scroll bar
/// shows it, in device pixels: the canvas and the stretch shown run
/// together from `start` to `end`; the view shows `page` of that from
/// `position`. `view.scroll` takes positions in the same terms.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScrollSpan {
    /// Where the canvas or the stretch shown begins, whichever is first.
    pub start: f64,
    /// Where the canvas or the stretch shown ends, whichever is last.
    pub end: f64,
    /// How much the view shows.
    pub page: f64,
    /// Where the stretch shown begins.
    pub position: f64,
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
    pub const ALL: [Self; 12] = [
        Self::Documents,
        Self::View,
        Self::Jobs,
        Self::Notices,
        Self::Commands,
        Self::Preferences,
        Self::Layout,
        Self::Appearance,
        Self::Rejections,
        Self::Menu,
        Self::Status,
        Self::Tools,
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

/// Every preference with its value now, by category, in the order a
/// preferences window shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencesState {
    /// The title of a window showing them.
    pub title: Text,
    /// The categories, which a window lists in its sidebar.
    pub categories: Vec<PreferenceCategory>,
}

impl PreferencesState {
    /// Every preference, in order.
    pub fn entries(&self) -> impl Iterator<Item = &PreferenceEntry> {
        self.categories
            .iter()
            .flat_map(|category| &category.groups)
            .flatten()
    }
}

/// One category of preferences.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferenceCategory {
    /// Stable, for the UI's own names.
    pub id: String,
    /// Its name.
    pub name: Text,
    /// Its icon in the project's set.
    pub icon: String,
    /// Its preferences, in groups of those that belong together.
    pub groups: Vec<Vec<PreferenceEntry>>,
}

/// What values a preference takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "takes", rename_all = "kebab-case")]
pub enum PreferenceRange {
    /// One of these colors, shown side by side.
    Color {
        /// The colors, in the order to offer them.
        colors: Vec<ColorEntry>,
    },
    /// A whole number from `min` to `max`.
    Number {
        /// The smallest value.
        min: i64,
        /// The largest value.
        max: i64,
    },
    /// On or off.
    Switch,
}

/// One color a preference offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorEntry {
    /// The value, as `preference.set` takes it.
    pub id: String,
    /// Its name.
    pub name: Text,
    /// How it is shown.
    pub look: ColorLook,
}

/// How a color a preference offers is shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorLook {
    /// As itself: red, green and blue, encoded sRGB.
    Swatch([u8; 3]),
    /// As an icon in the project's set: the system's own color, which the
    /// core does not know.
    Icon(String),
}

/// One preference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferenceEntry {
    /// Its key, as `preference.set` takes it.
    pub key: String,
    /// Its name.
    pub label: Text,
    /// What it does, to show under its name; none where the name says it.
    pub description: Option<Text>,
    /// What values it takes.
    pub range: PreferenceRange,
    /// Its value now.
    pub value: PreferenceValue,
}

/// Why a command was turned down. Always the sender's mistake, never the
/// user's: these are for scripts, tests and the log, not for display.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "kebab-case")]
pub enum Rejection {
    /// No open document has this id.
    UnknownDocument {
        /// The id sent.
        document: DocumentId,
    },
    /// No job has this id.
    UnknownJob {
        /// The id sent.
        job: JobId,
    },
    /// A number is not finite or out of its range.
    BadNumber {
        /// The field holding it.
        field: String,
    },
    /// No preference has this key.
    UnknownPreference {
        /// The key sent.
        key: String,
    },
    /// The preference does not take this value.
    BadPreferenceValue {
        /// The preference's key.
        key: String,
    },
    /// The panel has no place in the dock.
    NotDocked {
        /// The panel sent.
        panel: Panel,
    },
    /// No dock group has this id.
    UnknownGroup {
        /// The id sent.
        group: GroupId,
    },
    /// No dock column has this id.
    UnknownColumn {
        /// The id sent.
        column: ColumnId,
    },
    /// The column holds the tools, not panels.
    NotPanelColumn {
        /// The id sent.
        column: ColumnId,
    },
    /// What was moved cannot go there: a column into a group.
    Misplaced {
        /// What was moved.
        item: DockItem,
        /// Where it was sent.
        to: DockPlace,
    },
    /// The tool cannot be chosen in this version.
    ToolUnavailable {
        /// The tool sent.
        tool: Tool,
    },
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownDocument { document } => write!(f, "no document {}", document.0),
            Self::UnknownJob { job } => write!(f, "no job {}", job.0),
            Self::BadNumber { field } => write!(f, "`{field}` is not finite or out of range"),
            Self::UnknownPreference { key } => write!(f, "no preference `{key}`"),
            Self::BadPreferenceValue { key } => write!(f, "`{key}` does not take that value"),
            Self::NotDocked { panel } => write!(f, "{panel:?} has no place in the dock"),
            Self::UnknownGroup { group } => write!(f, "no dock group {}", group.0),
            Self::UnknownColumn { column } => write!(f, "no dock column {}", column.0),
            Self::NotPanelColumn { column } => {
                write!(f, "dock column {} holds no panels", column.0)
            }
            Self::Misplaced { item, to } => write!(f, "{item:?} cannot go to {to:?}"),
            Self::ToolUnavailable { tool } => write!(f, "{tool:?} cannot be chosen"),
        }
    }
}

/// The commands turned down most recently, the latest last.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectionsState {
    /// The most recent rejections.
    pub rejections: Vec<RejectionEntry>,
}

/// One command turned down.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectionEntry {
    /// The ticket `send` gave for it.
    pub ticket: Ticket,
    /// The command's identifier.
    pub command: String,
    /// Why.
    pub rejection: Rejection,
}

/// What the status bar shows: the zoom and size of the document shown, and
/// the work in progress.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StatusState {
    /// The zoom control, while a document is shown.
    pub zoom: Option<ZoomEntry>,
    /// The canvas size, such as "700 × 300 px".
    pub size: Option<Text>,
    /// The jobs that have not ended, the oldest first.
    pub work: Vec<WorkEntry>,
}

impl StatusState {
    /// Whether there is nothing to show: no document and no work.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.zoom.is_none() && self.size.is_none() && self.work.is_empty()
    }
}

/// The status bar's zoom control: a button saying the zoom that offers the
/// zoom commands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZoomEntry {
    /// The document shown, which the zoom field zooms.
    pub document: DocumentId,
    /// The zoom, such as "67%".
    pub percent: Text,
    /// The control's name, for accessibility.
    pub name: Text,
    /// The commands it offers, as the menu has them.
    pub items: Vec<MenuItem>,
}

/// One job as the status bar shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkEntry {
    /// The job; `job.cancel` with it stops the job.
    pub job: JobId,
    /// What the job does, such as "Opening “photo.png”".
    pub label: Text,
    /// What it does now, such as "Decoding the image".
    pub stage: Text,
    /// How much of the stage is done, from 0 to 1, when that is known.
    pub progress: Option<f64>,
    /// The cancel button's text, while the job can be stopped.
    pub cancel: Option<Text>,
}
