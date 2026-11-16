// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reading PNG files. Section numbers refer to the W3C Recommendation
//! "Portable Network Graphics (PNG) Specification (Third Edition)".

use std::io::Cursor;
use std::ops::ControlFlow;

use ::png::{BitDepth, ColorType, Decoder, DecodingError, InterlaceInfo, Reader, Transformations};
use photolith_pixels::{
    Canvas, ColorModel, Depth, PixelBuffer, PixelFormat, Point, Progress, Rect, TileGrid, Watch,
};

use crate::{Decode, DecodeError, Format, Image, ImageInfo, Opened};

pub(crate) const FORMAT: Format = Format { recognizes, open };

/// Section 5.2, "PNG signature".
const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// How many rows are decoded before they are moved into the tile store.
/// Chosen to keep the working memory small; nothing depends on the value.
const STRIP_ROWS: u32 = 64;

fn recognizes(bytes: &[u8]) -> bool {
    bytes.starts_with(&SIGNATURE)
}

fn damaged(error: &DecodingError) -> DecodeError {
    DecodeError::Damaged(error.to_string())
}

fn open(bytes: &[u8]) -> Opened<'_> {
    let mut decoder = Decoder::new(Cursor::new(bytes));
    // Palette entries become colors, gray of fewer than eight bits becomes
    // eight bits, and a transparency chunk becomes an alpha channel.
    decoder.set_transformations(Transformations::EXPAND);
    let reader = decoder.read_info().map_err(|error| damaged(&error))?;

    let (color, bits) = reader.output_color_type();
    let (model, alpha) = match color {
        ColorType::Grayscale => (ColorModel::Gray, false),
        ColorType::GrayscaleAlpha => (ColorModel::Gray, true),
        ColorType::Rgb => (ColorModel::Rgb, false),
        ColorType::Rgba => (ColorModel::Rgb, true),
        ColorType::Indexed => {
            return Err(DecodeError::Defect("the palette was not expanded".into()));
        }
    };
    let narrowed = match bits {
        BitDepth::Eight => false,
        BitDepth::Sixteen => true,
        BitDepth::One | BitDepth::Two | BitDepth::Four => {
            return Err(DecodeError::Defect(
                "samples under eight bits were not expanded".into(),
            ));
        }
    };
    let format = PixelFormat {
        model,
        depth: Depth::U8,
        alpha,
    };

    let header = reader.info();
    let row_bytes =
        u64::from(header.width) * u64::try_from(format.bytes_per_pixel()).unwrap_or(u64::MAX);
    // An interlaced image arrives out of order and is assembled whole before
    // it is stored, with one more row to narrow into; any other image is
    // stored strip by strip.
    let working_rows = if header.interlaced {
        u64::from(header.height) + u64::from(narrowed)
    } else {
        u64::from(header.height.min(STRIP_ROWS))
    };
    let info = ImageInfo {
        width: header.width,
        height: header.height,
        format,
        narrowed,
        working_bytes: row_bytes.saturating_mul(working_rows),
    };
    Ok(Box::new(PngDecode { reader, info }))
}

struct PngDecode<'a> {
    reader: Reader<Cursor<&'a [u8]>>,
    info: ImageInfo,
}

/// Rounds a 16-bit sample to the nearest 8-bit one: 65535 and 255 are both
/// full intensity.
fn narrow(sample: u16) -> u8 {
    let rounded = (u32::from(sample) * 255 + 32767) / 65535;
    u8::try_from(rounded).unwrap_or(u8::MAX)
}

/// Copies one decoded row into `target`, narrowing it on the way when the
/// file stores 16-bit samples (most significant byte first, section 7.1).
fn place(target: &mut [u8], row: &[u8], narrowed: bool) -> Result<(), DecodeError> {
    let stored = if narrowed {
        target.len() * 2
    } else {
        target.len()
    };
    if row.len() != stored {
        return Err(DecodeError::Defect(format!(
            "a row of {} bytes arrived where {stored} were expected",
            row.len()
        )));
    }
    if narrowed {
        for (out, sample) in target.iter_mut().zip(row.as_chunks::<2>().0) {
            *out = narrow(u16::from_be_bytes(*sample));
        }
    } else {
        target.copy_from_slice(row);
    }
    Ok(())
}

