// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Viewport projection: zoom, pan, margins, and screen-tile grids.

use photolith_document::CanvasSize;
use photolith_pixels::{Point, Rect, Space};

use crate::glass::GLASS_MARGIN;

/// Viewport device-pixel space: origin at top-left, +x right, +y down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Viewport {}

impl Space for Viewport {}

/// Scaled canvas space in device pixels at a specific zoom: origin at canvas top-left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zoomed {}

impl Space for Zoomed {}

/// Screen tile edge length in device pixels (provisional until benchmarked).
pub const SCREEN_TILE: u32 = 256;

/// Half the `i32` range, so positions on and around the zoomed canvas stay `i32`.
/// A canvas longer than 16,777,216 px stops short of the largest zoom.
const MAX_EXTENT: u32 = 1 << 30;

/// Longest side of the low-resolution base in device pixels. Chosen: at most 16 MiB of
/// tiles and half a 4K screen's width, so a fitted canvas is enlarged at most twice.
pub const BASE_EXTENT: u32 = 2048;

/// Longest side of the glass in its own pixels. Chosen: a soft wash when stretched,
/// and small enough to blur once per document.
pub const GLASS_EXTENT: u32 = 128;

/// Minimum canvas overlap kept inside the clear viewport when panning, in device pixels.
const KEPT_IN_VIEW: u32 = 32;

#[expect(
    clippy::cast_possible_truncation,
    reason = "callers pass rounded values"
)]
fn whole(value: f64) -> i32 {
    value as i32
}

/// Viewport zoom factor in device pixels per document pixel.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Zoom(f64);

impl Zoom {
    /// Minimum zoom (1%).
    pub const MIN: Self = Self(0.01);
    /// Maximum zoom (6400%).
    pub const MAX: Self = Self(64.0);
    /// 100% zoom (1:1 device to document pixels).
    pub const ACTUAL: Self = Self(1.0);

    /// Standard zoom stop table.
    const STOPS: [f64; 25] = [
        0.01,
        0.02,
        0.03,
        0.04,
        0.05,
        0.0625,
        1.0 / 12.0,
        0.125,
        1.0 / 6.0,
        0.25,
        1.0 / 3.0,
        0.5,
        2.0 / 3.0,
        1.0,
        2.0,
        3.0,
        4.0,
        5.0,
        6.0,
        7.0,
        8.0,
        12.0,
        16.0,
        32.0,
        64.0,
    ];

    /// Clamps a finite `factor` to `[MIN, MAX]`; returns `None` for NaN or infinity.
    #[must_use]
    pub fn clamped(factor: f64) -> Option<Self> {
        factor
            .is_finite()
            .then(|| Self(factor.clamp(Self::MIN.0, Self::MAX.0)))
    }

    /// Zoom factor in device pixels per document pixel.
    #[must_use]
    pub const fn factor(self) -> f64 {
        self.0
    }

    /// Next zoom stop above `self`, clamped at [`Self::MAX`].
    #[must_use]
    pub fn stepped_in(self) -> Self {
        let next = Self::STOPS.iter().find(|&&stop| stop > self.0);
        Self(next.copied().unwrap_or(Self::MAX.0))
    }

    /// Next zoom stop below `self`, clamped at [`Self::MIN`].
    #[must_use]
    pub fn stepped_out(self) -> Self {
        let next = Self::STOPS.iter().rev().find(|&&stop| stop < self.0);
        Self(next.copied().unwrap_or(Self::MIN.0))
    }

    fn limited_to(self, canvas: CanvasSize) -> Self {
        let longest = canvas.width().max(canvas.height());
        Self(self.0.min(f64::from(MAX_EXTENT) / f64::from(longest)))
    }
}

/// Viewport dimensions in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewportSize {
    /// Width in device pixels.
    pub width: u32,
    /// Height in device pixels.
    pub height: u32,
}

/// Edge insets occluded by floating UI in device pixels.
///
/// Fit and scrollbar calculations use the uncovered area; panning may move the canvas beneath margins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Margins {
    /// Top inset in device pixels.
    pub top: u32,
    /// Bottom inset in device pixels.
    pub bottom: u32,
    /// Left inset in device pixels.
    pub left: u32,
    /// Right inset in device pixels.
    pub right: u32,
}

impl Margins {
    /// Zero insets on all edges.
    pub const NONE: Self = Self {
        top: 0,
        bottom: 0,
        left: 0,
        right: 0,
    };
}

/// Scrollbar axis metrics in zoomed device pixels relative to the canvas start edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// Start of the combined canvas and visible range.
    pub start: f64,
    /// End of the combined canvas and visible range.
    pub end: f64,
    /// Visible viewport extent along this axis.
    pub page: f64,
    /// Start of the visible range.
    pub position: f64,
}

