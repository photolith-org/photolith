// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Viewport navigation, gestures and frames. From 100% up a view shows the document's own
//! pixels; below, reduced levels stretched while a zoom moves, its exact grid once still.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use photolith_pixels::{Point, Rect};
use photolith_render::{
    AheadTile, Checker, CheckerPattern, Filter, Frame, GUTTER, GlassTile, GridId, Layer, LayerTile,
    Margins, Placement, RenderError, SCREEN_TILE, ScreenGrid, ScreenTile, ScreenTileCoord, Span,
    Spot, TileKey, View, Viewport, ViewportSize, Zoom, level_at, moving_level, produce,
};

use super::documents::percent;
use super::{Application, Hold, Input, Levels, Motion, Open, Screen, StandIns, bad};
use crate::actor::Mailbox;
use crate::command::{Corner, Covered, DocumentId, Position, StepSize, Toward, ZoomChange};
use crate::input::{InputEvent, Phase, Pinch, Scroll, ScrollUnit, Wheel};
use crate::open::render_error;
use crate::pool::{Pool, Urgency};
use crate::topics::{Rejection, ScrollSpan, ViewEntry, ViewState};

/// Pause after which a pinch, touchpad or high-resolution wheel zoom counts as still. Chosen:
/// longer than a gesture's update gaps, short enough to feel immediate.
const SETTLE: Duration = Duration::from_millis(120);

/// Zoom steps closer than this are one motion (a wheel spin, a held key), settled this long after
/// the last; a lone step is still at once. Chosen above `SETTLE`.
const BURST: Duration = Duration::from_millis(160);

/// How long stand-ins stay under a whole, still view, while a presenter makes its textures.
/// Chosen: many times what one needs.
const RELEASE: Duration = Duration::from_secs(1);

/// Stand-in layers at most, besides the base and the wanted grid. Chosen: a third adds nothing.
const STAND_INS: usize = 2;

/// Level tiles kept at most: two 4K levels with their rings. Chosen; a sixteenth of the memory
/// limit may cap it lower.
const LEVEL_TILES: usize = 512;

/// Bytes of one level tile with its gutter.
const LEVEL_TILE_BYTES: u64 = {
    let side = SCREEN_TILE as u64 + 2 * GUTTER as u64;
    side * side * 4
};

/// Stretch from which the level shown gets a ring of tiles around the view; below it a zoom out
/// soon leaves the level. Chosen.
const RING_FROM: f64 = 0.85;

/// How a zoom change came, which decides whether the view moves or is still.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pace {
    /// A pinch, touchpad or fractional wheel about the spot: moving until it ends or pauses.
    Gesture(Spot),
    /// A whole notch, zoom key, menu zoom, or resize while fitted: still at once, unless more come
    /// within `BURST`.
    Step(Spot),
    /// Fit, 100% or a typed zoom: still at once.
    Jump,
    /// The gesture ended: still at once.
    End,
}

impl Open {
    /// When the view next settles or releases its stand-ins.
    pub(super) fn due(&self) -> Option<Duration> {
        let moving = match self.motion {
            Motion::Moving { until, .. } => Some(until),
            Motion::Still => None,
        };
        let release = match self.stand_ins {
            StandIns::Releasing(at) => Some(at),
            StandIns::Listed | StandIns::Released => None,
        };
        moving.into_iter().chain(release).min()
    }

    /// Where tiles are made first: the gesture's anchor while moving, the view's center when still.
    fn focus(&self) -> Spot {
        match self.motion {
            Motion::Moving { focus, .. } => focus,
            Motion::Still => self.view.center(),
        }
    }

    /// Moves or settles the view for a zoom change of `pace` at `now`.
    fn paced(&mut self, pace: Pace, now: Duration) {
        let canvas = self.document.canvas();
        let zoom = self.view.zoom();
        let (held, until) = match self.motion {
            Motion::Moving { level, until, .. } => (Some(level), until),
            Motion::Still => (None, Duration::ZERO),
        };
        let moving = |at: Duration, focus: Spot| Motion::Moving {
            until: until.max(at),
            level: moving_level(canvas, zoom, held),
            focus,
        };
        self.motion = match pace {
            Pace::Gesture(focus) => moving(now + SETTLE, focus),
            Pace::Step(focus) => {
                let burst = held.is_some()
                    || self
                        .stepped
                        .is_some_and(|at| now.saturating_sub(at) < BURST);
                self.stepped = Some(now);
                if burst {
                    moving(now + BURST, focus)
                } else {
                    Motion::Still
                }
            }
            Pace::Jump | Pace::End => {
                self.stepped = None;
                Motion::Still
            }
        };
        if matches!(self.motion, Motion::Moving { .. }) {
            self.stand_ins = StandIns::Listed;
        }
    }

