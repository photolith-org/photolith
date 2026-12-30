// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! User-facing application errors with paired diagnostic log formatting.

use std::fmt;

use crate::text::{Bytes, Message};
use crate::topics::NoticeKind;

/// Application error: [`fmt::Display`] formats for logs; [`Error::message`] formats for users.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Unsupported file format.
    Unrecognized {
        /// File display name.
        name: String,
    },
    /// Corrupt or truncated image file.
    Damaged {
        /// File display name.
        name: String,
        /// Diagnostic detail for the log.
        detail: String,
    },
    /// File read I/O failure.
    Unreadable {
        /// File display name.
        name: String,
        /// System error detail for the log.
        detail: String,
    },
    /// Image exceeds the configured memory budget before decoding begins.
    TooLarge {
        /// File display name.
        name: String,
        /// Estimated required memory.
        needed: Bytes,
        /// Available budget at check time.
        limit: Bytes,
    },
    /// System memory allocation failed.
    OutOfMemory {
        /// Requested byte count.
        needed: Bytes,
    },
    /// Settings file failed to parse and was backed up; defaults are active.
    SettingsDamaged {
        /// Backup filename.
        kept: String,
    },
    /// Settings file could not be written.
    NotSaved {
        /// System error detail for the log.
        detail: String,
    },
    /// Internal invariant violation.
    Defect {
        /// Diagnostic detail for the log.
        detail: String,
    },
}

impl Error {
    /// Whether this error is a recoverable notice or an unexpected core defect.
    #[must_use]
    pub const fn kind(&self) -> NoticeKind {
        match self {
            Self::Defect { .. } => NoticeKind::Fatal,
            _ => NoticeKind::Brief,
        }
    }

    /// Builds the localized user-facing [`Message`], referencing `log` path for defects.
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
                write!(f, "a settings file was damaged and kept as `{kept}`")
            }
            Self::NotSaved { detail } => write!(f, "settings could not be saved: {detail}"),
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
    use crate::topics::NoticeKind;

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
    fn a_defect_is_fatal_and_recoverable_errors_are_brief() {
        assert_eq!(
            Error::Defect {
                detail: "broken".to_owned()
            }
            .kind(),
            NoticeKind::Fatal
        );
        assert_eq!(
            Error::Unrecognized {
                name: "notes.txt".to_owned()
            }
            .kind(),
            NoticeKind::Brief
        );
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