/// Counts decoded pixels and asks the caller whether to go on.
struct Counter<'w> {
    progress: Progress,
    ask: &'w mut Watch<'w>,
}

impl Counter<'_> {
    fn advance(&mut self, pixels: u64) -> Result<(), DecodeError> {
        self.progress.done += pixels;
        match (self.ask)(self.progress) {
            ControlFlow::Continue(()) => Ok(()),
            ControlFlow::Break(()) => Err(DecodeError::Cancelled),
        }
    }
}

impl PngDecode<'_> {
    /// Rows arrive from top to bottom: decode a strip, store it, repeat.
    fn decode_in_order(
        &mut self,
        bounds: Rect<Canvas>,
        pixels: &mut TileGrid<Canvas>,
        watch: &mut Counter<'_>,
    ) -> Result<(), DecodeError> {
        let info = self.info;
        let mut top = bounds.top();
        while top < bounds.bottom() {
            let bottom = top.saturating_add_unsigned(STRIP_ROWS).min(bounds.bottom());
            let mut strip = PixelBuffer::new(
                info.format,
                Rect::from_edges(bounds.left(), top, bounds.right(), bottom),
            )?;
            let row_bytes = strip.row_bytes();
            for target in strip.bytes_mut().chunks_exact_mut(row_bytes) {
                let row = self.reader.next_row().map_err(|error| damaged(&error))?;
                let row =
                    row.ok_or_else(|| DecodeError::Damaged("the image data ends early".into()))?;
                place(target, row.data(), info.narrowed)?;
                watch.advance(u64::from(info.width))?;
            }
            pixels.write_from(&strip)?;
            top = bottom;
        }
        // Asking once more makes the decoder verify the end of the image
        // data, checksum included.
        match self.reader.next_row().map_err(|error| damaged(&error))? {
            None => Ok(()),
            Some(_) => Err(DecodeError::Damaged(
                "the image data holds too many rows".into(),
            )),
        }
    }

    /// Rows arrive in seven passes over the image (section 8.2): assemble
    /// the whole image, then store it.
    fn decode_interlaced(
        &mut self,
        bounds: Rect<Canvas>,
        pixels: &mut TileGrid<Canvas>,
        watch: &mut Counter<'_>,
    ) -> Result<(), DecodeError> {
        let info = self.info;
        let pixel_bytes = info.format.bytes_per_pixel();
        let pixel_bits = u8::try_from(pixel_bytes * 8)
            .map_err(|_| DecodeError::Defect("a pixel is wider than a pass can place".into()))?;
        let mut whole = PixelBuffer::new(info.format, bounds)?;
        let row_bytes = whole.row_bytes();
        let single_row = Rect::<Canvas>::from_edges(
            bounds.left(),
            bounds.top(),
            bounds.right(),
            bounds.top().saturating_add(1),
        );
        let mut narrowing = PixelBuffer::new(info.format, single_row)?;

        while let Some(row) = self
            .reader
            .next_interlaced_row()
            .map_err(|error| damaged(&error))?
        {
            let InterlaceInfo::Adam7(pass) = *row.interlace() else {
                return Err(DecodeError::Defect(
                    "a row of an interlaced image carries no pass".into(),
                ));
            };
            let samples = if info.narrowed {
                let target = narrowing
                    .bytes_mut()
                    .get_mut(..row.data().len() / 2)
                    .ok_or_else(|| {
                        DecodeError::Defect("a pass row is longer than the image is wide".into())
                    })?;
                place(target, row.data(), true)?;
                &*target
            } else {
                row.data()
            };
            ::png::expand_interlaced_row(whole.bytes_mut(), row_bytes, samples, &pass, pixel_bits);
            watch.advance(u64::try_from(samples.len() / pixel_bytes).unwrap_or(u64::MAX))?;
        }
        pixels.write_from(&whole)?;
        Ok(())
    }
}

