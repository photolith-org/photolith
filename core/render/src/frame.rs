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
    /// 1:1 at whole device pixels: a still view's grid at its own zoom.
    Exact,
    /// The tile pixel nearest each device pixel's center: the document's own pixels from 100% up.
    Nearest,
    /// Linear between tile pixels: an enlarged layer below 100%, or a moving one at its own zoom.
    Linear,
    /// Linear within and between mipmap levels: a shrunk layer, without aliasing.
    Trilinear,
}

/// A tile of a layer and where it lies.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerTile {
    /// Names the tile's pixels.
    pub key: TileKey,
    /// The device pixels this tile alone covers in the frame; neighbors share their edges.
    pub clip: Rect<Viewport>,
    /// The whole texture, gutter included, in viewport device pixels; whole pixels for
    /// [`Filter::Exact`].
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
    /// The tiles made so far, nearest the gesture's anchor or the view's center first: the order
    /// a presenter makes their textures in.
    pub tiles: Vec<LayerTile>,
}

/// The transparency checkerboard, in squares of a fixed size on screen, under each tile that is
/// not opaque, within its clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckerPattern {
    /// Light square sRGB color.
    pub light: [u8; 3],
    /// Dark square sRGB color.
    pub dark: [u8; 3],
    /// Square edge length in device pixels.
    pub square: NonZeroU32,
    /// Top-left corner of a light square, in viewport device pixels: the canvas's corner moved by
    /// whole pairs of squares near the origin, where single precision stays exact.
    pub origin: Point<Viewport>,
}

/// A tile not in view whose texture a presenter makes ahead of need.
#[derive(Clone, Debug, PartialEq)]
pub struct AheadTile {
    /// Names the tile's pixels.
    pub key: TileKey,
    /// Display pixels.
    pub tile: ScreenTile,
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
    /// Back to front: the base, stand-ins, the grid the view wants. A tile hides what lies under
    /// it within its clip; one without a texture yet leaves the layers under it showing.
    pub layers: Vec<Layer>,
    /// The device pixels whose centers fall on the canvas; every layer lies within them.
    pub canvas: Rect<Viewport>,
    /// The checkerboard under transparent tiles.
    pub checker: CheckerPattern,
    /// Tiles not listed now whose textures a presenter keeps, for the next zoom.
    pub keep: Vec<TileKey>,
    /// Tiles not in view a presenter makes textures of last, and keeps: the ring around the view,
    /// and the level a zoom from a still view shows first.
    pub ahead: Vec<AheadTile>,
    /// Small blurred canvas texture for translucent chrome; `None` until built.
    pub glass: Option<GlassTile>,
    /// The view's zoom does not move.
    pub still: bool,
    /// Still, and every visible tile of the grid the view wants is made.
    pub complete: bool,
}

impl Frame {
    /// Whether the top layer waits off screen: the view is still and the last draw, which drew
    /// tiles of `drawn`, drew none of its grid. What is on screen is never hidden.
    fn held(&self, drawn: &[GridId]) -> bool {
        self.still
            && self
                .layers
                .last()
                .is_some_and(|top| !drawn.contains(&top.grid))
    }

    /// Whether the top layer covers the canvas: complete, and a texture for each of its tiles.
    #[must_use]
    pub fn whole(&self, has: impl Fn(&TileKey) -> bool) -> bool {
        self.complete
            && self
                .layers
                .last()
                .is_some_and(|top| top.tiles.iter().all(|tile| has(&tile.key)))
    }

    /// The layers to draw: the top alone once whole, all but a held-back top before, else all.
    #[must_use]
    pub fn shown(&self, drawn: &[GridId], has: impl Fn(&TileKey) -> bool) -> &[Layer] {
        let layers = &self.layers[..];
        if self.whole(has) {
            &layers[layers.len().saturating_sub(1)..]
        } else if self.held(drawn) {
            &layers[..layers.len().saturating_sub(1)]
        } else {
            layers
        }
    }