/// Sub-pixel viewport position in device pixels (pointer or pinch anchor).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Distance from left edge in device pixels.
    pub x: f64,
    /// Distance from top edge in device pixels.
    pub y: f64,
}

/// Sub-pixel viewport rectangle in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    /// Left edge in device pixels.
    pub x: f64,
    /// Top edge in device pixels.
    pub y: f64,
    /// Width in device pixels.
    pub width: f64,
    /// Height in device pixels.
    pub height: f64,
}

/// Tile index in a [`ScreenGrid`], counted from the canvas top-left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScreenTileCoord {
    /// Column index.
    pub x: u32,
    /// Row index.
    pub y: u32,
}

/// Screen-tile grid for one canvas at one zoom level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenGrid {
    canvas: CanvasSize,
    zoom: Zoom,
}

impl ScreenGrid {
    /// Creates a grid for `canvas` at `zoom`, capped so extent stays within coordinate bounds.
    #[must_use]
    pub fn new(canvas: CanvasSize, zoom: Zoom) -> Self {
        Self {
            canvas,
            zoom: zoom.limited_to(canvas),
        }
    }

    /// Low-resolution base grid fitting `canvas` inside [`BASE_EXTENT`] without upscaling.
    #[must_use]
    pub fn base(canvas: CanvasSize) -> Self {
        Self::fitted(canvas, BASE_EXTENT)
    }

    /// Single-tile glass grid fitting `canvas` inside [`GLASS_EXTENT`] without upscaling.
    #[must_use]
    pub fn glass(canvas: CanvasSize) -> Self {
        Self::fitted(canvas, GLASS_EXTENT)
    }

    fn fitted(canvas: CanvasSize, extent: u32) -> Self {
        let longest = canvas.width().max(canvas.height());
        let factor = (f64::from(extent) / f64::from(longest)).min(1.0);
        Self::new(canvas, Zoom::clamped(factor).unwrap_or(Zoom::MIN))
    }

    /// All tile coordinates in row-major order.
    #[must_use]
    pub fn every(&self) -> Vec<ScreenTileCoord> {
        let extent = self.extent();
        let count = |pixels: u32| pixels.div_ceil(SCREEN_TILE);
        let (across, down) = (count(extent.width()), count(extent.height()));
        (0..down)
            .flat_map(|y| (0..across).map(move |x| ScreenTileCoord { x, y }))
            .collect()
    }

    /// Underlying canvas size.
    #[must_use]
    pub const fn canvas(&self) -> CanvasSize {
        self.canvas
    }

    /// Effective zoom level.
    #[must_use]
    pub const fn zoom(&self) -> Zoom {
        self.zoom
    }

    /// Canvas bounds in zoomed device pixels (at least `1x1`, covering pixel centers inside canvas).
    #[must_use]
    pub fn extent(&self) -> Rect<Zoomed> {
        let length = |pixels: u32| {
            let covered = (f64::from(pixels) * self.zoom.0 - 0.5).ceil();
            whole(covered.clamp(1.0, f64::from(MAX_EXTENT)))
        };
        Rect::from_edges(
            0,
            0,
            length(self.canvas.width()),
            length(self.canvas.height()),
        )
    }

    /// Tile bounds in [`Zoomed`] space, clipped to [`Self::extent`] (empty if out of grid).
    #[must_use]
    pub fn tile_area(&self, coord: ScreenTileCoord) -> Rect<Zoomed> {
        let edge = |index: u32| {
            i32::try_from(u64::from(index) * u64::from(SCREEN_TILE)).unwrap_or(i32::MAX)
        };
        let tile = Rect::from_edges(
            edge(coord.x),
            edge(coord.y),
            edge(coord.x.saturating_add(1)),
            edge(coord.y.saturating_add(1)),
        );
        tile.intersection(&self.extent())
    }
}

/// Validated viewport state: zoom is in range and at least a strip of the canvas
/// overlaps the uncovered viewport area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    canvas: CanvasSize,
    viewport: ViewportSize,
    margins: Margins,
    zoom: Zoom,
    /// Canvas top-left in viewport device pixels; kept fractional so sub-pixel pans accumulate.
    x: f64,
    y: f64,
}

impl View {
    /// Fits and centers `canvas` inside `viewport`.
    #[must_use]
    pub fn fit(canvas: CanvasSize, viewport: ViewportSize) -> Self {
        Self::fit_clear_of(canvas, viewport, Margins::NONE)
    }