    /// The reduced level the view wants: the moving one; still, level 0 from 100% up (nearest
    /// sampling gives the exact grid's pixels), below it a level at its own zoom.
    fn level_wanted(&self) -> Option<u32> {
        match self.motion {
            Motion::Moving { level, .. } => Some(level),
            Motion::Still if self.view.zoom() >= Zoom::ACTUAL => Some(0),
            Motion::Still => level_at(self.view.zoom()),
        }
    }

    /// The grid the view wants, or the base.
    fn wanted(&self) -> &Screen {
        self.target().unwrap_or(&self.base)
    }

    /// Where the frame lies: snapped to the wanted grid's pixels when it is drawn 1:1.
    fn placement(&self) -> Placement {
        let wanted = self.wanted().shape;
        let still = matches!(self.motion, Motion::Still);
        self.view
            .placement((still && one_to_one(self.view.zoom(), &wanted)).then_some(&wanted))
    }

    /// The level a zoom from a still exact grid shows first, made ahead if finer than the base.
    fn level_ahead(&self) -> Option<u32> {
        let wants_exact = matches!(self.motion, Motion::Still) && self.level_wanted().is_none();
        let level = moving_level(self.document.canvas(), self.view.zoom(), None);
        (wants_exact && Some(level) != self.base.shape.level_shown()).then_some(level)
    }

    /// The grid the view wants, if not the base.
    fn target(&self) -> Option<&Screen> {
        let base = self.base.shape.level_shown();
        match self.level_wanted() {
            Some(level) if Some(level) == base => None,
            Some(level) => self.levels.grids.get(&level),
            None => self.exact.as_ref(),
        }
    }

    /// Makes the wanted grid if new; returns the screens let go.
    fn make_target(&mut self, ids: &mut u64) -> Vec<Screen> {
        let mut dropped = Vec::new();
        let canvas = self.document.canvas();
        let base = self.base.shape.level_shown();
        match self.level_wanted() {
            Some(level) if Some(level) == base => {}
            Some(level) => {
                self.levels.grids.entry(level).or_insert_with(|| {
                    Screen::new(next_grid(ids), ScreenGrid::level(canvas, level))
                });
            }
            None => {
                // pans keep the grid and its phase; only a zoom replaces it
                let zoom = self.view.zoom();
                let current = self
                    .exact
                    .as_ref()
                    .is_some_and(|exact| one_to_one(zoom, &exact.shape));
                if !current {
                    let made = Screen::new(next_grid(ids), self.view.grid());
                    if let Some(old) = self.exact.replace(made) {
                        if old.made.is_empty() {
                            dropped.push(old);
                        } else {
                            dropped.extend(self.earlier.replace(old));
                        }
                    }
                    self.stand_ins = StandIns::Listed;
                }
            }
        }
        dropped
    }

    /// Out of view: stops motion and pending tiles, keeps only the still view's grid, so coming
    /// back is instant; returns what it drops.
    pub(super) fn leave(&mut self) -> (Levels, Option<Screen>) {
        self.motion = Motion::Still;
        self.pinch = None;
        self.stand_ins = StandIns::Listed;
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.targeted = None;
        let shown = self.level_wanted();
        let kept = shown.and_then(|level| self.levels.grids.remove(&level));
        let levels = std::mem::take(&mut self.levels);
        if let (Some(level), Some(mut grid)) = (shown, kept) {
            grid.asked.clear();
            self.levels.grids.insert(level, grid);
        }
        if let Some(exact) = &mut self.exact {
            exact.asked.clear();
        }
        (levels, self.earlier.take())
    }

    /// Whether `key`'s tile is still held by the base or a level.
    fn made(&self, key: &TileKey) -> bool {
        std::iter::once(&self.base)
            .chain(self.levels.grids.values())
            .any(|screen| screen.id == key.grid && screen.made.contains_key(&key.coord))
    }

    /// The screen of `grid`, of any kind.
    fn screen_mut(&mut self, grid: GridId) -> Option<&mut Screen> {
        std::iter::once(&mut self.base)
            .chain(std::iter::once(&mut self.glass))
            .chain(&mut self.exact)
            .chain(&mut self.earlier)
            .chain(self.levels.grids.values_mut())
            .find(|screen| screen.id == grid)
    }
}

/// A new grid id from `ids`.
fn next_grid(ids: &mut u64) -> GridId {
    let id = GridId(*ids);
    *ids += 1;
    id
}