    /// Tiles to make textures of, what shows next first: the top alone once whole; else the base,
    /// then the top (after the layers under it while held and incomplete, alone once complete);
    /// then the glass and `ahead`.
    #[must_use]
    pub fn order(
        &self,
        drawn: &[GridId],
        has: impl Fn(&TileKey) -> bool,
    ) -> Vec<(TileKey, &ScreenTile)> {
        let mut layers: Vec<&Layer> = Vec::new();
        if self.whole(&has) {
            layers.extend(self.layers.last());
        } else if let Some((top, under)) = self.layers.split_last() {
            if let Some((bottom, middle)) = under.split_first() {
                layers.push(bottom);
                if self.complete {
                    layers.push(top);
                } else if self.held(drawn) {
                    layers.extend(middle.iter().rev());
                    layers.push(top);
                } else {
                    layers.push(top);
                    layers.extend(middle.iter().rev());
                }
            } else {
                layers.push(top);
            }
        }
        let tiles = layers
            .into_iter()
            .flat_map(|layer| layer.tiles.iter().map(|tile| (tile.key, &tile.tile)));
        let glass = self.glass.iter().map(|glass| (glass.key, &glass.tile));
        let ahead = self.ahead.iter().map(|ahead| (ahead.key, &ahead.tile));
        tiles.chain(glass).chain(ahead).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::num::NonZeroU32;

    use photolith_pixels::{Point, Rect};

    use super::{AheadTile, CheckerPattern, Filter, Frame, GridId, Layer, LayerTile, TileKey};
    use crate::screen::ScreenTile;
    use crate::view::{Area, ScreenTileCoord};

    fn key(grid: u64, x: u32) -> TileKey {
        TileKey {
            grid: GridId(grid),
            coord: ScreenTileCoord { x, y: 0 },
            version: 0,
        }
    }

    fn tile(grid: u64, x: u32) -> LayerTile {
        let left = i32::try_from(x).unwrap() * 4;
        LayerTile {
            key: key(grid, x),
            clip: Rect::from_edges(left, 0, left + 4, 4),
            dest: Area {
                x: f64::from(left),
                y: 0.0,
                width: 4.0,
                height: 4.0,
            },
            tile: ScreenTile {
                width: 4,
                height: 4,
                opaque: true,
                pixels: vec![0; 64].into(),
            },
        }
    }

    /// Layers of two tiles each, back to front, and a tile ahead of grid 9.
    fn frame(grids: &[u64], still: bool, complete: bool) -> Frame {
        let layers = grids
            .iter()
            .map(|&grid| Layer {
                grid: GridId(grid),
                filter: Filter::Nearest,
                tiles: vec![tile(grid, 0), tile(grid, 1)],
            })
            .collect();
        Frame {
            layers,
            canvas: Rect::from_edges(0, 0, 8, 4),
            checker: CheckerPattern {
                light: [255; 3],
                dark: [204; 3],
                square: NonZeroU32::new(8).unwrap(),
                origin: Point::new(0, 0),
            },
            keep: Vec::new(),
            ahead: vec![AheadTile {
                key: key(9, 0),
                tile: tile(9, 0).tile,
            }],
            glass: None,
            still,
            complete,
        }
    }

    fn grids(layers: &[Layer]) -> Vec<u64> {
        layers.iter().map(|layer| layer.grid.0).collect()
    }

    /// The grids `order` makes textures of, in turn.
    fn made(order: Vec<(TileKey, &ScreenTile)>) -> Vec<u64> {
        let mut seen = Vec::new();
        for (key, _) in order {
            if seen.last() != Some(&key.grid.0) {
                seen.push(key.grid.0);
            }
        }
        seen
    }

    const NONE: fn(&TileKey) -> bool = |_| false;

    #[test]
    fn a_grid_drawn_in_the_last_draw_is_never_held_back() {
        let still = frame(&[1, 2, 3], true, false);
        assert!(still.held(&[GridId(1), GridId(2)]));
        assert!(!still.held(&[GridId(1), GridId(3)]));
        // while the view moves, a new grid shows as its tiles come
        assert!(!frame(&[1, 2, 3], false, false).held(&[GridId(1)]));
    }

    #[test]
    fn a_held_back_grid_shows_alone_once_it_covers_the_canvas() {
        let drawn = [GridId(1), GridId(2)];
        assert_eq!(
            grids(frame(&[1, 2, 3], true, false).shown(&drawn, NONE)),
            [1, 2]
        );
        let complete = frame(&[1, 2, 3], true, true);
        assert_eq!(
            grids(complete.shown(&drawn, |key| key.coord.x == 0)),
            [1, 2]
        );
        assert_eq!(grids(complete.shown(&drawn, |_| true)), [3]);
        let moving = frame(&[1, 2, 3], false, false);
        assert_eq!(grids(moving.shown(&drawn, NONE)), [1, 2, 3]);
    }

    #[test]
    fn textures_come_first_for_what_shows_next() {
        let drawn = [GridId(1), GridId(2), GridId(3)];
        // held back: what shows meanwhile first
        assert_eq!(
            made(frame(&[1, 2, 3, 4], true, false).order(&drawn, NONE)),
            [1, 3, 2, 4, 9]
        );
        // moving: the wanted grid, on screen, first
        assert_eq!(
            made(frame(&[1, 2, 3, 4], false, false).order(&drawn, NONE)),
            [1, 4, 3, 2, 9]
        );
        // complete: nothing under the wanted grid will show
        let complete = frame(&[1, 2, 3, 4], true, true);
        assert_eq!(made(complete.order(&drawn, NONE)), [1, 4, 9]);
        // whole: the top, then ahead
        let has: HashSet<TileKey> = [key(4, 0), key(4, 1)].into();
        assert_eq!(
            made(complete.order(&drawn, |key| has.contains(key))),
            [4, 9]
        );
    }
}