    /// Fits and centers `canvas` inside the uncovered area of `viewport`.
    #[must_use]
    pub fn fit_clear_of(canvas: CanvasSize, viewport: ViewportSize, margins: Margins) -> Self {
        let clear = Clear::of(viewport, margins);
        let across = clear.width / f64::from(canvas.width());
        let down = clear.height / f64::from(canvas.height());
        let zoom = Zoom::clamped(across.min(down)).unwrap_or(Zoom::ACTUAL);
        let unplaced = Self {
            canvas,
            viewport,
            margins,
            zoom: zoom.limited_to(canvas),
            x: 0.0,
            y: 0.0,
        };
        unplaced.centered_in(clear)
    }

    /// Updates occluded margins, clamping pan so part of the canvas remains visible.
    #[must_use]
    pub fn covered(self, margins: Margins) -> Self {
        Self { margins, ..self }.kept_in_view()
    }

    /// Current zoom level.
    #[must_use]
    pub const fn zoom(&self) -> Zoom {
        self.zoom
    }

    /// Current viewport dimensions in device pixels.
    #[must_use]
    pub const fn viewport(&self) -> ViewportSize {
        self.viewport
    }

    /// Screen-tile grid for the current canvas and zoom.
    #[must_use]
    pub fn grid(&self) -> ScreenGrid {
        ScreenGrid::new(self.canvas, self.zoom)
    }

    /// Rounded canvas top-left position in viewport device pixels.
    #[must_use]
    pub fn origin(&self) -> Point<Viewport> {
        Point::new(whole(self.x.round()), whole(self.y.round()))
    }

    /// Center of the uncovered viewport area in device pixels.
    #[must_use]
    pub fn center(&self) -> Spot {
        let clear = self.clear();
        Spot {
            x: clear.left + clear.width / 2.0,
            y: clear.top + clear.height / 2.0,
        }
    }

    /// Translates the canvas by `(right, down)` device pixels, clamped to keep it reachable.
    #[must_use]
    pub fn panned(self, right: f64, down: f64) -> Self {
        let moved = Self {
            x: self.x + right,
            y: self.y + down,
            ..self
        };
        moved.kept_in_view()
    }

    /// Sets `zoom`, keeping the document point under `anchor` stationary.
    #[must_use]
    pub fn zoomed(self, zoom: Zoom, anchor: Spot) -> Self {
        let zoom = zoom.limited_to(self.canvas);
        if zoom == self.zoom {
            // worked out again, the position could round away from where it is
            return self;
        }
        let ratio = zoom.0 / self.zoom.0;
        let scaled = Self {
            zoom,
            x: anchor.x - (anchor.x - self.x) * ratio,
            y: anchor.y - (anchor.y - self.y) * ratio,
            ..self
        };
        scaled.kept_in_view()
    }

    /// Updates viewport dimensions, preserving canvas offset from top-left and clamping into view.
    #[must_use]
    pub fn resized(self, viewport: ViewportSize) -> Self {
        Self { viewport, ..self }.kept_in_view()
    }

    /// Horizontal and vertical scrollbar spans for the uncovered viewport area.
    #[must_use]
    pub fn spans(&self) -> [Span; 2] {
        let extent = self.grid().extent();
        let clear = self.clear();
        let span = |corner: f64, canvas: u32, start: f64, length: f64| {
            let position = start - corner;
            Span {
                start: position.min(0.0),
                end: (position + length).max(f64::from(canvas)),
                page: length,
                position,
            }
        };
        [
            span(self.x, extent.width(), clear.left, clear.width),
            span(self.y, extent.height(), clear.top, clear.height),
        ]
    }

    /// Sets scroll offsets `(across, down)` in [`View::spans`] coordinates, clamped into view.
    #[must_use]
    pub fn scrolled_to(self, across: f64, down: f64) -> Self {
        let clear = self.clear();
        Self {
            x: clear.left - across,
            y: clear.top - down,
            ..self
        }
        .kept_in_view()
    }

    /// Shows the canvas's top-left corner in the uncovered area's, along each axis on which the
    /// canvas is longer than that area; along the others the view stays.
    #[must_use]
    pub fn at_start(self) -> Self {
        self.placed_where_longer([0.0; 2], |axis, _| axis.start)
    }

    /// Shows the canvas's bottom-right corner in the uncovered area's, along each axis on which
    /// the canvas is longer than that area; along the others the view stays.
    #[must_use]
    pub fn at_end(self) -> Self {
        self.placed_where_longer([0.0; 2], |axis, _| axis.end)
    }

    /// Translates the canvas by `(right, down)` device pixels, but not past where its edge meets
    /// the uncovered area's, nor further out than it already lies; along an axis on which the
    /// canvas fits that area, the view stays.
    #[must_use]
    pub fn stepped(self, right: f64, down: f64) -> Self {
        self.placed_where_longer([right, down], |axis, by| {
            (axis.now + by).clamp(axis.now.min(axis.end), axis.now.max(axis.start))
        })
    }

