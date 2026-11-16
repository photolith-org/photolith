// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the viewport producer asks of whatever composites the document.

use photolith_document::CanvasSize;
use photolith_pixels::{PixelBuffer, PixelFormat, Rect};

use crate::RenderError;
use crate::mip::Mip;

/// The image of one document state, at full size and at reduced levels.
pub trait Compositor: Send + Sync {
    /// The size of the document's canvas.
    fn canvas(&self) -> CanvasSize;

    /// The format of the pixels [`Self::composite`] returns. Alpha, when
    /// there is any, is straight.
    fn format(&self) -> PixelFormat;

    /// The most reduced level that can be asked for.
    fn top_level(&self) -> u32;

    /// The composite of `region` at `level`, where level 0 is full size and
    /// each further level halves it. Pixels outside the canvas are zero.
    ///
    /// # Errors
    ///
    /// Fails when there is no such level or memory runs out.
    fn composite(&self, level: u32, region: Rect<Mip>) -> Result<PixelBuffer<Mip>, RenderError>;
}
