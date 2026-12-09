// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Screen tiles: a grid's pixels from the compositor's reduced levels, in display RGBA with
//! premultiplied alpha. Transparency stays in the tile; the presenter lays the checkerboard
//! under it.

use std::num::NonZeroU32;
use std::ops::{Deref, Range};
use std::sync::Arc;

use photolith_pixels::{ColorModel, Depth, PixelBuffer, Rect};

use crate::RenderError;
use crate::composite::Compositor;
use crate::mip::{Mip, level_size};
use crate::view::{Kind, ScreenGrid, ScreenTileCoord, Zoomed};

/// Transparency checkerboard parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checker {
    /// Light square sRGB color (at the canvas top-left).
    pub light: [u8; 3],
    /// Dark square sRGB color.
    pub dark: [u8; 3],
    /// Square edge length in device pixels.
    pub square: NonZeroU32,
}

/// A tile's display pixels, shared by frames and the presenter without copying.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels(Arc<Vec<u8>>);

impl From<Vec<u8>> for Pixels {
    fn from(bytes: Vec<u8>) -> Self {
        Self(Arc::new(bytes))
    }
}

impl Deref for Pixels {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl AsRef<[u8]> for Pixels {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Display-ready screen tile in row-major RGBA8 with premultiplied alpha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenTile {
    /// Width in device pixels.
    pub width: u32,
    /// Height in device pixels.
    pub height: u32,
    /// Every pixel is fully opaque, so the tile hides whatever lies under it.
    pub opaque: bool,
    /// `width * height * 4` bytes.
    pub pixels: Pixels,
}

const SCREEN_BYTES: usize = 4;

/// Source pixels per device pixel the average reads at least: it reads the coarsest reduced
/// level with this many or more. Chosen by measurement (`cargo xtask bench`).
const AVERAGE_FROM: f64 = 1.0;

/// `color` times `alpha`, both 0 to 255, rounded to the nearest.
fn times(color: u8, alpha: u8) -> u8 {
    let product = (u32::from(color) * u32::from(alpha) + 127) / 255;
    u8::try_from(product).unwrap_or(u8::MAX)
}

/// A straight-alpha pixel with its color premultiplied.
fn premultiplied([red, green, blue, alpha]: [u8; 4]) -> [u8; 4] {
    [
        times(red, alpha),
        times(green, alpha),
        times(blue, alpha),
        alpha,
    ]
}

/// `value`, 0 to 255, to the nearest byte.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 before the cast"
)]
fn byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// A kernel, run once per tile with a reader of its source's pixels as straight RGBA, so no
/// kernel branches on the format per pixel. It returns the tile's bytes and whether every
/// pixel is opaque.
trait Kernel {
    fn run(
        &self,
        source: &PixelBuffer<Mip>,
        straight: impl Fn(&[u8]) -> [u8; 4],
    ) -> (Vec<u8>, bool);
}

/// Source pixels picked by index tables, premultiplied: a reduced level's own pixels with its
/// edge repeated into the gutter, or the source pixel under each device pixel's center.
struct Gather<'a> {
    columns: &'a [usize],
    rows: &'a [usize],
}

impl Kernel for Gather<'_> {
    fn run(
        &self,
        source: &PixelBuffer<Mip>,
        straight: impl Fn(&[u8]) -> [u8; 4],
    ) -> (Vec<u8>, bool) {
        let pixel_bytes = source.format().bytes_per_pixel();
        let row_bytes = source.row_bytes();
        let bytes = source.bytes();
        let mut out = Vec::with_capacity(self.columns.len() * self.rows.len() * SCREEN_BYTES);
        let mut opaque = true;
        for &row in self.rows {
            let line = &bytes[row * row_bytes..(row + 1) * row_bytes];
            for &column in self.columns {
                let start = column * pixel_bytes;
                let pixel = straight(&line[start..start + pixel_bytes]);
                opaque &= pixel[3] == u8::MAX;
                out.extend_from_slice(&premultiplied(pixel));
            }
        }
        (out, opaque)
    }
}

