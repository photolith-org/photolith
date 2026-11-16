// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Making one screen tile: the composite resampled to device pixels, laid
//! over the transparency checkerboard, in the format a presenter draws.

use std::num::NonZeroU32;
use std::sync::Arc;

use photolith_pixels::{ColorModel, Depth, PixelBuffer, Point, Rect};

use crate::RenderError;
use crate::composite::Compositor;
use crate::mip::{Mip, level_size};
use crate::view::{ScreenGrid, ScreenTileCoord, Zoomed};

/// The pattern shown where the document is transparent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checker {
    /// The color of the square at the canvas's top-left corner, as red,
    /// green and blue encoded for the display.
    pub light: [u8; 3],
    /// The color of the squares next to it.
    pub dark: [u8; 3],
    /// The edge of a square in device pixels.
    pub square: NonZeroU32,
}

/// The pixels of one screen tile: row by row from the top, four bytes per
/// pixel in the order red, green, blue, alpha, premultiplied by alpha and
/// encoded for the display. Shared, never copied, on the way to the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenTile {
    /// The number of pixel columns.
    pub width: u32,
    /// The number of pixel rows.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub pixels: Arc<[u8]>,
}

/// Bytes per pixel of a screen tile.
const SCREEN_BYTES: usize = 4;

/// For one device pixel along one axis: the two source pixels it lies
/// between, counted from the start of the source region, and how far it is
/// from the first toward the second.
#[derive(Clone, Copy)]
struct Tap {
    near: usize,
    far: usize,
    toward_far: f32,
}

/// The source pixels one axis of a tile needs.
struct Axis {
    /// The first source pixel, in level coordinates.
    first: i32,
    /// The source pixel past the last.
    past: i32,
    taps: Vec<Tap>,
}

impl Axis {
    /// The taps for the device pixels `start..start + count` of a grid in
    /// which one source pixel is `scale` device pixels long and the source
    /// is `length` pixels long. Positions past either end of the source use
    /// the pixel at that end.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positions are clamped to the source before they are converted"
    )]
    fn new(start: i32, count: u32, scale: f64, length: u32) -> Self {
        let last = f64::from(length - 1);
        let exact = scale >= 1.0;
        let places: Vec<(f64, f64, f32)> = (0..count)
            .map(|offset| {
                let center = (f64::from(start) + f64::from(offset) + 0.5) / scale;
                if exact {
                    // At full size and above each device pixel shows the one
                    // source pixel its center falls in, unfiltered.
                    let nearest = center.floor().clamp(0.0, last);
                    (nearest, nearest, 0.0)
                } else {
                    let position = center - 0.5;
                    let near = position.floor();
                    let toward_far = (position - near) as f32;
                    (
                        near.clamp(0.0, last),
                        (near + 1.0).clamp(0.0, last),
                        toward_far,
                    )
                }
            })
            .collect();
        let first = places.iter().map(|place| place.0).fold(last, f64::min);
        let past = places.iter().map(|place| place.1).fold(0.0, f64::max) + 1.0;
        let taps = places
            .iter()
            .map(|&(near, far, toward_far)| Tap {
                near: (near - first) as usize,
                far: (far - first) as usize,
                toward_far,
            })
            .collect();
        Self {
            first: first as i32,
            past: past as i32,
            taps,
        }
    }
}

/// What every pixel of one tile shares.
struct Layout {
    columns: Axis,
    rows: Axis,
    /// Whether each device pixel shows exactly one source pixel.
    exact: bool,
    /// The tile's top-left device pixel in its grid.
    corner: Point<Zoomed>,
    checker: Checker,
}

impl Layout {
    /// For each column of the tile, whether it lies in an odd square of the
    /// checkerboard counted from the left.
    fn odd_columns(&self) -> Vec<bool> {
        let square = self.checker.square.get();
        let first = self.corner.x.cast_unsigned();
        (0..self.columns.taps.len())
            .map(|offset| {
                (first.wrapping_add(u32::try_from(offset).unwrap_or(0)) / square) % 2 == 1
            })
            .collect()
    }