    /// Places the canvas along each axis on which it is longer than the uncovered area, with
    /// that axis's share of `by`; the other axes keep their exact position. Any place between
    /// the axis's start and end, or between either and where the canvas lies now, keeps it in view.
    fn placed_where_longer(self, by: [f64; 2], place: impl Fn(Overflowing, f64) -> f64) -> Self {
        let extent = self.grid().extent();
        let clear = self.clear();
        let along = |now: f64, canvas: u32, start: f64, length: f64, by: f64| {
            let overflow = f64::from(canvas) - length;
            if overflow > 0.0 {
                let end = start - overflow;
                place(Overflowing { now, start, end }, by)
            } else {
                now
            }
        };
        Self {
            x: along(self.x, extent.width(), clear.left, clear.width, by[0]),
            y: along(self.y, extent.height(), clear.top, clear.height, by[1]),
            ..self
        }
    }

    fn clear(&self) -> Clear {
        Clear::of(self.viewport, self.margins)
    }

    fn centered_in(self, clear: Clear) -> Self {
        let extent = self.grid().extent();
        Self {
            x: clear.left + (clear.width - f64::from(extent.width())) / 2.0,
            y: clear.top + (clear.height - f64::from(extent.height())) / 2.0,
            ..self
        }
    }

    fn kept_in_view(self) -> Self {
        let extent = self.grid().extent();
        let clear = self.clear();
        let held = |position: f64, canvas: u32, start: f64, length: f64| {
            let kept = f64::from(KEPT_IN_VIEW.min(canvas)).min(length);
            start + (position - start).clamp(kept - f64::from(canvas), length - kept)
        };
        Self {
            x: held(self.x, extent.width(), clear.left, clear.width),
            y: held(self.y, extent.height(), clear.top, clear.height),
            ..self
        }
    }

    /// Visible tiles in the current grid, ordered nearest to the viewport center first.
    #[must_use]
    pub fn visible(&self) -> Vec<ScreenTileCoord> {
        let origin = self.origin();
        let extent = self.grid().extent();
        let tile = i64::from(SCREEN_TILE);
        // Returns `(visible_tile_range, 2 * viewport_center_in_grid_px)`.
        let shown = |origin: i32, viewport: u32, extent: i32| {
            let first = i64::from(origin).saturating_neg();
            let past = first + i64::from(viewport);
            let tiles = if first.max(0) < past.min(i64::from(extent)) {
                first.max(0) / tile..(past.min(i64::from(extent)) - 1) / tile + 1
            } else {
                0..0
            };
            (tiles, first + past)
        };
        let (columns, center_x) = shown(origin.x, self.viewport.width, extent.right());
        let (rows, center_y) = shown(origin.y, self.viewport.height, extent.bottom());

        let mut tiles: Vec<(i64, ScreenTileCoord)> = Vec::new();
        for y in rows {
            for x in columns.clone() {
                // Doubled center offsets keep squared-distance math in integers.
                let across = (2 * x + 1) * tile - center_x;
                let down = (2 * y + 1) * tile - center_y;
                let coord = ScreenTileCoord {
                    x: u32::try_from(x).unwrap_or(u32::MAX),
                    y: u32::try_from(y).unwrap_or(u32::MAX),
                };
                tiles.push((across * across + down * down, coord));
            }
        }
        tiles.sort_unstable();
        tiles.into_iter().map(|(_, coord)| coord).collect()
    }

    /// Top-left draw position of tile `coord` in viewport device pixels.
    #[must_use]
    pub fn position(&self, coord: ScreenTileCoord) -> Point<Viewport> {
        let origin = self.origin();
        let tile = self.grid().tile_area(coord);
        Point::new(
            origin.x.saturating_add(tile.left()),
            origin.y.saturating_add(tile.top()),
        )
    }

    /// Canvas bounding rectangle in viewport device pixels.
    #[must_use]
    pub fn canvas_area(&self) -> Area {
        let origin = self.origin();
        let extent = self.grid().extent();
        Area {
            x: f64::from(origin.x),
            y: f64::from(origin.y),
            width: f64::from(extent.width()),
            height: f64::from(extent.height()),
        }
    }

