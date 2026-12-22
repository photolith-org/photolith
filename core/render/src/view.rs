// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Viewport projection: zoom, pan, margins, and screen-tile grids.

use std::ops::{Range, RangeInclusive};

use photolith_document::CanvasSize;
use photolith_pixels::{Point, Rect, Space};

use crate::glass::GLASS_MARGIN;
use crate::mip::level_size;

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

/// `value`, a whole number of pixels, as an `i32`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "callers pass whole numbers of pixels, far inside i32"
)]
pub(crate) fn whole(value: f64) -> i32 {
    value as i32
}

/// The pixel edge nearest `value`, halves down: the first pixel whose center is at or past it, as
/// nearest sampling has it. `round` sends positive halves up.
fn nearest(value: f64) -> f64 {
    (value - 0.5).ceil()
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

impl Area {
    /// The device pixels whose centers lie in this area.
    fn centers(&self) -> Rect<Viewport> {
        Rect::from_edges(
            whole(nearest(self.x)),
            whole(nearest(self.y)),
            whole(nearest(self.x + self.width)),
            whole(nearest(self.y + self.height)),
        )
    }

    /// This area, grown to `clip`'s one pixel along an axis where it is under a pixel: else a tiny
    /// canvas shows nothing.
    fn covering(self, clip: &Rect<Viewport>) -> Self {
        let axis = |start: f64, length: f64, from: i32, past: i32| {
            if length < 1.0 && past - from == 1 {
                (f64::from(from), 1.0)
            } else {
                (start, length)
            }
        };
        let (x, width) = axis(self.x, self.width, clip.left(), clip.right());
        let (y, height) = axis(self.y, self.height, clip.top(), clip.bottom());
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// Tile index in a [`ScreenGrid`], counted from the canvas top-left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScreenTileCoord {
    /// Column index.
    pub x: u32,
    /// Row index.
    pub y: u32,
}

/// Neighbor pixels around each level tile, the level's edge repeated past it, so stretched tiles
/// meet without seams. Two cover linear sampling and the first mipmap, down to half size.
pub const GUTTER: u32 = 2;

/// Stretches a moving view keeps a level within. The next level starts inside the range (0.80
/// after 1.60, 1.44 after 0.72), so a pinch near a switch does not flip. Chosen: at most about
/// 290 tiles a level at 4K.
const MOVING_STRETCH: RangeInclusive<f64> = 0.72..=1.60;

/// Subpixel offset of an exact grid: the canvas origin less the pixel the grid starts at, in
/// (-0.5, 0.5].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Phase {
    /// Across, in device pixels.
    pub x: f64,
    /// Down, in device pixels.
    pub y: f64,
}

/// What a grid's pixels are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    /// The canvas at a view's zoom, offset by the phase; drawn 1:1 while still.
    Exact { zoom: Zoom, phase: Phase },
    /// A reduced level's pixels, in tiles with gutters.
    Level(u32),
    /// The base: a reduced level in one tile, no gutter, so its mipmaps span the canvas.
    Base(u32),
}

/// A grid of screen tiles over one canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenGrid {
    canvas: CanvasSize,
    kind: Kind,
}

impl ScreenGrid {
    /// The canvas at `zoom`, capped to coordinate bounds, offset by `phase`; no phase at a level's
    /// own zoom, whose pixels a fraction would blur.
    #[must_use]
    pub(crate) fn exact(canvas: CanvasSize, zoom: Zoom, phase: Phase) -> Self {
        let zoom = zoom.limited_to(canvas);
        let phase = if level_at(zoom).is_some() {
            Phase::default()
        } else {
            phase
        };
        Self {
            canvas,
            kind: Kind::Exact { zoom, phase },
        }
    }

    /// Reduced level `level` of `canvas`, its pixels as they are.
    #[must_use]
    pub const fn level(canvas: CanvasSize, level: u32) -> Self {
        Self {
            canvas,
            kind: Kind::Level(level),
        }
    }

    /// The base: the largest reduced level within [`BASE_EXTENT`], in one tile.
    #[must_use]
    pub fn base(canvas: CanvasSize) -> Self {
        Self {
            canvas,
            kind: Kind::Base(base_level(canvas)),
        }
    }

    /// Single-tile glass grid fitting `canvas` inside [`GLASS_EXTENT`] without enlarging it.
    #[must_use]
    pub fn glass(canvas: CanvasSize) -> Self {
        let longest = canvas.width().max(canvas.height());
        let factor = (f64::from(GLASS_EXTENT) / f64::from(longest)).min(1.0);
        let zoom = Zoom::clamped(factor).unwrap_or(Zoom::MIN);
        Self::exact(canvas, zoom, Phase::default())
    }

