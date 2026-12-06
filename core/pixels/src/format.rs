// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pixel formats and channel layouts.

/// Color channel interpretation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorModel {
    /// Single luminance channel.
    Gray,
    /// Red, green, blue channel order.
    Rgb,
}

impl ColorModel {
    /// Number of color channels, excluding alpha.
    #[must_use]
    pub const fn color_channels(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::Rgb => 3,
        }
    }
}

/// Storage type of a single channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Depth {
    /// Unsigned 8-bit integer (`255` is full intensity).
    U8,
}

impl Depth {
    /// Size of one channel in bytes.
    #[must_use]
    pub const fn bytes(self) -> usize {
        match self {
            Self::U8 => 1,
        }
    }
}

/// Interleaved pixel layout: color channels followed by optional straight alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PixelFormat {
    /// Color channel model.
    pub model: ColorModel,
    /// Per-channel storage depth.
    pub depth: Depth,
    /// Trailing straight alpha channel present when true.
    pub alpha: bool,
}

impl PixelFormat {
    /// Total channel count, including alpha if present.
    #[must_use]
    pub const fn channels(self) -> usize {
        self.model.color_channels() + if self.alpha { 1 } else { 0 }
    }

    /// Size of one pixel in bytes.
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
