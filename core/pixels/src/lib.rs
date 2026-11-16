// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pixel formats, tiles and kernels.

mod buffer;
mod downsample;
mod format;
mod geometry;
mod grid;

pub use buffer::{AllocationError, FormatMismatch, PixelBuffer, Progress, Watch};
pub use downsample::{DownsampleError, downsample_2x};
pub use format::{ColorModel, Depth, PixelFormat};
pub use geometry::{Canvas, Point, Rect, Space};
pub use grid::{TileGrid, WriteError};

/// A count of pixels or bytes as a position in memory. Every target the
/// project builds for has addresses of at least 32 bits.
const fn index(count: u32) -> usize {
    count as usize
}
