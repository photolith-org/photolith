// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Other image formats behind one interface, one cargo feature each.
//!
//! A file is recognized by its content. Opening it reads only the header, so
//! that the caller can weigh the size of the image before any pixel is
//! decoded.

use std::error::Error;
use std::fmt;

use photolith_pixels::{AllocationError, Canvas, PixelFormat, TileGrid, Watch, WriteError};

#[cfg(feature = "png")]
mod png;

/// What an image file holds, known from its header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    /// The number of pixel columns.
    pub width: u32,
    /// The number of pixel rows.
    pub height: u32,
    /// The format the pixels are decoded into.
    pub format: PixelFormat,
    /// Whether the file stores more bits per channel than `format` keeps, so
    /// that decoding rounds each channel to fewer bits.
    pub narrowed: bool,
    /// The memory in bytes that decoding needs at its peak in addition to
    /// the decoded pixels themselves.
    pub working_bytes: u64,
}

/// A decoded image.
#[derive(Clone, Debug)]
pub struct Image {
    /// What the header said.
    pub info: ImageInfo,
    /// The pixels, with the image's top-left pixel at the origin.
    pub pixels: TileGrid<Canvas>,
    /// The color profile embedded in the file, as the bytes of an ICC
    /// profile, when there is one.
    pub profile: Option<Vec<u8>>,
}

/// Why an image could not be opened or decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The content is not in any format this build reads.
    Unrecognized,
    /// The file is recognized but broken or cut short. The text describes the
    /// problem for the log.
    Damaged(String),
    /// Memory for the pixels could not be obtained.
    Memory(AllocationError),
    /// The caller stopped the decode.
    Cancelled,
    /// The decoder contradicted itself. The text describes how, for the log.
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

/// An image file whose header has been read.
pub trait Decode {
    /// What the header said.
    fn info(&self) -> ImageInfo;

    /// Decodes the pixels. `watch` is called as the work advances and can
    /// stop it.
    ///
    /// # Errors
    ///
    /// Fails when the file is damaged, when memory runs out, or with
    /// [`DecodeError::Cancelled`] when `watch` stopped the work.
    fn decode(self: Box<Self>, watch: &mut Watch<'_>) -> Result<Image, DecodeError>;
}

/// An image file with its header read, or the reason it could not be.
type Opened<'a> = Result<Box<dyn Decode + 'a>, DecodeError>;

/// One image format this build reads.
struct Format {
    /// Whether the content starts like a file of this format.
    recognizes: fn(&[u8]) -> bool,
    /// Reads the header.
    open: for<'a> fn(&'a [u8]) -> Opened<'a>,
}

/// Every format this build reads. Adding a format means adding its entry.
const FORMATS: &[Format] = &[
    #[cfg(feature = "png")]
    png::FORMAT,
];

/// Recognizes the format of `bytes`, the whole content of an image file, and
/// reads its header.
///
/// # Errors
///
/// Fails with [`DecodeError::Unrecognized`] when no format matches, and with
/// [`DecodeError::Damaged`] when the header is broken.
pub fn open(bytes: &[u8]) -> Result<Box<dyn Decode + '_>, DecodeError> {
    let format = FORMATS
        .iter()
        .find(|format| (format.recognizes)(bytes))
        .ok_or(DecodeError::Unrecognized)?;
    (format.open)(bytes)
}
