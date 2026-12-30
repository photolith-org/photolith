// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Published board topics and display-ready state types.

use serde::{Deserialize, Serialize};

use std::fmt;

use crate::command::{DocumentId, JobId, Ticket};
use crate::layout::Panel;
use crate::menu::MenuItem;
use crate::preferences::PreferenceValue;
use crate::text::Text;
use crate::toolbox::Tool;
use crate::workspace::{ColumnId, DockItem, DockPlace, GroupId};

/// Identifier for a published state topic on [`crate::Board`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Topic {
    /// Open documents ([`DocumentsState`]).
    Documents,
    /// Per-document view state ([`ViewState`]).
    View,
    /// Background jobs ([`JobsState`]).
    Jobs,
    /// User notices ([`NoticesState`]).
    Notices,
    /// Command registry and availability ([`CommandsState`]).
    Commands,
    /// User preferences ([`PreferencesState`]).
    Preferences,
    /// Workspace layout ([`crate::LayoutState`]).
    Layout,
    /// Active theme and design tokens ([`crate::AppearanceState`]).
    Appearance,
    /// Recent rejected commands ([`RejectionsState`]).
    Rejections,
    /// Application menus and shortcuts ([`crate::MenuState`]).
    Menu,
    /// The zoom and the document's size ([`StatusState`]).
    Status,
    /// Toolbox state ([`crate::ToolsState`]).
    Tools,
    /// Window geometry and about metadata ([`WindowState`]).
    Window,
}

/// The open documents in their order, and what names the window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DocumentsState {
    /// Open document entries in their order.
    pub documents: Vec<DocumentEntry>,
    /// The document in front.
    pub active: Option<DocumentId>,
    /// OS window title (includes active document name).
    pub title: Text,
    /// The app's name, for where a document's would show if one were open.
    pub app: Text,
    /// Empty-window placeholder content.
    pub empty: EmptyState,
}

/// Content shown when no documents are open.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EmptyState {
    /// Icon name from the project icon set.
    pub icon: String,
    /// Primary heading.
    pub title: Text,
    /// Secondary hint text.
    pub hint: Text,
    /// What the user can start with, the likeliest first.
    pub actions: Vec<MenuItem>,
}

/// Summary of an open document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocumentEntry {
    /// Document handle.
    pub id: DocumentId,
    /// Display filename.
    pub name: String,
    /// Canvas width and height in pixels, once it is open.
    pub size: Option<(u32, u32)>,
    /// What is being done to it, such as opening, once that has taken a moment.
    pub work: Option<WorkEntry>,
    /// A menu of what can be done with it.
    pub menu: Vec<MenuItem>,
}

/// Viewport state for all open documents.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewState {
    /// One for each document that is open, in no order.
    pub views: Vec<ViewEntry>,
}

/// Viewport zoom and scrollbar spans for one document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewEntry {
    /// Target document.
    pub document: DocumentId,
    /// Zoom factor (device pixels per document pixel).
    pub zoom: f64,
    /// Horizontal scrollbar span.
    pub across: ScrollSpan,
    /// Vertical scrollbar span.
    pub down: ScrollSpan,
}

/// Scrollbar axis metrics in zoomed device pixels matching [`crate::Command::ViewScroll`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScrollSpan {
    /// Start of the combined canvas and visible range.
    pub start: f64,
    /// End of the combined canvas and visible range.
    pub end: f64,
    /// Visible viewport extent.
    pub page: f64,
    /// Current scroll offset.
    pub position: f64,
}

/// Running and recently completed background jobs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JobsState {
    /// Jobs ordered oldest-first.
    pub jobs: Vec<JobEntry>,
}

/// Category of background job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum JobKind {
    /// Opening and decoding an image file.
    Open,
}

/// Lifecycle state of a background job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum JobState {
    /// Waiting in the worker queue.
    Queued,
    /// Running an indeterminate setup stage.
    Preparing {
        /// Localized stage label.
        stage: Text,
    },
    /// Running with optional fractional progress in `0.0..=1.0`.
    Running {
        /// Localized stage label.
        stage: Text,
        /// Fractional progress (`0.0..=1.0`), if determinate.
        progress: Option<f64>,
    },
    /// Cancellation requested; waiting for worker exit.
    Cancelling,
    /// Completed successfully.
    Done,
    /// Terminated with an error.
    Failed {
        /// Localized failure message.
        reason: Text,
    },
    /// Cancelled before completion.
    Cancelled,
}

impl Topic {
    /// All published topics in fixed order.
    pub const ALL: [Self; 13] = [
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
        Self::Window,
    ];
}

impl JobState {
    /// Returns `true` if the job has reached a terminal state.
    #[must_use]
    pub const fn ended(&self) -> bool {
        matches!(self, Self::Done | Self::Failed { .. } | Self::Cancelled)
    }
}

/// Snapshot of a single background job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobEntry {
    /// Job handle.
    pub id: JobId,
    /// Job category.
    pub kind: JobKind,
    /// Localized job summary.
    pub label: Text,
    /// Current lifecycle state.
    pub state: JobState,
    /// The document it works on.
    pub document: Option<DocumentId>,
    /// `true` if [`crate::Command::JobCancel`] is accepted.
    pub cancellable: bool,
}