/// The source pixels each output pixel along one axis covers, and the share of each.
struct Footprints {
    /// Per output pixel: its first source pixel, counted from `read.start`, and how many.
    spans: Vec<(usize, usize)>,
    /// `stride` shares per output pixel, adding up to 1; those past its count are zero.
    shares: Vec<f32>,
    stride: usize,
    /// Source pixels read along the axis.
    read: Range<i32>,
}

impl Footprints {
    /// Output pixels `first..first + count` of a grid with `scale` output pixels per source
    /// pixel (at most 1), every output pixel offset by `phase`, over a source `length` pixels
    /// long: output pixel `u` covers source pixels `(u - phase) / scale` to
    /// `(u + 1 - phase) / scale`. The part past the source's ends is left out, and the rest
    /// counts in full.
    fn new(first: i32, count: u32, scale: f64, phase: f64, length: u32) -> Self {
        let last = f64::from(length);
        let covers: Vec<(f64, f64)> = (0..count)
            .map(|offset| {
                let u = f64::from(first) + f64::from(offset);
                let start = ((u - phase) / scale).clamp(0.0, last - 1.0);
                let end = ((u + 1.0 - phase) / scale).clamp(start, last);
                (start, end)
            })
            .collect();
        let low = covers.first().map_or(0.0, |cover| cover.0.floor());
        let high = covers
            .last()
            .map_or(1.0, |cover| cover.1.ceil().max(low + 1.0));
        let spans: Vec<(usize, usize)> = covers
            .iter()
            .map(|&(start, end)| {
                let from = start.floor();
                let to = end.ceil().max(from + 1.0);
                (index(from - low), index(to - from))
            })
            .collect();
        let stride = spans.iter().map(|span| span.1).max().unwrap_or(1);
        let mut shares = vec![0.0_f32; stride * spans.len()];
        for ((&(start, end), &(from, taken)), row) in covers
            .iter()
            .zip(&spans)
            .zip(shares.chunks_exact_mut(stride))
        {
            let length = end - start;
            for (offset, share) in row.iter_mut().take(taken).enumerate() {
                let pixel = low + float(from + offset);
                let overlap = end.min(pixel + 1.0) - start.max(pixel);
                *share = if length > 0.0 {
                    narrow(overlap.max(0.0) / length)
                } else {
                    1.0
                };
            }
        }
        Self {
            spans,
            shares,
            stride,
            read: whole(low)..whole(high),
        }
    }

    fn each(&self) -> impl Iterator<Item = (&(usize, usize), &[f32])> {
        self.spans.iter().zip(self.shares.chunks_exact(self.stride))
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "non-negative whole numbers of pixels, far inside usize"
)]
fn index(value: f64) -> usize {
    value as usize
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "whole numbers of pixels inside a canvas, far inside i32"
)]
fn whole(value: f64) -> i32 {
    value as i32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a pixel index is far inside f64's exact integers"
)]
fn float(value: usize) -> f64 {
    value as f64
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a share between 0 and 1 needs no more than f32 holds"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

/// The average of the source pixels each output pixel covers, weighted by how much of each it
/// covers and by alpha, so a transparent pixel's color lends nothing; premultiplied. Across
/// first, then down.
struct Average<'a> {
    columns: &'a Footprints,
    rows: &'a Footprints,
}

