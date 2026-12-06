// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Presenter-ready frame descriptions: tiles and viewport positions.

use photolith_pixels::Point;

use crate::screen::ScreenTile;
use crate::view::{Area, ScreenTileCoord, Viewport};

/// Identifier for a screen-tile grid at a specific zoom and document state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GridId(pub u64);

/// Current-grid tile drawn 1:1 at `position`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameTile {
    /// Tile coordinate in the current grid (with `grid` and `version`, identifies cached GPU textures).
    pub coord: ScreenTileCoord,
    /// Monotonic revision of this tile's pixels within its grid.
    pub version: u64,
    /// Top-left position in viewport device pixels.
    pub position: Point<Viewport>,
    /// Premultiplied display RGBA pixels.
    pub tile: ScreenTile,
}

/// Tile from the base or a previous grid, stretched to `area` as a fallback while current tiles render.
#[derive(Clone, Debug, PartialEq)]
pub struct StaleTile {
    /// Source grid identifier.
    pub grid: GridId,
    /// Tile coordinate in `grid`.
    pub coord: ScreenTileCoord,
    /// Monotonic revision of this tile's pixels within `grid`.
    pub version: u64,
    /// Target rectangle in viewport device pixels.
    pub area: Area,
    /// Premultiplied display RGBA pixels.
    pub tile: ScreenTile,
}

/// Complete display description for one viewport at one instant.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Current grid identifier.
    pub grid: GridId,
    /// Ready tiles belonging to `grid`.
    pub tiles: Vec<FrameTile>,
    /// Low-resolution full-canvas fallback tiles drawn first.
    pub base: Vec<StaleTile>,
    /// Previous-grid fallback tiles drawn oldest-first over `base`.
    pub stale: Vec<StaleTile>,
    /// Canvas rectangle in viewport device pixels (clips `base` and `stale`).
    pub canvas: Area,
    /// Small blurred canvas texture stretched behind translucent chrome; `None` until built.
    pub glass: Option<StaleTile>,
    /// `true` once all visible tiles of `grid` are present in `tiles`.
    pub complete: bool,
}
