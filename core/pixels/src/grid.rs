// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A sparse store of pixels, divided into square tiles.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::error::Error;
use std::fmt;
use std::marker::PhantomData;
use std::ops::Range;

use crate::buffer::{AllocationError, FormatMismatch, PixelBuffer, zeroed};
use crate::format::PixelFormat;
use crate::geometry::{Rect, Space};
use crate::index;

/// The edge of a tile in pixels. Provisional: no measurement has chosen it
/// yet. A power of two, so that finding a pixel's tile is a shift.
const TILE: i32 = 256;

/// The position of a tile, counted in tiles from the tile whose top-left
/// pixel is the origin. Ordered, so that walking the store is repeatable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TileCoord {
    y: i32,
    x: i32,
}

impl TileCoord {
    /// The tiles that hold at least one pixel of `rect`, row by row.
    fn covering<S: Space>(rect: Rect<S>) -> impl Iterator<Item = Self> {
        // Floor division: plain division rounds toward zero and would put
        // the pixels left of and above the origin into the wrong tile.
        let (columns, rows) = if rect.is_empty() {
            (0..0, 0..0)
        } else {
            let first = |edge: i32| edge.div_euclid(TILE);
            let past = |edge: i32| (edge - 1).div_euclid(TILE) + 1;
            (
                first(rect.left())..past(rect.right()),
                first(rect.top())..past(rect.bottom()),
            )
        };
        rows.flat_map(move |y| columns.clone().map(move |x| Self { y, x }))
    }

    /// The pixels of this tile. The far edges of the last tile stop at the
    /// end of the coordinate range.
    fn rect<S: Space>(self) -> Rect<S> {
        let left = self.x.saturating_mul(TILE);
        let top = self.y.saturating_mul(TILE);
        Rect::from_edges(
            left,
            top,
            left.saturating_add(TILE),
            top.saturating_add(TILE),
        )
    }
}

/// For each row that `tile` and `buffer` share: where that row's shared
/// pixels sit in the tile's bytes and in the buffer's bytes.
fn shared_rows<S: Space>(
    tile: Rect<S>,
    buffer: Rect<S>,
    pixel_bytes: usize,
) -> impl Iterator<Item = (Range<usize>, Range<usize>)> {
    let shared = tile.intersection(&buffer);
    let len = index(shared.width()) * pixel_bytes;
    let tile_column = index(shared.left().abs_diff(tile.left()));
    let buffer_column = index(shared.left().abs_diff(buffer.left()));
    let tile_edge = index(TILE.unsigned_abs());
    let buffer_width = index(buffer.width());
    (shared.top()..shared.bottom()).map(move |y| {
        let in_tile = (index(y.abs_diff(tile.top())) * tile_edge + tile_column) * pixel_bytes;
        let in_buffer =
            (index(y.abs_diff(buffer.top())) * buffer_width + buffer_column) * pixel_bytes;
        (in_tile..in_tile + len, in_buffer..in_buffer + len)
    })
}

/// Writing into a grid failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// The pixels to write are not in the grid's format.
    Format(FormatMismatch),
    /// Memory for a new tile could not be obtained.
    Allocation(AllocationError),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(error) => error.fmt(f),
            Self::Allocation(error) => error.fmt(f),
        }
    }
}

impl Error for WriteError {}

impl From<FormatMismatch> for WriteError {
    fn from(error: FormatMismatch) -> Self {
        Self::Format(error)
    }
}

impl From<AllocationError> for WriteError {
    fn from(error: AllocationError) -> Self {
        Self::Allocation(error)
    }
}

/// Pixels of one format over the whole of the space `S`, stored only where
/// something was written. Every channel of a pixel never written is zero.
#[derive(Clone, Debug)]
pub struct TileGrid<S: Space> {
    format: PixelFormat,
    tiles: BTreeMap<TileCoord, Box<[u8]>>,
    space: PhantomData<S>,
}