impl Application {
    pub(super) fn zoom(
        &mut self,
        document: DocumentId,
        change: ZoomChange,
        anchor: Option<Position>,
    ) -> Result<(), Rejection> {
        let view = self.find(document)?.view;
        let zoom = match change {
            ZoomChange::StepIn => view.zoom().stepped_in(),
            ZoomChange::StepOut => view.zoom().stepped_out(),
            ZoomChange::Scale { factor } if factor > 0.0 => {
                Zoom::clamped(view.zoom().factor() * factor).ok_or(bad("factor"))?
            }
            ZoomChange::Scale { .. } => return Err(bad("factor")),
            ZoomChange::To { percent } if percent > 0.0 => {
                Zoom::clamped(percent / 100.0).ok_or(bad("percent"))?
            }
            ZoomChange::To { .. } => return Err(bad("percent")),
        };
        let anchor = anchor.map_or_else(|| view.center(), |Position { x, y }| Spot { x, y });
        if !(anchor.x.is_finite() && anchor.y.is_finite()) {
            return Err(bad("anchor"));
        }
        let pace = match change {
            ZoomChange::To { .. } => Pace::Jump,
            _ => Pace::Step(anchor),
        };
        let zoomed = view.zoomed(zoom, anchor);
        self.change_view(document, zoomed, Hold::Free, Some(pace))
    }

    pub(super) fn pan(
        &mut self,
        document: DocumentId,
        right: f64,
        down: f64,
    ) -> Result<(), Rejection> {
        if !(right.is_finite() && down.is_finite()) {
            return Err(bad("right, down"));
        }
        let view = self.find(document)?.view;
        self.move_view(document, view.panned(right, down), None)
    }

    pub(super) fn scroll(
        &mut self,
        document: DocumentId,
        across: f64,
        down: f64,
    ) -> Result<(), Rejection> {
        if !(across.is_finite() && down.is_finite()) {
            return Err(bad("across, down"));
        }
        let view = self.find(document)?.view;
        self.move_view(document, view.scrolled_to(across, down), None)
    }

    pub(super) fn step(
        &mut self,
        document: DocumentId,
        toward: Toward,
        size: StepSize,
    ) -> Result<(), Rejection> {
        let view = self.find(document)?.view;
        let [horizontal, vertical] = view.spans();
        let length = |span: Span| match size {
            StepSize::Screenful => screenful(span.page),
            StepSize::Small => small(view.zoom()),
        };
        // a step brings a side into view, so the canvas moves away from it
        let (right, down) = match toward {
            Toward::Up => (0.0, length(vertical)),
            Toward::Down => (0.0, -length(vertical)),
            Toward::Left => (length(horizontal), 0.0),
            Toward::Right => (-length(horizontal), 0.0),
        };
        self.move_view(document, view.stepped(right, down), None)
    }

    pub(super) fn corner(&mut self, document: DocumentId, corner: Corner) -> Result<(), Rejection> {
        let view = self.find(document)?.view;
        let shown = match corner {
            Corner::TopLeft => view.at_start(),
            Corner::BottomRight => view.at_end(),
        };
        self.move_view(document, shown, None)
    }

    pub(super) fn resize(
        &mut self,
        document: DocumentId,
        size: ViewportSize,
    ) -> Result<(), Rejection> {
        let open = self.find(document)?;
        let view = match open.hold {
            Hold::Fit => View::fit_clear_of(open.document.canvas(), size, self.covered),
            Hold::Free => open.view.resized(size),
        };
        let hold = open.hold;
        self.viewport = size;
        self.change_view(document, view, hold, Some(Pace::Step(view.center())))
    }

    pub(super) fn cover(
        &mut self,
        document: DocumentId,
        covered: Covered,
    ) -> Result<(), Rejection> {
        let margins = Margins {
            top: covered.top,
            bottom: covered.bottom,
            left: covered.left,
            right: covered.right,
        };
        let open = self.find(document)?;
        let (view, hold) = match open.hold {
            Hold::Fit => (
                View::fit_clear_of(open.document.canvas(), open.view.viewport(), margins),
                Hold::Fit,
            ),
            Hold::Free => (open.view.covered(margins), Hold::Free),
        };
        self.covered = margins;
        self.change_view(document, view, hold, Some(Pace::Step(view.center())))
    }

