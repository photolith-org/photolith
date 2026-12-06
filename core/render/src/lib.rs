// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compositor, mip pyramid and viewport producer.
//!
//! This crate turns a document into what a presenter shows: square tiles of
//! display-ready pixels and the positions to draw them at. All of the
//! arithmetic of zooming and panning lives here.

mod composite;
mod frame;
mod glass;
mod mip;
mod screen;
mod view;

use std::error::Error;
use std::fmt;

use photolith_pixels::{AllocationError, DownsampleError, FormatMismatch, WriteError};

pub use composite::Compositor;
pub use frame::{Frame, FrameTile, GridId, StaleTile};
pub use glass::{GLASS_MARGIN, glass};
pub use mip::{Mip, Pyramid, level_size, pyramid_bytes};
pub use screen::{Checker, ScreenTile, produce};
pub use view::{
    Area, BASE_EXTENT, GLASS_EXTENT, Margins, SCREEN_TILE, ScreenGrid, ScreenTileCoord, Span, Spot,
    View, Viewport, ViewportSize, Zoom, Zoomed,
};

/// Why pixels could not be produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// Memory for the pixels could not be obtained.
    Memory(AllocationError),
    /// The caller stopped the work.
    Cancelled,
    /// A reduced copy was asked for that does not exist.
    Level {
        /// The level asked for.
        asked: u32,
        /// The most reduced level there is.
        top: u32,
    },
    /// A screen tile was asked for that lies outside its grid.
    OutsideGrid,
    /// The renderer contradicted itself. The text describes how, for the log.
    Defect(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Memory(error) => error.fmt(f),
            Self::Cancelled => f.write_str("rendering was cancelled"),
            Self::Level { asked, top } => {
                write!(
                    f,
                    "reduced copy {asked} was asked for and the last one is {top}"
                )
            }
            Self::OutsideGrid => f.write_str("the screen tile lies outside its grid"),
            Self::Defect(detail) => write!(f, "the renderer failed: {detail}"),
        }
    }
}

impl Error for RenderError {}

impl From<AllocationError> for RenderError {
    fn from(error: AllocationError) -> Self {
        Self::Memory(error)
    }
}

impl From<FormatMismatch> for RenderError {
    fn from(error: FormatMismatch) -> Self {
        Self::Defect(error.to_string())
    }
}

impl From<DownsampleError> for RenderError {
    fn from(error: DownsampleError) -> Self {
        Self::Defect(error.to_string())
    }
}

impl From<WriteError> for RenderError {
    fn from(error: WriteError) -> Self {
        match error {
            WriteError::Allocation(error) => Self::Memory(error),
            WriteError::Format(error) => Self::Defect(error.to_string()),
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::ops::ControlFlow;
    use std::sync::Arc;

    use photolith_document::{CanvasSize, Document};
    use photolith_pixels::{Canvas, ColorModel, Depth, PixelBuffer, PixelFormat, Rect, TileGrid};

    use crate::Pyramid;

    pub(crate) const GRAY: PixelFormat = format(ColorModel::Gray, false);
    pub(crate) const GRAY_ALPHA: PixelFormat = format(ColorModel::Gray, true);
    pub(crate) const RGB: PixelFormat = format(ColorModel::Rgb, false);
    pub(crate) const RGBA: PixelFormat = format(ColorModel::Rgb, true);

    const fn format(model: ColorModel, alpha: bool) -> PixelFormat {
        PixelFormat {
            model,
            depth: Depth::U8,
            alpha,
        }
    }

    /// The pyramid of an image given as its bytes, row by row.
    pub(crate) fn pyramid(format: PixelFormat, width: u32, height: u32, bytes: &[u8]) -> Pyramid {
        let canvas = CanvasSize::new(width, height).unwrap();
        let mut image = PixelBuffer::<Canvas>::new(format, canvas.rect()).unwrap();
        image.bytes_mut().copy_from_slice(bytes);
        let mut pixels = TileGrid::new(format);
        pixels.write_from(&image).unwrap();
        let document = Document::from_image(canvas, pixels, None);
        Pyramid::build(canvas, Arc::clone(document.layer()), &mut |_| {
            ControlFlow::Continue(())
        })
        .unwrap()
    }

    /// The whole of one level, row by row.
    pub(crate) fn level(pyramid: &Pyramid, level: u32, width: i32, height: i32) -> Vec<u8> {
        pyramid
            .read(level, Rect::from_edges(0, 0, width, height))
            .unwrap()
            .bytes()
            .to_vec()
    }
}