impl<S: Space> TileGrid<S> {
    /// A grid with nothing written.
    #[must_use]
    pub const fn new(format: PixelFormat) -> Self {
        Self {
            format,
            tiles: BTreeMap::new(),
            space: PhantomData,
        }
    }

    /// The layout of each pixel.
    #[must_use]
    pub const fn format(&self) -> PixelFormat {
        self.format
    }

    /// Fills `target` with the grid's pixels for the rectangle it covers.
    ///
    /// # Errors
    ///
    /// Fails when `target` is not in the grid's format; `target` is then
    /// unchanged.
    pub fn read_into(&self, target: &mut PixelBuffer<S>) -> Result<(), FormatMismatch> {
        FormatMismatch::check(self.format, target.format())?;
        let rect = target.rect();
        let pixel_bytes = self.format.bytes_per_pixel();
        let bytes = target.bytes_mut();
        bytes.fill(0);
        for coord in TileCoord::covering(rect) {
            let Some(tile) = self.tiles.get(&coord) else {
                continue;
            };
            for (in_tile, in_buffer) in shared_rows(coord.rect(), rect, pixel_bytes) {
                bytes[in_buffer].copy_from_slice(&tile[in_tile]);
            }
        }
        Ok(())
    }

    /// Replaces the grid's pixels in the rectangle `source` covers.
    ///
    /// # Errors
    ///
    /// Fails when `source` is not in the grid's format, leaving the grid
    /// unchanged, or when memory for a new tile cannot be obtained, in which
    /// case the tiles before it have been written.
    pub fn write_from(&mut self, source: &PixelBuffer<S>) -> Result<(), WriteError> {
        FormatMismatch::check(self.format, source.format())?;
        let rect = source.rect();
        let pixel_bytes = self.format.bytes_per_pixel();
        let tile_bytes =
            u64::from(TILE.unsigned_abs()).pow(2) * u64::try_from(pixel_bytes).unwrap_or(u64::MAX);
        for coord in TileCoord::covering(rect) {
            let tile = match self.tiles.entry(coord) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(zeroed(tile_bytes)?.into_boxed_slice()),
            };
            for (in_tile, in_buffer) in shared_rows(coord.rect(), rect, pixel_bytes) {
                tile[in_tile].copy_from_slice(&source.bytes()[in_buffer]);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{TILE, TileCoord, TileGrid, WriteError};
    use crate::buffer::PixelBuffer;
    use crate::format::{ColorModel, Depth, PixelFormat};
    use crate::geometry::{Document, Rect};

    const GRAY: PixelFormat = PixelFormat {
        model: ColorModel::Gray,
        depth: Depth::U8,
        alpha: false,
    };
    const RGBA: PixelFormat = PixelFormat {
        model: ColorModel::Rgb,
        depth: Depth::U8,
        alpha: true,
    };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect<Document> {
        Rect::from_edges(left, top, right, bottom)
    }

    /// A buffer whose every byte differs from its neighbors and is never
    /// zero, so that a misplaced or missing byte shows.
    fn patterned(format: PixelFormat, rect: Rect<Document>) -> PixelBuffer<Document> {
        let mut buffer = PixelBuffer::new(format, rect).unwrap();
        for (position, byte) in buffer.bytes_mut().iter_mut().enumerate() {
            *byte = u8::try_from(position % 251).unwrap() + 1;
        }
        buffer
    }

    fn read(grid: &TileGrid<Document>, rect: Rect<Document>) -> PixelBuffer<Document> {
        let mut buffer = PixelBuffer::new(grid.format(), rect).unwrap();
        grid.read_into(&mut buffer).unwrap();
        buffer
    }

    fn tiles(rect: Rect<Document>) -> Vec<(i32, i32)> {
        TileCoord::covering(rect)
            .map(|coord| (coord.x, coord.y))
            .collect()
    }

    #[test]
    fn pixels_left_of_and_above_the_origin_belong_to_negative_tiles() {
        assert_eq!(tiles(rect(-1, -1, 0, 0)), [(-1, -1)]);
        assert_eq!(tiles(rect(-TILE, -TILE, 0, 0)), [(-1, -1)]);
        assert_eq!(tiles(rect(-TILE - 1, 0, -TILE, 1)), [(-2, 0)]);
        assert_eq!(
            tiles(rect(-1, -1, 1, 1)),
            [(-1, -1), (0, -1), (-1, 0), (0, 0)]
        );
    }

    #[test]
    fn a_rectangle_ending_on_a_tile_edge_does_not_reach_the_next_tile() {
        assert_eq!(tiles(rect(0, 0, TILE, TILE)), [(0, 0)]);
        assert_eq!(tiles(rect(0, 0, TILE + 1, TILE)), [(0, 0), (1, 0)]);
        assert_eq!(tiles(rect(5, 5, 5, 900)), []);
    }

    #[test]
    fn what_is_written_across_tiles_is_read_back() {
        let mut grid = TileGrid::new(RGBA);
        let written = patterned(RGBA, rect(-300, -7, 270, 301));
        grid.write_from(&written).unwrap();
        // Four tile columns (-2 to 1) by three tile rows (-1 to 1).
        assert_eq!(grid.tiles.len(), 12);
        assert_eq!(read(&grid, written.rect()), written);
    }

    #[test]
    fn a_read_takes_exactly_its_own_rectangle() {
        let mut grid = TileGrid::new(GRAY);
        let written = patterned(GRAY, rect(250, 250, 262, 258));
        grid.write_from(&written).unwrap();

        let part = read(&grid, rect(255, 251, 258, 253));
        let row = |y: usize| &written.bytes()[y * 12 + 5..y * 12 + 8];
        assert_eq!(part.bytes(), [row(1), row(2)].concat());
    }

    #[test]
    fn pixels_never_written_read_as_zero() {
        let mut grid = TileGrid::new(GRAY);
        grid.write_from(&patterned(GRAY, rect(0, 0, 2, 1))).unwrap();

        assert_eq!(
            read(&grid, rect(-1, 0, 3, 2)).bytes(),
            [0, 1, 2, 0, 0, 0, 0, 0]
        );
        assert!(
            read(&grid, rect(5000, -5000, 5003, -4999))
                .bytes()
                .iter()
                .all(|&byte| byte == 0)
        );
    }

    #[test]
    fn a_later_write_replaces_only_its_rectangle() {
        let mut grid = TileGrid::new(GRAY);
        grid.write_from(&patterned(GRAY, rect(0, 0, 3, 1))).unwrap();
        let mut middle = PixelBuffer::new(GRAY, rect(1, 0, 2, 1)).unwrap();
        middle.bytes_mut()[0] = 200;
        grid.write_from(&middle).unwrap();

        assert_eq!(read(&grid, rect(0, 0, 3, 1)).bytes(), [1, 200, 3]);
    }

    #[test]
    fn the_tiles_at_the_ends_of_the_coordinate_range_can_be_used() {
        let mut grid = TileGrid::new(GRAY);
        for corner in [
            rect(i32::MIN, i32::MIN, i32::MIN + 2, i32::MIN + 1),
            rect(i32::MAX - 2, i32::MAX - 1, i32::MAX, i32::MAX),
        ] {
            let written = patterned(GRAY, corner);
            grid.write_from(&written).unwrap();
            assert_eq!(read(&grid, corner), written);
        }
    }

    #[test]
    fn another_format_is_refused_and_changes_nothing() {
        let mut grid = TileGrid::new(RGBA);
        let gray = patterned(GRAY, rect(0, 0, 4, 4));
        assert!(matches!(grid.write_from(&gray), Err(WriteError::Format(_))));
        assert!(grid.tiles.is_empty());

        let mut target = gray.clone();
        let mismatch = grid.read_into(&mut target).unwrap_err();
        assert_eq!((mismatch.expected, mismatch.found), (RGBA, GRAY));
        assert_eq!(target, gray);
    }
}
