// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Golden-image viewport rendering tests.

#![expect(clippy::unwrap_used, reason = "a panic fails the test")]

use std::num::NonZeroU32;
use std::ops::ControlFlow;
use std::sync::Arc;

use photolith_document::{CanvasSize, Document};
use photolith_golden::{Picture, assert_golden};
use photolith_pixels::{Canvas, ColorModel, Depth, PixelBuffer, PixelFormat, TileGrid};
use photolith_render::{Checker, Pyramid, Spot, View, ViewportSize, Zoom, produce};

const WIDTH: u32 = 600;
const HEIGHT: u32 = 400;
const VIEWPORT: ViewportSize = ViewportSize {
    width: 320,
    height: 240,
};
const SURROUND: [u8; 4] = [60, 60, 60, 255];

/// Synthetic test pattern: 1px red border, 1px monochrome stripes on the left, color gradient, and
/// a radial alpha fade at the center.
fn pixel(x: u32, y: u32) -> [u8; 4] {
    let byte = |value: u32| u8::try_from(value.min(255)).unwrap();
    if x == 0 || y == 0 || x == WIDTH - 1 || y == HEIGHT - 1 {
        return [255, 0, 0, 255];
    }
    if x <= 64 {
        let shade = if x.is_multiple_of(2) { 0 } else { 255 };
        return [shade, shade, shade, 255];
    }
    let (across, down) = (x.abs_diff(WIDTH / 2), y.abs_diff(HEIGHT / 2));
    let distance_squared = across * across + down * down;
    let alpha = byte(distance_squared * 255 / (120 * 120));
    [byte(x * 255 / WIDTH), byte(y * 255 / HEIGHT), 128, alpha]
}

fn image() -> Pyramid {
    let format = PixelFormat {
        model: ColorModel::Rgb,
        depth: Depth::U8,
        alpha: true,
    };
    let canvas = CanvasSize::new(WIDTH, HEIGHT).unwrap();
    let mut buffer = PixelBuffer::<Canvas>::new(format, canvas.rect()).unwrap();
    let positions = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y)));
    for (bytes, (x, y)) in buffer
        .bytes_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(positions)
    {
        *bytes = pixel(x, y);
    }
    let mut pixels = TileGrid::new(format);
    pixels.write_from(&buffer).unwrap();
    let document = Document::from_image(canvas, pixels, None);
    Pyramid::build(canvas, Arc::clone(document.layer()), &mut |_| {
        ControlFlow::Continue(())
    })
    .unwrap()
}

/// What a presenter shows of `view` once it is still: its exact tiles 1:1, each laid over the
/// checkerboard anchored at the canvas's corner.
fn shown(image: &Pyramid, view: &View) -> Picture {
    let checker = Checker {
        light: [255, 255, 255],
        dark: [204, 204, 204],
        square: NonZeroU32::new(8).unwrap(),
    };
    let mut picture = Picture::filled(VIEWPORT.width, VIEWPORT.height, SURROUND);
    let grid = view.grid();
    let placement = view.placement(Some(&grid));
    let corner = placement.canvas().origin();
    for coord in placement.visible(&grid, view.center()) {
        let tile = produce(image, &grid, coord).unwrap();
        let placed = placement.tile(&grid, coord).unwrap();
        let (left, top) = (placed.clip.left(), placed.clip.top());
        let width = tile.width;
        let laid: Vec<u8> = tile
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .flat_map(|(index, pixel)| {
                let index = u32::try_from(index).unwrap();
                let x = left + i32::try_from(index % width).unwrap() - corner.x;
                let y = top + i32::try_from(index / width).unwrap() - corner.y;
                let square = i32::try_from(checker.square.get()).unwrap();
                let light = (x.div_euclid(square) + y.div_euclid(square)) % 2 == 0;
                let behind = if light { checker.light } else { checker.dark };
                over(*pixel, behind)
            })
            .collect();
        picture.place(left, top, width, &laid);
    }
    picture
}

/// A premultiplied pixel over an opaque one, rounded as a presenter rounds.
fn over(pixel: [u8; 4], behind: [u8; 3]) -> [u8; 4] {
    let uncovered = 255 - u32::from(pixel[3]);
    let mix = |color: u8, under: u8| {
        u8::try_from(u32::from(color) + (u32::from(under) * uncovered + 127) / 255).unwrap()
    };
    [
        mix(pixel[0], behind[0]),
        mix(pixel[1], behind[1]),
        mix(pixel[2], behind[2]),
        255,
    ]
}

fn fit() -> View {
    View::fit(CanvasSize::new(WIDTH, HEIGHT).unwrap(), VIEWPORT)
}

fn zoom(factor: f64) -> Zoom {
    Zoom::clamped(factor).unwrap()
}

#[test]
fn the_whole_canvas_fitted() {
    assert_golden!("fitted", &shown(&image(), &fit()));
}

#[test]
fn actual_size_about_the_center() {
    let view = fit().zoomed(Zoom::ACTUAL, fit().center());
    assert_golden!("actual-size-center", &shown(&image(), &view));
}

#[test]
fn actual_size_panned_to_the_top_left_corner() {
    let view = fit()
        .zoomed(Zoom::ACTUAL, fit().center())
        .panned(9000.0, 9000.0);
    assert_golden!("actual-size-corner", &shown(&image(), &view));
}

#[test]
fn a_quarter_size() {
    let view = fit().zoomed(zoom(0.25), fit().center());
    assert_golden!("quarter-size", &shown(&image(), &view));
}

#[test]
fn eight_times_over_the_stripes() {
    let anchor = Spot { x: 20.0, y: 120.0 };
    let view = fit().zoomed(zoom(8.0), anchor).panned(40.0, 0.0);
    assert_golden!("eight-times-stripes", &shown(&image(), &view));
}

#[test]
fn two_thirds_size_panned_off_the_bottom_right() {
    let view = fit()
        .zoomed(zoom(2.0 / 3.0), fit().center())
        .panned(-9000.0, -9000.0);
    assert_golden!("two-thirds-bottom-right", &shown(&image(), &view));
}