    pub(super) fn input(&mut self, document: DocumentId, events: &[InputEvent]) {
        let wheel = self.preferences.wheel();
        let Some(open) = self.find_mut(document) else {
            log::warn!("input for document {} that is not open", document.0);
            return;
        };
        let mut view = open.view;
        let mut pace = None;
        for event in events {
            if !event.finite() {
                log::warn!("input with a number that is not finite: {event:?}");
                continue;
            }
            let before = view.zoom();
            let (next, how) = match *event {
                InputEvent::Drag { phase, at } => {
                    let from = open.dragged.unwrap_or(at);
                    open.dragged = (phase != Phase::End).then_some(at);
                    (view.panned(at.x - from.x, at.y - from.y), None)
                }
                InputEvent::Scroll(scroll) => (
                    scrolled(view, wheel, &mut open.notches, &scroll),
                    Some(scroll_pace(&scroll)),
                ),
                InputEvent::ScrollEnd => (view, Some(Pace::End)),
                InputEvent::Pinch(Pinch::Begin) => {
                    open.pinch = Some(view.zoom().factor());
                    (view, None)
                }
                InputEvent::Pinch(Pinch::Update { scale, center }) => {
                    let start = *open.pinch.get_or_insert(view.zoom().factor() / scale);
                    // only a zoom past the largest overflows
                    let zoom = Zoom::clamped(start * scale).unwrap_or(Zoom::MAX);
                    let at = Spot {
                        x: center.x,
                        y: center.y,
                    };
                    (view.zoomed(zoom, at), Some(Pace::Gesture(at)))
                }
                InputEvent::Pinch(Pinch::End) => {
                    open.pinch = None;
                    (view, Some(Pace::End))
                }
            };
            // the last zoom change or end decides the pace
            if next.zoom() != before || how == Some(Pace::End) {
                pace = how.or(pace);
            }
            view = next;
        }
        if let Err(rejection) = self.move_view(document, view, pace) {
            log::error!("input lost its view: {rejection}");
        }
    }

    /// Keeps `Hold::Fit` if a no-op gesture (e.g. a plain click) did not move the view.
    fn move_view(
        &mut self,
        document: DocumentId,
        view: View,
        pace: Option<Pace>,
    ) -> Result<(), Rejection> {
        let open = self.find(document)?;
        let hold = if open.view == view {
            open.hold
        } else {
            Hold::Free
        };
        self.change_view(document, view, hold, pace)
    }

    /// Shows `view`; `pace` says how its zoom changed.
    pub(super) fn change_view(
        &mut self,
        document: DocumentId,
        view: View,
        hold: Hold,
        pace: Option<Pace>,
    ) -> Result<(), Rejection> {
        let now = self.now;
        let open = self
            .find_mut(document)
            .ok_or(Rejection::UnknownDocument { document })?;
        let (moved, zoomed) = (open.view != view, open.view.zoom() != view.zoom());
        let shown = percent(open.view.zoom()) != percent(view.zoom());
        open.view = view;
        open.hold = hold;
        // a jump or an end settles the view even at the same zoom
        if let Some(pace) = pace.filter(|&pace| zoomed || matches!(pace, Pace::Jump | Pace::End)) {
            open.paced(pace, now);
        }
        if moved {
            self.publish_views();
        }
        if shown {
            self.publish_status();
        }
        self.refresh(document);
        Ok(())
    }

    /// Settles paused views; after `RELEASE`, drops stand-ins and an unused exact grid.
    pub(super) fn settle_due(&mut self) {
        let now = self.now;
        let mut still = Vec::new();
        let mut released = Vec::new();
        for open in &mut self.documents {
            if let Motion::Moving { until, .. } = open.motion
                && until <= now
            {
                open.motion = Motion::Still;
                still.push(open.id);
            }
            if let StandIns::Releasing(at) = open.stand_ins
                && at <= now
            {
                open.stand_ins = StandIns::Released;
                open.dirty = true;
                released.extend(open.earlier.take());
                if open.level_wanted().is_some() {
                    released.extend(open.exact.take());
                }
            }
        }
        if !released.is_empty() {
            self.free(released);
        }
        for document in still {
            self.refresh(document);
        }
    }

    /// Asks for the wanted tiles and rebuilds the frame at the next flush.
    pub(super) fn refresh(&mut self, document: DocumentId) {
        if self.active != Some(document) {
            return;
        }
        let cap = self.level_cap();
        let Some(index) = self.documents.iter().position(|open| open.id == document) else {
            return;
        };
        let dropped = self.documents[index].make_target(&mut self.next_id);
        let open = &mut self.documents[index];
        open.dirty = true;
        let aimed = open.target().map(|screen| screen.id);
        if open.targeted != aimed {
            // the old grid's tasks are skipped, so ask again; stand-ins stay until whole
            open.generation.fetch_add(1, Ordering::Relaxed);
            open.targeted = aimed;
            open.stand_ins = StandIns::Listed;
            let asked = open.levels.grids.values_mut().chain(&mut open.exact);
            for screen in asked.chain(&mut open.earlier) {
                screen.asked.clear();
            }
        }
        if let Some(target) = open.target() {
            let (grid, shape) = (target.id, target.shape);
            let placement = open.placement();
            let visible = placement.visible(&shape, open.focus());
            let ring = ring(open, &placement, visible.len(), cap);
            let producer = Producer {
                pool: &self.pool,
                mailbox: &self.mailbox,
            };
            producer.ask(open, grid, &visible, Urgency::Interactive);
            producer.ask(open, grid, &ring, Urgency::Background);
        }
        if !dropped.is_empty() {
            self.free(dropped);
        }
    }

