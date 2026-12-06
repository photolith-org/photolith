// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The glass: the whole canvas at a very low resolution, blurred, which
//! shows through the chrome with transparency effects on. Made once for a
//! document and stretched over the view, it costs a presenter one texture
//! where a blur under the chrome would cost a pass over it every frame.

use crate::RenderError;
use crate::composite::Compositor;
use crate::screen::{Checker, ScreenTile, produce};
use crate::view::{ScreenGrid, ScreenTileCoord};

/// How far one pass of the blur reaches each way, in the glass's pixels.
/// Chosen: colors run together and shapes go.
const BLUR_REACH: u32 = 2;

/// How many times the blur's box runs: three come close to a Gaussian.
const BLUR_PASSES: u32 = 3;

/// The transparent margin around the canvas that the blur spreads into, in
/// the glass's pixels: as far as its passes reach together.
pub const GLASS_MARGIN: u32 = BLUR_REACH * BLUR_PASSES;

/// Bytes per pixel, as a screen tile has them.
const BYTES: usize = 4;

/// The glass of the canvas `compositor` makes: the canvas as the grid of
/// [`ScreenGrid::glass`] shows it, transparent checks included, in a
/// transparent margin [`GLASS_MARGIN`] wide, blurred. Its pixels are a
/// screen tile's, premultiplied, so the blur mixes colors by how much each
/// covers.
///
/// # Errors
///
/// Fails as [`produce`] does, when the compositor fails.
pub fn glass(compositor: &dyn Compositor, checker: Checker) -> Result<ScreenTile, RenderError> {
    let grid = ScreenGrid::glass(compositor.canvas());
    let inner = produce(compositor, &grid, ScreenTileCoord { x: 0, y: 0 }, checker)?;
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
        for (to, from) in pixels[start..start + inner_width]
            .iter_mut()
            .zip(line.as_chunks::<BYTES>().0)
        {
            *to = *from;
        }
    }
    for _ in 0..BLUR_PASSES {
        for row in pixels.chunks_exact_mut(width) {
            blur(row);
        }
        let mut column = vec![[0_u8; BYTES]; height];
        for x in 0..width {
            for (y, pixel) in column.iter_mut().enumerate() {
                *pixel = pixels[y * width + x];
            }
            blur(&mut column);
            for (y, pixel) in column.iter().enumerate() {
                pixels[y * width + x] = *pixel;
            }
        }
    }
    Ok(ScreenTile {
        width: glass_width,
        height: glass_height,
        pixels: pixels.into_flattened().into(),
    })
}

/// Each pixel of `line` the mean of those within [`BLUR_REACH`] of it, the
/// line's ends counting as transparent beyond it.
fn blur(line: &mut [[u8; BYTES]]) {
    let reach = BLUR_REACH as usize;
    let span = 2 * BLUR_REACH + 1;
    let source = line.to_vec();
    for (index, pixel) in line.iter_mut().enumerate() {
        let near = &source[index.saturating_sub(reach)..(index + reach + 1).min(source.len())];
        let mut sums = [0_u32; BYTES];
        for other in near {
            for (sum, value) in sums.iter_mut().zip(other) {
                *sum += u32::from(*value);
            }
        }
        // rounded; at most 255, the mean of bytes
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
        // a red image twice as wide as high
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
        // the middle stays the image's own, the margin's corner clear
        assert_eq!(pixel(glass.width / 2, glass.height / 2), [200, 0, 0, 255]);
        assert_eq!(pixel(0, 0), [0, 0, 0, 0]);
        // just outside the canvas the blur has spread, fading
        let [red, _, _, alpha] = pixel(GLASS_MARGIN - 1, glass.height / 2);
        assert!(alpha > 0 && alpha < 255, "{alpha}");
        // premultiplied: no color brighter than its coverage allows
        assert!(red <= alpha, "{red} {alpha}");
    }
}
