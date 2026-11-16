// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Comparing a picture that a test produced with the stored picture it must
//! equal, for tests whose result is easier to look at than to write down.
//!
//! A stored picture is `tests/golden/<name>.png` in the crate of the test.
//! When a test's picture differs, or none is stored yet, the test fails and
//! leaves its own picture beside it as `<name>.actual.png`. Look at it, then
//! run `cargo xtask golden accept --reason <why>` to store it, or fix the
//! code. A picture is never stored without a reason.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::Path;

use png::{BitDepth, ColorType, Decoder, Encoder};

/// Bytes per pixel of a picture.
const PIXEL: usize = 4;

/// What follows the name of a picture that a test left to be looked at.
/// `cargo xtask golden` finds such files by this ending.
const ACTUAL: &str = ".actual.png";

/// A picture to compare: row by row from the top, four bytes per pixel,
/// stored as they are given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

impl Picture {
    /// A picture of `width` by `height` pixels that all hold `pixel`.
    #[must_use]
    pub fn filled(width: u32, height: u32, pixel: [u8; PIXEL]) -> Self {
        let count = width as usize * height as usize;
        Self {
            width,
            height,
            bytes: pixel.repeat(count),
        }
    }

    /// Copies a block of pixels into the picture with its top-left pixel at
    /// `left`, `top`. `block` holds rows of `block_width` pixels. Whatever
    /// falls outside the picture is left out.
    pub fn place(&mut self, left: i32, top: i32, block_width: u32, block: &[u8]) {
        let row_bytes = block_width as usize * PIXEL;
        if row_bytes == 0 {
            return;
        }
        // The columns of the block that fall inside the picture.
        let first = i64::from(left)
            .saturating_neg()
            .clamp(0, i64::from(block_width));
        let past = (i64::from(self.width) - i64::from(left)).clamp(first, i64::from(block_width));
        let (Ok(first), Ok(past)) = (usize::try_from(first), usize::try_from(past)) else {
            return;
        };
        for (offset, row) in block.chunks_exact(row_bytes).enumerate() {
            let Ok(offset) = i64::try_from(offset) else {
                return;
            };
            let y = i64::from(top) + offset;
            let x = i64::from(left) + i64::try_from(first).unwrap_or(0);
            if y < 0 || y >= i64::from(self.height) || first == past {
                continue;
            }
            let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
                continue;
            };
            let start = (y * self.width as usize + x) * PIXEL;
            let visible = &row[first * PIXEL..past * PIXEL];
            self.bytes[start..start + visible.len()].copy_from_slice(visible);
        }
    }

    fn read(path: &Path) -> Result<Self, String> {
        let unreadable = |problem: &dyn std::fmt::Display| format!("{}: {problem}", path.display());
        let file = File::open(path).map_err(|error| unreadable(&error))?;
        let mut reader = Decoder::new(BufReader::new(file))
            .read_info()
            .map_err(|error| unreadable(&error))?;
        if reader.output_color_type() != (ColorType::Rgba, BitDepth::Eight) {
            return Err(unreadable(&"a stored picture must be 8-bit RGBA"));
        }
        let size = reader
            .output_buffer_size()
            .ok_or_else(|| unreadable(&"the picture is too large"))?;
        let mut bytes = vec![0; size];
        let frame = reader
            .next_frame(&mut bytes)
            .map_err(|error| unreadable(&error))?;
        Ok(Self {
            width: frame.width,
            height: frame.height,
            bytes,
        })
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let unwritable = |problem: &dyn std::fmt::Display| format!("{}: {problem}", path.display());
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory).map_err(|error| unwritable(&error))?;
        }
        let file = File::create(path).map_err(|error| unwritable(&error))?;
        let mut encoder = Encoder::new(BufWriter::new(file), self.width, self.height);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|error| unwritable(&error))?;
        writer
            .write_image_data(&self.bytes)
            .map_err(|error| unwritable(&error))?;
        writer.finish().map_err(|error| unwritable(&error))
    }

    /// How this picture differs from `stored`, or `None` when they are
    /// equal.
    fn difference_from(&self, stored: &Self) -> Option<String> {
        if (self.width, self.height) != (stored.width, stored.height) {
            return Some(format!(
                "it is {}x{} pixels and the stored picture is {}x{}",
                self.width, self.height, stored.width, stored.height
            ));
        }
        let pixels = self
            .bytes
            .as_chunks::<PIXEL>()
            .0
            .iter()
            .zip(stored.bytes.as_chunks::<PIXEL>().0);
        let differing: Vec<(usize, u8)> = pixels
            .enumerate()
            .filter(|(_, (ours, theirs))| ours != theirs)
            .map(|(index, (ours, theirs))| {
                let furthest = ours.iter().zip(theirs).map(|(a, b)| a.abs_diff(*b)).max();
                (index, furthest.unwrap_or(0))
            })
            .collect();
        let &(first, _) = differing.first()?;
        let largest = differing
            .iter()
            .map(|&(_, furthest)| furthest)
            .max()
            .unwrap_or(0);
        let width = self.width as usize;
        Some(format!(
            "{} of {} pixels differ, the first at column {} of row {}; the largest difference in one channel is {largest}",
            differing.len(),
            self.bytes.len() / PIXEL,
            first % width,
            first / width,
        ))
    }
}

/// Compares `picture` with the one stored under `name` for the crate in
/// `crate_directory`. Tests call this through [`assert_golden`].
///
/// # Errors
///
/// Fails when the pictures differ or none is stored. The message says how
/// they differ and where the test's own picture was left.
pub fn compare(crate_directory: &Path, name: &str, picture: &Picture) -> Result<(), String> {
    let directory = crate_directory.join("tests").join("golden");
    let stored_path = directory.join(format!("{name}.png"));
    let actual_path = directory.join(format!("{name}{ACTUAL}"));

    let problem = if stored_path.exists() {
        picture.difference_from(&Picture::read(&stored_path)?)
    } else {
        Some("no picture is stored for it yet".to_owned())
    };
    let Some(problem) = problem else {
        // A picture left by an earlier failure no longer says anything.
        if actual_path.exists() {
            fs::remove_file(&actual_path)
                .map_err(|error| format!("{}: {error}", actual_path.display()))?;
        }
        return Ok(());
    };
    picture.write(&actual_path)?;
    Err(format!(
        "picture `{name}`: {problem}.\n\
         The test's picture is at {}.\n\
         Look at it; if it is right, store it with `cargo xtask golden accept --reason <why>`.",
        actual_path.display()
    ))
}

/// Fails the test unless the [`Picture`] equals the one stored under the
/// given name in the crate of the test.
#[macro_export]
macro_rules! assert_golden {
    ($name:expr, $picture:expr) => {
        if let Err(difference) = $crate::compare(
            ::std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
            $name,
            $picture,
        ) {
            panic!("{difference}");
        }
    };
}
