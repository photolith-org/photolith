// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pre-blurred low-resolution canvas texture for translucent chrome backdrops.
//!
//! Built once per document and stretched by the presenter, avoiding per-frame GPU blur passes.

use crate::RenderError;
use crate::composite::Compositor;
use crate::screen::{Checker, ScreenTile, produce};
use crate::view::{ScreenGrid, ScreenTileCoord};

/// Blur reach per pass in glass pixels. Chosen: colors run together and shapes go.
const BLUR_REACH: u32 = 2;
/// Three box passes come close to a Gaussian.
const BLUR_PASSES: u32 = 3;

/// Transparent margin around the canvas in glass pixels to contain blur bleed.
pub const GLASS_MARGIN: u32 = BLUR_REACH * BLUR_PASSES;

const BYTES: usize = 4;

/// Builds a premultiplied RGBA blurred glass texture on [`ScreenGrid::glass`] padded by
/// [`GLASS_MARGIN`] on each side, the canvas laid over `checker` first as the presenter shows it.
///
/// # Errors
///
/// Propagates [`produce`] errors if compositing fails.
pub fn glass(compositor: &dyn Compositor, checker: Checker) -> Result<ScreenTile, RenderError> {
    let grid = ScreenGrid::glass(compositor.canvas());
    let inner = produce(compositor, &grid, ScreenTileCoord { x: 0, y: 0 })?;
    let (glass_width, glass_height) = (
        inner.width + 2 * GLASS_MARGIN,
        inner.height + 2 * GLASS_MARGIN,
    );
    let margin = GLASS_MARGIN as usize;
    let inner_width = inner.width as usize;
    let (width, height) = (glass_width as usize, glass_height as usize);
    let mut pixels = vec![[0_u8; BYTES]; width * height];
    for (row, line) in inner.pixels.chunks_exact(inner_width * BYTES).enumerate() {
        let start = (row + margin) * width + margin;
        for (column, (to, from)) in pixels[start..start + inner_width]
            .iter_mut()
            .zip(line.as_chunks::<BYTES>().0)
            .enumerate()
        {
            *to = over_checker(*from, checker, column, row);
        }
    }
    let mut scratch = Vec::with_capacity(width.max(height));
    let mut column = vec![[0_u8; BYTES]; height];
    for _ in 0..BLUR_PASSES {
        for row in pixels.chunks_exact_mut(width) {
            blur(row, &mut scratch);
        }
        for x in 0..width {
            for (y, pixel) in column.iter_mut().enumerate() {
                *pixel = pixels[y * width + x];
            }
            blur(&mut column, &mut scratch);
            for (y, pixel) in column.iter().enumerate() {
                pixels[y * width + x] = *pixel;
            }
        }
    }
    Ok(ScreenTile {
        width: glass_width,
        height: glass_height,
        opaque: false,
        pixels: pixels.into_flattened().into(),
    })
}

/// A premultiplied pixel laid over the checkerboard square it lies on, counted in the glass's
/// own pixels from the canvas's top-left corner, where a light square starts.
fn over_checker(pixel: [u8; BYTES], checker: Checker, column: usize, row: usize) -> [u8; BYTES] {
    let square = usize::try_from(checker.square.get()).unwrap_or(usize::MAX);
    let light = (column / square) % 2 == (row / square) % 2;
    let backdrop = if light { checker.light } else { checker.dark };
    let uncovered = 255 - u32::from(pixel[3]);
    let mix = |color: u8, behind: u8| {
        let behind = (u32::from(behind) * uncovered + 127) / 255;
        u8::try_from(u32::from(color) + behind).unwrap_or(u8::MAX)
    };
    [
        mix(pixel[0], backdrop[0]),
        mix(pixel[1], backdrop[1]),
        mix(pixel[2], backdrop[2]),
        u8::MAX,
    ]
}

/// 1D box blur with zero-padded edges.
fn blur(line: &mut [[u8; BYTES]], scratch: &mut Vec<[u8; BYTES]>) {
    let reach = BLUR_REACH as usize;
    let span = 2 * BLUR_REACH + 1;
    scratch.clear();
    scratch.extend_from_slice(line);
    for (index, pixel) in line.iter_mut().enumerate() {
        let near = &scratch[index.saturating_sub(reach)..(index + reach + 1).min(scratch.len())];
        let mut sums = [0_u32; BYTES];
        for other in near {
            for (sum, value) in sums.iter_mut().zip(other) {
                *sum += u32::from(*value);
            }
        }
        *pixel = sums.map(|sum| u8::try_from((sum + span / 2) / span).unwrap_or(u8::MAX));
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use super::{BYTES, GLASS_MARGIN, glass};
    use crate::testing::{RGB, pyramid};
    use crate::view::GLASS_EXTENT;

    const CHECKER: crate::Checker = crate::Checker {
        light: [255; 3],
        dark: [204; 3],
        square: NonZeroU32::MIN,
    };

    #[test]
    fn the_glass_is_the_canvas_fitted_small_in_a_margin_the_blur_spreads_into() {
        let (width, height) = (1000, 500);
        let red: Vec<u8> = [200, 0, 0].repeat(width * height);
        let glass = glass(&pyramid(RGB, 1000, 500, &red), CHECKER).unwrap();
        let (inner_width, inner_height) = (GLASS_EXTENT, GLASS_EXTENT / 2);
        assert_eq!(
            (glass.width, glass.height),
            (
                inner_width + 2 * GLASS_MARGIN,
                inner_height + 2 * GLASS_MARGIN
            )
        );
        let pixel = |x: u32, y: u32| {
            let at = (y * glass.width + x) as usize * BYTES;
            [0, 1, 2, 3].map(|channel| glass.pixels[at + channel])
        };
        assert_eq!(pixel(glass.width / 2, glass.height / 2), [200, 0, 0, 255]);
        assert_eq!(pixel(0, 0), [0, 0, 0, 0]);
        let [red, _, _, alpha] = pixel(GLASS_MARGIN - 1, glass.height / 2);
        assert!(alpha > 0 && alpha < 255, "{alpha}");
        // Premultiplied alpha invariant: color channels cannot exceed alpha.
        assert!(red <= alpha, "{red} {alpha}");
    }

    #[test]
    fn transparency_in_the_glass_shows_the_checkerboard_alternating_both_ways() {
        let checker = crate::Checker {
            light: [200; 3],
            dark: [100; 3],
            square: NonZeroU32::new(2).unwrap(),
        };
        let at = |column, row| super::over_checker([0; BYTES], checker, column, row)[0];
        assert_eq!(
            [at(0, 0), at(1, 1), at(2, 0), at(0, 2), at(2, 2)],
            [200, 200, 100, 100, 200]
        );
        // a pixel half covered by gray 100 over the light square: 50 + 200 / 2
        assert_eq!(
            super::over_checker([50, 50, 50, 128], checker, 0, 0)[0],
            50 + 100
        );
    }
}