    /// Stretched draw rectangle in viewport device pixels for a tile from `earlier`.
    #[must_use]
    pub fn stale_area(&self, earlier: &ScreenGrid, coord: ScreenTileCoord) -> Area {
        let origin = self.origin();
        let tile = earlier.tile_area(coord);
        let stretch = self.zoom.0 / earlier.zoom.0;
        Area {
            x: f64::from(origin.x) + f64::from(tile.left()) * stretch,
            y: f64::from(origin.y) + f64::from(tile.top()) * stretch,
            width: f64::from(tile.width()) * stretch,
            height: f64::from(tile.height()) * stretch,
        }
    }

    /// Stretched draw rectangle in viewport device pixels for the blurred glass texture,
    /// including its [`GLASS_MARGIN`] bleed.
    #[must_use]
    pub fn glass_area(&self, glass: &ScreenGrid) -> Area {
        let canvas = self.canvas_area();
        let inner = glass.extent();
        let margin = f64::from(GLASS_MARGIN);
        let across = canvas.width / f64::from(inner.width()) * margin;
        let down = canvas.height / f64::from(inner.height()) * margin;
        Area {
            x: canvas.x - across,
            y: canvas.y - down,
            width: canvas.width + 2.0 * across,
            height: canvas.height + 2.0 * down,
        }
    }
}

/// Where the canvas starts along an axis on which it is longer than the uncovered area, in
/// viewport device pixels.
#[derive(Clone, Copy)]
struct Overflowing {
    /// Now.
    now: f64,
    /// When its start meets the area's: the furthest toward the end of the axis.
    start: f64,
    /// When its end meets the area's: the furthest toward the start of the axis.
    end: f64,
}

#[derive(Clone, Copy)]
struct Clear {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Clear {
    fn of(viewport: ViewportSize, margins: Margins) -> Self {
        let across = margins.left.saturating_add(margins.right);
        let down = margins.top.saturating_add(margins.bottom);
        // Ignore margins on an axis if they leave no space, so fit stays usable.
        let (left, width) = match viewport.width.checked_sub(across) {
            Some(width) if width > 0 => (margins.left, width),
            _ => (0, viewport.width),
        };
        let (top, height) = match viewport.height.checked_sub(down) {
            Some(height) if height > 0 => (margins.top, height),
            _ => (0, viewport.height),
        };
        Self {
            left: f64::from(left),
            top: f64::from(top),
            width: f64::from(width),
            height: f64::from(height),
        }
    }
}

#[cfg(test)]
mod tests {
    use photolith_document::CanvasSize;
    use photolith_pixels::{Point, Rect};

    use super::{Area, Margins, ScreenGrid, ScreenTileCoord, Spot, View, ViewportSize, Zoom};

    fn canvas(width: u32, height: u32) -> CanvasSize {
        CanvasSize::new(width, height).unwrap()
    }

    fn viewport(width: u32, height: u32) -> ViewportSize {
        ViewportSize { width, height }
    }

    fn zoom(factor: f64) -> Zoom {
        Zoom::clamped(factor).unwrap()
    }

    fn tile(x: u32, y: u32) -> ScreenTileCoord {
        ScreenTileCoord { x, y }
    }

    fn actual_size_at(canvas: CanvasSize, viewport: ViewportSize, x: f64, y: f64) -> View {
        let view = View::fit(canvas, viewport).zoomed(Zoom::ACTUAL, Spot { x: 0.0, y: 0.0 });
        let origin = view.origin();
        view.panned(x - f64::from(origin.x), y - f64::from(origin.y))
    }

    #[test]
    fn a_zoom_stays_in_range_and_must_be_a_number() {
        assert_eq!(Zoom::clamped(0.0), Some(Zoom::MIN));
        assert_eq!(Zoom::clamped(-3.0), Some(Zoom::MIN));
        assert_eq!(Zoom::clamped(1000.0), Some(Zoom::MAX));
        assert_eq!(Zoom::clamped(1.0), Some(Zoom::ACTUAL));
        assert_eq!(Zoom::clamped(f64::NAN), None);
        assert_eq!(Zoom::clamped(f64::INFINITY), None);
    }

    #[test]
    fn stepping_moves_to_the_next_stop_and_ends_at_the_range() {
        assert_eq!(Zoom::ACTUAL.stepped_in(), zoom(2.0));
        assert_eq!(Zoom::ACTUAL.stepped_out(), zoom(2.0 / 3.0));
        assert_eq!(zoom(0.7).stepped_in(), Zoom::ACTUAL);
        assert_eq!(zoom(0.7).stepped_out(), zoom(2.0 / 3.0));
        assert_eq!(zoom(0.3).stepped_out(), zoom(0.25));
        assert_eq!(zoom(9.0).stepped_in(), zoom(12.0));
        assert_eq!(Zoom::MAX.stepped_in(), Zoom::MAX);
        assert_eq!(Zoom::MIN.stepped_out(), Zoom::MIN);
    }