    fn odd_row(&self, offset: usize) -> bool {
        let square = self.checker.square.get();
        let row = self
            .corner
            .y
            .cast_unsigned()
            .wrapping_add(u32::try_from(offset).unwrap_or(0));
        (row / square) % 2 == 1
    }
}

/// A pixel with straight alpha laid over an opaque backdrop.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a mix of two bytes with weights that sum to 255, divided by 255, is a byte"
)]
fn over(pixel: [u8; 4], backdrop: [u8; 3]) -> [u8; 4] {
    let alpha = u32::from(pixel[3]);
    let mix = |color: u8, behind: u8| {
        ((u32::from(color) * alpha + u32::from(behind) * (255 - alpha) + 127) / 255) as u8
    };
    [
        mix(pixel[0], backdrop[0]),
        mix(pixel[1], backdrop[1]),
        mix(pixel[2], backdrop[2]),
        255,
    ]
}

/// Four pixels with straight alpha, mixed by `weights`, laid over an opaque
/// backdrop. The colors are weighted by their alpha, so that a transparent
/// pixel lends no color to the mix.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is a weighted mean of bytes plus one half, between 0 and 256"
)]
fn mixed_over(pixels: [[u8; 4]; 4], weights: [f32; 4], backdrop: [u8; 3]) -> [u8; 4] {
    let mut color = [0.0_f32; 3];
    let mut alpha = 0.0_f32;
    for (pixel, weight) in pixels.iter().zip(weights) {
        let covered = f32::from(pixel[3]) * weight;
        alpha += covered;
        for (sum, &channel) in color.iter_mut().zip(pixel) {
            *sum += f32::from(channel) * covered;
        }
    }
    let uncovered = 255.0 - alpha;
    let finish = |sum: f32, behind: u8| ((sum + f32::from(behind) * uncovered) / 255.0 + 0.5) as u8;
    [
        finish(color[0], backdrop[0]),
        finish(color[1], backdrop[1]),
        finish(color[2], backdrop[2]),
        255,
    ]
}

/// Fills `out`, the pixels of the tile, from `source`. `straight` reads one
/// source pixel as red, green, blue and straight alpha.
fn fill(
    layout: &Layout,
    source: &PixelBuffer<Mip>,
    out: &mut [u8],
    straight: impl Fn(&[u8]) -> [u8; 4],
) {
    let pixel_bytes = source.format().bytes_per_pixel();
    let row_bytes = source.row_bytes();
    let bytes = source.bytes();
    let at = |row: usize, column: usize| {
        let start = row * row_bytes + column * pixel_bytes;
        straight(&bytes[start..start + pixel_bytes])
    };
    let odd_columns = layout.odd_columns();
    let out_rows = out.chunks_exact_mut(layout.columns.taps.len() * SCREEN_BYTES);

    for (row_offset, (row, out_row)) in layout.rows.taps.iter().zip(out_rows).enumerate() {
        let odd_row = layout.odd_row(row_offset);
        let columns = layout.columns.taps.iter().zip(&odd_columns);
        for ((column, &odd_column), pixel) in columns.zip(out_row.as_chunks_mut::<SCREEN_BYTES>().0)
        {
            let backdrop = if odd_column == odd_row {
                layout.checker.light
            } else {
                layout.checker.dark
            };
            *pixel = if layout.exact {
                over(at(row.near, column.near), backdrop)
            } else {
                let pixels = [
                    at(row.near, column.near),
                    at(row.near, column.far),
                    at(row.far, column.near),
                    at(row.far, column.far),
                ];
                let (across, down) = (column.toward_far, row.toward_far);
                let weights = [
                    (1.0 - across) * (1.0 - down),
                    across * (1.0 - down),
                    (1.0 - across) * down,
                    across * down,
                ];
                mixed_over(pixels, weights, backdrop)
            };
        }
    }
}

