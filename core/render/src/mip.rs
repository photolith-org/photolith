// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reduced copies of a layer, each half the size of the one before, so that
//! a zoomed-out view costs in proportion to the screen and not to the image.

use std::ops::ControlFlow;
use std::sync::Arc;

use photolith_document::{CanvasSize, PixelLayer};
use photolith_pixels::{
    Canvas, PixelBuffer, PixelFormat, Progress, Rect, Space, TileGrid, Watch, downsample_2x,
};

use crate::RenderError;
use crate::composite::Compositor;

/// The coordinates of a reduced copy: document coordinates halved once per
/// level. At level 0 they are document coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mip {}

impl Space for Mip {}

/// How many rows of a reduced copy are made at a time. Chosen to keep the
/// working memory small; nothing depends on the value.
const STRIP_ROWS: u32 = 128;

/// One length of the canvas at `level`: halved once per level, rounding up.
const fn level_length(length: u32, level: u32) -> u32 {
    if level >= u32::BITS {
        1
    } else {
        ((length - 1) >> level) + 1
    }
}

/// Width and height in pixels of the copy of `canvas` at `level`.
#[must_use]
pub const fn level_size(canvas: CanvasSize, level: u32) -> (u32, u32) {
    (
        level_length(canvas.width(), level),
        level_length(canvas.height(), level),
    )
}

/// The level at which `canvas` is one pixel.
const fn top_level(canvas: CanvasSize) -> u32 {
    let longest = if canvas.width() > canvas.height() {
        canvas.width()
    } else {
        canvas.height()
    };
    u32::BITS - (longest - 1).leading_zeros()
}

/// Bytes of pixel memory the reduced copies of a layer of `format` over
/// `canvas` take; level 0 is the layer itself and not counted.
#[must_use]
pub fn pyramid_bytes(canvas: CanvasSize, format: PixelFormat) -> u64 {
    (1..=top_level(canvas))
        .map(|level| {
            let (width, height) = level_size(canvas, level);
            TileGrid::<Mip>::bytes_to_hold(format, strip(width, 0..height))
        })
        .fold(0, u64::saturating_add)
}

/// The rectangle from the origin of a level to `width`, `height`, with its
/// rows limited to `rows`. Lengths at any level are at most twice a canvas
/// length, which the canvas size keeps inside the coordinate range.
fn strip(width: u32, rows: std::ops::Range<u32>) -> Rect<Mip> {
    Rect::from_edges(
        0,
        rows.start.cast_signed(),
        width.cast_signed(),
        rows.end.cast_signed(),
    )
}

/// Where a level is one pixel short of twice the next one, `source` reaches
/// one column or row past the level and holds nothing there. Repeats the
/// last real column and row into that margin, so that the edge of the image
/// keeps its color and its opacity at every level.
fn repeat_edges(source: &mut PixelBuffer<Mip>, level_width: u32, level_height: u32) {
    let rect = source.rect();
    let pixel_bytes = source.format().bytes_per_pixel();
    let row_bytes = source.row_bytes();
    if rect.width() > level_width && level_width > 0 {
        let edge = (level_width as usize - 1) * pixel_bytes;
        for row in source.bytes_mut().chunks_exact_mut(row_bytes) {
            row.copy_within(edge..edge + pixel_bytes, edge + pixel_bytes);
        }
    }
    let rows_inside = level_height.saturating_sub(rect.top().cast_unsigned());
    if rect.height() > rows_inside && rows_inside > 0 {
        let edge = (rows_inside as usize - 1) * row_bytes;
        source
            .bytes_mut()
            .copy_within(edge..edge + row_bytes, edge + row_bytes);
    }
}

/// A layer together with its reduced copies, down to a single pixel.
#[derive(Debug)]
pub struct Pyramid {
    canvas: CanvasSize,
    base: Arc<PixelLayer>,
    /// The copies at levels 1, 2, and so on.
    reduced: Vec<TileGrid<Mip>>,
}

