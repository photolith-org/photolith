// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Immutable document snapshots: layer tree, masks, selection, and history.
//!
//! Clones share unchanged subtrees via `Arc`, allowing concurrent reads from worker threads.

use std::sync::Arc;

use photolith_pixels::{Canvas, Rect, TileGrid};

/// Validated canvas dimensions in pixels (`1..=CanvasSize::MAX_LENGTH`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CanvasSize {
    width: u32,
    height: u32,
}

impl CanvasSize {
    /// Longest canvas side: half the `i32` range, so twice any position on the canvas is still an `i32`.
    pub const MAX_LENGTH: u32 = 1 << 30;

    /// Returns `None` if either dimension is zero or exceeds [`Self::MAX_LENGTH`].
    #[must_use]
    pub const fn new(width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 || width > Self::MAX_LENGTH || height > Self::MAX_LENGTH {
            return None;
        }
        Some(Self { width, height })
    }

    /// Width in pixels.
    #[must_use]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// Canvas bounds in document coordinates starting at `(0, 0)`.
    #[must_use]
    pub fn rect(self) -> Rect<Canvas> {
        Rect::from_edges(0, 0, self.width.cast_signed(), self.height.cast_signed())
    }
}

/// Raster pixel layer in document coordinates with straight alpha.
#[derive(Clone, Debug)]
pub struct PixelLayer {
    pixels: TileGrid<Canvas>,
}

impl PixelLayer {
    /// Layer pixel store.
    #[must_use]
    pub const fn pixels(&self) -> &TileGrid<Canvas> {
        &self.pixels
    }
}

#[derive(Debug)]
struct Content {
    canvas: CanvasSize,
    layer: Arc<PixelLayer>,
    profile: Option<Arc<[u8]>>,
}

/// Immutable document snapshot; cloning is `O(1)` and shares content.
#[derive(Clone, Debug)]
pub struct Document(Arc<Content>);

impl Document {
    /// Creates a single-layer document from decoded pixels and an optional ICC profile.
    #[must_use]
    pub fn from_image(
        canvas: CanvasSize,
        pixels: TileGrid<Canvas>,
        profile: Option<Arc<[u8]>>,
    ) -> Self {
        let layer = Arc::new(PixelLayer { pixels });
        Self(Arc::new(Content {
            canvas,
            layer,
            profile,
        }))
    }

    /// Canvas dimensions.
    #[must_use]
    pub fn canvas(&self) -> CanvasSize {
        self.0.canvas
    }

    /// Sole pixel layer.
    #[must_use]
    pub fn layer(&self) -> &Arc<PixelLayer> {
        &self.0.layer
    }

    /// Embedded ICC color profile bytes, if any.
    #[must_use]
    pub fn profile(&self) -> Option<&[u8]> {
        self.0.profile.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use photolith_pixels::{Canvas, ColorModel, Depth, PixelFormat, Rect, TileGrid};

    use super::{CanvasSize, Document};

    #[test]
    fn a_canvas_has_at_least_one_pixel_and_fits_the_coordinates() {
        let size = CanvasSize::new(30_000, 1).unwrap();
        assert_eq!(size.rect(), Rect::from_edges(0, 0, 30_000, 1));
        let longest = CanvasSize::new(CanvasSize::MAX_LENGTH, 7).unwrap();
        assert_eq!(longest.rect().width(), 1 << 30);

        assert_eq!(CanvasSize::new(0, 10), None);
        assert_eq!(CanvasSize::new(10, 0), None);
        assert_eq!(CanvasSize::new(CanvasSize::MAX_LENGTH + 1, 10), None);
        assert_eq!(CanvasSize::new(10, u32::MAX), None);
    }

    #[test]
    fn a_copy_of_a_document_shares_its_layer() {
        let format = PixelFormat {
            model: ColorModel::Rgb,
            depth: Depth::U8,
            alpha: true,
        };
        let grid = TileGrid::<Canvas>::new(format);
        let document =
            Document::from_image(CanvasSize::new(4, 3).unwrap(), grid, Some([1, 2, 3].into()));
        let copy = document.clone();

        assert!(std::sync::Arc::ptr_eq(copy.layer(), document.layer()));
        assert_eq!(copy.layer().pixels().format(), format);
        assert_eq!(copy.profile(), Some(&[1, 2, 3][..]));
        assert_eq!(copy.canvas().height(), 3);
    }
}