    /// Level tiles kept at most: `LEVEL_TILES`, or fewer within a sixteenth of the memory limit.
    fn level_cap(&self) -> usize {
        let share = self.budget.limit() / 16 / LEVEL_TILE_BYTES;
        usize::try_from(share).map_or(LEVEL_TILES, |share| share.min(LEVEL_TILES))
    }

    pub(super) fn tile_made(
        &mut self,
        document: DocumentId,
        grid: GridId,
        coord: ScreenTileCoord,
        tile: Result<ScreenTile, RenderError>,
    ) {
        let Some(open) = self.find_mut(document) else {
            return;
        };
        let mut levels = open.levels.grids.iter();
        let level = levels.find_map(|(&level, screen)| (screen.id == grid).then_some(level));
        let Some(screen) = open.screen_mut(grid) else {
            return;
        };
        screen.asked.remove(&coord);
        match tile {
            Ok(tile) => {
                screen.made.insert(coord, tile);
                open.dirty = true;
                if let Some(level) = level {
                    // newest, so not evicted before it is shown
                    let next = open.levels.frames + 1;
                    open.levels.shown.insert((level, coord), next);
                }
            }
            Err(error) => {
                log::error!("a screen tile could not be made: {error}");
                if let Some(error) = render_error(error) {
                    self.notify(&error);
                }
            }
        }
    }

    /// Publishes a changed active frame, trims levels to their cap, asks ahead once whole.
    pub(super) fn publish_frames(&mut self) {
        let checker = self.tokens.checker();
        let now = self.now;
        let cap = self.level_cap();
        let mut evicted = Vec::new();
        let producer = Producer {
            pool: &self.pool,
            mailbox: &self.mailbox,
        };
        for open in &mut self.documents {
            if !open.dirty {
                continue;
            }
            open.dirty = false;
            if Some(open.id) != self.active {
                continue;
            }
            let mut frame = frame(open, checker, cap);
            if frame.complete && open.stand_ins == StandIns::Listed {
                open.stand_ins = StandIns::Releasing(now + RELEASE);
            }
            let trimmed = evict(&mut open.levels, cap);
            if !trimmed.is_empty() {
                frame.keep.retain(|key| open.made(key));
                evicted.extend(trimmed);
            }
            if frame.complete {
                ask_ahead(open, &mut self.next_id, cap, producer);
            }
            self.board.publish_frame(open.id, Some(frame));
        }
        if !evicted.is_empty() {
            self.free(evicted);
        }
    }

    pub(super) fn publish_view(&self) {
        self.publish_views();
        self.publish_status();
    }

    fn publish_views(&self) {
        let views = self
            .documents
            .iter()
            .map(|open| {
                let [across, down] = open.view.spans().map(|span| ScrollSpan {
                    start: span.start,
                    end: span.end,
                    page: span.page,
                    position: span.position,
                });
                ViewEntry {
                    document: open.id,
                    zoom: open.view.zoom().factor(),
                    across,
                    down,
                }
            })
            .collect();
        self.board.publish_view(ViewState { views });
    }
}

/// A zooming scroll's pace: touchpad or fractional wheel as a gesture, whole notches as steps.
fn scroll_pace(scroll: &Scroll) -> Pace {
    let at = Spot {
        x: scroll.at.x,
        y: scroll.at.y,
    };
    match scroll.unit {
        ScrollUnit::Wheel if scroll.dy.fract() == 0.0 => Pace::Step(at),
        ScrollUnit::Wheel | ScrollUnit::Surface => Pace::Gesture(at),
    }
}

/// Makes screen tiles on the pool and delivers them to the actor.
#[derive(Clone, Copy)]
struct Producer<'a> {
    pool: &'a Pool,
    mailbox: &'a Mailbox<Input>,
}

impl Producer<'_> {
    /// Asks for `grid`'s tiles at `coords` not made or asked, in order; workers skip them once
    /// another grid is wanted.
    fn ask(self, open: &mut Open, grid: GridId, coords: &[ScreenTileCoord], urgency: Urgency) {
        let document = open.id;
        let pyramid = Arc::clone(&open.pyramid);
        let current = Arc::clone(&open.generation);
        let asked_in = current.load(Ordering::Relaxed);
        let Some(screen) = open.screen_mut(grid) else {
            return;
        };
        for &coord in coords {
            if screen.made.contains_key(&coord) || !screen.asked.insert(coord) {
                continue;
            }
            let (pyramid, current) = (Arc::clone(&pyramid), Arc::clone(&current));
            let mailbox = self.mailbox.clone();
            let shape = screen.shape;
            self.pool.submit(urgency, move || {
                if current.load(Ordering::Relaxed) != asked_in {
                    return;
                }
                let tile = produce(&*pyramid, &shape, coord);
                mailbox.deliver(Input::TileMade {
                    document,
                    grid,
                    coord,
                    tile,
                });
            });
        }
    }
}

