// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the document is on screen: the zoom, the pan, and the grid of
//! screen tiles that follows from them.

use photolith_document::CanvasSize;
use photolith_pixels::{Point, Rect, Space};

/// Device pixels of the area the document is shown in, the origin at its
/// top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Viewport {}

impl Space for Viewport {}

/// The canvas scaled to device pixels at one zoom, the origin at the
/// canvas's top-left corner. Screen tiles are laid out in this space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zoomed {}

impl Space for Zoomed {}

/// The edge of a screen tile in device pixels. Provisional: no measurement
/// has chosen it yet.
pub const SCREEN_TILE: u32 = 256;

/// The longest the zoomed canvas may be in device pixels: half the
/// coordinate range, so that positions on it and around it stay
/// coordinates. A canvas longer than 16,777,216 pixels therefore stops
/// short of the largest zoom.
const MAX_EXTENT: u32 = 1 << 30;

/// The longest side of the base, the copy of the whole canvas at a low
/// resolution that lies under every view while its own tiles are made, in
/// device pixels: 2048, at most 16 MB of tiles, and half a 4K screen's
/// width, so a canvas fitted to such a screen is shown at most twice
/// enlarged until it is sharp. Chosen.
pub const BASE_EXTENT: u32 = 2048;

/// The longest side of the glass, the copy of the whole canvas that shows
/// blurred through the chrome with transparency effects on, in its own
/// pixels: 128. Chosen: on a large image at 100% one of its pixels spans
/// tens of device pixels, so stretched it is a soft wash of the image's
/// colors, and it is small enough to blur once for each document.
pub const GLASS_EXTENT: u32 = 128;

/// How much of the canvas stays inside the viewport when the view is panned
/// away, in device pixels.
const KEPT_IN_VIEW: u32 = 32;

/// The whole number in `value`. The conversion saturates at the ends of the
/// range and turns a value that is not a number into zero.
#[expect(
    clippy::cast_possible_truncation,
    reason = "callers pass a value they have already rounded"
)]
fn whole(value: f64) -> i32 {
    value as i32
}

/// The magnification of the view: device pixels per document pixel.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Zoom(f64);

impl Zoom {
    /// The smallest zoom, 1%.
    pub const MIN: Self = Self(0.01);
    /// The largest zoom, 6400%.
    pub const MAX: Self = Self(64.0);
    /// 100%: one document pixel is one device pixel.
    pub const ACTUAL: Self = Self(1.0);

    /// The zooms that stepping moves through: the customary series of
    /// professional image editors.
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

    /// The zoom nearest to `factor` within the range, or `None` when
    /// `factor` is not a finite number.
    #[must_use]
    pub fn clamped(factor: f64) -> Option<Self> {
        factor
            .is_finite()
            .then(|| Self(factor.clamp(Self::MIN.0, Self::MAX.0)))
    }

    /// Device pixels per document pixel.
    #[must_use]
    pub const fn factor(self) -> f64 {
        self.0
    }

    /// The next stop above this zoom, or the largest zoom.
    #[must_use]
    pub fn stepped_in(self) -> Self {
        let next = Self::STOPS.iter().find(|&&stop| stop > self.0);
        Self(next.copied().unwrap_or(Self::MAX.0))
    }

    /// The next stop below this zoom, or the smallest zoom.
    #[must_use]
    pub fn stepped_out(self) -> Self {
        let next = Self::STOPS.iter().rev().find(|&&stop| stop < self.0);
        Self(next.copied().unwrap_or(Self::MIN.0))
    }

    /// This zoom, lowered where `canvas` is too long to be shown at it.
    fn limited_to(self, canvas: CanvasSize) -> Self {
        let longest = canvas.width().max(canvas.height());
        Self(self.0.min(f64::from(MAX_EXTENT) / f64::from(longest)))
    }
}

/// The size of the viewport in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewportSize {
    /// The number of device-pixel columns.
    pub width: u32,
    /// The number of device-pixel rows.
    pub height: u32,
}

/// Strips along the viewport's edges that something floats over, in device
/// pixels. A fitted canvas keeps clear of them; panning does not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Margins {
    /// Covered from the top edge down.
    pub top: u32,
    /// Covered from the bottom edge up.
    pub bottom: u32,
    /// Covered from the left edge in.
    pub left: u32,
    /// Covered from the right edge in.
    pub right: u32,
}

impl Margins {
    /// Nothing covered.
    pub const NONE: Self = Self {
        top: 0,
        bottom: 0,
        left: 0,
        right: 0,
    };
}