    #[test]
    fn the_canvas_covers_the_device_pixels_whose_centers_fall_on_it() {
        let extent = |length, factor| {
            ScreenGrid::new(canvas(length, 1), zoom(factor))
                .extent()
                .width()
        };
        assert_eq!(extent(300, 1.0), 300);
        assert_eq!(extent(10, 1.5), 15);
        // Three pixels at 50% are one and a half device pixels: the center
        // of the second device pixel is already off the canvas.
        assert_eq!(extent(3, 0.5), 1);
        assert_eq!(extent(1, 0.01), 1);
        assert_eq!(extent(7, 64.0), 448);
    }

    #[test]
    fn tiles_at_the_far_edges_are_cut_to_the_canvas() {
        let grid = ScreenGrid::new(canvas(300, 600), Zoom::ACTUAL);
        assert_eq!(grid.tile_area(tile(0, 0)), Rect::from_edges(0, 0, 256, 256));
        assert_eq!(
            grid.tile_area(tile(1, 2)),
            Rect::from_edges(256, 512, 300, 600)
        );
        assert!(grid.tile_area(tile(2, 0)).is_empty());
        assert!(grid.tile_area(tile(0, 3)).is_empty());
        assert!(grid.tile_area(tile(u32::MAX, u32::MAX)).is_empty());
    }

    #[test]
    fn fit_shows_the_whole_canvas_centered() {
        let enlarged = View::fit(canvas(400, 200), viewport(800, 800));
        assert_eq!(enlarged.zoom(), zoom(2.0));
        assert_eq!(enlarged.origin(), Point::new(0, 200));

        let reduced = View::fit(canvas(4000, 2000), viewport(800, 600));
        assert_eq!(reduced.zoom(), zoom(0.2));
        assert_eq!(reduced.origin(), Point::new(0, 100));
    }

    #[test]
    fn fit_keeps_clear_of_the_covered_margins() {
        let margins = Margins {
            top: 100,
            bottom: 100,
            left: 0,
            right: 200,
        };
        // the clear part is 800 by 800 from (0, 100)
        let view = View::fit_clear_of(canvas(400, 200), viewport(1000, 1000), margins);
        assert_eq!(view.zoom(), zoom(2.0));
        assert_eq!(view.origin(), Point::new(0, 300));
        // margins that cover everything are ignored
        let all = Margins {
            top: 600,
            bottom: 600,
            ..Margins::NONE
        };
        let view = View::fit_clear_of(canvas(400, 200), viewport(800, 800), all);
        assert_eq!(view.origin(), Point::new(0, 200));
    }

    #[test]
    fn fit_in_a_viewport_without_size_is_the_smallest_zoom() {
        assert_eq!(
            View::fit(canvas(400, 200), viewport(0, 0)).zoom(),
            Zoom::MIN
        );
    }

    #[test]
    fn zooming_keeps_the_document_point_under_the_anchor() {
        let view = View::fit(canvas(400, 200), viewport(800, 800));
        // The anchor is over the document pixel (50, 50): (100 - 0) / 2 and
        // (300 - 200) / 2. At 400% that pixel is 200 device pixels from the
        // canvas's corner.
        let closer = view.zoomed(zoom(4.0), Spot { x: 100.0, y: 300.0 });
        assert_eq!(closer.zoom(), zoom(4.0));
        assert_eq!(closer.origin(), Point::new(-100, 100));
    }