impl Decode for PngDecode<'_> {
    fn info(&self) -> ImageInfo {
        self.info
    }

    fn decode(mut self: Box<Self>, watch: &mut Watch<'_>) -> Result<Image, DecodeError> {
        let info = self.info;
        let bounds =
            Rect::from_size(Point::new(0, 0), info.width, info.height).ok_or_else(|| {
                DecodeError::Damaged("the image is larger than the coordinate range".into())
            })?;
        let header = self.reader.info();
        let interlaced = header.interlaced;
        let profile = header.icc_profile.as_ref().map(|profile| profile.to_vec());

        let mut pixels = TileGrid::new(info.format);
        let mut watch = Counter {
            progress: Progress {
                done: 0,
                total: bounds.area(),
            },
            ask: watch,
        };
        if interlaced {
            self.decode_interlaced(bounds, &mut pixels, &mut watch)?;
        } else {
            self.decode_in_order(bounds, &mut pixels, &mut watch)?;
        }
        Ok(Image {
            info,
            pixels,
            profile,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::ops::ControlFlow;

    use photolith_pixels::{Canvas, ColorModel, Depth, PixelBuffer, PixelFormat, Progress, Rect};

    use super::{STRIP_ROWS, narrow};
    use crate::{DecodeError, Image, open};

    // The test files are written here byte by byte, without the library that
    // reads them, so that the two cannot agree on a shared mistake.

    /// Annex D, "Sample CRC implementation", without the table.
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = u32::MAX;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    0xEDB8_8320 ^ (crc >> 1)
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// RFC 1950, section 8.2, "The Adler-32 algorithm".
    fn adler32(bytes: &[u8]) -> u32 {
        let (mut a, mut b) = (1_u32, 0_u32);
        for &byte in bytes {
            a = (a + u32::from(byte)) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }

    /// A zlib stream (RFC 1950) of stored blocks, which hold their data
    /// uncompressed (RFC 1951, section 3.2.4).
    fn zlib_stored(data: &[u8]) -> Vec<u8> {
        let mut stream = vec![0x78, 0x01];
        let mut blocks = data.chunks(usize::from(u16::MAX)).peekable();
        if blocks.peek().is_none() {
            stream.extend([1, 0, 0, 0xFF, 0xFF]);
        }
        while let Some(block) = blocks.next() {
            let len = u16::try_from(block.len()).unwrap();
            stream.push(u8::from(blocks.peek().is_none()));
            stream.extend(len.to_le_bytes());
            stream.extend((!len).to_le_bytes());
            stream.extend(block);
        }
        stream.extend(adler32(data).to_be_bytes());
        stream
    }

    /// Section 5.3, "Chunk layout".
    fn chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
        let mut bytes = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
        bytes.extend(kind);
        bytes.extend(data);
        bytes.extend(crc32(&[&kind, data].concat()).to_be_bytes());
        bytes
    }

    /// The fields of the image header that the tests vary (section 11.2.1).
    #[derive(Clone, Copy)]
    struct Header {
        width: u32,
        height: u32,
        bit_depth: u8,
        color_type: u8,
        interlace: u8,
    }

    const GRAY: u8 = 0;
    const RGB: u8 = 2;
    const PALETTE: u8 = 3;
    const RGBA: u8 = 6;

    /// A PNG file from its header, any chunks that go before the image
    /// data, and the scanlines in file order without their filter bytes.
    fn png(header: Header, before_data: &[Vec<u8>], scanlines: &[Vec<u8>]) -> Vec<u8> {
        let mut ihdr = [header.width.to_be_bytes(), header.height.to_be_bytes()].concat();
        ihdr.extend([header.bit_depth, header.color_type, 0, 0, header.interlace]);
        // Filter type 0 leaves the scanline as it is (section 9.2).
        let filtered: Vec<u8> = scanlines
            .iter()
            .flat_map(|line| [&[0][..], line].concat())
            .collect();

        let mut file = super::SIGNATURE.to_vec();
        file.extend(chunk(*b"IHDR", &ihdr));
        file.extend(before_data.concat());
        file.extend(chunk(*b"IDAT", &zlib_stored(&filtered)));
        file.extend(chunk(*b"IEND", &[]));
        file
    }

    fn header(width: u32, height: u32, bit_depth: u8, color_type: u8) -> Header {
        Header {
            width,
            height,
            bit_depth,
            color_type,
            interlace: 0,
        }
    }

    fn format(model: ColorModel, alpha: bool) -> PixelFormat {
        PixelFormat {
            model,
            depth: Depth::U8,
            alpha,
        }
    }

    fn decode(file: &[u8]) -> Result<Image, DecodeError> {
        open(file)?.decode(&mut |_| ControlFlow::Continue(()))
    }

    /// The decoded pixels of the whole image and one pixel beyond each edge.
    fn pixels_with_margin(image: &Image) -> Vec<u8> {
        let (width, height) = (
            i32::try_from(image.info.width).unwrap(),
            i32::try_from(image.info.height).unwrap(),
        );
        let around = Rect::<Canvas>::from_edges(-1, -1, width + 1, height + 1);
        let mut buffer = PixelBuffer::new(image.info.format, around).unwrap();
        image.pixels.read_into(&mut buffer).unwrap();
        buffer.bytes().to_vec()
    }

    #[test]
    fn content_that_is_not_an_image_is_unrecognized() {
        for content in [&b""[..], b"\x89PN", b"not an image at all"] {
            assert!(matches!(open(content), Err(DecodeError::Unrecognized)));
        }
    }

    #[test]
    fn color_with_alpha_lands_at_the_origin_and_nowhere_else() {
        let rows = vec![
            vec![1, 2, 3, 4, 5, 6, 7, 8],
            vec![9, 10, 11, 12, 13, 14, 15, 16],
        ];
        let image = decode(&png(header(2, 2, 8, RGBA), &[], &rows)).unwrap();

        assert_eq!((image.info.width, image.info.height), (2, 2));
        assert_eq!(image.info.format, format(ColorModel::Rgb, true));
        assert!(!image.info.narrowed);
        assert_eq!(image.profile, None);
        #[rustfmt::skip]
        assert_eq!(pixels_with_margin(&image), [
            0, 0, 0, 0,   0, 0, 0, 0,     0, 0, 0, 0,       0, 0, 0, 0,
            0, 0, 0, 0,   1, 2, 3, 4,     5, 6, 7, 8,       0, 0, 0, 0,
            0, 0, 0, 0,   9, 10, 11, 12,  13, 14, 15, 16,   0, 0, 0, 0,
            0, 0, 0, 0,   0, 0, 0, 0,     0, 0, 0, 0,       0, 0, 0, 0,
        ]);
    }

    #[test]
    fn sixteen_bit_samples_are_rounded_to_eight() {
        // 128 is just under half a step of 257 and 129 just over it.
        assert_eq!(
            [0, 128, 129, 0x8080, 0xFFFE, 0xFFFF].map(narrow),
            [0, 0, 1, 128, 255, 255]
        );

        let row = [0_u16, 129, 0x8080, 0xFFFF]
            .iter()
            .flat_map(|sample| sample.to_be_bytes())
            .collect();
        let image = decode(&png(header(4, 1, 16, GRAY), &[], &[row])).unwrap();
        assert!(image.info.narrowed);
        assert_eq!(image.info.format, format(ColorModel::Gray, false));
        assert_eq!(pixels_with_margin(&image)[7..11], [0, 1, 128, 255]);
    }

    #[test]
    fn one_bit_gray_becomes_black_and_white() {
        // Eight pixels packed into one byte, the leftmost in the highest bit
        // (section 7.2).
        let image = decode(&png(header(8, 1, 1, GRAY), &[], &[vec![0b1010_0011]])).unwrap();
        assert_eq!(image.info.format, format(ColorModel::Gray, false));
        assert_eq!(
            pixels_with_margin(&image)[11..19],
            [255, 0, 255, 0, 0, 0, 255, 255]
        );
    }

    #[test]
    fn a_palette_with_transparency_becomes_color_with_alpha() {
        let palette = chunk(*b"PLTE", &[10, 20, 30, 40, 50, 60, 70, 80, 90]);
        // Alpha for the first two entries; the third is opaque (section
        // 11.3.1.1).
        let transparency = chunk(*b"tRNS", &[0, 128]);
        let file = png(
            header(3, 1, 8, PALETTE),
            &[palette, transparency],
            &[vec![2, 0, 1]],
        );
        let image = decode(&file).unwrap();

        assert_eq!(image.info.format, format(ColorModel::Rgb, true));
        assert_eq!(
            pixels_with_margin(&image)[24..36],
            [70, 80, 90, 255, 10, 20, 30, 0, 40, 50, 60, 128]
        );
    }

    /// The scanlines of a `width` by `height` gray image in the order an
    /// interlaced file stores them, where the pixel at `x`, `y` has the
    /// value `shade(x, y)`. Passes as in section 8.2: for each, the first
    /// column and row and the steps between columns and rows.
    fn interlaced_scanlines(
        width: u32,
        height: u32,
        shade: impl Fn(u32, u32) -> Vec<u8>,
    ) -> Vec<Vec<u8>> {
        const PASSES: [(u32, u32, usize, usize); 7] = [
            (0, 0, 8, 8),
            (4, 0, 8, 8),
            (0, 4, 4, 8),
            (2, 0, 4, 4),
            (0, 2, 2, 4),
            (1, 0, 2, 2),
            (0, 1, 1, 2),
        ];
        let mut lines = Vec::new();
        for (first_x, first_y, step_x, step_y) in PASSES {
            if first_x >= width {
                continue;
            }
            for y in (first_y..height).step_by(step_y) {
                lines.push(
                    (first_x..width)
                        .step_by(step_x)
                        .flat_map(|x| shade(x, y))
                        .collect(),
                );
            }
        }
        lines
    }

    fn row_major(width: u32, height: u32, shade: impl Fn(u32, u32) -> Vec<u8>) -> Vec<u8> {
        (0..height)
            .flat_map(|y| (0..width).flat_map(|x| shade(x, y)).collect::<Vec<_>>())
            .collect()
    }

    fn without_margin(image: &Image) -> Vec<u8> {
        let rect = Rect::<Canvas>::from_edges(
            0,
            0,
            i32::try_from(image.info.width).unwrap(),
            i32::try_from(image.info.height).unwrap(),
        );
        let mut buffer = PixelBuffer::new(image.info.format, rect).unwrap();
        image.pixels.read_into(&mut buffer).unwrap();
        buffer.bytes().to_vec()
    }

    #[test]
    fn an_interlaced_image_is_put_back_in_order() {
        let shade = |x: u32, y: u32| vec![u8::try_from(y * 16 + x + 1).unwrap()];
        let mut interlaced = header(11, 9, 8, GRAY);
        interlaced.interlace = 1;
        let image = decode(&png(interlaced, &[], &interlaced_scanlines(11, 9, shade))).unwrap();

        assert_eq!(without_margin(&image), row_major(11, 9, shade));
        assert_eq!(image.info.working_bytes, 11 * 9);
    }

    #[test]
    fn an_interlaced_sixteen_bit_color_image_is_narrowed_and_put_back_in_order() {
        let stored = |x: u32, y: u32| {
            let sample = u16::try_from(x * 257 * 20 + y * 257).unwrap();
            [sample, sample + 257, sample + 514]
                .iter()
                .flat_map(|s| s.to_be_bytes())
                .collect()
        };
        let shown = |x: u32, y: u32| {
            let sample = u8::try_from(x * 20 + y).unwrap();
            vec![sample, sample + 1, sample + 2]
        };
        let mut interlaced = header(5, 3, 16, RGB);
        interlaced.interlace = 1;
        let image = decode(&png(interlaced, &[], &interlaced_scanlines(5, 3, stored))).unwrap();

        assert!(image.info.narrowed);
        assert_eq!(without_margin(&image), row_major(5, 3, shown));
    }

    #[test]
    fn an_image_taller_than_one_strip_keeps_every_row() {
        let height = STRIP_ROWS * 2 + 5;
        let shade = |x: u32, y: u32| vec![u8::try_from((y * 3 + x) % 251).unwrap()];
        let rows: Vec<Vec<u8>> = (0..height)
            .map(|y| row_major(3, 1, |x, _| shade(x, y)))
            .collect();
        let image = decode(&png(header(3, height, 8, GRAY), &[], &rows)).unwrap();

        assert_eq!(without_margin(&image), row_major(3, height, shade));
        assert_eq!(image.info.working_bytes, u64::from(3 * STRIP_ROWS));
    }

    #[test]
    fn an_embedded_profile_is_kept() {
        // Section 11.3.2.3: a name, a zero byte, the compression method, then
        // the compressed profile.
        let profile = b"stands in for a profile".to_vec();
        let embedded = chunk(
            *b"iCCP",
            &[&b"name\0\0"[..], &zlib_stored(&profile)].concat(),
        );
        let image = decode(&png(header(1, 1, 8, GRAY), &[embedded], &[vec![7]])).unwrap();
        assert_eq!(image.profile, Some(profile));
    }

    #[test]
    fn a_file_cut_short_anywhere_is_damaged() {
        let rows: Vec<Vec<u8>> = (0..40_u8).map(|y| vec![y; 30]).collect();
        let file = png(header(10, 40, 8, RGB), &[], &rows);
        // Up to the last byte of the image data chunk; what follows is only
        // the end marker.
        let end_of_data = file.len() - 12;
        for len in (8..end_of_data).step_by(7) {
            let outcome = decode(&file[..len]);
            assert!(
                matches!(outcome, Err(DecodeError::Damaged(_))),
                "cut at {len}: {outcome:?}"
            );
        }
    }

    #[test]
    fn a_changed_byte_in_the_image_data_is_damaged() {
        let mut file = png(header(2, 2, 8, GRAY), &[], &[vec![1, 2], vec![3, 4]]);
        let last_pixel = file.len() - 12 - 4 - 4 - 1;
        assert_eq!(file[last_pixel], 4);
        file[last_pixel] = 5;
        assert!(matches!(decode(&file), Err(DecodeError::Damaged(_))));
    }

    #[test]
    fn fewer_rows_than_the_header_promises_is_damaged() {
        let file = png(header(2, 3, 8, GRAY), &[], &[vec![1, 2], vec![3, 4]]);
        assert!(matches!(decode(&file), Err(DecodeError::Damaged(_))));
    }

    #[test]
    fn progress_counts_every_pixel_and_a_break_cancels() {
        let rows: Vec<Vec<u8>> = (0..5_u8).map(|y| vec![y; 4]).collect();
        let file = png(header(4, 5, 8, GRAY), &[], &rows);

        let mut reports = Vec::new();
        let decoded = open(&file).unwrap().decode(&mut |progress| {
            reports.push(progress);
            ControlFlow::Continue(())
        });
        assert!(decoded.is_ok());
        let expected: Vec<Progress> = (1..=5)
            .map(|row| Progress {
                done: row * 4,
                total: 20,
            })
            .collect();
        assert_eq!(reports, expected);

        let mut calls = 0;
        let cancelled = open(&file).unwrap().decode(&mut |_| {
            calls += 1;
            if calls == 2 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        assert!(matches!(cancelled, Err(DecodeError::Cancelled)));
        assert_eq!(calls, 2);
    }
}