/// Where a view stands over its canvas along one axis, as a scroll bar
/// shows it, in device pixels from the canvas's start edge at the view's
/// zoom. The canvas and the stretch shown run together from `start` to
/// `end`; the view shows `page` of that from `position`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// Where the canvas or the stretch shown begins, whichever is first.
    pub start: f64,
    /// Where the canvas or the stretch shown ends, whichever is last.
    pub end: f64,
    /// How much the view shows: the viewport's length.
    pub page: f64,
    /// Where the stretch shown begins.
    pub position: f64,
}

/// A position in the viewport in device pixels, which may lie between
/// pixels: the pointer, or the center of a pinch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Distance from the left edge.
    pub x: f64,
    /// Distance from the top edge.
    pub y: f64,
}

/// A rectangle in the viewport in device pixels whose edges may lie between
/// pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The width.
    pub width: f64,
    /// The height.
    pub height: f64,
}

/// The position of a screen tile in its grid, counted in tiles from the one
/// at the canvas's top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScreenTileCoord {
    /// Tiles from the left.
    pub x: u32,
    /// Tiles from the top.
    pub y: u32,
}

/// The screen tiles of one canvas at one zoom. Panning moves the grid;
/// another zoom is another grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenGrid {
    canvas: CanvasSize,
    zoom: Zoom,
}

impl ScreenGrid {
    /// The grid for `canvas` at `zoom`, or at the largest zoom the canvas
    /// can be shown at when that is lower.
    #[must_use]
    pub fn new(canvas: CanvasSize, zoom: Zoom) -> Self {
        Self {
            canvas,
            zoom: zoom.limited_to(canvas),
        }
    }

    /// The grid of the base of `canvas`: the whole canvas no longer than
    /// [`BASE_EXTENT`] each way, and never enlarged.
    #[must_use]
    pub fn base(canvas: CanvasSize) -> Self {
        Self::fitted(canvas, BASE_EXTENT)
    }

    /// The grid of the glass of `canvas`: the whole canvas no longer than
    /// [`GLASS_EXTENT`] each way, and never enlarged, so one tile.
    #[must_use]
    pub fn glass(canvas: CanvasSize) -> Self {
        Self::fitted(canvas, GLASS_EXTENT)
    }

    /// The whole canvas no longer than `extent` each way, never enlarged.
    fn fitted(canvas: CanvasSize, extent: u32) -> Self {
        let longest = canvas.width().max(canvas.height());
        let factor = (f64::from(extent) / f64::from(longest)).min(1.0);
        Self::new(canvas, Zoom::clamped(factor).unwrap_or(Zoom::MIN))
    }

    /// Every tile of the grid, by rows from the top.
    #[must_use]
    pub fn every(&self) -> Vec<ScreenTileCoord> {
        let extent = self.extent();
        let count = |pixels: u32| pixels.div_ceil(SCREEN_TILE);
        let (across, down) = (count(extent.width()), count(extent.height()));
        (0..down)
            .flat_map(|y| (0..across).map(move |x| ScreenTileCoord { x, y }))
            .collect()
    }

    /// The canvas the grid shows.
    #[must_use]
    pub const fn canvas(&self) -> CanvasSize {
        self.canvas
    }

    /// The zoom of the grid.
    #[must_use]
    pub const fn zoom(&self) -> Zoom {
        self.zoom
    }

    /// The device pixels the canvas covers: those whose center falls on it,
    /// and at least one each way.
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

    /// The device pixels of the tile at `coord`: a full tile, or less at the
    /// right and bottom edges of the canvas, or nothing outside the grid.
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

/// One view of a document: its canvas, the viewport it is shown in and
/// what floats over the viewport's edges, the zoom, and where the canvas
/// sits. Every view this type can hold is valid: the zoom is in range and
/// part of the canvas is in the part of the viewport left clear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    canvas: CanvasSize,
    viewport: ViewportSize,
    /// What floats over the viewport's edges; fits, scrolling and the
    /// canvas kept in sight count from the part it leaves clear.
    margins: Margins,
    zoom: Zoom,
    /// Where the canvas's top-left corner is in the viewport, in device
    /// pixels. Kept as a fraction so that small pans add up.
    x: f64,
    y: f64,
}

impl View {
    /// The view that shows the whole of `canvas`, centered, as large as
    /// `viewport` and the zoom range allow.
    #[must_use]
    pub fn fit(canvas: CanvasSize, viewport: ViewportSize) -> Self {
        Self::fit_clear_of(canvas, viewport, Margins::NONE)
    }

    /// The view that shows the whole of `canvas` in the part of `viewport`
    /// that `margins` leave clear, centered there, as large as that part
    /// and the zoom range allow.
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

    /// The view with `margins` floating over its viewport's edges, the
    /// canvas where it is as far as keeping part of it clear allows.
    #[must_use]
    pub fn covered(self, margins: Margins) -> Self {
        Self { margins, ..self }.kept_in_view()
    }