    #[test]
    fn zooming_to_the_zoom_a_view_has_moves_nothing() {
        // worked out again, 481.13 - (481.13 - 7.1) would come back as 7.100000000000023
        let fitted = View::fit(canvas(700, 300), viewport(500, 400));
        for (right, down) in [(7.1, -0.1), (-0.5, 12.345_678), (0.0, 0.0)] {
            let view = fitted.panned(right, down);
            for (x, y) in [(481.13, 255.7), (250.0, 33.3), (33.3, 47.7), (0.1, 399.9)] {
                assert_eq!(
                    view.zoomed(view.zoom(), Spot { x, y }),
                    view,
                    "at ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn the_start_and_the_end_show_the_canvas_corners_in_the_views() {
        let view = actual_size_at(canvas(1000, 800), viewport(500, 400), -120.0, -30.0);
        assert_eq!(view.at_start().origin(), Point::new(0, 0));
        assert_eq!(view.at_end().origin(), Point::new(-500, -400));
    }

    #[test]
    fn a_step_stops_where_the_canvas_edge_meets_the_views() {
        let view = actual_size_at(canvas(1000, 800), viewport(500, 400), -120.0, -30.0);
        assert_eq!(view.stepped(100.0, 0.0).origin(), Point::new(-20, -30));
        assert_eq!(view.stepped(-9000.0, 9000.0).origin(), Point::new(-500, 0));
    }

    #[test]
    fn a_step_moves_nothing_along_an_axis_the_canvas_fits_on() {
        let view = actual_size_at(canvas(300, 800), viewport(500, 400), 90.0, -30.0);
        assert_eq!(view.stepped(50.0, -50.0).origin(), Point::new(90, -80));
    }

    #[test]
    fn a_step_never_carries_a_canvas_past_its_edge_further_out() {
        // its left edge 100 pixels inside the view, its bottom edge 50
        let view = actual_size_at(canvas(1000, 800), viewport(500, 400), 100.0, -450.0);
        assert_eq!(view.stepped(50.0, -50.0).origin(), Point::new(100, -450));
        assert_eq!(view.stepped(-50.0, 30.0).origin(), Point::new(50, -420));
    }

    #[test]
    fn under_a_bar_the_start_and_the_end_leave_an_axis_the_canvas_fits_on_exactly() {
        // worked out again under 80 pixels of bar, 0.3 would come back as 0.29999999999999716
        let view = View {
            canvas: canvas(1000, 300),
            viewport: viewport(500, 400),
            margins: Margins {
                top: 80,
                left: 60,
                right: 40,
                ..Margins::NONE
            },
            zoom: Zoom::ACTUAL,
            x: -100.0,
            y: 0.3,
        };
        // across, 400 of the 1000 show between the bars at 60 and 460
        assert_eq!(view.at_start(), View { x: 60.0, ..view });
        assert_eq!(view.at_end(), View { x: -540.0, ..view });
    }

    #[test]
    fn along_an_axis_the_canvas_fits_on_the_start_and_the_end_leave_the_view() {
        let view = actual_size_at(canvas(300, 800), viewport(500, 400), 90.0, -30.0);
        assert_eq!(view.at_start().origin(), Point::new(90, 0));
        assert_eq!(view.at_end().origin(), Point::new(90, -400));
    }

    #[test]
    fn a_pan_stops_while_part_of_the_canvas_is_still_in_view() {
        let view = actual_size_at(canvas(100, 100), viewport(500, 400), 200.0, 150.0);
        assert_eq!(view.origin(), Point::new(200, 150));
        assert_eq!(view.panned(9000.0, 9000.0).origin(), Point::new(468, 368));
        assert_eq!(view.panned(-9000.0, -9000.0).origin(), Point::new(-68, -68));
    }

    #[test]
    fn a_canvas_smaller_than_the_margin_stays_in_view_whole() {
        let view = actual_size_at(canvas(10, 10), viewport(500, 400), 0.0, 0.0);
        assert_eq!(view.panned(9000.0, -9000.0).origin(), Point::new(490, 0));
    }

    #[test]
    fn spans_cover_the_canvas_and_the_stretch_shown() {
        // a 1000x800 canvas at 100%, its corner 200 pixels left of and
        // 100 above the viewport's
        let view = actual_size_at(canvas(1000, 800), viewport(500, 400), -200.0, -100.0);
        let [across, down] = view.spans();
        assert_eq!(
            across,
            super::Span {
                start: 0.0,
                end: 1000.0,
                page: 500.0,
                position: 200.0
            }
        );
        assert_eq!((down.start, down.end, down.position), (0.0, 800.0, 100.0));
        // a small canvas in the middle: the stretch shown is all there is
        let view = actual_size_at(canvas(100, 100), viewport(500, 400), 200.0, 150.0);
        let [across, _] = view.spans();
        assert!((across.start - across.position).abs() < 1e-9);
        assert!(across.start < -199.0);
        assert!((across.end - across.start - across.page).abs() < 1e-9);
    }

    #[test]
    fn scrolling_to_a_span_position_shows_the_canvas_from_there() {
        let view = actual_size_at(canvas(1000, 800), viewport(500, 400), 0.0, 0.0);
        let scrolled = view.scrolled_to(300.0, 250.0);
        assert_eq!(scrolled.origin(), Point::new(-300, -250));
        assert!((scrolled.spans()[0].position - 300.0).abs() < 1e-9);
        // never so far that the canvas leaves the view
        assert_eq!(view.scrolled_to(9000.0, 0.0).origin().x, -968);
    }

    #[test]
    fn with_margins_the_clear_part_is_what_scrolls_and_keeps_the_canvas() {
        // 100 covered at the left, 50 at the top of a 500x400 viewport
        let margins = Margins {
            top: 50,
            left: 100,
            ..Margins::NONE
        };
        let view = actual_size_at(canvas(1000, 800), viewport(500, 400), 0.0, 0.0).covered(margins);
        let [across, down] = view.spans();
        assert!((across.page - 400.0).abs() < 1e-9);
        assert!((down.page - 350.0).abs() < 1e-9);
        // at the start, the canvas's corner meets the clear part's
        assert_eq!(view.scrolled_to(0.0, 0.0).origin(), Point::new(100, 50));
        // at the end, its far edges meet the clear part's
        let end = view.scrolled_to(across.end - across.page, down.end - down.page);
        assert_eq!(end.origin(), Point::new(500 - 1000, 400 - 800));
        // panned away, some of it stays in the clear part
        assert_eq!(view.panned(9000.0, 0.0).origin().x, 500 - 32);
        assert_eq!(view.panned(-9000.0, 0.0).origin().x, 100 + 32 - 1000);
    }

    #[test]
    fn pans_smaller_than_a_pixel_add_up() {
        let mut view = actual_size_at(canvas(100, 100), viewport(500, 400), 200.0, 150.0);
        for _ in 0..10 {
            view = view.panned(0.3, -0.3);
        }
        assert_eq!(view.origin(), Point::new(203, 147));
    }

    #[test]
    fn a_smaller_viewport_pulls_the_canvas_back_into_view() {
        let view = actual_size_at(canvas(100, 100), viewport(500, 400), 450.0, 350.0);
        assert_eq!(
            view.resized(viewport(300, 200)).origin(),
            Point::new(268, 168)
        );
    }

    #[test]
    fn only_tiles_in_the_viewport_are_visible_nearest_the_center_first() {
        // The viewport shows the device pixels 200 to 500 of the grid, both
        // ways; its center is at 350.
        let view = actual_size_at(canvas(1000, 1000), viewport(300, 300), -200.0, -200.0);
        assert_eq!(
            view.visible(),
            [tile(1, 1), tile(0, 1), tile(1, 0), tile(0, 0)]
        );
    }

    #[test]
    fn a_canvas_inside_the_viewport_shows_all_its_tiles() {
        let view = View::fit(canvas(300, 200), viewport(1000, 1000))
            .zoomed(Zoom::ACTUAL, Spot { x: 0.0, y: 0.0 });
        let mut visible = view.visible();
        visible.sort_unstable();
        assert_eq!(visible, [tile(0, 0), tile(1, 0)]);
    }

    #[test]
    fn a_viewport_without_size_shows_no_tile() {
        assert_eq!(View::fit(canvas(300, 200), viewport(0, 0)).visible(), []);
    }

    #[test]
    fn a_tile_is_drawn_at_the_origin_plus_its_place_in_the_grid() {
        let view = actual_size_at(canvas(1000, 1000), viewport(300, 300), -200.0, 40.0);
        assert_eq!(view.position(tile(0, 0)), Point::new(-200, 40));
        assert_eq!(view.position(tile(2, 1)), Point::new(312, 296));
    }

    #[test]
    fn a_tile_of_the_earlier_grid_is_stretched_by_the_change_in_zoom() {
        let earlier = ScreenGrid::new(canvas(300, 300), Zoom::ACTUAL);
        let view = actual_size_at(canvas(300, 300), viewport(900, 900), 10.0, 20.0)
            .zoomed(zoom(2.0), Spot { x: 10.0, y: 20.0 });
        assert_eq!(view.origin(), Point::new(10, 20));
        assert_eq!(
            view.stale_area(&earlier, tile(1, 0)),
            Area {
                x: 522.0,
                y: 20.0,
                width: 88.0,
                height: 512.0
            }
        );
    }

    #[test]
    fn the_glass_covers_the_canvas_and_its_blur_margin() {
        let size = canvas(640, 320);
        let glass = ScreenGrid::glass(size);
        let view = actual_size_at(size, viewport(1000, 1000), 100.0, 50.0);
        // 640x320 maps to 128x64 (5x); 6px glass margin = 30 device px per side.
        assert_eq!(
            view.glass_area(&glass),
            Area {
                x: 70.0,
                y: 20.0,
                width: 700.0,
                height: 380.0,
            }
        );
    }

    #[test]
    fn a_very_long_canvas_stops_short_of_the_largest_zoom() {
        let long = canvas(CanvasSize::MAX_LENGTH, 1);
        let view = View::fit(long, viewport(1000, 1000)).zoomed(Zoom::MAX, Spot { x: 0.0, y: 0.0 });
        assert_eq!(view.zoom(), Zoom::ACTUAL);
        assert_eq!(view.grid().extent(), Rect::from_edges(0, 0, 1 << 30, 1));
        assert_eq!(ScreenGrid::new(long, Zoom::MAX).zoom(), Zoom::ACTUAL);
    }
}