    /// All tile coordinates in row-major order.
    #[must_use]
    pub fn every(&self) -> Vec<ScreenTileCoord> {
        let (across, down) = self.tiles();
        (0..down)
            .flat_map(|y| (0..across).map(move |x| ScreenTileCoord { x, y }))
            .collect()
    }

    /// Tile size: [`SCREEN_TILE`], or the whole extent for the base.
    fn tile_size(&self) -> (u32, u32) {
        match self.kind {
            Kind::Base(_) => {
                let extent = self.extent();
                (extent.width(), extent.height())
            }
            Kind::Exact { .. } | Kind::Level(_) => (SCREEN_TILE, SCREEN_TILE),
        }
    }

    /// Tiles across and down.
    fn tiles(&self) -> (u32, u32) {
        let extent = self.extent();
        let (width, height) = self.tile_size();
        (
            extent.width().div_ceil(width.max(1)),
            extent.height().div_ceil(height.max(1)),
        )
    }

    /// Underlying canvas size.
    #[must_use]
    pub const fn canvas(&self) -> CanvasSize {
        self.canvas
    }

    /// Grid pixels per document pixel.
    #[must_use]
    pub fn factor(&self) -> f64 {
        match self.kind {
            Kind::Exact { zoom, .. } => zoom.0,
            Kind::Level(level) | Kind::Base(level) => level_factor(level),
        }
    }

    /// The reduced level shown; `None` for an exact grid.
    #[must_use]
    pub const fn level_shown(&self) -> Option<u32> {
        match self.kind {
            Kind::Exact { .. } => None,
            Kind::Level(level) | Kind::Base(level) => Some(level),
        }
    }

    /// The exact grid's phase; zero for a reduced level.
    #[must_use]
    pub(crate) const fn phase(&self) -> Phase {
        match self.kind {
            Kind::Exact { phase, .. } => phase,
            Kind::Level(_) | Kind::Base(_) => Phase { x: 0.0, y: 0.0 },
        }
    }

    /// Neighbor pixels around each tile's own.
    #[must_use]
    const fn gutter(&self) -> u32 {
        match self.kind {
            Kind::Exact { .. } | Kind::Base(_) => 0,
            Kind::Level(_) => GUTTER,
        }
    }

    pub(crate) const fn kind(&self) -> Kind {
        self.kind
    }

    /// The grid's pixels, at least `1x1`: an exact grid's whose centers fall on the canvas, or a
    /// whole level.
    #[must_use]
    pub fn extent(&self) -> Rect<Zoomed> {
        let (width, height) = match self.kind {
            Kind::Exact { zoom, phase } => (
                covered(self.canvas.width(), zoom.0, phase.x),
                covered(self.canvas.height(), zoom.0, phase.y),
            ),
            Kind::Level(level) | Kind::Base(level) => {
                let (width, height) = level_size(self.canvas, level);
                (width.cast_signed(), height.cast_signed())
            }
        };
        Rect::from_edges(0, 0, width, height)
    }

    /// Tile bounds in [`Zoomed`] space, clipped to [`Self::extent`] (empty if out of grid).
    #[must_use]
    pub fn tile_area(&self, coord: ScreenTileCoord) -> Rect<Zoomed> {
        let (width, height) = self.tile_size();
        let edge = |index: u32, size: u32| {
            i32::try_from(u64::from(index) * u64::from(size)).unwrap_or(i32::MAX)
        };
        let tile = Rect::from_edges(
            edge(coord.x, width),
            edge(coord.y, height),
            edge(coord.x.saturating_add(1), width),
            edge(coord.y.saturating_add(1), height),
        );
        tile.intersection(&self.extent())
    }

    /// The tile's area with its gutter, which may reach past the extent; empty outside the grid.
    #[must_use]
    pub(crate) fn texture_area(&self, coord: ScreenTileCoord) -> Rect<Zoomed> {
        let area = self.tile_area(coord);
        let gutter = self.gutter().cast_signed();
        if area.is_empty() || gutter == 0 {
            return area;
        }
        Rect::from_edges(
            area.left() - gutter,
            area.top() - gutter,
            area.right() + gutter,
            area.bottom() + gutter,
        )
    }
}

/// Pixels of a side `pixels` long at `factor` and `phase` whose centers fall on the canvas: 1 to
/// [`MAX_EXTENT`].
fn covered(pixels: u32, factor: f64, phase: f64) -> i32 {
    let covered = (f64::from(pixels) * factor + phase - 0.5).ceil();
    whole(covered.clamp(1.0, f64::from(MAX_EXTENT)))
}

/// Pixels of reduced level `level` per document pixel.
fn level_factor(level: u32) -> f64 {
    (-f64::from(level)).exp2()
}

