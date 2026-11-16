// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Halving an image, for the reduced copies a zoomed-out view is made from.

use std::error::Error;
use std::fmt;

use crate::buffer::{FormatMismatch, PixelBuffer};
use crate::format::Depth;
use crate::geometry::Space;

/// The two buffers given to [`downsample_2x`] do not fit each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownsampleError {
    /// The buffers are not in the same format.
    Format(FormatMismatch),
    /// The source is not exactly twice as wide and twice as high as the
    /// target.
    Size {
        /// Width and height of the source in pixels.
        source: (u32, u32),
        /// Width and height of the target in pixels.
        target: (u32, u32),
    },
}

impl fmt::Display for DownsampleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(error) => error.fmt(f),
            Self::Size { source, target } => write!(
                f,
                "a source of {}x{} pixels cannot be halved into {}x{}",
                source.0, source.1, target.0, target.1
            ),
        }
    }
}

impl Error for DownsampleError {}

impl From<FormatMismatch> for DownsampleError {
    fn from(error: FormatMismatch) -> Self {
        Self::Format(error)
    }
}

/// Writes into `target` the image in `source` at half the size: each target
/// pixel is the mean of the two-by-two block of source pixels it replaces.
///
/// With an alpha channel the colors are weighted by their alpha, so a fully
/// transparent pixel lends no color to its neighbors, and alpha itself is the
/// plain mean. The positions of the two buffers are not compared; they may
/// lie in different spaces.
///
/// # Errors
///
/// Fails, leaving `target` unchanged, when the formats differ or the source
/// is not exactly twice the target's width and height.
pub fn downsample_2x<A: Space, B: Space>(
    source: &PixelBuffer<A>,
    target: &mut PixelBuffer<B>,
) -> Result<(), DownsampleError> {
    let format = source.format();
    FormatMismatch::check(format, target.format())?;
    let from = (source.rect().width(), source.rect().height());
    let to = (target.rect().width(), target.rect().height());
    if (u64::from(to.0) * 2, u64::from(to.1) * 2) != (u64::from(from.0), u64::from(from.1)) {
        return Err(DownsampleError::Size {
            source: from,
            target: to,
        });
    }
    if target.bytes().is_empty() {
        return Ok(());
    }

    let channels = format.channels();
    let source_row = source.row_bytes();
    let target_row = target.row_bytes();
    let row_pairs = source.bytes().chunks_exact(source_row * 2);
    let halve_rows = match (format.depth, format.alpha) {
        (Depth::U8, false) => mean_u8,
        (Depth::U8, true) => alpha_weighted_mean_u8,
    };
    for (pair, out) in row_pairs.zip(target.bytes_mut().chunks_exact_mut(target_row)) {
        let (upper, lower) = pair.split_at(source_row);
        halve_rows(upper, lower, out, channels);
    }
    Ok(())
}

/// The rounded mean of each two-by-two block, channel by channel.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the rounded mean of four bytes is at most 255"
)]
fn mean_u8(upper: &[u8], lower: &[u8], out: &mut [u8], channels: usize) {
    let blocks = upper
        .chunks_exact(channels * 2)
        .zip(lower.chunks_exact(channels * 2));
    for (pixel, (above, below)) in out.chunks_exact_mut(channels).zip(blocks) {
        for (channel, value) in pixel.iter_mut().enumerate() {
            let sum = u16::from(above[channel])
                + u16::from(above[channels + channel])
                + u16::from(below[channel])
                + u16::from(below[channels + channel]);
            *value = ((sum + 2) / 4) as u8;
        }
    }
}