impl Kernel for Average<'_> {
    fn run(
        &self,
        source: &PixelBuffer<Mip>,
        straight: impl Fn(&[u8]) -> [u8; 4],
    ) -> (Vec<u8>, bool) {
        let pixel_bytes = source.format().bytes_per_pixel();
        let row_bytes = source.row_bytes();
        let width = self.columns.spans.len();
        let height = usize::try_from(source.rect().height()).unwrap_or(0);
        // premultiplied sums for each output column, along every source row read
        let mut across = vec![[0.0_f32; 4]; width * height];
        for (line, sums) in source
            .bytes()
            .chunks_exact(row_bytes)
            .zip(across.chunks_exact_mut(width))
        {
            for (sum, (&(from, taken), shares)) in sums.iter_mut().zip(self.columns.each()) {
                for (offset, &share) in shares.iter().take(taken).enumerate() {
                    let start = (from + offset) * pixel_bytes;
                    let [red, green, blue, alpha] = straight(&line[start..start + pixel_bytes]);
                    let covered = f32::from(alpha) / 255.0 * share;
                    sum[0] += f32::from(red) * covered;
                    sum[1] += f32::from(green) * covered;
                    sum[2] += f32::from(blue) * covered;
                    sum[3] += f32::from(alpha) * share;
                }
            }
        }
        let mut out = Vec::with_capacity(width * self.rows.spans.len() * SCREEN_BYTES);
        let mut opaque = true;
        let mut down = vec![[0.0_f32; 4]; width];
        for (&(from, taken), shares) in self.rows.each() {
            down.fill([0.0; 4]);
            for (offset, &share) in shares.iter().take(taken).enumerate() {
                let line = &across[(from + offset) * width..(from + offset + 1) * width];
                for (sum, part) in down.iter_mut().zip(line) {
                    for (total, value) in sum.iter_mut().zip(part) {
                        *total += value * share;
                    }
                }
            }
            for sum in &down {
                let alpha = byte(sum[3]);
                let color = |value: f32| byte(value).min(alpha);
                opaque &= alpha == u8::MAX;
                out.extend_from_slice(&[color(sum[0]), color(sum[1]), color(sum[2]), alpha]);
            }
        }
        (out, opaque)
    }
}

/// Each output pixel's source pixel along an axis: the pixel under its center at `scale`
/// output pixels per source pixel, each offset by `phase`, within a source `length` long; for
/// a reduced level as it is (scale 1, no phase), the pixel itself, its edge repeated beyond it.
fn picked(pixels: Range<i32>, scale: f64, phase: f64, length: u32) -> Vec<i32> {
    let last = f64::from(length) - 1.0;
    pixels
        .map(|u| {
            whole(
                ((f64::from(u) + 0.5 - phase) / scale)
                    .floor()
                    .clamp(0.0, last),
            )
        })
        .collect()
}

/// The reduced level an exact grid at `factor` device pixels per document pixel reads, and its
/// device pixels per source pixel: level 0 from 100% up, a reduced level's own at its zoom, and
/// otherwise the coarsest with at least [`AVERAGE_FROM`] of its pixels per device pixel.
#[expect(
    clippy::float_cmp,
    reason = "doubling is exact, so only a reduced level's own zoom reaches exactly 1"
)]
fn source_level(factor: f64, top: u32) -> (u32, f64) {
    let mut level = 0;
    let mut scale = factor;
    while level < top && (scale * 2.0 <= 1.0 / AVERAGE_FROM || scale * 2.0 == 1.0) {
        level += 1;
        scale *= 2.0;
    }
    (level, scale)
}

/// Reads `columns` and `rows` of `level` and picks them.
fn copied(
    compositor: &dyn Compositor,
    level: u32,
    columns: &[i32],
    rows: &[i32],
) -> Result<(Vec<u8>, bool), RenderError> {
    let span = |picks: &[i32]| {
        let low = picks.iter().copied().min().unwrap_or(0);
        let high = picks.iter().copied().max().unwrap_or(0) + 1;
        (low, high)
    };
    let ((left, right), (top, bottom)) = (span(columns), span(rows));
    let source = compositor.composite(level, Rect::from_edges(left, top, right, bottom))?;
    let from = |picks: &[i32], low: i32| -> Vec<usize> {
        picks
            .iter()
            .map(|&pick| usize::try_from(pick - low).unwrap_or(0))
            .collect()
    };
    let (columns, rows) = (from(columns, left), from(rows, top));
    let gather = Gather {
        columns: &columns,
        rows: &rows,
    };
    Ok(by_format(&source, &gather))
}