    /// The zoom of the view.
    #[must_use]
    pub const fn zoom(&self) -> Zoom {
        self.zoom
    }

    /// The size of the viewport.
    #[must_use]
    pub const fn viewport(&self) -> ViewportSize {
        self.viewport
    }

    /// The grid of screen tiles this view shows.
    #[must_use]
    pub fn grid(&self) -> ScreenGrid {
        ScreenGrid::new(self.canvas, self.zoom)
    }

    /// The device pixel at which the canvas's top-left corner is drawn.
    #[must_use]
    pub fn origin(&self) -> Point<Viewport> {
        Point::new(whole(self.x.round()), whole(self.y.round()))
    }

    /// The middle of the part of the viewport left clear.
    #[must_use]
    pub fn center(&self) -> Spot {
        let clear = self.clear();
        Spot {
            x: clear.left + clear.width / 2.0,
            y: clear.top + clear.height / 2.0,
        }
    }

    /// The view moved by `right` and `down` device pixels, as far as keeping
    /// part of the canvas in view allows.
    #[must_use]
    pub fn panned(self, right: f64, down: f64) -> Self {
        let moved = Self {
            x: self.x + right,
            y: self.y + down,
            ..self
        };
        moved.kept_in_view()
    }

    /// The view at `zoom`, with the point of the document that is under
    /// `anchor` staying under it.
    #[must_use]
    pub fn zoomed(self, zoom: Zoom, anchor: Spot) -> Self {
        let zoom = zoom.limited_to(self.canvas);
        let ratio = zoom.0 / self.zoom.0;
        let scaled = Self {
            zoom,
            x: anchor.x - (anchor.x - self.x) * ratio,
            y: anchor.y - (anchor.y - self.y) * ratio,
            ..self
        };
        scaled.kept_in_view()
    }

    /// The view in a viewport of another size. The canvas stays where it is
    /// relative to the viewport's top-left corner.
    #[must_use]
    pub fn resized(self, viewport: ViewportSize) -> Self {
        Self { viewport, ..self }.kept_in_view()
    }

    /// Where the view stands across the canvas and down it, the part of
    /// the viewport left clear being what it shows.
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

    /// The view showing the canvas from `across` and `down`, positions as
    /// [`View::spans`] gives them, as far as keeping part of the canvas in
    /// view allows.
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

    /// The view with some of the canvas in the clear part of the viewport.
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

    /// The tiles of the grid that the viewport shows at least one pixel of,
    /// those nearest its center first.
    #[must_use]
    pub fn visible(&self) -> Vec<ScreenTileCoord> {
        let origin = self.origin();
        let extent = self.grid().extent();
        let tile = i64::from(SCREEN_TILE);
        // The stretch of the grid that one axis of the viewport shows, as
        // the first tile, the tile past the last, and twice the center.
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
                // Twice the distance from the tile's center to the
                // viewport's, so that halves stay whole numbers.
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

    /// The device pixel of the viewport at which the top-left corner of the
    /// tile at `coord` is drawn.
    #[must_use]
    pub fn position(&self, coord: ScreenTileCoord) -> Point<Viewport> {
        let origin = self.origin();
        let tile = self.grid().tile_area(coord);
        Point::new(
            origin.x.saturating_add(tile.left()),
            origin.y.saturating_add(tile.top()),
        )
    }

    /// The device pixels of the viewport the canvas covers.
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

    /// Where the tile at `coord` of `earlier`, a grid of the same canvas at
    /// another zoom, is drawn stretched while this view's own tiles are
    /// still being made.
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
}

/// The part of a viewport its margins leave clear, in device pixels; none
/// when the margins cover it all.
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
        // margins that leave nothing clear are ignored, so a fit still shows
        // the canvas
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

    /// A view of `canvas` at 100% whose top-left corner is at `x`, `y`.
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
        // a 1000 × 800 canvas at 100%, its corner 200 pixels left of and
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
        // 100 covered at the left, 50 at the top of a 500 × 400 viewport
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
    fn a_very_long_canvas_stops_short_of_the_largest_zoom() {
        let long = canvas(CanvasSize::MAX_LENGTH, 1);
        let view = View::fit(long, viewport(1000, 1000)).zoomed(Zoom::MAX, Spot { x: 0.0, y: 0.0 });
        assert_eq!(view.zoom(), Zoom::ACTUAL);
        assert_eq!(view.grid().extent(), Rect::from_edges(0, 0, 1 << 30, 1));
        assert_eq!(ScreenGrid::new(long, Zoom::MAX).zoom(), Zoom::ACTUAL);
    }
}