/// The reduced level whose own zoom `zoom` is, if any.
#[must_use]
#[expect(
    clippy::float_cmp,
    reason = "a reduced level's zoom is a power of two, which a zoom holds exactly"
)]
pub fn level_at(zoom: Zoom) -> Option<u32> {
    (0..u32::BITS).find(|&level| level_factor(level) == zoom.0)
}

/// The base's level: the first whose longer side is at most [`BASE_EXTENT`].
fn base_level(canvas: CanvasSize) -> u32 {
    let fits = |&level: &u32| {
        let (width, height) = level_size(canvas, level);
        width.max(height) <= BASE_EXTENT
    };
    (0..u32::BITS).find(fits).unwrap_or(u32::BITS)
}

/// The level a view moving at `zoom` shows: `held` while its stretch stays in range, else the
/// nearest (a stretch of 0.75 to 1.5); never past the base's; level 0 from 100% up.
#[must_use]
pub fn moving_level(canvas: CanvasSize, zoom: Zoom, held: Option<u32>) -> u32 {
    let base = base_level(canvas);
    let kept = held.filter(|&level| MOVING_STRETCH.contains(&(zoom.0 / level_factor(level))));
    let level = kept.unwrap_or_else(|| {
        let nearest = (1.5_f64.log2() - zoom.0.log2()).floor();
        if nearest > 0.0 {
            u32::try_from(whole(nearest)).unwrap_or(base)
        } else {
            0
        }
    });
    level.min(base)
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

    /// The exact grid of the view: its zoom and phase.
    #[must_use]
    pub fn grid(&self) -> ScreenGrid {
        ScreenGrid::exact(self.canvas, self.zoom, self.phase())
    }

    /// The canvas's pixels at this zoom as if its origin were whole: what scroll spans and pan
    /// limits measure.
    fn extent(&self) -> Rect<Zoomed> {
        ScreenGrid::exact(self.canvas, self.zoom, Phase::default()).extent()
    }

    /// Rounded canvas top-left position in viewport device pixels.
    #[must_use]
    pub fn origin(&self) -> Point<Viewport> {
        Point::new(whole(nearest(self.x)), whole(nearest(self.y)))
    }

    /// The canvas origin less its nearest whole pixel, in (-0.5, 0.5].
    #[must_use]
    fn phase(&self) -> Phase {
        Phase {
            x: self.x - nearest(self.x),
            y: self.y - nearest(self.y),
        }
    }

    /// Where a frame lies: from the view's origin, or with `still` (drawn 1:1) from the nearest
    /// origin that keeps its pixels whole, so a fractional pan moves it by whole pixels.
    #[must_use]
    pub fn placement(&self, still: Option<&ScreenGrid>) -> Placement {
        let phase = still.map_or_else(|| self.phase(), ScreenGrid::phase);
        let left = nearest(self.x - phase.x);
        let top = nearest(self.y - phase.y);
        let width = covered(self.canvas.width(), self.zoom.0, phase.x);
        let height = covered(self.canvas.height(), self.zoom.0, phase.y);
        let (left_edge, top_edge) = (whole(left), whole(top));
        let canvas = Rect::from_edges(
            left_edge,
            top_edge,
            left_edge.saturating_add(width),
            top_edge.saturating_add(height),
        );
        Placement {
            x: left + phase.x,
            y: top + phase.y,
            zoom: self.zoom.0,
            phase,
            canvas,
            viewport: self.viewport,
        }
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
        let extent = self.extent();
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
        let extent = self.extent();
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
        let extent = self.extent();
        Self {
            x: clear.left + (clear.width - f64::from(extent.width())) / 2.0,
            y: clear.top + (clear.height - f64::from(extent.height())) / 2.0,
            ..self
        }
    }

    fn kept_in_view(self) -> Self {
        let extent = self.extent();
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
}

/// Where a frame's layers lie: the canvas origin, and the canvas pixels that clip every layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Canvas origin in viewport device pixels, fractional.
    x: f64,
    y: f64,
    /// The view's device pixels per document pixel.
    zoom: f64,
    /// The phase the origin keeps: the 1:1 grid's, or the view's otherwise.
    phase: Phase,
    canvas: Rect<Viewport>,
    viewport: ViewportSize,
}

/// A tile's place in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// The pixels the tile alone covers, within the canvas, all with their centers in `dest`.
    pub clip: Rect<Viewport>,
    /// The whole texture, gutter included; whole pixels when drawn 1:1.
    pub dest: Area,
}

impl Placement {
    /// The pixels whose centers fall on the canvas; every layer is clipped to them.
    #[must_use]
    pub const fn canvas(&self) -> Rect<Viewport> {
        self.canvas
    }

    /// Device pixels a pixel of `grid` spans on the screen.
    fn stretch(&self, grid: &ScreenGrid) -> f64 {
        self.zoom / grid.factor()
    }

