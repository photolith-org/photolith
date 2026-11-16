// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The description that travels with every block of pixels.

/// What the color channels of a pixel mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorModel {
    /// One channel of lightness.
    Gray,
    /// Red, green and blue, in that order.
    Rgb,
}

impl ColorModel {
    /// The number of color channels, not counting alpha.
    #[must_use]
    pub const fn color_channels(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::Rgb => 3,
        }
    }
}

/// How one channel of one pixel is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Depth {
    /// An unsigned byte; 255 is full intensity.
    U8,
}

impl Depth {
    /// The number of bytes one channel occupies.
    #[must_use]
    pub const fn bytes(self) -> usize {
        match self {
            Self::U8 => 1,
        }
    }
}

/// The layout of one pixel: the color channels first, then alpha when there
/// is one. Stored alpha is always straight, never premultiplied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PixelFormat {
    /// The meaning of the color channels.
    pub model: ColorModel,
    /// The storage of each channel.
    pub depth: Depth,
    /// Whether a straight alpha channel follows the color channels.
    pub alpha: bool,
}

impl PixelFormat {
    /// The number of channels in one pixel, alpha included.
    #[must_use]
    pub const fn channels(self) -> usize {
        self.model.color_channels() + if self.alpha { 1 } else { 0 }
    }

    /// The number of bytes one pixel occupies.
    #[must_use]
    pub const fn bytes_per_pixel(self) -> usize {
        self.channels() * self.depth.bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::{ColorModel, Depth, PixelFormat};

    #[test]
    fn pixel_size_counts_color_and_alpha() {
        let format = |model, alpha| PixelFormat {
            model,
            depth: Depth::U8,
            alpha,
        };
        assert_eq!(format(ColorModel::Gray, false).bytes_per_pixel(), 1);
        assert_eq!(format(ColorModel::Gray, true).bytes_per_pixel(), 2);
        assert_eq!(format(ColorModel::Rgb, false).bytes_per_pixel(), 3);
        assert_eq!(format(ColorModel::Rgb, true).bytes_per_pixel(), 4);
    }
}
