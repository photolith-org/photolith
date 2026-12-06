// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a presenter draws: tiles and where to put them, nothing to work out.

use photolith_pixels::Point;

use crate::screen::ScreenTile;
use crate::view::{Area, ScreenTileCoord, Viewport};

/// Names one grid of screen tiles. Tiles of different grids are unrelated
/// even at the same position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GridId(pub u64);

/// A tile of the current grid, drawn unscaled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameTile {
    /// The tile's place in its grid. With the grid and the version it
    /// identifies the pixels, so that a presenter can keep what it has
    /// already prepared.
    pub coord: ScreenTileCoord,
    /// Counts the changes to the pixels at this place in the grid.
    pub version: u64,
    /// The device pixel of the viewport at which the tile's top-left corner
    /// is drawn.
    pub position: Point<Viewport>,
    /// The pixels.
    pub tile: ScreenTile,
}

/// A tile of another grid, drawn stretched beneath the current grid until
/// the tiles that replace it are ready: an earlier grid's, or the base's.
#[derive(Clone, Debug, PartialEq)]
pub struct StaleTile {
    /// The grid the tile belongs to.
    pub grid: GridId,
    /// The tile's place in that grid.
    pub coord: ScreenTileCoord,
    /// Counts the changes to the pixels at that place in the grid.
    pub version: u64,
    /// The part of the viewport the tile is stretched over.
    pub area: Area,
    /// The pixels.
    pub tile: ScreenTile,
}

/// Everything a presenter draws for one view at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The grid the tiles belong to.
    pub grid: GridId,
    /// The tiles of the current grid that are ready.
    pub tiles: Vec<FrameTile>,
    /// The whole canvas at a low resolution, as far as it is ready: drawn
    /// first, so no part of the canvas waits empty for its tiles.
    pub base: Vec<StaleTile>,
    /// Tiles of earlier grids, the oldest first, drawn over the base.
    pub stale: Vec<StaleTile>,
    /// The part of the viewport the canvas covers. The base and stale
    /// tiles are drawn within it, so that none of them, stretched, shows
    /// past the canvas's edge.
    pub canvas: Area,
    /// The whole canvas very small and blurred, stretched over it and the
    /// margin it fades into: what shows through the chrome with
    /// transparency effects on, never drawn on the canvas. None until made.
    pub glass: Option<StaleTile>,
    /// Whether every tile the view shows is in `tiles`; nothing more is
    /// coming until the view or the document changes.
    pub complete: bool,
}
