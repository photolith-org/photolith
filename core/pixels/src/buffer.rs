// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Contiguous pixel buffers paired with format and bounds.

use std::error::Error;
use std::fmt;
use std::ops::ControlFlow;

use crate::format::PixelFormat;
use crate::geometry::{Rect, Space};

/// Pixel memory allocation failure (exceeds address space or OOM).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AllocationError {
    /// Requested byte count, saturated at `u64::MAX`.
    pub bytes: u64,
}

impl fmt::Display for AllocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "could not allocate {} bytes of pixel memory", self.bytes)
    }
}

impl Error for AllocationError {}

/// Error returned when two buffers do not share a [`PixelFormat`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatMismatch {
    /// Expected format.
    pub expected: PixelFormat,
    /// Actual format.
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
    pub(crate) fn check(expected: PixelFormat, found: PixelFormat) -> Result<(), Self> {
        if expected == found {
            Ok(())
        } else {
            Err(Self { expected, found })
        }
    }
}

/// Progress of a pixel operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Pixels completed.
    pub done: u64,
    /// Total pixels.
    pub total: u64,
}

/// Progress and cancellation callback; returning [`ControlFlow::Break`] cancels.
pub type Watch<'a> = dyn FnMut(Progress) -> ControlFlow<()> + 'a;

/// Sizes can come from untrusted files, so fail instead of aborting on OOM.
pub(crate) fn zeroed(bytes: u64) -> Result<Vec<u8>, AllocationError> {
    let error = AllocationError { bytes };
    let len = usize::try_from(bytes).map_err(|_| error)?;
    let mut memory = Vec::new();
    memory.try_reserve_exact(len).map_err(|_| error)?;
    memory.resize(len, 0);
    Ok(memory)
}

/// Contiguous row-major pixel buffer covering `rect` in space `S`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PixelBuffer<S: Space> {
    format: PixelFormat,
    rect: Rect<S>,
    bytes: Vec<u8>,
}

impl<S: Space> PixelBuffer<S> {
    /// Allocates a zero-initialized buffer for `rect`.
    ///
    /// # Errors
    ///
    /// Returns [`AllocationError`] if the byte size overflows `usize` or allocation fails.
    pub fn new(format: PixelFormat, rect: Rect<S>) -> Result<Self, AllocationError> {
        let per_pixel = u64::try_from(format.bytes_per_pixel()).unwrap_or(u64::MAX);
        let bytes = zeroed(rect.area().saturating_mul(per_pixel))?;
        Ok(Self {
            format,
            rect,
            bytes,
        })
    }

    /// Re-tags the buffer into space `T` without copying.
    #[must_use]
    pub fn retag<T: Space>(self) -> PixelBuffer<T> {
        PixelBuffer {
            format: self.format,
            rect: self.rect.retag(),
            bytes: self.bytes,
        }
    }

    /// Pixel format.
    #[must_use]
    pub const fn format(&self) -> PixelFormat {
        self.format
    }

    /// Covered rectangle in space `S`.
    #[must_use]
    pub const fn rect(&self) -> Rect<S> {
        self.rect
    }

    /// Stride of one row in bytes.
    #[must_use]
    pub fn row_bytes(&self) -> usize {
        crate::index(self.rect.width()) * self.format.bytes_per_pixel()
    }

    /// Raw pixel bytes in row-major order (`row_bytes()` per row).
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Mutable raw pixel bytes in row-major order (`row_bytes()` per row).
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