/// Reads what `columns` and `rows` cover of `level` and averages it.
fn averaged(
    compositor: &dyn Compositor,
    level: u32,
    columns: &Footprints,
    rows: &Footprints,
) -> Result<(Vec<u8>, bool), RenderError> {
    let region = Rect::from_edges(
        columns.read.start,
        rows.read.start,
        columns.read.end,
        rows.read.end,
    );
    let source = compositor.composite(level, region)?;
    Ok(by_format(&source, &Average { columns, rows }))
}

/// Runs `kernel` with a reader of `source`'s pixels as straight RGBA, chosen once per tile.
fn by_format(source: &PixelBuffer<Mip>, kernel: &impl Kernel) -> (Vec<u8>, bool) {
    let format = source.format();
    match (format.model, format.depth, format.alpha) {
        (ColorModel::Gray, Depth::U8, false) => kernel.run(source, |p| [p[0], p[0], p[0], 255]),
        (ColorModel::Gray, Depth::U8, true) => kernel.run(source, |p| [p[0], p[0], p[0], p[1]]),
        (ColorModel::Rgb, Depth::U8, false) => kernel.run(source, |p| [p[0], p[1], p[2], 255]),
        (ColorModel::Rgb, Depth::U8, true) => kernel.run(source, |p| [p[0], p[1], p[2], p[3]]),
    }
}

/// Renders the tile at `coord` of `grid` in display RGBA with premultiplied alpha.
///
/// A reduced level's tile is its pixels as they are, its edge repeated into the gutter. An exact
/// grid's tile shows, from 100% up, the document pixel under each device pixel's center; at a
/// reduced level's own zoom, that level's pixels; and below 100% otherwise the average of the
/// source pixels each device pixel covers. Every pixel is offset by the grid's phase.
///
/// # Errors
///
/// Returns [`RenderError::OutsideGrid`] if `coord` is outside `grid`, or propagates compositor errors.
pub fn produce(
    compositor: &dyn Compositor,
    grid: &ScreenGrid,
    coord: ScreenTileCoord,
) -> Result<ScreenTile, RenderError> {
    let area = grid.tile_area(coord);
    if area.is_empty() {
        return Err(RenderError::OutsideGrid);
    }
    let texture: Rect<Zoomed> = grid.texture_area(coord);
    let canvas = compositor.canvas();
    let (pixels, opaque) = match grid.kind() {
        Kind::Level(level) => {
            let level = level.min(compositor.top_level());
            let (width, height) = level_size(canvas, level);
            let columns = picked(texture.left()..texture.right(), 1.0, 0.0, width);
            let rows = picked(texture.top()..texture.bottom(), 1.0, 0.0, height);
            copied(compositor, level, &columns, &rows)?
        }
        Kind::Exact { zoom, phase } => {
            let (level, scale) = source_level(zoom.factor(), compositor.top_level());
            let (width, height) = level_size(canvas, level);
            if scale >= 1.0 {
                let columns = picked(texture.left()..texture.right(), scale, phase.x, width);
                let rows = picked(texture.top()..texture.bottom(), scale, phase.y, height);
                copied(compositor, level, &columns, &rows)?
            } else {
                let columns =
                    Footprints::new(texture.left(), texture.width(), scale, phase.x, width);
                let rows = Footprints::new(texture.top(), texture.height(), scale, phase.y, height);
                averaged(compositor, level, &columns, &rows)?
            }
        }
    };
    Ok(ScreenTile {
        width: texture.width(),
        height: texture.height(),
        opaque,
        pixels: pixels.into(),
    })
}