/// Monotonic identifier for a user-facing notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NoticeId(pub u64);

/// Recent user-facing notices ordered oldest-first; UIs present each [`NoticeId`] once.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticesState {
    /// Notice ring buffer.
    pub notices: Vec<NoticeEntry>,
}

/// Urgency of a user-facing notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoticeKind {
    /// Recoverable notice that may dismiss after a short time.
    Brief,
    /// Unexpected core failure that stays visible until dismissed.
    Fatal,
}

/// Single user-facing notice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticeEntry {
    /// Unique notice ID.
    pub id: NoticeId,
    /// Urgency of the notice.
    pub kind: NoticeKind,
    /// Localized message.
    pub text: Text,
}

/// Command catalog and enablement state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandsState {
    /// All commands in registry order.
    pub commands: Vec<CommandEntry>,
}

/// Metadata and availability for one command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandEntry {
    /// Stable command ID.
    pub id: String,
    /// Localized display name.
    pub name: Text,
    /// `true` if the command is currently valid.
    pub enabled: bool,
}

/// Localized labels for preference search controls and empty search results.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencesSearch {
    /// Toggle button label and tooltip (`Search`).
    pub button: Text,
    /// Placeholder text inside the search field.
    pub placeholder: Text,
    /// Title shown when no preference matches.
    pub no_results: Text,
    /// Hint shown under the empty search title.
    pub no_results_hint: Text,
}

/// The preferences, by category and group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencesState {
    /// Localized title.
    pub title: Text,
    /// Search bar and empty-results copy.
    pub search: PreferencesSearch,
    /// Categories in display order.
    pub categories: Vec<PreferenceCategory>,
}

impl PreferencesState {
    /// Iterates all preference entries across categories and groups.
    pub fn entries(&self) -> impl Iterator<Item = &PreferenceEntry> {
        self.categories
            .iter()
            .flat_map(|category| &category.groups)
            .flatten()
    }

    /// The categories that hold what is `sought`, in names and descriptions and in letters of either
    /// case. Every one holds an empty text.
    #[must_use]
    pub fn search(&self, sought: &str) -> Vec<PreferencesFound> {
        let sought = sought.trim().to_lowercase();
        let has = |text: &Text| text.as_str().to_lowercase().contains(&sought);
        let found = |(place, category): (usize, &PreferenceCategory)| {
            let mut entries = category.groups.iter().flatten();
            let preference = if has(&category.name) {
                None
            } else {
                let about = |entry: &PreferenceEntry| entry.description.as_ref().is_some_and(has);
                let entry = entries.find(|entry| has(&entry.label) || about(entry))?;
                Some(entry.label.clone())
            };
            Some(PreferencesFound { place, preference })
        };
        self.categories
            .iter()
            .enumerate()
            .filter_map(found)
            .collect()
    }
}

/// A category that holds what a search is for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencesFound {
    /// Its place among the categories.
    pub place: usize,
    /// The first preference that matches, unless the category's own name does.
    pub preference: Option<Text>,
}

/// A category of preferences.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferenceCategory {
    /// Stable category ID.
    pub id: String,
    /// Localized category title.
    pub name: Text,
    /// Icon name from the project icon set.
    pub icon: String,
    /// Preference groups rendered as separate sections.
    pub groups: Vec<Vec<PreferenceEntry>>,
}

/// Valid domain for a preference entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "takes", rename_all = "kebab-case")]
pub enum PreferenceRange {
    /// Discrete color/swatch choices.
    Color {
        /// Choices in display order.
        colors: Vec<ColorEntry>,
    },
    /// Inclusive integer range `[min, max]`.
    Number {
        /// Minimum allowed value.
        min: i64,
        /// Maximum allowed value.
        max: i64,
    },
    /// Boolean switch.
    Switch,
}

/// Single option in a [`PreferenceRange::Color`] picker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorEntry {
    /// Choice identifier passed to [`crate::Command::PreferenceSet`].
    pub id: String,
    /// Localized label.
    pub name: Text,
    /// The place in the name, in characters, of the letter that chooses it, if it shows its name.
    pub access: Option<usize>,
    /// Visual representation (swatch or icon).
    pub look: ColorLook,
}

/// Visual preview for a [`ColorEntry`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorLook {
    /// Solid sRGB color swatch.
    Swatch([u8; 3]),
    /// A window in a theme; two, light and dark, where the platform chooses between them.
    Windows(Vec<WindowColors>),
    /// Project icon name (used for the system's accent).
    Icon(String),
}

/// The main colors of a window in a theme, sRGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowColors {
    /// The bars and panels.
    pub frame: [u8; 3],
    /// Around the image.
    pub document: [u8; 3],
    /// Text on either.
    pub text: [u8; 3],
}

