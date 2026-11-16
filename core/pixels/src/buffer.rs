// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A rectangle of pixels that carries its format and its position.

use std::error::Error;
use std::fmt;
use std::ops::ControlFlow;

use crate::format::PixelFormat;
use crate::geometry::{Rect, Space};

/// Pixel memory could not be obtained: the size does not fit the address
/// space, or the system refused it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AllocationError {
    /// The number of bytes that were asked for, saturated at the largest
    /// value the type holds.
    pub bytes: u64,
}

impl fmt::Display for AllocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "could not allocate {} bytes of pixel memory", self.bytes)
    }
}

impl Error for AllocationError {}

/// Two blocks of pixels that must share a format do not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatMismatch {
    /// The format the operation works in.
    pub expected: PixelFormat,
    /// The format it was given.
    pub found: PixelFormat,
}

impl fmt::Display for FormatMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "pixel format is {:?} where {:?} is required",
            self.found, self.expected
        )
    }
}

impl Error for FormatMismatch {}

impl FormatMismatch {
    /// Passes when `found` is `expected`.
    pub(crate) fn check(expected: PixelFormat, found: PixelFormat) -> Result<(), Self> {
        if expected == found {
            Ok(())
        } else {
            Err(Self { expected, found })
        }
    }
}

/// How far a long operation over pixels has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Pixels finished so far.
    pub done: u64,
    /// Pixels to do in all.
    pub total: u64,
}

/// What a long operation calls as it advances. Returning
/// [`ControlFlow::Break`] stops the operation.
pub type Watch<'a> = dyn FnMut(Progress) -> ControlFlow<()> + 'a;

/// `bytes` zeroed bytes. Sizes reach this from files and from user input, so
/// a size that cannot be had is an error and never an abort.
pub(crate) fn zeroed(bytes: u64) -> Result<Vec<u8>, AllocationError> {
    let error = AllocationError { bytes };
    let len = usize::try_from(bytes).map_err(|_| error)?;
    let mut memory = Vec::new();
    memory.try_reserve_exact(len).map_err(|_| error)?;
    memory.resize(len, 0);
    Ok(memory)
}

/// The pixels of one rectangle in the space `S`, row by row from the top,
/// each row from the left, each pixel laid out as its format says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PixelBuffer<S: Space> {
    format: PixelFormat,
    rect: Rect<S>,
    bytes: Vec<u8>,
}

impl<S: Space> PixelBuffer<S> {
    /// A buffer covering `rect` with every channel of every pixel zero.
    ///
    /// # Errors
    ///
    /// Fails when the memory for it cannot be obtained.
    pub fn new(format: PixelFormat, rect: Rect<S>) -> Result<Self, AllocationError> {
        let per_pixel = u64::try_from(format.bytes_per_pixel()).unwrap_or(u64::MAX);
        let bytes = zeroed(rect.area().saturating_mul(per_pixel))?;
        Ok(Self {
            format,
            rect,
            bytes,
        })
    }

    /// The same pixels declared to lie in the space `T`. An explicit
    /// conversion for the places where two spaces coincide; it moves and
    /// copies nothing.
    #[must_use]
    pub fn retag<T: Space>(self) -> PixelBuffer<T> {
        PixelBuffer {
            format: self.format,
            rect: self.rect.retag(),
            bytes: self.bytes,
        }
    }

    /// The layout of each pixel.
    #[must_use]
    pub const fn format(&self) -> PixelFormat {
        self.format
    }

    /// The rectangle the buffer covers.
    #[must_use]
    pub const fn rect(&self) -> Rect<S> {
        self.rect
    }

    /// The number of bytes in one row.
    #[must_use]
    pub fn row_bytes(&self) -> usize {
        crate::index(self.rect.width()) * self.format.bytes_per_pixel()
    }

    /// All pixels, `row_bytes` bytes per row.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// All pixels for writing, `row_bytes` bytes per row.
    #[must_use]
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        &mut self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::{PixelBuffer, zeroed};
    use crate::format::{ColorModel, Depth, PixelFormat};
    use crate::geometry::{Canvas, Rect};

    const RGBA: PixelFormat = PixelFormat {
        model: ColorModel::Rgb,
        depth: Depth::U8,
        alpha: true,
    };

    #[test]
    fn a_new_buffer_is_zeroed_and_sized_by_its_format() {
        let buffer = PixelBuffer::<Canvas>::new(RGBA, Rect::from_edges(-5, 2, 1, 5)).unwrap();
        assert_eq!(buffer.row_bytes(), 24);
        assert_eq!(buffer.bytes().len(), 72);
        assert!(buffer.bytes().iter().all(|&byte| byte == 0));
    }

    #[test]
    fn an_empty_rectangle_gives_an_empty_buffer() {
        let buffer = PixelBuffer::<Canvas>::new(RGBA, Rect::from_edges(9, 9, 9, 40)).unwrap();
        assert!(buffer.bytes().is_empty());
    }

    #[test]
    fn a_size_beyond_memory_is_an_error_with_the_size() {
        let everything = Rect::<Canvas>::from_edges(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
        let error = PixelBuffer::new(RGBA, everything).unwrap_err();
        assert_eq!(error.bytes, everything.area().saturating_mul(4));
        assert_eq!(zeroed(u64::MAX).unwrap_err().bytes, u64::MAX);
    }
}