#[cfg(test)]
mod tests {
    use photolith_document::CanvasSize;
    use photolith_pixels::PixelFormat;

    use super::{ScreenTile, produce};
    use crate::RenderError;
    use crate::mip::Pyramid;
    use crate::testing::{GRAY, GRAY_ALPHA, RGB, RGBA, pyramid};
    use crate::view::{GUTTER, Phase, ScreenGrid, ScreenTileCoord, Zoom};

    fn grid_at(image: &Pyramid, zoom: f64, phase: Phase) -> ScreenGrid {
        let canvas = crate::Compositor::canvas(image);
        ScreenGrid::exact(canvas, Zoom::clamped(zoom).unwrap(), phase)
    }

    fn tile_at(image: &Pyramid, zoom: f64, x: u32, y: u32) -> ScreenTile {
        let grid = grid_at(image, zoom, Phase::default());
        produce(image, &grid, ScreenTileCoord { x, y }).unwrap()
    }

    /// The tile's gray shades and alpha, checking each pixel is gray.
    fn shades_of(tile: &ScreenTile) -> Vec<(u8, u8)> {
        tile.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| {
                assert_eq!((pixel[1], pixel[2]), (pixel[0], pixel[0]));
                (pixel[0], pixel[3])
            })
            .collect()
    }

    fn shades(
        format: PixelFormat,
        width: u32,
        height: u32,
        bytes: &[u8],
        zoom: f64,
    ) -> (u32, u32, Vec<u8>) {
        let tile = tile_at(&pyramid(format, width, height, bytes), zoom, 0, 0);
        let shades = shades_of(&tile)
            .into_iter()
            .map(|(shade, alpha)| {
                assert_eq!(alpha, 255);
                shade
            })
            .collect();
        (tile.width, tile.height, shades)
    }

    #[test]
    fn at_actual_size_every_tile_holds_the_source_pixels_exactly() {
        let color = |x: u32, y: u32| [u8::try_from(x % 256).unwrap(), u8::try_from(y).unwrap(), 77];
        let bytes: Vec<u8> = (0..2)
            .flat_map(|y| (0..300).flat_map(move |x| color(x, y)))
            .collect();
        let image = pyramid(RGB, 300, 2, &bytes);

        for (tile_x, columns) in [(0, 0..256), (1, 256..300)] {
            let tile = tile_at(&image, 1.0, tile_x, 0);
            let expected: Vec<u8> = (0..2)
                .flat_map(|y| {
                    columns
                        .clone()
                        .flat_map(move |x| [&color(x, y)[..], &[255]].concat())
                })
                .collect();
            assert_eq!((tile.width, tile.height), (columns.end - columns.start, 2));
            assert_eq!(*tile.pixels, *expected);
            assert!(tile.opaque);
        }
    }

    #[test]
    fn above_actual_size_each_source_pixel_becomes_a_block() {
        assert_eq!(
            shades(GRAY, 2, 1, &[10, 20], 2.0),
            (4, 2, vec![10, 10, 20, 20, 10, 10, 20, 20])
        );
    }

    #[test]
    fn at_a_zoom_between_whole_numbers_pixels_are_repeated_not_blended() {
        // Device pixel centers at 0.5, 1.5 and 2.5 are over the document at
        // 0.33, 1.0 and 1.67.
        assert_eq!(shades(GRAY, 2, 1, &[10, 20], 1.5), (3, 1, vec![10, 20, 20]));
    }

    #[test]
    fn a_phase_moves_the_blocks_by_its_fraction() {
        // With the canvas half a pixel before the whole pixel the tile starts at, the centers
        // at 0.5, 1.5 and 2.5 are over the document at 0.5, 1.0 and 1.5: the first block is one
        // pixel shorter, and the canvas covers one pixel fewer.
        let image = pyramid(GRAY, 2, 1, &[10, 20]);
        let row = |phase: f64| -> Vec<u8> {
            let grid = grid_at(&image, 2.0, Phase { x: phase, y: 0.0 });
            let tile = produce(&image, &grid, ScreenTileCoord { x: 0, y: 0 }).unwrap();
            let width = usize::try_from(tile.width).unwrap();
            shades_of(&tile)[..width]
                .iter()
                .map(|&(shade, _)| shade)
                .collect()
        };
        assert_eq!(row(0.0), [10, 10, 20, 20]);
        assert_eq!(row(-0.5), [10, 20, 20]);
    }

    #[test]
    fn at_half_size_the_tile_is_the_first_reduced_copy() {
        #[rustfmt::skip]
        let bytes = [
            0, 0,   10, 20,
            0, 1,   30, 42,
        ];
        assert_eq!(shades(GRAY, 4, 2, &bytes, 0.5), (2, 1, vec![0, 26]));
    }

    #[test]
    fn at_a_quarter_size_the_tile_is_the_second_reduced_copy() {
        let bytes: Vec<u8> = (0..4)
            .flat_map(|_| [40, 40, 40, 40, 80, 80, 80, 80])
            .collect();
        assert_eq!(shades(GRAY, 8, 4, &bytes, 0.25), (2, 1, vec![40, 80]));
    }

    #[test]
    fn below_actual_size_each_device_pixel_averages_what_it_covers() {
        // At 75% each device pixel covers 4/3 of a document pixel: the first all of 0 and a
        // third of 100, the second two thirds each of 100 and 200, the third a third of 200
        // and all of 40, each sum divided by 4/3.
        assert_eq!(
            shades(GRAY, 4, 1, &[0, 100, 200, 40], 0.75),
            (3, 1, vec![25, 150, 80])
        );
    }

    #[test]
    fn a_transparent_neighbor_lends_no_color_to_an_average() {
        // The second pixel is transparent, so its color, 200, lends nothing. The first device
        // pixel is three quarters of gray 100 and a quarter of nothing: alpha 191, color 75
        // premultiplied. The second is half nothing and half gray 50: alpha 128, color 25.
        let bytes = [100, 255, 200, 0, 50, 255, 50, 255];
        let tile = tile_at(&pyramid(GRAY_ALPHA, 4, 1, &bytes), 0.75, 0, 0);
        assert_eq!(shades_of(&tile), [(75, 191), (25, 128), (50, 255)]);
        assert!(!tile.opaque);
    }

    #[test]
    fn transparency_stays_in_the_tile_premultiplied() {
        let bytes = [255, 0, 0, 255, 255, 0, 0, 0, 0, 0, 255, 128, 10, 20, 30, 0];
        let tile = tile_at(&pyramid(RGBA, 4, 1, &bytes), 1.0, 0, 0);
        #[rustfmt::skip]
        assert_eq!(*tile.pixels, [
            255, 0, 0, 255,
            0, 0, 0, 0,
            0, 0, 128, 128,
            0, 0, 0, 0,
        ]);
        assert!(!tile.opaque);
    }

    #[test]
    fn a_reduced_level_repeats_its_edge_into_the_gutter() {
        let bytes: Vec<u8> = (0..3)
            .flat_map(|y| (0..3).map(move |x| y * 10 + x))
            .collect();
        let image = pyramid(GRAY, 3, 3, &bytes);
        let canvas = CanvasSize::new(3, 3).unwrap();
        let grid = ScreenGrid::level(canvas, 0);
        let tile = produce(&image, &grid, ScreenTileCoord { x: 0, y: 0 }).unwrap();
        let side = 3 + 2 * GUTTER;
        assert_eq!((tile.width, tile.height), (side, side));
        let rows: Vec<Vec<u8>> = shades_of(&tile)
            .chunks(side as usize)
            .map(|row| row.iter().map(|&(shade, _)| shade).collect())
            .collect();
        assert_eq!(rows[0], [0, 0, 0, 1, 2, 2, 2]);
        assert_eq!(rows[3], [10, 10, 10, 11, 12, 12, 12]);
        assert_eq!(rows[6], [20, 20, 20, 21, 22, 22, 22]);
    }

    /// The average of the level's pixels over each device pixel's footprint, worked out pixel
    /// by pixel in `f64`: the reference the separable average is checked against.
    fn slow_average(
        level: &[(u8, u8)],
        length: u32,
        out: u32,
        scale: f64,
        phase: f64,
    ) -> Vec<(u8, u8)> {
        let last = f64::from(length);
        (0..out)
            .map(|u| {
                let start = ((f64::from(u) - phase) / scale).clamp(0.0, last - 1.0);
                let end = ((f64::from(u) + 1.0 - phase) / scale).clamp(start, last);
                let (mut color, mut alpha) = (0.0, 0.0);
                for (index, &(shade, coverage)) in level.iter().enumerate() {
                    let pixel = f64::from(u32::try_from(index).unwrap());
                    let share = (end.min(pixel + 1.0) - start.max(pixel)).max(0.0) / (end - start);
                    color += f64::from(shade) * f64::from(coverage) / 255.0 * share;
                    alpha += f64::from(coverage) * share;
                }
                let alpha = alpha.round();
                (to_byte(color.round().min(alpha)), to_byte(alpha))
            })
            .collect()
    }

    fn to_byte(value: f64) -> u8 {
        u8::try_from(format!("{value:.0}").parse::<u32>().unwrap()).unwrap()
    }

    #[test]
    fn the_average_agrees_with_one_worked_out_pixel_by_pixel() {
        // a fixed sequence, so every run checks the same images
        let mut seed = 0x9e37_79b9_u32;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let mut byte = || u8::try_from(next() % 256).unwrap();
        for _ in 0..200 {
            let length = u32::from(byte()) % 23 + 2;
            let pixels: Vec<(u8, u8)> = (0..length)
                .map(|_| {
                    let alpha = [0, 255, byte()][usize::from(byte() % 3)];
                    (byte(), alpha)
                })
                .collect();
            let bytes: Vec<u8> = pixels.iter().flat_map(|&(s, a)| [s, a]).collect();
            let image = pyramid(GRAY_ALPHA, length, 1, &bytes);
            // above 50% and below 100%, so the average reads the image's own pixels
            let zoom = 0.501 + f64::from(byte()) / 512.0;
            let phase = f64::from(byte()) / 255.0 - 0.5;
            let grid = grid_at(&image, zoom, Phase { x: phase, y: 0.0 });
            let tile = produce(&image, &grid, ScreenTileCoord { x: 0, y: 0 }).unwrap();
            let expected = slow_average(&pixels, length, tile.width, zoom, grid.phase().x);
            let found = shades_of(&tile);
            for (got, want) in found.iter().zip(&expected) {
                assert!(
                    got.0.abs_diff(want.0) <= 1 && got.1.abs_diff(want.1) <= 1,
                    "{length} pixels at {zoom}, phase {phase}: {found:?} against {expected:?}"
                );
            }
        }
    }

    #[test]
    fn an_image_smaller_than_a_device_pixel_shows_as_one_pixel() {
        assert_eq!(shades(GRAY, 1, 1, &[90], 0.01), (1, 1, vec![90]));
        assert_eq!(shades(GRAY, 3, 2, &[90; 6], 0.01), (1, 1, vec![90]));
    }

    #[test]
    fn a_tile_outside_the_grid_is_an_error() {
        let image = pyramid(GRAY, 2, 2, &[1; 4]);
        let grid = grid_at(&image, 1.0, Phase::default());
        let outside = produce(&image, &grid, ScreenTileCoord { x: 1, y: 0 });
        assert_eq!(outside.unwrap_err(), RenderError::OutsideGrid);
    }
}
