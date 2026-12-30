// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Non-PSD image codecs behind one interface, gated by cargo feature.
//!
//! Formats are detected by content. [`open`] parses only the header so callers can check memory
//! bounds before decoding pixels.

use std::error::Error;
use std::fmt;

use photolith_pixels::{AllocationError, Canvas, PixelFormat, TileGrid, Watch, WriteError};

#[cfg(feature = "png")]
mod png;

/// Image metadata read from the file header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Decoded pixel format.
    pub format: PixelFormat,
    /// `true` when source bit depth exceeds `format` and samples are rounded down.
    pub narrowed: bool,
    /// Peak scratch memory in bytes required during decode, excluding the output [`TileGrid`].
    pub working_bytes: u64,
}

/// Decoded image pixels and metadata.
#[derive(Clone, Debug)]
pub struct Image {
    /// Header metadata.
    pub info: ImageInfo,
    /// Decoded pixels placed at canvas origin `(0, 0)`.
    pub pixels: TileGrid<Canvas>,
    /// Embedded ICC profile bytes, if present.
    pub profile: Option<Vec<u8>>,
}

/// Image open or decode error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Unrecognized file signature.
    Unrecognized,
    /// Corrupt or truncated file; payload is for diagnostics.
    Damaged(String),
    /// Pixel buffer allocation failed.
    Memory(AllocationError),
    /// Decode stopped via the progress callback.
    Cancelled,
    /// Internal decoder invariant violation; payload is for diagnostics.
    Defect(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unrecognized => f.write_str("the content is not a known image format"),
            Self::Damaged(detail) => write!(f, "the image is damaged: {detail}"),
            Self::Memory(error) => error.fmt(f),
            Self::Cancelled => f.write_str("decoding was cancelled"),
            Self::Defect(detail) => write!(f, "the decoder failed: {detail}"),
        }
    }
}

impl Error for DecodeError {}

impl From<AllocationError> for DecodeError {
    fn from(error: AllocationError) -> Self {
        Self::Memory(error)
    }
}

impl From<WriteError> for DecodeError {
    fn from(error: WriteError) -> Self {
        match error {
            WriteError::Allocation(error) => Self::Memory(error),
            WriteError::Format(error) => Self::Defect(error.to_string()),
        }
    }
}

/// Image decoder with its header already parsed.
pub trait Decode {
    /// Parsed header metadata.
    fn info(&self) -> ImageInfo;

    /// Decodes pixels into a [`TileGrid`], reporting progress and checking cancellation via `watch`.
    ///
    /// # Errors
    ///
    /// Returns [`DecodeError::Damaged`], [`DecodeError::Memory`], [`DecodeError::Defect`], or
    /// [`DecodeError::Cancelled`] if `watch` returns [`std::ops::ControlFlow::Break`].
    fn decode(self: Box<Self>, watch: &mut Watch<'_>) -> Result<Image, DecodeError>;
}

type Opened<'a> = Result<Box<dyn Decode + 'a>, DecodeError>;

/// How systems name files of a format, for the choice of files. What is opened is told by content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileType {
    /// Its media type.
    pub media: &'static str,
    /// The usual endings of its files' names, without the dot.
    pub extensions: &'static [&'static str],
}

struct Format {
    file: FileType,
    recognizes: fn(&[u8]) -> bool,
    open: for<'a> fn(&'a [u8]) -> Opened<'a>,
}

const FORMATS: &[Format] = &[
    #[cfg(feature = "png")]
    png::FORMAT,
];

/// The types of the files that [`open`] reads.
pub fn file_types() -> impl Iterator<Item = FileType> {
    FORMATS.iter().map(|format| format.file)
}

/// Sniffs `bytes` and parses the matching format's header.
///
/// # Errors
///
/// Returns [`DecodeError::Unrecognized`] if no format matches, or [`DecodeError::Damaged`] if the
/// header is invalid.
pub fn open(bytes: &[u8]) -> Result<Box<dyn Decode + '_>, DecodeError> {
    let format = FORMATS
        .iter()
        .find(|format| (format.recognizes)(bytes))
        .ok_or(DecodeError::Unrecognized)?;
    (format.open)(bytes)
}