/// Single preference entry with schema and current value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferenceEntry {
    /// Preference key passed to [`crate::Command::PreferenceSet`].
    pub key: String,
    /// Localized label.
    pub label: Text,
    /// The place in the label, in characters, of the letter that brings the keyboard to it. None
    /// for colors to choose from, of which each is a control of its own.
    pub access: Option<usize>,
    /// Optional secondary description.
    pub description: Option<Text>,
    /// Allowed value domain.
    pub range: PreferenceRange,
    /// Effective current value.
    pub value: PreferenceValue,
}

/// Caller error explaining why a command was rejected (for scripts, tests, and logs; not UI text).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "kebab-case")]
pub enum Rejection {
    /// Unknown document handle.
    UnknownDocument {
        /// Rejected document ID.
        document: DocumentId,
    },
    /// Unknown job handle.
    UnknownJob {
        /// Rejected job ID.
        job: JobId,
    },
    /// Non-finite or out-of-range numeric argument.
    BadNumber {
        /// Offending field name.
        field: String,
    },
    /// Unknown preference key.
    UnknownPreference {
        /// Rejected key.
        key: String,
    },
    /// Preference value outside its valid type or range.
    BadPreferenceValue {
        /// Target preference key.
        key: String,
    },
    /// Panel is not currently present in the dock.
    NotDocked {
        /// Target panel.
        panel: Panel,
    },
    /// Unknown dock group handle.
    UnknownGroup {
        /// Rejected group ID.
        group: GroupId,
    },
    /// Unknown dock column handle.
    UnknownColumn {
        /// Rejected column ID.
        column: ColumnId,
    },
    /// Column is the tool strip rather than a panel column.
    NotPanelColumn {
        /// Rejected column ID.
        column: ColumnId,
    },
    /// Invalid dock move destination for `item`.
    Misplaced {
        /// Item being moved.
        item: DockItem,
        /// Rejected destination.
        to: DockPlace,
    },
    /// Tool is gated or unavailable.
    ToolUnavailable {
        /// Rejected tool.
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

/// Recent rejected commands, ordered oldest-first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectionsState {
    /// Rejection ring buffer.
    pub rejections: Vec<RejectionEntry>,
}

/// Single rejected command record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectionEntry {
    /// Ticket returned by [`crate::App::send`].
    pub ticket: Ticket,
    /// Stable command ID.
    pub command: String,
    /// Rejection reason.
    pub rejection: Rejection,
}

/// The zoom and the size of the document in front.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StatusState {
    /// Accessible name of what shows these.
    pub name: Text,
    /// Active document zoom readout and menu.
    pub zoom: Option<ZoomEntry>,
    /// Active document canvas dimensions readout.
    pub size: Option<Text>,
}

/// The zoom of a document and the commands for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZoomEntry {
    /// Active document ID.
    pub document: DocumentId,
    /// Formatted zoom percentage, with up to two decimals (e.g. `"66.67%"`).
    pub percent: Text,
    /// Accessible control name.
    pub name: Text,
    /// Zoom preset/action items.
    pub items: Vec<MenuItem>,
}

/// Work in progress on a document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkEntry {
    /// Localized job summary.
    pub label: Text,
    /// Localized current stage.
    pub stage: Text,
    /// Optional fractional progress in `0.0..=1.0`.
    pub progress: Option<f64>,
}

/// Default unmaximized window width in device-independent pixels.
pub const DEFAULT_WINDOW_WIDTH: u16 = 1280;
/// Default unmaximized window height in device-independent pixels.
pub const DEFAULT_WINDOW_HEIGHT: u16 = 800;

/// Stored window geometry from machine state (`state.toml`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowGeometry {
    /// Unmaximized width in device-independent pixels.
    pub width: u16,
    /// Unmaximized height in device-independent pixels.
    pub height: u16,
    /// Whether the window is maximized.
    pub maximized: bool,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        Self {
            width: DEFAULT_WINDOW_WIDTH,
            height: DEFAULT_WINDOW_HEIGHT,
            maximized: false,
        }
    }
}

/// What the platform's own page about the app says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AboutInfo {
    /// Localized application display name.
    pub name: Text,
    /// Semantic version string.
    pub version: String,
    /// Who makes it.
    pub developer: Text,
    /// Project repository URL.
    pub website: String,
    /// Where problems are reported.
    pub issues: String,
    /// Localized copyright line.
    pub copyright: Text,
}

/// A type of file that can be opened.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenedType {
    /// Its media type, such as `image/png`.
    pub media: String,
    /// The usual endings of its files' names, without the dot.
    pub extensions: Vec<String>,
}

/// What the choice of files to open says, for [`crate::Ask::FilesToOpen`] and for files dropped.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilesToOpen {
    /// The title of the choice.
    pub title: Text,
    /// The name of the filter for `types`.
    pub supported: Text,
    /// The name of the filter that shows every file, as files are told by content.
    pub all: Text,
    /// What files held over the window are told.
    pub drop: Text,
    /// The types that can be opened.
    pub types: Vec<OpenedType>,
}

/// Window-level geometry and about metadata.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowState {
    /// Last stored window geometry (or default).
    pub geometry: WindowGeometry,
    /// What the page about the app says.
    pub about: AboutInfo,
    /// What the choice of files to open says.
    pub opening: FilesToOpen,
}