/// As [`mean_u8`] for pixels whose last channel is straight alpha: each color
/// is the mean weighted by alpha, and a block with no alpha at all is zero.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a mean of bytes, weighted or not, is at most 255"
)]
fn alpha_weighted_mean_u8(upper: &[u8], lower: &[u8], out: &mut [u8], channels: usize) {
    let alpha = channels - 1;
    let blocks = upper
        .chunks_exact(channels * 2)
        .zip(lower.chunks_exact(channels * 2));
    for (pixel, (above, below)) in out.chunks_exact_mut(channels).zip(blocks) {
        let block = [
            &above[..channels],
            &above[channels..],
            &below[..channels],
            &below[channels..],
        ];
        let weight: u32 = block.iter().map(|source| u32::from(source[alpha])).sum();
        pixel[alpha] = ((weight + 2) / 4) as u8;
        for (channel, value) in pixel[..alpha].iter_mut().enumerate() {
            let weighted: u32 = block
                .iter()
                .map(|source| u32::from(source[channel]) * u32::from(source[alpha]))
                .sum();
            let mean = (weighted + weight / 2).checked_div(weight);
            *value = mean.unwrap_or(0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DownsampleError, downsample_2x};
    use crate::buffer::PixelBuffer;
    use crate::format::{ColorModel, Depth, PixelFormat};
    use crate::geometry::{Document, Rect};

    const GRAY: PixelFormat = PixelFormat {
        model: ColorModel::Gray,
        depth: Depth::U8,
        alpha: false,
    };
    const RGB: PixelFormat = PixelFormat {
        model: ColorModel::Rgb,
        depth: Depth::U8,
        alpha: false,
    };
    const GRAY_ALPHA: PixelFormat = PixelFormat {
        model: ColorModel::Gray,
        depth: Depth::U8,
        alpha: true,
    };
    const RGBA: PixelFormat = PixelFormat {
        model: ColorModel::Rgb,
        depth: Depth::U8,
        alpha: true,
    };

    fn buffer(format: PixelFormat, width: i32, height: i32, bytes: &[u8]) -> PixelBuffer<Document> {
        let mut buffer = PixelBuffer::new(format, Rect::from_edges(0, 0, width, height)).unwrap();
        buffer.bytes_mut().copy_from_slice(bytes);
        buffer
    }

    fn halved(source: &PixelBuffer<Document>) -> Vec<u8> {
        let rect = source.rect();
        let half = Rect::from_edges(40, -40, 40 + rect.right() / 2, -40 + rect.bottom() / 2);
        let mut target = PixelBuffer::<Document>::new(source.format(), half).unwrap();
        downsample_2x(source, &mut target).unwrap();
        target.bytes().to_vec()
    }

    #[test]
    fn each_block_becomes_its_mean_rounded_to_nearest() {
        #[rustfmt::skip]
        let source = buffer(GRAY, 4, 2, &[
            0, 0,   10, 20,
            0, 1,   30, 42,
        ]);
        // 1 / 4 rounds down to 0; 102 / 4 = 25.5 rounds up to 26.
        assert_eq!(halved(&source), [0, 26]);

        let half = buffer(GRAY, 2, 2, &[255, 255, 255, 1]);
        // 766 / 4 = 191.5 rounds up to 192.
        assert_eq!(halved(&half), [192]);
    }

    #[test]
    fn channels_are_averaged_separately_and_rows_stay_in_order() {
        #[rustfmt::skip]
        let source = buffer(RGB, 2, 4, &[
            10, 0, 200,   30, 0, 200,
            10, 8, 200,   30, 8, 200,
            90, 90, 90,   90, 90, 90,
            90, 90, 90,   90, 90, 94,
        ]);
        assert_eq!(halved(&source), [20, 4, 200, 90, 90, 91]);
    }

    #[test]
    fn a_transparent_pixel_lends_no_color() {
        #[rustfmt::skip]
        let source = buffer(RGBA, 2, 2, &[
            200, 100, 50, 255,   0, 0, 0, 0,
            0, 0, 0, 0,          0, 0, 0, 0,
        ]);
        // The color survives; a quarter of the block is covered: 255 / 4
        // = 63.75, rounded to 64.
        assert_eq!(halved(&source), [200, 100, 50, 64]);
    }

    #[test]
    fn colors_are_weighted_by_their_alpha() {
        #[rustfmt::skip]
        let source = buffer(GRAY_ALPHA, 2, 2, &[
            100, 255,   200, 85,
            0, 0,       0, 0,
        ]);
        // Color: (100 * 255 + 200 * 85) / 340 = 125. Alpha: 340 / 4 = 85.
        assert_eq!(halved(&source), [125, 85]);
    }

    #[test]
    fn a_block_without_any_alpha_is_all_zero() {
        let source = buffer(
            RGBA,
            2,
            2,
            &[9, 9, 9, 0, 7, 7, 7, 0, 5, 5, 5, 0, 3, 3, 3, 0],
        );
        assert_eq!(halved(&source), [0, 0, 0, 0]);
    }

    #[test]
    fn full_values_stay_full() {
        let source = buffer(RGBA, 2, 2, &[255; 16]);
        assert_eq!(halved(&source), [255; 4]);
    }

    #[test]
    fn a_target_of_the_wrong_size_or_format_is_refused_unchanged() {
        let source = buffer(GRAY, 4, 2, &[9; 8]);

        let mut wide = buffer(GRAY, 3, 1, &[1, 2, 3]);
        assert_eq!(
            downsample_2x(&source, &mut wide),
            Err(DownsampleError::Size {
                source: (4, 2),
                target: (3, 1)
            })
        );
        assert_eq!(wide.bytes(), [1, 2, 3]);

        let mut other = buffer(GRAY_ALPHA, 2, 1, &[1, 2, 3, 4]);
        assert!(matches!(
            downsample_2x(&source, &mut other),
            Err(DownsampleError::Format(_))
        ));
        assert_eq!(other.bytes(), [1, 2, 3, 4]);
    }

    #[test]
    fn an_empty_source_halves_into_an_empty_target() {
        let source = buffer(RGBA, 0, 6, &[]);
        assert_eq!(halved(&source), [] as [u8; 0]);
    }
}
