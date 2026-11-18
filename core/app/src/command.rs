// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Every user action as plain data with a stable identifier.

use serde::{Deserialize, Serialize};

use crate::preferences::PreferenceValue;
use crate::text::Message;

/// Names an open document. Never reused while the app runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DocumentId(pub u64);

/// Names a job. Never reused while the app runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JobId(pub u64);

/// Names one sent command, so the sender can match a rejection to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Ticket(pub u64);

/// A file the user chose, as the files service names it. Only that service
/// knows what the token means.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileToken(pub String);

/// A place in the view, in device pixels from its top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    /// Distance from the left edge.
    pub x: f64,
    /// Distance from the top edge.
    pub y: f64,
}

/// How a zoom command changes the zoom.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "kebab-case")]
pub enum ZoomChange {
    /// To the next stop above.
    StepIn,
    /// To the next stop below.
    StepOut,
    /// By a factor, as a pinch does: 2 doubles the zoom.
    Scale {
        /// The factor; finite and above zero.
        factor: f64,
    },
}

/// A command: what the user or a script asks the app to do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command")]
pub enum Command {
    /// Opens a file in a new tab, or switches to its tab when it is open.
    #[serde(rename = "document.open")]
    DocumentOpen {
        /// The file to open.
        file: FileToken,
    },
    /// Closes a document.
    #[serde(rename = "document.close")]
    DocumentClose {
        /// The document to close.
        document: DocumentId,
    },
    /// Shows a document's tab.
    #[serde(rename = "document.activate")]
    DocumentActivate {
        /// The document to show.
        document: DocumentId,
    },
    /// Zooms a document's view.
    #[serde(rename = "view.zoom")]
    ViewZoom {
        /// The document whose view zooms.
        document: DocumentId,
        /// How the zoom changes.
        change: ZoomChange,
        /// The point that stays where it is; the middle of the view when
        /// there is none.
        anchor: Option<Position>,
    },
    /// Moves a document's view.
    #[serde(rename = "view.pan")]
    ViewPan {
        /// The document whose view moves.
        document: DocumentId,
        /// Device pixels to move the image to the right; negative moves it
        /// to the left.
        right: f64,
        /// Device pixels to move the image down; negative moves it up.
        down: f64,
    },
    /// Shows the whole canvas.
    #[serde(rename = "view.fit")]
    ViewFit {
        /// The document whose view changes.
        document: DocumentId,
    },
    /// Shows one document pixel per device pixel.
    #[serde(rename = "view.actual-size")]
    ViewActualSize {
        /// The document whose view changes.
        document: DocumentId,
    },
    /// Tells the core the size of the area a document is shown in.
    #[serde(rename = "view.resize")]
    ViewResize {
        /// The document shown in the area.
        document: DocumentId,
        /// The width in device pixels.
        width: u32,
        /// The height in device pixels.
        height: u32,
    },
    /// Stops a job.
    #[serde(rename = "job.cancel")]
    JobCancel {
        /// The job to stop.
        job: JobId,
    },
    /// Changes a preference.
    #[serde(rename = "preference.set")]
    PreferenceSet {
        /// The preference's key, such as `memory.limit`.
        key: String,
        /// Its new value.
        value: PreferenceValue,
    },
    /// Tells the core the user's settings changed.
    #[serde(rename = "environment.change")]
    EnvironmentChange {
        /// The settings now.
        environment: Environment,
    },
}

/// Which way text runs in the user's language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    /// From left to right.
    #[default]
    LeftToRight,
    /// From right to left.
    RightToLeft,
}

/// The user's settings that the app follows: language, writing direction,
/// light or dark, contrast, motion and text size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Environment {
    /// Language tags such as `de-AT`, the most wanted first.
    pub languages: Vec<String>,
    /// Which way text runs.
    pub direction: Direction,
    /// Whether the user prefers dark colors.
    pub dark: bool,
    /// Whether the user asked for more contrast.
    pub high_contrast: bool,
    /// Whether the user asked for less motion.
    pub reduced_motion: bool,
    /// How much larger than normal text is shown; 1 is normal.
    pub text_scale: f64,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            languages: Vec::new(),
            direction: Direction::LeftToRight,
            dark: false,
            high_contrast: false,
            reduced_motion: false,
            text_scale: 1.0,
        }
    }
}