/// The ring of tiles made ahead around a wanted level the view is not about to leave, if it and
/// the `in_view` tiles fit half the cap.
fn ring(open: &Open, placement: &Placement, in_view: usize, cap: usize) -> Vec<ScreenTileCoord> {
    let Some(target) = open.target() else {
        return Vec::new();
    };
    let stretch = open.view.zoom().factor() / target.shape.factor();
    if target.shape.level_shown().is_none() || stretch < RING_FROM {
        return Vec::new();
    }
    let around = placement.around(&target.shape, open.focus());
    if (in_view + around.len()).saturating_mul(2) > cap {
        return Vec::new();
    }
    around
}

/// The tiles of `shape` made ahead: in view and around, or in view only, whatever fits half the
/// cap; more would push out what the view shows.
fn ahead_coords(
    shape: &ScreenGrid,
    placement: &Placement,
    focus: Spot,
    cap: usize,
) -> Vec<ScreenTileCoord> {
    let mut coords = placement.visible(shape, focus);
    let around = placement.around(shape, focus);
    if (coords.len() + around.len()).saturating_mul(2) <= cap {
        coords.extend(around);
    } else if coords.len().saturating_mul(2) > cap {
        coords.clear();
    }
    coords
}

/// Asks, behind everything in view, for the level a zoom from the whole, still view shows first.
fn ask_ahead(open: &mut Open, ids: &mut u64, cap: usize, producer: Producer<'_>) {
    let Some(level) = open.level_ahead() else {
        return;
    };
    let shape = ScreenGrid::level(open.document.canvas(), level);
    let coords = ahead_coords(&shape, &open.placement(), open.focus(), cap);
    if coords.is_empty() {
        return;
    }
    let screen = open
        .levels
        .grids
        .entry(level)
        .or_insert_with(|| Screen::new(next_grid(ids), shape));
    let grid = screen.id;
    producer.ask(open, grid, &coords, Urgency::Background);
}

/// Drops the least recently shown level tiles past `cap`, never one the last frame listed.
fn evict(levels: &mut Levels, cap: usize) -> Vec<ScreenTile> {
    let mut dropped = Vec::new();
    let count: usize = levels.grids.values().map(|grid| grid.made.len()).sum();
    if count <= cap {
        return dropped;
    }
    let mut ages: Vec<(u64, u32, ScreenTileCoord)> = levels
        .grids
        .iter()
        .flat_map(|(&level, grid)| {
            let shown = &levels.shown;
            grid.made.keys().map(move |&coord| {
                let at = shown.get(&(level, coord)).copied().unwrap_or(0);
                (at, level, coord)
            })
        })
        .collect();
    ages.sort_unstable();
    for (at, level, coord) in ages.into_iter().take(count - cap) {
        if at >= levels.frames {
            break;
        }
        levels.shown.remove(&(level, coord));
        let grid = levels.grids.get_mut(&level);
        dropped.extend(grid.and_then(|grid| grid.made.remove(&coord)));
    }
    dropped
}

/// Whether `grid` is at `zoom`, drawn 1:1 when still.
#[expect(
    clippy::float_cmp,
    reason = "a grid made for a zoom has exactly its factor, and a reduced level's is a power of \
              two, which a zoom holds exactly"
)]
fn one_to_one(zoom: Zoom, grid: &ScreenGrid) -> bool {
    grid.factor() == zoom.factor()
}

/// How `grid` is sampled at `zoom`: 1:1 when still at its zoom; nearest from 100% up, for hard
/// pixels; trilinear shrunk; else linear, which keeps a moving grid at its own zoom from jumping.
fn filter(zoom: Zoom, grid: &ScreenGrid, still: bool) -> Filter {
    let factor = grid.factor();
    if still && one_to_one(zoom, grid) {
        Filter::Exact
    } else if zoom >= Zoom::ACTUAL && factor >= 1.0 {
        Filter::Nearest
    } else if zoom.factor() < factor {
        Filter::Trilinear
    } else {
        Filter::Linear
    }
}

/// `screen`'s made tiles among `in_view`.
fn layer(
    screen: &Screen,
    placement: &Placement,
    in_view: &[ScreenTileCoord],
    filter: Filter,
) -> Layer {
    let tiles = in_view
        .iter()
        .filter_map(|&coord| {
            let tile = screen.made.get(&coord)?;
            let placed = placement.tile(&screen.shape, coord)?;
            Some(LayerTile {
                key: key(screen, coord),
                clip: placed.clip,
                dest: placed.dest,
                tile: tile.clone(),
            })
        })
        .collect();
    Layer {
        grid: screen.id,
        filter,
        tiles,
    }
}

/// The key of `screen`'s tile at `coord`.
fn key(screen: &Screen, coord: ScreenTileCoord) -> TileKey {
    TileKey {
        grid: screen.id,
        coord,
        version: 0,
    }
}