impl Pyramid {
    /// Makes every reduced copy of `base`, a layer that covers `canvas`.
    /// `watch` is called as the work advances and can stop it.
    ///
    /// # Errors
    ///
    /// Fails when memory runs out, or with [`RenderError::Cancelled`] when
    /// `watch` stopped the work.
    pub fn build(
        canvas: CanvasSize,
        base: Arc<PixelLayer>,
        watch: &mut Watch<'_>,
    ) -> Result<Self, RenderError> {
        let format = base.pixels().format();
        let top = top_level(canvas);
        let area = |level| {
            let (width, height) = level_size(canvas, level);
            u64::from(width) * u64::from(height)
        };
        let mut progress = Progress {
            done: 0,
            total: (1..=top).map(area).sum(),
        };

        let mut pyramid = Self {
            canvas,
            base,
            reduced: Vec::new(),
        };
        for level in 1..=top {
            let (width, height) = level_size(canvas, level);
            let (source_width, source_height) = level_size(canvas, level - 1);
            let mut copy = TileGrid::new(format);
            let mut first = 0;
            while first < height {
                let past = first.saturating_add(STRIP_ROWS).min(height);
                let mut source = pyramid.read(level - 1, strip(width * 2, first * 2..past * 2))?;
                repeat_edges(&mut source, source_width, source_height);
                let mut target = PixelBuffer::new(format, strip(width, first..past))?;
                downsample_2x(&source, &mut target)?;
                copy.write_from(&target)?;

                progress.done += u64::from(width) * u64::from(past - first);
                if watch(progress) == ControlFlow::Break(()) {
                    return Err(RenderError::Cancelled);
                }
                first = past;
            }
            pyramid.reduced.push(copy);
        }
        Ok(pyramid)
    }

    /// The most reduced level, at which the image is a single pixel.
    #[must_use]
    pub fn top_level(&self) -> u32 {
        u32::try_from(self.reduced.len()).unwrap_or(u32::MAX)
    }

    /// The pixels of `region` at `level`. Pixels outside the image are zero.
    ///
    /// # Errors
    ///
    /// Fails when there is no such level or memory runs out.
    pub fn read(&self, level: u32, region: Rect<Mip>) -> Result<PixelBuffer<Mip>, RenderError> {
        let format = self.base.pixels().format();
        let Some(above_base) = level.checked_sub(1) else {
            // Level 0 is the layer itself, where the two spaces coincide.
            let mut pixels = PixelBuffer::<Canvas>::new(format, region.retag())?;
            self.base.pixels().read_into(&mut pixels)?;
            return Ok(pixels.retag());
        };
        let copy = self
            .reduced
            .get(above_base as usize)
            .ok_or(RenderError::Level {
                asked: level,
                top: self.top_level(),
            })?;
        let mut pixels = PixelBuffer::new(format, region)?;
        copy.read_into(&mut pixels)?;
        Ok(pixels)
    }
}

/// With a single layer and nothing to blend, the composite of the document
/// is that layer.
impl Compositor for Pyramid {
    fn canvas(&self) -> CanvasSize {
        self.canvas
    }

    fn format(&self) -> PixelFormat {
        self.base.pixels().format()
    }

    fn top_level(&self) -> u32 {
        Self::top_level(self)
    }

    fn composite(&self, level: u32, region: Rect<Mip>) -> Result<PixelBuffer<Mip>, RenderError> {
        self.read(level, region)
    }
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;
    use std::sync::Arc;

    use photolith_document::{CanvasSize, Document};
    use photolith_pixels::{Progress, Rect, TileGrid};

    use super::{Pyramid, STRIP_ROWS, level_size, pyramid_bytes};
    use crate::RenderError;
    use crate::testing::{GRAY, GRAY_ALPHA, level, pyramid};

    #[test]
    fn each_level_is_half_the_one_before_rounded_up() {
        let canvas = CanvasSize::new(5, 3).unwrap();
        let sizes = [0, 1, 2, 3, 4, 40].map(|level| level_size(canvas, level));
        assert_eq!(sizes, [(5, 3), (3, 2), (2, 1), (1, 1), (1, 1), (1, 1)]);
    }

    #[test]
    fn the_estimate_is_what_the_built_pyramid_holds() {
        for (width, height) in [(1, 1), (700, 300), (5, 3), (1, 257)] {
            let image = pyramid(GRAY, width, height, &vec![9; (width * height) as usize]);
            let held: u64 = image.reduced.iter().map(TileGrid::bytes_held).sum();
            let canvas = CanvasSize::new(width, height).unwrap();
            assert_eq!(pyramid_bytes(canvas, GRAY), held, "{width}x{height}");
        }
    }