    /// Whether `grid`'s pixels lie on whole device pixels, 1:1.
    #[expect(
        clippy::float_cmp,
        reason = "a grid of the view's own zoom has exactly its factor"
    )]
    fn one_to_one(&self, grid: &ScreenGrid) -> bool {
        self.stretch(grid) == 1.0 && grid.phase() == self.phase
    }

    /// The left edge of `grid`'s column `u` and the top edge of its row `v`, in device pixels.
    fn edge(&self, grid: &ScreenGrid, u: i32, v: i32) -> (f64, f64) {
        let stretch = self.stretch(grid);
        let phase = grid.phase();
        (
            self.x + (f64::from(u) - phase.x) * stretch,
            self.y + (f64::from(v) - phase.y) * stretch,
        )
    }

    /// `grid`'s tiles on the canvas in the viewport, nearest `focus` first.
    #[must_use]
    pub fn visible(&self, grid: &ScreenGrid, focus: Spot) -> Vec<ScreenTileCoord> {
        let Some((columns, rows)) = self.spans(grid) else {
            return Vec::new();
        };
        let coords = rows.flat_map(|y| columns.clone().map(move |x| ScreenTileCoord { x, y }));
        self.nearest_first(grid, coords, focus)
    }

    /// The ring of tiles next to [`Self::visible`]'s, what a zoom out or pan shows next, nearest
    /// `focus` first.
    #[must_use]
    pub fn around(&self, grid: &ScreenGrid, focus: Spot) -> Vec<ScreenTileCoord> {
        let Some((columns, rows)) = self.spans(grid) else {
            return Vec::new();
        };
        let (across, down) = grid.tiles();
        let wider = |span: &Range<u32>, count: u32| {
            span.start.saturating_sub(1)..span.end.saturating_add(1).min(count)
        };
        let (outer_columns, outer_rows) = (wider(&columns, across), wider(&rows, down));
        let coords = outer_rows
            .flat_map(|y| outer_columns.clone().map(move |x| ScreenTileCoord { x, y }))
            .filter(|coord| !(columns.contains(&coord.x) && rows.contains(&coord.y)));
        self.nearest_first(grid, coords, focus)
    }

    /// Columns and rows of `grid`'s tiles over the canvas in the viewport; `None` if none is.
    fn spans(&self, grid: &ScreenGrid) -> Option<(Range<u32>, Range<u32>)> {
        let viewport =
            Rect::from_size(Point::new(0, 0), self.viewport.width, self.viewport.height)?;
        let shown = self.canvas.intersection(&viewport);
        if shown.is_empty() {
            return None;
        }
        let stretch = self.stretch(grid);
        let phase = grid.phase();
        let extent = grid.extent();
        let (tile_width, tile_height) = grid.tile_size();
        // tiles over the device pixels `first..past` along an axis
        let tiles = |first: i32, past: i32, origin: f64, phase: f64, length: i32, tile: u32| {
            let tile = f64::from(tile.max(1));
            let pixel = |at: i32| (f64::from(at) - origin) / stretch + phase;
            let start = pixel(first).floor().max(0.0);
            let end = pixel(past).ceil().min(f64::from(length));
            let from = u32::try_from(whole((start / tile).floor())).unwrap_or(0);
            let to = u32::try_from(whole((end / tile).ceil())).unwrap_or(0);
            from..to.max(from)
        };
        let columns = tiles(
            shown.left(),
            shown.right(),
            self.x,
            phase.x,
            extent.right(),
            tile_width,
        );
        let rows = tiles(
            shown.top(),
            shown.bottom(),
            self.y,
            phase.y,
            extent.bottom(),
            tile_height,
        );
        Some((columns, rows))
    }

    /// `coords` on `grid`, by distance from `focus`.
    fn nearest_first(
        &self,
        grid: &ScreenGrid,
        coords: impl Iterator<Item = ScreenTileCoord>,
        focus: Spot,
    ) -> Vec<ScreenTileCoord> {
        let mut near: Vec<(f64, ScreenTileCoord)> = coords
            .filter_map(|coord| {
                let area = grid.tile_area(coord);
                if area.is_empty() {
                    return None;
                }
                let (left, top) = self.edge(grid, area.left(), area.top());
                let (right, bottom) = self.edge(grid, area.right(), area.bottom());
                let across = f64::midpoint(left, right) - focus.x;
                let down = f64::midpoint(top, bottom) - focus.y;
                Some((across * across + down * down, coord))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.into_iter().map(|(_, coord)| coord).collect()
    }

    /// Where tile `coord` of `grid` lies; `None` when off the canvas.
    #[must_use]
    pub fn tile(&self, grid: &ScreenGrid, coord: ScreenTileCoord) -> Option<Placed> {
        let area = grid.tile_area(coord);
        let texture = grid.texture_area(coord);
        if area.is_empty() {
            return None;
        }
        let placed = if self.one_to_one(grid) {
            let left = whole(nearest(self.x - self.phase.x));
            let top = whole(nearest(self.y - self.phase.y));
            let shift = |rect: Rect<Zoomed>| {
                Rect::<Viewport>::from_edges(
                    left.saturating_add(rect.left()),
                    top.saturating_add(rect.top()),
                    left.saturating_add(rect.right()),
                    top.saturating_add(rect.bottom()),
                )
            };
            let whole_texture = shift(texture);
            Placed {
                clip: shift(area).intersection(&self.canvas),
                dest: Area {
                    x: f64::from(whole_texture.left()),
                    y: f64::from(whole_texture.top()),
                    width: f64::from(whole_texture.width()),
                    height: f64::from(whole_texture.height()),
                },
            }
        } else {
            let (left, top) = self.edge(grid, area.left(), area.top());
            let (right, bottom) = self.edge(grid, area.right(), area.bottom());
            // neighbors round inner edges alike; outer edges are the canvas's, for every layer
            let extent = grid.extent();
            let canvas = self.canvas;
            let edge = |own: bool, canvas_edge: i32, at: f64| {
                if own { canvas_edge } else { whole(nearest(at)) }
            };
            let clip = Rect::from_edges(
                edge(area.left() == 0, canvas.left(), left),
                edge(area.top() == 0, canvas.top(), top),
                edge(area.right() == extent.right(), canvas.right(), right),
                edge(area.bottom() == extent.bottom(), canvas.bottom(), bottom),
            )
            .intersection(&canvas);
            let (x, y) = self.edge(grid, texture.left(), texture.top());
            let stretch = self.stretch(grid);
            let dest = Area {
                x,
                y,
                width: f64::from(texture.width()) * stretch,
                height: f64::from(texture.height()) * stretch,
            }
            .covering(&clip);
            // an exact grid has no gutter, so stretched it can stop short of the canvas's edge,
            // where the layers under it show
            Placed {
                clip: clip.intersection(&dest.centers()),
                dest,
            }
        };
        (!placed.clip.is_empty()).then_some(placed)
    }

    /// Stretched draw rectangle in viewport device pixels for the blurred glass texture,
    /// including its [`GLASS_MARGIN`] bleed.
    #[must_use]
    pub fn glass_area(&self, glass: &ScreenGrid) -> Area {
        let canvas = self.canvas;
        let (width, height) = (f64::from(canvas.width()), f64::from(canvas.height()));
        let inner = glass.extent();
        let margin = f64::from(GLASS_MARGIN);
        let across = width / f64::from(inner.width()) * margin;
        let down = height / f64::from(inner.height()) * margin;
        Area {
            x: f64::from(canvas.left()) - across,
            y: f64::from(canvas.top()) - down,
            width: width + 2.0 * across,
            height: height + 2.0 * down,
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

    use super::{
        Area, GUTTER, Margins, Phase, Placed, ScreenGrid, ScreenTileCoord, Spot, View,
        ViewportSize, Zoom, moving_level,
    };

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

    /// The canvas at 100% with its origin at `x`, `y`.
    fn actual_size_at(canvas: CanvasSize, viewport: ViewportSize, x: f64, y: f64) -> View {
        let view = View::fit(canvas, viewport).zoomed(Zoom::ACTUAL, Spot { x: 0.0, y: 0.0 });
        view.panned(x - view.x, y - view.y)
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
            ScreenGrid::exact(canvas(length, 1), zoom(factor), Phase::default())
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
        let grid = ScreenGrid::exact(canvas(300, 600), Zoom::ACTUAL, Phase::default());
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
    fn only_tiles_in_the_viewport_are_visible_nearest_the_focus_first() {
        // The viewport shows the device pixels 200 to 500 of the grid, both
        // ways; its center is at 350.
        let view = actual_size_at(canvas(1000, 1000), viewport(300, 300), -200.0, -200.0);
        let placement = view.placement(None);
        let center = Spot { x: 150.0, y: 150.0 };
        assert_eq!(
            placement.visible(&view.grid(), center),
            [tile(1, 1), tile(0, 1), tile(1, 0), tile(0, 0)]
        );
        // the focus at the viewport's top-left corner, over the grid's tile (0, 0)
        let corner = Spot { x: 0.0, y: 0.0 };
        assert_eq!(placement.visible(&view.grid(), corner)[0], tile(0, 0));
    }

    #[test]
    fn a_canvas_inside_the_viewport_shows_all_its_tiles() {
        let view = View::fit(canvas(300, 200), viewport(1000, 1000))
            .zoomed(Zoom::ACTUAL, Spot { x: 0.0, y: 0.0 });
        let mut visible = view.placement(None).visible(&view.grid(), view.center());
        visible.sort_unstable();
        assert_eq!(visible, [tile(0, 0), tile(1, 0)]);
    }

    #[test]
    fn a_viewport_without_size_shows_no_tile() {
        let view = View::fit(canvas(300, 200), viewport(0, 0));
        assert_eq!(
            view.placement(None).visible(&view.grid(), view.center()),
            []
        );
    }

    #[test]
    fn a_tile_is_drawn_at_the_origin_plus_its_place_in_the_grid() {
        let view = actual_size_at(canvas(1000, 1000), viewport(300, 300), -200.0, 40.0);
        let placement = view.placement(None);
        let at = |coord| {
            let placed = placement.tile(&view.grid(), coord).unwrap();
            (placed.dest.x, placed.dest.y)
        };
        assert_eq!(at(tile(0, 0)), (-200.0, 40.0));
        assert_eq!(at(tile(2, 1)), (312.0, 296.0));
    }

    #[test]
    fn a_tile_of_the_earlier_grid_is_stretched_by_the_change_in_zoom() {
        let earlier = ScreenGrid::exact(canvas(300, 300), Zoom::ACTUAL, Phase::default());
        let view = actual_size_at(canvas(300, 300), viewport(900, 900), 10.0, 20.0)
            .zoomed(zoom(2.0), Spot { x: 10.0, y: 20.0 });
        assert_eq!(view.origin(), Point::new(10, 20));
        let placed = view.placement(None).tile(&earlier, tile(1, 0)).unwrap();
        assert_eq!(
            placed.dest,
            Area {
                x: 522.0,
                y: 20.0,
                width: 88.0,
                height: 512.0
            }
        );
        assert_eq!(placed.clip, Rect::from_edges(522, 20, 610, 532));
    }

    #[test]
    fn stretched_neighbors_share_their_edges_and_reach_the_canvas_edge() {
        // a reduced level shown at a zoom it does not have, from a fractional origin
        let size = canvas(1000, 700);
        let level = ScreenGrid::level(size, 1);
        let view = View::fit(size, viewport(640, 480))
            .zoomed(zoom(0.61), view_spot())
            .panned(0.37, -0.81);
        let placement = view.placement(None);
        let clips: Vec<_> = level
            .every()
            .into_iter()
            .filter_map(|coord| Some((coord, placement.tile(&level, coord)?.clip)))
            .collect();
        for (coord, clip) in &clips {
            let right = clips
                .iter()
                .find(|(other, _)| *other == tile(coord.x + 1, coord.y));
            match right {
                Some((_, next)) => assert_eq!(clip.right(), next.left(), "{coord:?}"),
                None => assert_eq!(clip.right(), placement.canvas().right(), "{coord:?}"),
            }
            let below = clips
                .iter()
                .find(|(other, _)| *other == tile(coord.x, coord.y + 1));
            match below {
                Some((_, next)) => assert_eq!(clip.bottom(), next.top(), "{coord:?}"),
                None => assert_eq!(clip.bottom(), placement.canvas().bottom(), "{coord:?}"),
            }
        }
        let placed = placement.tile(&level, tile(0, 0)).unwrap();
        // the texture reaches past its clip by the gutter, stretched
        let gutter = f64::from(GUTTER) * 0.61 * 2.0;
        assert!((f64::from(placed.clip.left()) - placed.dest.x - gutter).abs() < 0.51);
    }

    #[test]
    fn a_still_grid_stays_on_whole_pixels_when_the_view_pans_by_fractions() {
        let size = canvas(1000, 700);
        let still = View::fit(size, viewport(640, 480)).zoomed(zoom(0.61), view_spot());
        let grid = still.grid();
        let panned = still.panned(0.3, -0.45);
        let placement = panned.placement(Some(&grid));
        let placed = placement.tile(&grid, tile(1, 1)).unwrap();
        let whole = |value: f64| (value - value.round()).abs() < 1e-9;
        assert!(whole(placed.dest.x) && whole(placed.dest.y), "{placed:?}");
        assert!((f64::from(placed.clip.left()) - placed.dest.x).abs() < 1e-9);
        // the canvas is the grid's own pixels, wherever the pan left the view
        let extent = grid.extent();
        assert_eq!(placement.canvas().width(), extent.width());
        assert_eq!(placement.canvas().height(), extent.height());
    }

    fn view_spot() -> Spot {
        Spot { x: 233.3, y: 101.7 }
    }

    #[test]
    fn at_a_reduced_levels_own_zoom_an_exact_grid_has_no_phase() {
        let size = canvas(1000, 700);
        let phase = Phase { x: 0.3, y: -0.2 };
        assert_eq!(
            ScreenGrid::exact(size, zoom(0.5), phase).phase(),
            Phase::default()
        );
        assert_eq!(ScreenGrid::exact(size, zoom(0.6), phase).phase(), phase);
    }

    #[test]
    fn the_base_is_the_largest_reduced_level_within_its_extent() {
        let base = |width, height| ScreenGrid::base(canvas(width, height));
        assert_eq!(base(10_000, 8_000).level_shown(), Some(3));
        assert_eq!(base(2048, 100).level_shown(), Some(0));
        assert_eq!(base(2049, 100).level_shown(), Some(1));
        assert_eq!(
            base(10_000, 8_000).extent(),
            Rect::from_edges(0, 0, 1250, 1000)
        );
    }

    #[test]
    fn a_reduced_level_covers_the_whole_canvas_enlarged_back() {
        // an odd length: 8001 rows at level 3 are 1001, which enlarged cover 8008
        let level = ScreenGrid::level(canvas(10_001, 8_001), 3);
        assert_eq!(level.extent(), Rect::from_edges(0, 0, 1251, 1001));
        assert_eq!(
            level.texture_area(tile(0, 0)),
            Rect::from_edges(-2, -2, 258, 258)
        );
    }

    #[test]
    fn a_moving_view_keeps_its_level_until_the_stretch_leaves_the_range() {
        let size = canvas(10_000, 8_000);
        let level = |zoom_factor, held| moving_level(size, zoom(zoom_factor), held);
        // from nothing: the nearest, a stretch between 0.75 and 1.5
        assert_eq!(level(0.5, None), 1);
        assert_eq!(level(0.38, None), 1);
        assert_eq!(level(0.37, None), 2);
        // held while within 0.72 to 1.6
        assert_eq!(level(0.36, Some(1)), 1);
        assert_eq!(level(0.79, Some(1)), 1);
        assert_eq!(level(0.81, Some(1)), 0);
        assert_eq!(level(0.35, Some(1)), 2);
        // never past the base's level, 3 here, and the document's own pixels from 100% up
        assert_eq!(level(0.01, None), 3);
        assert_eq!(level(4.0, Some(0)), 0);
        assert_eq!(level(4.0, None), 0);
    }

    #[test]
    fn the_glass_covers_the_canvas_and_its_blur_margin() {
        let size = canvas(640, 320);
        let glass = ScreenGrid::glass(size);
        let view = actual_size_at(size, viewport(1000, 1000), 100.0, 50.0);
        // 640x320 maps to 128x64 (5x); 6px glass margin = 30 device px per side.
        assert_eq!(
            view.placement(None).glass_area(&glass),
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
        let grid = ScreenGrid::exact(long, Zoom::MAX, Phase::default());
        assert!((grid.factor() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn the_base_is_one_tile_without_a_gutter() {
        let base = ScreenGrid::base(canvas(10_000, 8_000));
        assert_eq!(base.every(), [tile(0, 0)]);
        assert_eq!(base.gutter(), 0);
        assert_eq!(base.texture_area(tile(0, 0)), base.extent());
    }

    /// How many visible tile clips of `grid` cover each viewport pixel.
    fn coverage(placement: &super::Placement, grid: &ScreenGrid, size: ViewportSize) -> Vec<u32> {
        let (width, height) = (size.width.cast_signed(), size.height.cast_signed());
        let mut counts = vec![0; usize::try_from(size.width * size.height).unwrap()];
        let focus = Spot { x: 0.0, y: 0.0 };
        for coord in placement.visible(grid, focus) {
            let clip = placement.tile(grid, coord).unwrap().clip;
            for y in clip.top().max(0)..clip.bottom().min(height) {
                for x in clip.left().max(0)..clip.right().min(width) {
                    counts[usize::try_from(y * width + x).unwrap()] += 1;
                }
            }
        }
        counts
    }

    #[test]
    fn every_layer_covers_the_canvas_in_view_once_whatever_its_position() {
        let size = canvas(1000, 700);
        let port = viewport(300, 200);
        let mut starts: Vec<View> = [0.3, 0.77, 1.0, 2.6]
            .iter()
            .map(|&factor| View::fit(size, port).zoomed(zoom(factor), Spot { x: 150.0, y: 100.0 }))
            .collect();
        // exact grids made at origins on half pixels, below zero and above
        for factor in [0.77, 2.6] {
            let zoomed = View::fit(size, port).zoomed(zoom(factor), Spot { x: 0.0, y: 0.0 });
            for (x, y) in [(-10.5, -7.5), (10.5, 7.5)] {
                starts.push(zoomed.panned(x - zoomed.x, y - zoomed.y));
            }
        }
        for start in starts {
            let factor = start.zoom().factor();
            let exact = start.grid();
            // quarters to half a pixel either way, ties, and 21 pixels across zero
            for step in (-6..=6).chain([-84, 84]) {
                let shift = f64::from(step) * 0.25 + 0.03 * f64::from(step % 3);
                let view = start.panned(shift, -shift);
                let layers = [
                    ScreenGrid::base(size),
                    ScreenGrid::level(size, 0),
                    ScreenGrid::level(size, 1),
                ];
                for still in [None, Some(&exact)] {
                    let placement = view.placement(still);
                    let canvas = placement.canvas();
                    let mut grids = layers.to_vec();
                    grids.extend(still.copied());
                    for grid in &grids {
                        let counts = coverage(&placement, grid, port);
                        for (index, &count) in counts.iter().enumerate() {
                            let index = i32::try_from(index).unwrap();
                            let (x, y) = (index % 300, index / 300);
                            let wanted = u32::from(canvas.contains(Point::new(x, y)));
                            assert_eq!(count, wanted, "{factor} {shift} {grid:?} at {x}, {y}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_tile_covers_every_pixel_center_of_its_clip_however_far_it_is_stretched() {
        let size = canvas(1000, 700);
        let port = viewport(300, 200);
        // exact grids made with the canvas's corner at `at`: phases of -0.49, 0.49 and -0.2
        let exact = |factor: f64, at: f64| {
            let view = View::fit(size, port).zoomed(zoom(factor), Spot { x: 0.0, y: 0.0 });
            view.panned(at - view.x, at - view.y).grid()
        };
        let mut grids = vec![
            ScreenGrid::base(size),
            ScreenGrid::level(size, 0),
            ScreenGrid::level(size, 1),
        ];
        for factor in [0.3, 0.67] {
            grids.extend([100.51, 100.49, -7.2].map(|at| exact(factor, at)));
        }
        let inside = |at: i32, from: f64, length: f64| {
            (from..from + length).contains(&(f64::from(at) + 0.5))
        };
        for factor in [0.17, 0.4, 0.9, 1.7, 6.0, 64.0] {
            for shift in [0.0, 0.31, -0.49] {
                let view = View::fit(size, port)
                    .zoomed(zoom(factor), view_spot())
                    .panned(shift, shift);
                let placement = view.placement(None);
                for grid in &grids {
                    for coord in placement.visible(grid, view_spot()) {
                        let Some(Placed { clip, dest }) = placement.tile(grid, coord) else {
                            continue;
                        };
                        let across =
                            (clip.left()..clip.right()).all(|x| inside(x, dest.x, dest.width));
                        let down =
                            (clip.top()..clip.bottom()).all(|y| inside(y, dest.y, dest.height));
                        assert!(
                            across && down,
                            "{factor} {shift} {grid:?} {coord:?}: {clip:?} {dest:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_canvas_under_a_device_pixel_still_shows_its_pixel() {
        let view = View::fit(canvas(10, 10), viewport(300, 200))
            .zoomed(zoom(0.01), Spot { x: 150.0, y: 100.0 });
        let placement = view.placement(None);
        let base = ScreenGrid::base(canvas(10, 10));
        let placed = placement.tile(&base, tile(0, 0)).unwrap();
        assert_eq!((placed.clip.width(), placed.clip.height()), (1, 1));
        let dest = placed.dest;
        assert!(
            dest.x <= f64::from(placed.clip.left())
                && dest.x + dest.width >= f64::from(placed.clip.right())
        );
        assert!(
            dest.y <= f64::from(placed.clip.top())
                && dest.y + dest.height >= f64::from(placed.clip.bottom())
        );
    }

    #[test]
    fn the_ring_lies_next_to_the_tiles_in_view_and_apart_from_them() {
        let view = actual_size_at(canvas(4000, 3000), viewport(600, 400), -1000.0, -800.0);
        let level = ScreenGrid::level(canvas(4000, 3000), 0);
        let placement = view.placement(None);
        let focus = Spot { x: 0.0, y: 0.0 };
        let visible = placement.visible(&level, focus);
        let around = placement.around(&level, focus);
        let span = |pick: fn(&ScreenTileCoord) -> u32| {
            let values = visible.iter().map(pick);
            (values.clone().min().unwrap(), values.max().unwrap())
        };
        let ((left, right), (top, bottom)) = (span(|c| c.x), span(|c| c.y));
        let tiles_in_view = (right - left + 1) * (bottom - top + 1);
        assert_eq!(u32::try_from(visible.len()).unwrap(), tiles_in_view);
        assert_eq!(
            u32::try_from(around.len()).unwrap(),
            (right - left + 3) * (bottom - top + 3) - tiles_in_view
        );
        assert!(around.iter().all(|coord| !visible.contains(coord)));
        assert!(around.iter().all(|coord| {
            (left - 1..=right + 1).contains(&coord.x) && (top - 1..=bottom + 1).contains(&coord.y)
        }));
    }
}