/// How far `grid`'s zoom is from `zoom`, in octaves.
fn misfit(zoom: f64, grid: &ScreenGrid) -> f64 {
    (grid.factor() / zoom).log2().abs()
}

/// Stand-ins under the wanted grid, worst first: the `STAND_INS` nearest `zoom` with tiles, none
/// shrunk past half, which would sample beyond its gutters.
fn stand_ins(open: &Open, zoom: Zoom) -> Vec<&Screen> {
    let factor = zoom.factor();
    let wanted = open.wanted().id;
    let mut stand_ins: Vec<&Screen> = open
        .levels
        .grids
        .values()
        .chain(&open.exact)
        .chain(&open.earlier)
        .filter(|screen| screen.id != wanted && screen.id != open.base.id)
        .filter(|screen| !screen.made.is_empty())
        .filter(|screen| factor >= 0.5 * screen.shape.factor())
        .collect();
    // the best on top; of two as far, the finer
    stand_ins.sort_by(|a, b| {
        let (a_off, b_off) = (misfit(factor, &a.shape), misfit(factor, &b.shape));
        b_off
            .total_cmp(&a_off)
            .then(a.shape.factor().total_cmp(&b.shape.factor()))
    });
    let best = stand_ins.len().saturating_sub(STAND_INS);
    stand_ins.split_off(best)
}

/// `open`'s frame: base, stand-ins until whole for `RELEASE`, wanted grid.
fn frame(open: &mut Open, checker: Checker, cap: usize) -> Frame {
    let zoom = open.view.zoom();
    let still = matches!(open.motion, Motion::Still);
    let focus = open.focus();
    let placement = open.placement();
    open.levels.frames += 1;
    let frames = open.levels.frames;
    let wanted = open.wanted();
    let in_view = placement.visible(&wanted.shape, focus);
    let complete = still && in_view.iter().all(|coord| wanted.made.contains_key(coord));
    if still && !complete {
        // tiles missing: stand-ins back until whole
        open.stand_ins = StandIns::Listed;
    }

    let wanted = open.wanted();
    let mut layers = Vec::new();
    let base = std::iter::once(&open.base).filter(|base| base.id != wanted.id);
    let standing = if still && open.stand_ins == StandIns::Released {
        Vec::new()
    } else {
        stand_ins(open, zoom)
    };
    for screen in base.chain(standing) {
        let visible = placement.visible(&screen.shape, focus);
        let under = filter(zoom, &screen.shape, false);
        layers.push(layer(screen, &placement, &visible, under));
    }
    let wanted_filter = filter(zoom, &wanted.shape, still);
    layers.push(layer(wanted, &placement, &in_view, wanted_filter));

    let mut listed: HashSet<TileKey> = layers
        .iter()
        .flat_map(|layer| layer.tiles.iter().map(|tile| tile.key))
        .collect();
    let mut ahead = Vec::new();
    let mut add = |screen: &Screen, coords: Vec<ScreenTileCoord>| {
        for coord in coords {
            let key = key(screen, coord);
            if let Some(tile) = screen.made.get(&coord)
                && listed.insert(key)
            {
                ahead.push(AheadTile {
                    key,
                    tile: tile.clone(),
                });
            }
        }
    };
    if let Some(target) = open.target() {
        add(target, ring(open, &placement, in_view.len(), cap));
    }
    if complete
        && let Some(level) = open.level_ahead()
        && let Some(screen) = open.levels.grids.get(&level)
    {
        add(screen, ahead_coords(&screen.shape, &placement, focus, cap));
    }

    let mut keep = Vec::new();
    for (&level, grid) in &open.levels.grids {
        for &coord in grid.made.keys() {
            let key = key(grid, coord);
            if listed.contains(&key) {
                open.levels.shown.insert((level, coord), frames);
            } else {
                keep.push(key);
            }
        }
    }
    let base_keys = open.base.made.keys().map(|&coord| key(&open.base, coord));
    keep.extend(base_keys.filter(|key| !listed.contains(key)));

    let glass = open.glass.made.values().next().map(|tile| GlassTile {
        key: key(&open.glass, ScreenTileCoord { x: 0, y: 0 }),
        area: placement.glass_area(&open.glass.shape),
        tile: tile.clone(),
    });
    Frame {
        layers,
        canvas: placement.canvas(),
        checker: pattern(checker, placement.canvas()),
        keep,
        ahead,
        glass,
        still,
        complete,
    }
}

/// The checkerboard from `canvas`'s corner, moved by whole square pairs near the origin.
fn pattern(checker: Checker, canvas: Rect<Viewport>) -> CheckerPattern {
    let pair = i32::try_from(checker.square.get())
        .unwrap_or(i32::MAX)
        .saturating_mul(2);
    CheckerPattern {
        light: checker.light,
        dark: checker.dark,
        square: checker.square,
        origin: Point::new(
            canvas.left().rem_euclid(pair),
            canvas.top().rem_euclid(pair),
        ),
    }
}

