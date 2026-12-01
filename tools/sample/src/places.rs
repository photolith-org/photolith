// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A picture whose every pixel says where in it it is, and the check that
//! part of a screenshot shows such a picture pixel for pixel. The check
//! needs no knowledge of how the window is laid out or what it shows of
//! the picture.

use std::error::Error;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// The pixel at `x`, `y`, both under 4096: the low eight bits of each in
/// red and green, the high four of both in blue. The low bits are in
/// reverse, so neighbors are far apart: in plain order a mix of two would
/// be the value of one of them, and a blurred picture would pass.
pub(crate) fn pixel(x: u32, y: u32, _width: u32, _height: u32) -> [u8; 3] {
    let ([x, across, ..], [y, down, ..]) = (x.to_le_bytes(), y.to_le_bytes());
    [x.reverse_bits(), y.reverse_bits(), across << 4 | down]
}

/// Where the pixel with this color is.
fn place([red, green, blue]: [u8; 3]) -> [u32; 2] {
    [(red, blue >> 4), (green, blue & 15)]
        .map(|(low, high)| u32::from_le_bytes([low.reverse_bits(), high, 0, 0]))
}

/// Part of a picture, in its pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Area {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// A picture read from a file.
pub(crate) struct Picture {
    width: u32,
    height: u32,
    /// Row by row from the top.
    pixels: Vec<[u8; 3]>,
}

