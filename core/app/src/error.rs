// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What can go wrong, said twice: as a message for the user and as a line
//! for the log.

use std::fmt;

use crate::text::{Bytes, Message};

/// A failure of something the user asked for. Its [`fmt::Display`] form is
/// for the log; [`Error::message`] is for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A file is not in a format the app reads.
    Unrecognized {
        /// The name of the file.
        name: String,
    },
    /// A file is in a known format but broken or cut short.
    Damaged {
        /// The name of the file.
        name: String,
        /// What is wrong with it, for the log.
        detail: String,
    },
    /// A file could not be read from where it is stored.
    Unreadable {
        /// The name of the file.
        name: String,
        /// What the system reported, for the log.
        detail: String,
    },
    /// An image needs more memory than the app may use. Found before any of
    /// that memory is taken.
    TooLarge {
        /// The name of the file.
        name: String,
        /// The memory the image needs.
        needed: Bytes,
        /// The memory the app may still use.
        limit: Bytes,
    },
    /// The system refused memory the app asked for.
    OutOfMemory {
        /// The memory that was asked for.
        needed: Bytes,
    },
    /// The preferences file could not be understood. Defaults are used.
    SettingsDamaged {
        /// The name under which the file was kept.
        kept: String,
    },
    /// The preferences could not be written.
    NotSaved {
        /// What the system reported, for the log.
        detail: String,
    },
    /// The app contradicted itself.
    Defect {
        /// What happened, for the log.
        detail: String,
    },
}

impl Error {
    /// What to tell the user. `log` is where the log is, for the failures
    /// whose explanation is only there.
    #[must_use]
    pub fn message(&self, log: &str) -> Message {
        match self {
            Self::Unrecognized { name } => Message::Unrecognized { name: name.clone() },
            Self::Damaged { name, .. } => Message::Damaged { name: name.clone() },
            Self::Unreadable { name, .. } => Message::Unreadable { name: name.clone() },
            Self::TooLarge {
                name,
                needed,
                limit,
            } => Message::TooLarge {
                name: name.clone(),
                needed: *needed,
                limit: *limit,
            },
            Self::OutOfMemory { needed } => Message::OutOfMemory { needed: *needed },
            Self::SettingsDamaged { kept } => Message::SettingsDamaged { kept: kept.clone() },
            Self::NotSaved { .. } => Message::NotSaved {},
            Self::Defect { .. } => Message::Defect {
                log: log.to_owned(),
            },
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unrecognized { name } => write!(f, "`{name}` is not in a known format"),
            Self::Damaged { name, detail } => write!(f, "`{name}` is damaged: {detail}"),
            Self::Unreadable { name, detail } => write!(f, "`{name}` could not be read: {detail}"),
            Self::TooLarge {
                name,
                needed,
                limit,
            } => write!(
                f,
                "`{name}` needs {} bytes of memory and {} are available",
                needed.0, limit.0
            ),
            Self::OutOfMemory { needed } => {
                write!(f, "{} bytes of memory could not be obtained", needed.0)
            }
            Self::SettingsDamaged { kept } => {
                write!(f, "the preferences were damaged and kept as `{kept}`")
            }
            Self::NotSaved { detail } => write!(f, "the preferences could not be saved: {detail}"),
            Self::Defect { detail } => write!(f, "defect: {detail}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::Error;
    use crate::catalog::Catalog;
    use crate::text::Bytes;

    #[test]
    fn the_user_is_told_what_happened_and_the_log_is_told_why() {
        let error = Error::Damaged {
            name: "scan.png".to_owned(),
            detail: "the image data ends early".to_owned(),
        };
        let told = Catalog::new(&["en"]).text(&error.message("/logs/app.log"));
        assert_eq!(told.id(), "error-damaged");
        assert!(told.as_str().contains("scan.png"));
        assert!(!told.as_str().contains("ends early"));
        assert_eq!(
            error.to_string(),
            "`scan.png` is damaged: the image data ends early"
        );
    }

    #[test]
    fn a_defect_points_the_user_to_the_log() {
        let error = Error::Defect {
            detail: "two formats disagree".to_owned(),
        };
        let told = Catalog::new(&["en"]).text(&error.message("/logs/app.log"));
        assert_eq!(told.id(), "error-defect");
        assert!(told.as_str().contains("/logs/app.log"));
        assert!(!told.as_str().contains("disagree"));
    }

    #[test]
    fn the_log_gets_exact_numbers() {
        let error = Error::TooLarge {
            name: "wall.png".to_owned(),
            needed: Bytes(3_460_000_001),
            limit: Bytes(512),
        };
        assert_eq!(
            error.to_string(),
            "`wall.png` needs 3460000001 bytes of memory and 512 are available"
        );
    }
}