    #[test]
    fn the_pyramid_ends_at_a_single_pixel() {
        assert_eq!(pyramid(GRAY, 1, 1, &[9]).top_level(), 0);
        assert_eq!(pyramid(GRAY, 2, 1, &[9; 2]).top_level(), 1);
        assert_eq!(pyramid(GRAY, 5, 3, &[9; 15]).top_level(), 3);
        assert_eq!(pyramid(GRAY, 1, 257, &[9; 257]).top_level(), 9);
    }

    #[test]
    fn each_level_averages_the_one_before() {
        #[rustfmt::skip]
        let image = pyramid(GRAY, 4, 2, &[
            0, 0,   10, 20,
            0, 1,   30, 42,
        ]);
        assert_eq!(level(&image, 1, 2, 1), [0, 26]);
        assert_eq!(level(&image, 2, 1, 1), [13]);
    }

    #[test]
    fn an_odd_edge_repeats_its_last_column_and_row() {
        #[rustfmt::skip]
        let image = pyramid(GRAY, 3, 3, &[
            1, 2, 3,
            4, 5, 6,
            7, 8, 9,
        ]);
        // Right column: the mean of 3, 3, 6, 6 is 4.5, rounded up. Bottom
        // row: the mean of 7, 8, 7, 8 is 7.5, rounded up. Corner: 9 alone.
        assert_eq!(level(&image, 1, 2, 2), [3, 5, 8, 9]);
        // (3 + 5 + 8 + 9) / 4 = 6.25.
        assert_eq!(level(&image, 2, 1, 1), [6]);
    }

    #[test]
    fn the_edge_of_an_opaque_image_stays_opaque_at_every_level() {
        let image = pyramid(GRAY_ALPHA, 3, 1, &[10, 255, 20, 255, 90, 255]);
        assert_eq!(level(&image, 1, 2, 1), [15, 255, 90, 255]);
        assert_eq!(level(&image, 2, 1, 1), [53, 255]);
    }

    #[test]
    fn an_image_taller_than_one_strip_keeps_every_row() {
        let height = STRIP_ROWS * 4 + 6;
        let shade = |row: u32| u8::try_from(row % 200).unwrap();
        let bytes: Vec<u8> = (0..height).flat_map(|row| [shade(row); 2]).collect();
        let image = pyramid(GRAY, 2, height, &bytes);

        // Both columns are alike, so a block's mean is the mean of its two
        // rows, and a half rounds up.
        let mean =
            |row: u32| (u16::from(shade(row * 2)) + u16::from(shade(row * 2 + 1))).div_ceil(2);
        let expected: Vec<u8> = (0..height / 2)
            .map(|row| u8::try_from(mean(row)).unwrap())
            .collect();
        assert_eq!(
            level(&image, 1, 1, i32::try_from(height / 2).unwrap()),
            expected
        );
    }

    #[test]
    fn outside_the_image_every_level_reads_as_zero() {
        let image = pyramid(GRAY, 2, 2, &[8; 4]);
        let around = Rect::from_edges(-1, -1, 2, 2);
        assert_eq!(
            image.read(1, around).unwrap().bytes(),
            [0, 0, 0, 0, 8, 0, 0, 0, 0]
        );
    }

    #[test]
    fn a_level_past_the_top_is_an_error() {
        let image = pyramid(GRAY, 2, 2, &[8; 4]);
        let region = Rect::from_edges(0, 0, 1, 1);
        assert_eq!(
            image.read(2, region).unwrap_err(),
            RenderError::Level { asked: 2, top: 1 }
        );
    }

    #[test]
    fn progress_counts_every_reduced_pixel_and_a_break_cancels() {
        let canvas = CanvasSize::new(5, 3).unwrap();
        let document = Document::from_image(canvas, TileGrid::new(GRAY), None);
        let build = |watch: &mut dyn FnMut(Progress) -> ControlFlow<()>| {
            Pyramid::build(canvas, Arc::clone(document.layer()), watch).map(|_| ())
        };

        let mut last = None;
        let finished = build(&mut |progress| {
            last = Some(progress);
            ControlFlow::Continue(())
        });
        assert_eq!(finished, Ok(()));
        // Levels of 3 by 2, 2 by 1 and 1 by 1 pixels.
        assert_eq!(last, Some(Progress { done: 9, total: 9 }));

        assert_eq!(
            build(&mut |_| ControlFlow::Break(())),
            Err(RenderError::Cancelled)
        );
    }
}