impl Picture {
    /// Reads the PNG at `path`, its alpha left out.
    ///
    /// # Errors
    ///
    /// When it cannot be read, or is not in color with eight bits a channel.
    pub(crate) fn read(path: &Path) -> Result<Self, Box<dyn Error>> {
        let mut reader = png::Decoder::new(BufReader::new(File::open(path)?)).read_info()?;
        let size = reader.output_buffer_size().ok_or("it is too large")?;
        let mut bytes = vec![0; size];
        let info = reader.next_frame(&mut bytes)?;
        let channels = match (info.color_type, info.bit_depth) {
            (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
            (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
            other => return Err(format!("it holds {other:?}, not color in eight bits").into()),
        };
        let pixels = bytes[..info.buffer_size()]
            .chunks_exact(channels)
            .map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .collect();
        Ok(Self {
            width: info.width,
            height: info.height,
            pixels,
        })
    }

    fn at(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        let index = u64::from(y) * u64::from(self.width) + u64::from(x);
        self.pixels.get(usize::try_from(index).ok()?).copied()
    }
}

/// Checks that `area` of `picture` shows [`pixel`]s one for one, and gives
/// the place of its first.
///
/// # Errors
///
/// Says how many pixels are wrong, and which is the first.
pub(crate) fn check(picture: &Picture, area: Area) -> Result<[u32; 2], String> {
    let Area {
        x,
        y,
        width,
        height,
    } = area;
    let within = |start: u32, length: u32, whole: u32| {
        length > 0 && start.checked_add(length).is_some_and(|end| end <= whole)
    };
    if !within(x, width, picture.width) || !within(y, height, picture.height) {
        let (across, down) = (picture.width, picture.height);
        return Err(format!("{area:?} is not within {across} × {down} pixels"));
    }
    let first = picture.at(x, y).map(place).unwrap_or_default();
    let mut wrong = 0_u64;
    let mut example = None;
    for down in 0..height {
        for across in 0..width {
            let shown = picture.at(x + across, y + down);
            let expected = pixel(first[0] + across, first[1] + down, 0, 0);
            if shown != Some(expected) {
                wrong += 1;
                example.get_or_insert((x + across, y + down, shown, expected));
            }
        }
    }
    let Some((x, y, shown, expected)) = example else {
        return Ok(first);
    };
    let all = u64::from(width) * u64::from(height);
    let shown = shown.unwrap_or_default();
    Err(format!(
        "{wrong} of {all} pixels are not the picture's, the first at {x}, {y}: {shown:?}, not {expected:?}"
    ))
}

#[cfg(test)]
mod tests {
    use super::{Area, Picture, check, pixel, place};

    const AREA: Area = Area {
        x: 10,
        y: 20,
        width: 300,
        height: 270,
    };

    /// What a view shows at each of its pixels.
    type Shown = fn(u32, u32) -> [u8; 3];

    /// What a view of 400 by 300 shows when each of its pixels is what
    /// `shown` gives for it.
    fn view(shown: impl Fn(u32, u32) -> [u8; 3]) -> Picture {
        let shown = &shown;
        Picture {
            width: 400,
            height: 300,
            pixels: (0..300)
                .flat_map(|y| (0..400).map(move |x| shown(x, y)))
                .collect(),
        }
    }

    /// The picture's pixel where the view stands over it, across a change
    /// in the high bits of both coordinates.
    fn source(x: u32, y: u32) -> [u8; 3] {
        pixel(1900 + x, 1100 + y, 0, 0)
    }

    fn mix(a: [u8; 3], b: [u8; 3], share: u32) -> [u8; 3] {
        [0, 1, 2].map(|channel| {
            let [a, b] = [a, b].map(|color| u32::from(color[channel]));
            u8::try_from((a * (100 - share) + b * share + 50) / 100).unwrap_or(u8::MAX)
        })
    }

    #[test]
    fn every_pixel_says_where_it_is() {
        for x in 0..4096 {
            let y = 4095 - x;
            assert_eq!(place(pixel(x, y, 0, 0)), [x, y]);
        }
    }

    #[test]
    fn a_view_of_the_picture_itself_passes() {
        assert_eq!(check(&view(source), AREA), Ok([1910, 1120]));
        // what is around the area does not matter
        let framed = view(|x, y| match (x, y) {
            (10..310, 20..290) => source(x, y),
            _ => [0; 3],
        });
        assert_eq!(check(&framed, AREA), Ok([1910, 1120]));
    }

    #[test]
    fn one_wrong_pixel_fails_and_is_named() {
        for (x, y) in [(11, 20), (309, 289), (160, 150)] {
            let spoiled = view(|across, down| {
                let [red, green, blue] = source(across, down);
                let off = u8::from((across, down) == (x, y));
                [red, green, blue ^ off]
            });
            let problem = check(&spoiled, AREA).unwrap_err();
            assert!(problem.starts_with("1 of 81000 pixels"), "{problem}");
            assert!(problem.contains(&format!("at {x}, {y}:")), "{problem}");
        }
        // the first pixel says where all the others should be from
        let spoiled = view(|x, y| {
            if (x, y) == (10, 20) {
                [1; 3]
            } else {
                source(x, y)
            }
        });
        assert!(check(&spoiled, AREA).is_err());
    }

    #[test]
    fn a_blurred_stretched_or_torn_view_fails() {
        // between two pixels, even a little, either way
        for share in [1, 10, 50, 90] {
            let across = view(|x, y| mix(source(x, y), source(x + 1, y), share));
            assert!(check(&across, AREA).is_err(), "{share}% across");
            let down = view(|x, y| mix(source(x, y), source(x, y + 1), share));
            assert!(check(&down, AREA).is_err(), "{share}% down");
        }
        let views: [(&str, Shown); 5] = [
            ("enlarged", |x, y| source(x * 4 / 5, y * 4 / 5)),
            ("reduced", |x, y| source(x * 5 / 4, y * 5 / 4)),
            ("one column twice", |x, y| source(x - u32::from(x > 200), y)),
            ("one row left out", |x, y| source(x, y + u32::from(y > 200))),
            ("mirrored", |x, y| source(400 - x, y)),
        ];
        for (name, shown) in views {
            assert!(check(&view(shown), AREA).is_err(), "{name}");
        }
        assert!(check(&view(|_, _| [0; 3]), AREA).is_err(), "black");
    }

    #[test]
    fn an_area_that_is_empty_or_outside_fails() {
        let picture = view(source);
        for area in [
            Area { x: 101, ..AREA },
            Area { y: 31, ..AREA },
            Area { width: 0, ..AREA },
            Area { height: 0, ..AREA },
            Area {
                x: u32::MAX,
                ..AREA
            },
        ] {
            assert!(check(&picture, area).is_err(), "{area:?}");
        }
    }
}
