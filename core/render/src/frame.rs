// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Presenter-ready frame descriptions: layers of tiles, where they lie, and how to draw them.

use std::num::NonZeroU32;

use photolith_pixels::{Point, Rect};

use crate::screen::ScreenTile;
use crate::view::{Area, ScreenTileCoord, Viewport};

/// Identifier of a tile grid: a view's exact grid at one zoom, or a reduced level of a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GridId(pub u64);

/// Names a tile's pixels: a presenter keeps one texture per key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileKey {
    /// The tile's grid.
    pub grid: GridId,
    /// The tile's place in its grid.
    pub coord: ScreenTileCoord,
    /// Monotonic revision of the tile's pixels within its grid.
    pub version: u64,
}

/// How the presenter samples a layer's tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Drawn 1:1 at whole device pixels: the view's exact grid while it is still. A presenter
    /// holds a new grid drawn this way back until the frame is complete and it has the texture of
    /// every tile, shows it all at once, and from then on as the frame lists it.
    Exact,
    /// Each device pixel shows the tile pixel nearest its center: hard pixels at 100% and above.
    Nearest,
    /// Linear between tile pixels: an enlarged layer below 100%.
    Linear,
    /// Linear within and between the texture's mipmap levels: a shrunk layer, without aliasing.
    Trilinear,
}

/// A tile of a layer and where it lies.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerTile {
    /// Names the tile's pixels.
    pub key: TileKey,
    /// The device pixels this tile alone covers in the frame; neighbors share their edges.
    pub clip: Rect<Viewport>,
    /// Where the whole texture, gutter included, lies in device pixels; whole pixels when the
    /// layer's filter is [`Filter::Exact`].
    pub dest: Area,
    /// Display pixels.
    pub tile: ScreenTile,
}

/// One grid's tiles in a frame, drawn with one filter.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// The grid the tiles belong to.
    pub grid: GridId,
    /// How the presenter samples the tiles.
    pub filter: Filter,
    /// The tiles made so far, nearest where the eye is first (the gesture's anchor while the
    /// view moves, the view's center otherwise): a presenter makes their textures in this order.
    pub tiles: Vec<LayerTile>,
}

/// The transparency checkerboard: two colors in squares of a fixed size on the screen, laid
/// under every tile that is not opaque, inside the tile's clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckerPattern {
    /// Light square sRGB color.
    pub light: [u8; 3],
    /// Dark square sRGB color.
    pub dark: [u8; 3],
    /// Square edge length in device pixels.
    pub square: NonZeroU32,
    /// Top-left corner of a light square, in viewport device pixels: the canvas's own corner
    /// moved by whole pairs of squares to lie within two squares of the viewport's origin, where
    /// a presenter's single-precision numbers stay exact.
    pub origin: Point<Viewport>,
}

/// The blurred glass texture, stretched behind translucent chrome.
#[derive(Clone, Debug, PartialEq)]
pub struct GlassTile {
    /// Names the glass's pixels.
    pub key: TileKey,
    /// Where it lies in viewport device pixels, its blur margin included.
    pub area: Area,
    /// Display pixels.
    pub tile: ScreenTile,
}

/// Complete display description for one viewport at one instant.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Layers, drawn back to front: the base first, the target last. Each tile hides what lies
    /// under it within its clip once drawn, transparent tiles over their checkerboard; a tile
    /// whose texture a presenter has not made yet leaves the layers under it showing.
    pub layers: Vec<Layer>,
    /// The device pixels whose centers fall on the canvas; every layer lies within them.
    pub canvas: Rect<Viewport>,
    /// The checkerboard under transparent tiles.
    pub checker: CheckerPattern,
    /// Tiles not listed now whose textures a presenter keeps: what the next zoom may show again.
    pub keep: Vec<TileKey>,
    /// Small blurred canvas texture for translucent chrome; `None` until built.
    pub glass: Option<GlassTile>,
    /// The view is still and its last layer is its exact grid, with every visible tile made.
    pub complete: bool,
}