/// Zoom factor of one wheel notch, not snapped to the zoom stops. Chosen from the leading
/// editors' step as measured (0030).
const NOTCH_ZOOM: f64 = 1.1;

/// Touchpad scroll distance in device pixels per 2x zoom change. Chosen to feel like
/// the platform's image viewers.
const PIXELS_PER_DOUBLING: f64 = 200.0;

/// Device pixels of a screenful still in view after Shift and a notch scroll past it: the
/// leading editors' overlap as measured (0030).
const OVERLAP: f64 = 16.0;

/// Device pixels a wheel notch scrolls along a visible `page` of that many: the page to the
/// power 2/3, GTK's step for its scrolled views, which takes the page in logical pixels.
fn notch(page: f64) -> f64 {
    page.powf(2.0 / 3.0)
}

/// Device pixels Shift and a wheel notch, or a page key, scroll along a visible `page` of that many.
fn screenful(page: f64) -> f64 {
    (page - OVERLAP).max(0.0)
}

/// Document pixels Shift and a page key scroll: the leading editors' "10 units", measured as
/// document pixels at every zoom.
const SMALL_STEP: f64 = 10.0;

/// Device pixels of a small step at `zoom`: whole ones, as measured, and at least one.
fn small(zoom: Zoom) -> f64 {
    (SMALL_STEP * zoom.factor()).round().max(1.0)
}

/// Alt gives a scroll the role `wheel` does not, Ctrl turns it sideways, and Shift makes a wheel
/// notch's step a screenful or the next zoom stop (0030). `notches` keeps what part of a notch
/// Shift has not yet turned into a stop.
fn scrolled(view: View, wheel: Wheel, notches: &mut f64, scroll: &Scroll) -> View {
    let Scroll {
        unit,
        dx,
        dy,
        at,
        modifiers,
    } = *scroll;
    let zooms = match wheel {
        Wheel::Scrolls => modifiers.alt,
        Wheel::Zooms => !modifiers.alt,
    };
    // a touchpad's motion has no notches to make bigger
    let bigger = modifiers.shift && unit == ScrollUnit::Wheel;
    let anchor = Spot { x: at.x, y: at.y };
    if zooms && bigger {
        return view.zoomed(stopped(view.zoom(), notches, dy), anchor);
    }
    // a part of a notch counts toward a stop only while Shift keeps zooming
    *notches = 0.0;
    if zooms {
        // only the motion up and down zooms
        let factor = match unit {
            ScrollUnit::Wheel => NOTCH_ZOOM.powf(-dy),
            ScrollUnit::Surface => (-dy / PIXELS_PER_DOUBLING).exp2(),
        };
        // only a zoom past the largest overflows
        let zoom = Zoom::clamped(view.zoom().factor() * factor).unwrap_or(Zoom::MAX);
        return view.zoomed(zoom, anchor);
    }
    let (across, down) = if modifiers.primary {
        (dy, dx)
    } else {
        (dx, dy)
    };
    let (across, down) = match unit {
        ScrollUnit::Wheel => {
            let step: fn(f64) -> f64 = if bigger { screenful } else { notch };
            let [horizontal, vertical] = view.spans();
            (across * step(horizontal.page), down * step(vertical.page))
        }
        ScrollUnit::Surface => (across, down),
    };
    // a scroll brings into view what lies further along, so the canvas moves the other way;
    // a screenful stops at the canvas's edge, as a page key's does
    if bigger {
        view.stepped(-across, -down)
    } else {
        view.panned(-across, -down)
    }
}

/// `zoom` moved a stop for each whole notch gathered in `notches`, which keeps the rest.
fn stopped(mut zoom: Zoom, notches: &mut f64, dy: f64) -> Zoom {
    *notches += dy;
    while notches.abs() >= 1.0 {
        let next = if *notches < 0.0 {
            zoom.stepped_in()
        } else {
            zoom.stepped_out()
        };
        if next == zoom {
            // past the last stop the notches left change nothing
            *notches = 0.0;
            break;
        }
        zoom = next;
        *notches -= notches.signum();
    }
    zoom
}

#[cfg(test)]
mod tests {
    use photolith_render::Zoom;

    use super::small;

    #[test]
    fn a_small_step_is_ten_document_pixels_in_whole_device_pixels_and_at_least_one() {
        // at 25% they are 2.5, and at 1% a tenth
        for (factor, pixels) in [(4.0, 40.0), (0.25, 3.0), (0.01, 1.0)] {
            let step = small(Zoom::clamped(factor).unwrap());
            assert!((step - pixels).abs() < 1e-9, "{factor}: {step}");
        }
    }
}