/// Makes the screen tile at `coord` of `grid` from what `compositor` shows.
///
/// From 100% up, each device pixel shows one document pixel unfiltered.
/// Below 100% the tile is filtered from the reduced copy just larger than
/// the tile needs. Where the document is transparent the checkerboard shows
/// through; a finished tile is opaque.
///
/// # Errors
///
/// Fails with [`RenderError::OutsideGrid`] when the grid has no tile at
/// `coord`, and when the compositor fails.
pub fn produce(
    compositor: &dyn Compositor,
    grid: &ScreenGrid,
    coord: ScreenTileCoord,
    checker: Checker,
) -> Result<ScreenTile, RenderError> {
    let area = grid.tile_area(coord);
    if area.is_empty() {
        return Err(RenderError::OutsideGrid);
    }

    // The most reduced copy that is still at least as large as the screen
    // needs: one of its pixels covers between one and two device pixels.
    let zoom = grid.zoom().factor();
    let mut level = 0;
    let mut scale = zoom;
    while scale * 2.0 <= 1.0 && level < compositor.top_level() {
        level += 1;
        scale *= 2.0;
    }

    let (width, height) = level_size(compositor.canvas(), level);
    let layout = Layout {
        columns: Axis::new(area.left(), area.width(), scale, width),
        rows: Axis::new(area.top(), area.height(), scale, height),
        exact: scale >= 1.0,
        corner: area.origin(),
        checker,
    };
    let region = Rect::from_edges(
        layout.columns.first,
        layout.rows.first,
        layout.columns.past,
        layout.rows.past,
    );
    let source = compositor.composite(level, region)?;

    let mut pixels = vec![0; area.width() as usize * area.height() as usize * SCREEN_BYTES];
    let format = source.format();
    match (format.model, format.depth, format.alpha) {
        (ColorModel::Gray, Depth::U8, false) => {
            fill(&layout, &source, &mut pixels, |p| [p[0], p[0], p[0], 255]);
        }
        (ColorModel::Gray, Depth::U8, true) => {
            fill(&layout, &source, &mut pixels, |p| [p[0], p[0], p[0], p[1]]);
        }
        (ColorModel::Rgb, Depth::U8, false) => {
            fill(&layout, &source, &mut pixels, |p| [p[0], p[1], p[2], 255]);
        }
        (ColorModel::Rgb, Depth::U8, true) => {
            fill(&layout, &source, &mut pixels, |p| [p[0], p[1], p[2], p[3]]);
        }
    }
    Ok(ScreenTile {
        width: area.width(),
        height: area.height(),
        pixels: pixels.into(),
    })
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use photolith_pixels::PixelFormat;

    use super::{Checker, ScreenTile, produce};
    use crate::RenderError;
    use crate::mip::Pyramid;
    use crate::testing::{GRAY, GRAY_ALPHA, RGB, RGBA, pyramid};
    use crate::view::{ScreenGrid, ScreenTileCoord, Zoom};

    const LIGHT: u8 = 200;
    const DARK: u8 = 100;

    fn checker(square: u32) -> Checker {
        Checker {
            light: [LIGHT; 3],
            dark: [DARK; 3],
            square: NonZeroU32::new(square).unwrap(),
        }
    }

    fn tile_at(image: &Pyramid, zoom: f64, x: u32, y: u32, square: u32) -> ScreenTile {
        let grid = ScreenGrid::new(
            crate::Compositor::canvas(image),
            Zoom::clamped(zoom).unwrap(),
        );
        produce(image, &grid, ScreenTileCoord { x, y }, checker(square)).unwrap()
    }

    /// The first tile of a gray image at `zoom`, as one gray value per
    /// pixel, after checking that every pixel is gray and opaque.
    fn shades(
        format: PixelFormat,
        width: u32,
        height: u32,
        bytes: &[u8],
        zoom: f64,
    ) -> (u32, u32, Vec<u8>) {
        let tile = tile_at(&pyramid(format, width, height, bytes), zoom, 0, 0, 2);
        let shades = tile
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| {
                assert_eq!((pixel[1], pixel[2], pixel[3]), (pixel[0], pixel[0], 255));
                pixel[0]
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
            let tile = tile_at(&image, 1.0, tile_x, 0, 8);
            let expected: Vec<u8> = (0..2)
                .flat_map(|y| {
                    columns
                        .clone()
                        .flat_map(move |x| [&color(x, y)[..], &[255]].concat())
                })
                .collect();
            assert_eq!((tile.width, tile.height), (columns.end - columns.start, 2));
            assert_eq!(*tile.pixels, *expected);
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
    fn below_actual_size_neighbors_are_blended_by_distance() {
        // At 75% the device pixel centers are over the document at 0.67,
        // 2.0 and 3.33, that is 0.17, 1.5 and 2.83 pixel centers along:
        // 100 / 6 = 16.7, (100 + 200) / 2, and 200 / 6 + 40 * 5 / 6 = 66.7.
        assert_eq!(
            shades(GRAY, 4, 1, &[0, 100, 200, 40], 0.75),
            (3, 1, vec![17, 150, 67])
        );
    }

    #[test]
    fn a_transparent_neighbor_lends_no_color_to_a_blend() {
        // The first device pixel is five sixths of gray 100 and one sixth of
        // a transparent pixel, which shows the light square behind it:
        // (100 * 5 + 200) / 6 = 116.7. The second is half transparent over
        // the light square and half gray 50: (200 + 50) / 2.
        let bytes = [100, 255, 0, 0, 50, 255, 50, 255];
        assert_eq!(
            shades(GRAY_ALPHA, 4, 1, &bytes, 0.75),
            (3, 1, vec![117, 125, 50])
        );
    }

    #[test]
    fn transparency_shows_the_checkerboard_and_the_tile_is_opaque() {
        let bytes = [255, 0, 0, 255, 255, 0, 0, 0, 0, 0, 255, 128, 10, 20, 30, 0];
        let tile = tile_at(&pyramid(RGBA, 4, 1, &bytes), 1.0, 0, 0, 2);
        // The third pixel is blue at 128 of 255 over a dark square:
        // (100 * 127 + 127) / 255 = 50 and (255 * 128 + 100 * 127 + 127) / 255 = 178.
        #[rustfmt::skip]
        assert_eq!(*tile.pixels, [
            255, 0, 0, 255,
            LIGHT, LIGHT, LIGHT, 255,
            50, 50, 178, 255,
            DARK, DARK, DARK, 255,
        ]);
    }

    #[test]
    fn the_checkerboard_alternates_both_ways() {
        let (_, _, shown) = shades(GRAY_ALPHA, 4, 4, &[0; 32], 1.0);
        #[rustfmt::skip]
        assert_eq!(shown, [
            LIGHT, LIGHT, DARK, DARK,
            LIGHT, LIGHT, DARK, DARK,
            DARK, DARK, LIGHT, LIGHT,
            DARK, DARK, LIGHT, LIGHT,
        ]);
    }

    #[test]
    fn the_checkerboard_runs_on_across_tiles() {
        let image = pyramid(GRAY_ALPHA, 300, 1, &[0; 600]);
        let first = tile_at(&image, 1.0, 0, 0, 128);
        let second = tile_at(&image, 1.0, 1, 0, 128);
        // Columns 128 to 255 are a dark square and 256 to 383 a light one.
        assert_eq!(first.pixels[255 * 4], DARK);
        assert_eq!(second.pixels[0], LIGHT);
        assert_eq!(second.pixels[43 * 4], LIGHT);
    }

    #[test]
    fn an_image_smaller_than_a_device_pixel_shows_as_one_pixel() {
        assert_eq!(shades(GRAY, 1, 1, &[90], 0.01), (1, 1, vec![90]));
        assert_eq!(shades(GRAY, 3, 2, &[90; 6], 0.01), (1, 1, vec![90]));
    }

    #[test]
    fn a_tile_outside_the_grid_is_an_error() {
        let image = pyramid(GRAY, 2, 2, &[1; 4]);
        let grid = ScreenGrid::new(crate::Compositor::canvas(&image), Zoom::ACTUAL);
        let outside = produce(&image, &grid, ScreenTileCoord { x: 1, y: 0 }, checker(2));
        assert_eq!(outside.unwrap_err(), RenderError::OutsideGrid);
    }
}