/// When a command can be carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Needs {
    /// Always.
    Nothing,
    /// While a document is shown.
    Document,
    /// While a job can be cancelled.
    CancellableJob,
}

/// Every command: its identifier, its name for the user, and when it can be
/// carried out. Adding a command means adding its entry here and its variant
/// to [`Command`]; a test fails while the two disagree.
pub(crate) const COMMANDS: [(&str, Message, Needs); 11] = [
    (
        "document.open",
        Message::CommandDocumentOpen {},
        Needs::Nothing,
    ),
    (
        "document.close",
        Message::CommandDocumentClose {},
        Needs::Document,
    ),
    (
        "document.activate",
        Message::CommandDocumentActivate {},
        Needs::Document,
    ),
    ("view.zoom", Message::CommandViewZoom {}, Needs::Document),
    ("view.pan", Message::CommandViewPan {}, Needs::Document),
    ("view.fit", Message::CommandViewFit {}, Needs::Document),
    (
        "view.actual-size",
        Message::CommandViewActualSize {},
        Needs::Document,
    ),
    (
        "view.resize",
        Message::CommandViewResize {},
        Needs::Document,
    ),
    (
        "job.cancel",
        Message::CommandJobCancel {},
        Needs::CancellableJob,
    ),
    (
        "preference.set",
        Message::CommandPreferenceSet {},
        Needs::Nothing,
    ),
    (
        "environment.change",
        Message::CommandEnvironmentChange {},
        Needs::Nothing,
    ),
];

impl Command {
    /// The command's stable identifier, the same in every language and in
    /// the serialized form.
    #[must_use]
    pub const fn id(&self) -> &'static str {
        match self {
            Self::DocumentOpen { .. } => "document.open",
            Self::DocumentClose { .. } => "document.close",
            Self::DocumentActivate { .. } => "document.activate",
            Self::ViewZoom { .. } => "view.zoom",
            Self::ViewPan { .. } => "view.pan",
            Self::ViewFit { .. } => "view.fit",
            Self::ViewActualSize { .. } => "view.actual-size",
            Self::ViewResize { .. } => "view.resize",
            Self::JobCancel { .. } => "job.cancel",
            Self::PreferenceSet { .. } => "preference.set",
            Self::EnvironmentChange { .. } => "environment.change",
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{COMMANDS, Command, DocumentId, FileToken, JobId, Position, ZoomChange};

    /// One of every command.
    pub(crate) fn every() -> Vec<Command> {
        let document = DocumentId(3);
        vec![
            Command::DocumentOpen {
                file: FileToken("file:///a.png".to_owned()),
            },
            Command::DocumentClose { document },
            Command::DocumentActivate { document },
            Command::ViewZoom {
                document,
                change: ZoomChange::Scale { factor: 1.5 },
                anchor: Some(Position { x: 1.0, y: 2.5 }),
            },
            Command::ViewPan {
                document,
                right: -4.0,
                down: 0.5,
            },
            Command::ViewFit { document },
            Command::ViewActualSize { document },
            Command::ViewResize {
                document,
                width: 800,
                height: 600,
            },
            Command::JobCancel { job: JobId(9) },
            Command::PreferenceSet {
                key: "memory.limit".to_owned(),
                value: crate::preferences::PreferenceValue::Number(60),
            },
            Command::EnvironmentChange {
                environment: super::Environment::default(),
            },
        ]
    }

    #[test]
    fn the_table_lists_every_command_once_in_order() {
        let ids: Vec<&str> = every().iter().map(Command::id).collect();
        let listed: Vec<&str> = COMMANDS.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(ids, listed);
    }

    #[test]
    fn the_serialized_form_names_the_command_by_its_identifier() {
        for command in every() {
            let data = serde_json::to_value(&command).unwrap();
            assert_eq!(data["command"], command.id());
            let back: Command = serde_json::from_value(data).unwrap();
            assert_eq!(back, command);
        }
    }

    #[test]
    fn the_serialized_form_is_plain() {
        let zoom = Command::ViewZoom {
            document: DocumentId(1),
            change: ZoomChange::StepIn,
            anchor: None,
        };
        assert_eq!(
            serde_json::to_string(&zoom).unwrap(),
            r#"{"command":"view.zoom","document":1,"change":{"by":"step-in"},"anchor":null}"#
        );
    }
}
