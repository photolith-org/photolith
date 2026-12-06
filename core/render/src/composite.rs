// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Document compositing interface consumed by the tile producer.

use photolith_document::CanvasSize;
use photolith_pixels::{PixelBuffer, PixelFormat, Rect};

use crate::RenderError;
use crate::mip::Mip;

/// Document image source across mip levels (level 0 is full resolution).
pub trait Compositor: Send + Sync {
    /// Document canvas dimensions.
    fn canvas(&self) -> CanvasSize;

    /// Pixel format returned by [`Self::composite`] (alpha is straight when present).
    fn format(&self) -> PixelFormat;

    /// Highest available mip level.
    fn top_level(&self) -> u32;

    /// Composites `region` at `level` (0 = full size, each level halves dimensions).
    /// Pixels outside the canvas read as zero.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError::Level`] for invalid levels or [`RenderError::Memory`] on OOM.
    fn composite(&self, level: u32, region: Rect<Mip>) -> Result<PixelBuffer<Mip>, RenderError>;
}
