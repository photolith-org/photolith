// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Deterministic test-image generator and exact-pixel screenshot verifier.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a development tool: the terminal is its interface"
)]

mod places;

use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

use places::{Area, Picture};

struct Sample {
    name: &'static str,
    width: u32,
    height: u32,
    pixel: fn(x: u32, y: u32, width: u32, height: u32) -> [u8; 3],
}

const SAMPLES: [Sample; 2] = [
    // 80 MP benchmark image.
    Sample {
        name: "large-image",
        width: 10_000,
        height: 8_000,
        pixel: photo,
    },
    // Exceeds checked 100% viewports across all scales.
    Sample {
        name: "pixel-places",
        width: 4000,
        height: 3000,
        pixel: places::pixel,
    },
];

/// Grid line pitch (not a power of two so lines straddle tile boundaries).
const LINES: u32 = 100;

/// Deterministic gradient + noise + 1px grid lines (resists trivial PNG compression).
fn photo(x: u32, y: u32, width: u32, height: u32) -> [u8; 3] {
    if x.is_multiple_of(LINES) || y.is_multiple_of(LINES) {
        return [0; 3];
    }
    // 0..=191 ramp + 0..=63 noise stays within u8.
    let ramp = |at: u32, length: u32| u64::from(at) * 191 / u64::from(length.max(1));
    let [red, green, blue, _] = noise(x, y).to_le_bytes().map(|byte| u64::from(byte & 63));
    [
        ramp(x, width) + red,
        ramp(y, height) + green,
        ramp(width - x, width) + blue,
    ]
    .map(|value| u8::try_from(value).unwrap_or(u8::MAX))
}

/// xxHash32 avalanche mixer using the standard xxHash32 prime constants.
fn noise(x: u32, y: u32) -> u32 {
    const PRIMES: [u32; 3] = [0x9E37_79B1, 0x85EB_CA77, 0xC2B2_AE3D];
    let mut mixed = x.wrapping_mul(PRIMES[0]) ^ y.wrapping_mul(PRIMES[2]).rotate_left(17);
    mixed = (mixed ^ (mixed >> 15)).wrapping_mul(PRIMES[1]);
    mixed = (mixed ^ (mixed >> 13)).wrapping_mul(PRIMES[2]);
    mixed ^ (mixed >> 16)
}

fn write(sample: &Sample, out: impl Write) -> Result<(), Box<dyn Error>> {
    let &Sample { width, height, .. } = sample;
    let mut encoder = png::Encoder::new(out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    let mut rows = writer.stream_writer()?;
    for y in 0..height {
        let row: Vec<u8> = (0..width)
            .flat_map(|x| (sample.pixel)(x, y, width, height))
            .collect();
        rows.write_all(&row)?;
    }
    rows.finish()?;
    Ok(writer.finish()?)
}

fn make(name: &str, folder: &Path) -> Result<(), Box<dyn Error>> {
    let Some(sample) = SAMPLES.iter().find(|sample| sample.name == name) else {
        let names: Vec<&str> = SAMPLES.iter().map(|sample| sample.name).collect();
        return Err(format!("no sample `{name}`; there is: {}", names.join(", ")).into());
    };
    fs::create_dir_all(folder)?;
    // Write to `.part` and atomically rename after sync so interrupted runs leave no partial PNG.
    let (part, whole) = (
        folder.join(format!("{name}.part")),
        folder.join(format!("{name}.png")),
    );
    let mut out = BufWriter::new(File::create(&part)?);
    write(sample, &mut out)?;
    out.into_inner()?.sync_all()?;
    fs::rename(&part, &whole)?;
    println!("{}", whole.display());
    Ok(())
}

fn check(path: &Path, area: &[String]) -> Result<(), Box<dyn Error>> {
    let numbers: Vec<u32> = area
        .iter()
        .map(|word| word.parse())
        .collect::<Result<_, _>>()?;
    let &[x, y, width, height] = numbers.as_slice() else {
        return Err("the part takes four numbers: x, y, width and height".into());
    };
    let picture = Picture::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let area = Area {
        x,
        y,
        width,
        height,
    };
    let [across, down] = places::check(&picture, area)?;
    println!("{width} × {height} pixels, each the picture's own, from {across}, {down} on");
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.as_slice() {
        [command, path, area @ ..] if command == "check" => check(Path::new(path), area),
        [name, folder] => make(name, Path::new(folder)),
        _ => Err("usage: photolith-sample <name> <folder>, or check <screenshot> <x> <y> <width> <height>".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::io::Cursor;

    use super::{LINES, SAMPLES, Sample, photo, write};

    const SMALL: Sample = Sample {
        name: "small",
        width: 300,
        height: 200,
        pixel: photo,
    };

    #[test]
    fn a_picture_reads_back_as_its_pixels() {
        let mut file = Vec::new();
        write(&SMALL, &mut file).unwrap();
        let mut reader = png::Decoder::new(Cursor::new(file)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((info.width, info.height), (300, 200));
        assert_eq!(info.color_type, png::ColorType::Rgb);
        let expected: Vec<u8> = (0..200)
            .flat_map(|y| (0..300).flat_map(move |x| photo(x, y, 300, 200)))
            .collect();
        let wrong = pixels.iter().zip(&expected).position(|(a, b)| a != b);
        assert_eq!((pixels.len(), wrong), (expected.len(), None));
    }

    #[test]
    fn the_pixels_are_the_same_everywhere() {
        // Golden output pin: changing `photo` invalidates historical benchmark comparisons.
        let at = |x, y| photo(x, y, 10_000, 8_000);
        assert_eq!([at(0, 0), at(LINES, 7)], [[0; 3]; 2]);
        assert_eq!(
            [at(1, 1), at(5_001, 4_001), at(9_999, 7_999)],
            [[35, 4, 227], [95, 110, 120], [233, 218, 3]]
        );
    }

    #[test]
    fn it_is_noisy_so_it_does_not_compress_to_nothing() {
        let mut file = Vec::new();
        write(&SMALL, &mut file).unwrap();
        assert!(file.len() > 300 * 200 * 3 / 2, "{} bytes", file.len());
        let colors: HashSet<[u8; 3]> = (1..LINES).map(|x| photo(x, 1, 300, 200)).collect();
        assert!(colors.len() > 90, "{} colors", colors.len());
    }

    #[test]
    fn every_sample_has_its_own_name_and_some_pixels() {
        let names: HashSet<&str> = SAMPLES.iter().map(|sample| sample.name).collect();
        assert_eq!(names.len(), SAMPLES.len());
        for sample in &SAMPLES {
            assert!(sample.width > 0 && sample.height > 0, "{}", sample.name);
        }
        // `places::pixel` encodes 12-bit coordinates (max 4096).
        let places = SAMPLES.iter().find(|sample| sample.name == "pixel-places");
        assert!(places.is_some_and(|sample| sample.width.max(sample.height) <= 4096));
    }
}
