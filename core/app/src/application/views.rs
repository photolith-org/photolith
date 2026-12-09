// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Viewport navigation, gestures, and screen-tile frames. While a zoom moves, reduced levels of
//! the document stand in, stretched by the presenter; once it is still, the view's exact grid
//! takes their place.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use photolith_pixels::{Point, Rect};
use photolith_render::{
    Checker, CheckerPattern, Filter, Frame, GlassTile, GridId, Layer, LayerTile, Margins,
    Placement, RenderError, ScreenGrid, ScreenTile, ScreenTileCoord, Span, Spot, TileKey, View,
    Viewport, ViewportSize, Zoom, level_at, moving_level, produce,
};

use super::documents::percent;
use super::{Application, Hold, Input, Levels, Motion, Open, Screen, bad};
use crate::actor::Mailbox;
use crate::command::{Corner, Covered, DocumentId, Position, StepSize, Toward, ZoomChange};
use crate::input::{InputEvent, Phase, Pinch, Scroll, ScrollUnit, Wheel};
use crate::open::render_error;
use crate::pool::{Pool, Urgency};
use crate::topics::{Rejection, ScrollSpan, ViewEntry, ViewState};

/// Time a pinch, a touchpad zoom or a high-resolution wheel can pause before the view counts as
/// still and its exact grid is made. Chosen: longer than the gap between the updates of a moving
/// gesture, short enough that the sharp image follows a pause at once.
const SETTLE: Duration = Duration::from_millis(120);

/// Zoom steps closer together than this are one motion, settled this long after the last: a spin
/// of the wheel, or a held zoom key's repeats. A lone step gets its exact grid at once. Chosen
/// above `SETTLE`, so no cadence settles the view between two steps of one burst.
const BURST: Duration = Duration::from_millis(160);

/// Time a complete exact grid keeps its stand-ins listed under it, for a presenter still making
/// its textures to show; then they go. Chosen: many times what a presenter needs.
const RELEASE: Duration = Duration::from_secs(1);

/// Stand-in layers a frame lists at most, besides the base and the target. Chosen: the two
/// nearest the view's zoom cover what a third would.
const STAND_INS: usize = 2;

/// Tiles of the reduced levels kept across gestures at most: at 4K about a level and a half.
/// Chosen; a sixteenth of the memory limit caps it lower.
const LEVEL_TILES: usize = 384;

/// Bytes of one level tile with its gutter, for the cap.
const LEVEL_TILE_BYTES: u64 = (256 + 2 * 2) * (256 + 2 * 2) * 4;

/// How a zoom change came, which decides whether the view moves or is still.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pace {
    /// A pinch, a touchpad, or the wheel in fractions of a notch, about the spot: moving until
    /// it ends or pauses.
    Gesture(Spot),
    /// A whole notch, a zoom key, a menu's zoom in or out, or a window resized while the view
    /// fits, about the spot: still at once, unless more come within `BURST`.
    Step(Spot),
    /// Fit, 100% or a typed zoom: still at once.
    Jump,
    /// The gesture ended: still at once.
    End,
}

impl Open {
    /// When the view next settles or releases its stand-ins, on the clock's time line.
    pub(super) fn due(&self) -> Option<Duration> {
        let moving = match self.motion {
            Motion::Moving { until, .. } => Some(until),
            Motion::Still => None,
        };
        moving.into_iter().chain(self.release).min()
    }

    /// Where tiles are made first: the gesture's anchor while moving, the view's center still.
    fn focus(&self) -> Spot {
        match self.motion {
            Motion::Moving { focus, .. } => focus,
            Motion::Still => self.view.center(),
        }
    }

    /// Records how the zoom changed at `now`: a gesture keeps the view moving until it pauses,
    /// a step starts a burst only within `BURST` of the last one or while moving, and a jump or
    /// the gesture's end makes it still.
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
            Pace::Jump | Pace::End => Motion::Still,
        };
        if matches!(self.motion, Motion::Moving { .. }) {
            self.settled = false;
            self.release = None;
        }
    }

    /// The reduced level the view wants, if any: while moving, the one it shows; still, the
    /// one whose own zoom the view has.
    fn level_wanted(&self) -> Option<u32> {
        match self.motion {
            Motion::Moving { level, .. } => Some(level),
            Motion::Still => level_at(self.view.zoom()),
        }
    }

    /// The grid the view wants now, if not the base: while moving, its reduced level; still,
    /// its exact grid, which at a reduced level's own zoom is that level.
    fn target(&self) -> Option<&Screen> {
        let base = self.base.shape.level_shown();
        match self.level_wanted() {
            Some(level) if Some(level) == base => None,
            Some(level) => self.levels.grids.get(&level),
            None => self.exact.as_ref(),
        }
    }

    /// Makes the grid the view wants if it is new, taking ids from `ids`; returns the screens it
    /// let go of.
    fn aim(&mut self, ids: &mut u64) -> Vec<Screen> {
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
                let wanted = self.view.grid();
                let current = self.exact.as_ref().is_some_and(|exact| {
                    exact.shape == ScreenGrid::exact(canvas, self.view.zoom(), exact.shape.phase())
                });
                if !current {
                    let made = Screen::new(next_grid(ids), wanted);
                    if let Some(old) = self.exact.replace(made) {
                        if old.made.is_empty() {
                            dropped.push(old);
                        } else {
                            dropped.extend(self.earlier.replace(old));
                        }
                    }
                    self.settled = false;
                    self.release = None;
                }
            }
        }
        dropped
    }

    fn screen_mut(&mut self, grid: GridId) -> Option<&mut Screen> {
        std::iter::once(&mut self.base)
            .chain(std::iter::once(&mut self.glass))
            .chain(&mut self.exact)
            .chain(&mut self.earlier)
            .chain(self.levels.grids.values_mut())
            .find(|screen| screen.id == grid)
    }
}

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
            // a zoom change or an end decides how the view moves; the last one counts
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
    pub(super) fn move_view(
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

    /// Shows `view`; `pace` says how its zoom changed, which decides whether it moves or is still.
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
        if let Some(pace) = pace.filter(|&pace| zoomed || pace == Pace::End) {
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

    /// Settles views whose gestures paused and releases the stand-ins of complete exact grids.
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
            if open.release.is_some_and(|at| at <= now) {
                open.release = None;
                open.settled = true;
                open.dirty = true;
                released.extend(open.earlier.take());
            }
        }
        if !released.is_empty() {
            self.free(released);
        }
        for document in still {
            self.refresh(document);
        }
    }

    /// Asks for the tiles the view wants and has its frame built again at the next flush.
    pub(super) fn refresh(&mut self, document: DocumentId) {
        if self.active != Some(document) {
            return;
        }
        let cap = self.level_cap();
        let Some(index) = self.documents.iter().position(|open| open.id == document) else {
            return;
        };
        let dropped = self.documents[index].aim(&mut self.next_id);
        let open = &mut self.documents[index];
        open.dirty = true;
        let aimed = open.target().map(|screen| screen.id);
        if open.aim != aimed {
            // tasks of the grid wanted before are skipped, so what they asked is asked again
            open.wanted.fetch_add(1, Ordering::Relaxed);
            open.aim = aimed;
            let asked = open.levels.grids.values_mut().chain(&mut open.exact);
            for screen in asked.chain(&mut open.earlier) {
                screen.asked.clear();
            }
        }
        if let Some(grid) = aimed {
            ask(open, grid, &self.pool, &self.mailbox);
        }
        let evicted = evict(&mut open.levels, cap);
        if !evicted.is_empty() {
            self.free(evicted);
        }
        if !dropped.is_empty() {
            self.free(dropped);
        }
    }

    /// Tiles of the reduced levels kept at most: `LEVEL_TILES`, or a sixteenth of the memory
    /// limit if that is fewer.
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
        let Some(screen) = open.screen_mut(grid) else {
            return;
        };
        screen.asked.remove(&coord);
        match tile {
            Ok(tile) => {
                screen.made.insert(coord, tile);
                open.dirty = true;
            }
            Err(error) => {
                log::error!("a screen tile could not be made: {error}");
                if let Some(error) = render_error(error) {
                    self.notify(&error);
                }
            }
        }
    }

    /// Builds and publishes the frame of the active document if anything in it changed.
    pub(super) fn publish_frames(&mut self) {
        let checker = self.tokens.checker();
        let now = self.now;
        for open in &mut self.documents {
            if !open.dirty {
                continue;
            }
            open.dirty = false;
            if Some(open.id) != self.active {
                continue;
            }
            let frame = frame(open, checker);
            if frame.complete && !open.settled && open.release.is_none() {
                open.release = Some(now + RELEASE);
            }
            self.board.publish_frame(open.id, Some(frame));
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

/// How a scroll that zooms moves the view: a touchpad, or a wheel in fractions of a notch, as a
/// gesture; a wheel's whole notches, which a wheel without high resolution reports exactly, as
/// steps.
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

/// Asks the pool for `grid`'s tiles in view that are neither made nor asked, nearest the focus
/// first; a worker skips one once the view wants another grid.
fn ask(open: &mut Open, grid: GridId, pool: &Pool, mailbox: &Mailbox<Input>) {
    let document = open.id;
    let still = matches!(open.motion, Motion::Still);
    let focus = open.focus();
    let view = open.view;
    let pyramid = Arc::clone(&open.pyramid);
    let wanted = Arc::clone(&open.wanted);
    let generation = wanted.load(Ordering::Relaxed);
    let Some(screen) = open.screen_mut(grid) else {
        return;
    };
    let placement = view.placement(still.then_some(&screen.shape));
    for coord in placement.visible(&screen.shape, focus) {
        if screen.made.contains_key(&coord) || !screen.asked.insert(coord) {
            continue;
        }
        let (pyramid, mailbox, wanted) =
            (Arc::clone(&pyramid), mailbox.clone(), Arc::clone(&wanted));
        let shape = screen.shape;
        pool.submit(Urgency::Interactive, move || {
            if wanted.load(Ordering::Relaxed) != generation {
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

/// Drops the reduced-level tiles least recently shown past `cap`, never one the last frame
/// showed; returns them.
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

/// How the presenter samples `grid`'s tiles in a view at `zoom`: 1:1 for the grid a still view
/// shows; nearest where the view and the grid are both at 100% or above, keeping pixels hard;
/// trilinear where the grid is shrunk, against aliasing; linear where it is enlarged.
fn filter(zoom: f64, grid: &ScreenGrid, still: bool) -> Filter {
    let factor = grid.factor();
    if still {
        Filter::Exact
    } else if zoom >= 1.0 && factor >= 1.0 {
        Filter::Nearest
    } else if zoom < factor {
        Filter::Trilinear
    } else if zoom > factor {
        Filter::Linear
    } else {
        Filter::Nearest
    }
}

/// `screen`'s tiles made and in view, nearest the focus first.
fn layer(screen: &Screen, placement: &Placement, focus: Spot, filter: Filter) -> Layer {
    let tiles = placement
        .visible(&screen.shape, focus)
        .into_iter()
        .filter_map(|coord| {
            let tile = screen.made.get(&coord)?;
            let placed = placement.tile(&screen.shape, coord)?;
            Some(LayerTile {
                key: TileKey {
                    grid: screen.id,
                    coord,
                    version: 0,
                },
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

/// How far `grid`'s zoom is from `zoom`, in octaves.
fn misfit(zoom: f64, grid: &ScreenGrid) -> f64 {
    (grid.factor() / zoom).log2().abs()
}

/// The frame of `open`'s view: the base; while it moves, or until the stand-ins are released,
/// the stand-ins nearest its zoom, worst first; and the grid it wants, last.
fn frame(open: &mut Open, checker: Checker) -> Frame {
    let zoom = open.view.zoom().factor();
    let still = matches!(open.motion, Motion::Still);
    let focus = open.focus();
    let target = open.target().map(|screen| screen.id);
    let target_shape = open.target().map_or(open.base.shape, |screen| screen.shape);
    let placement = open.view.placement(still.then_some(&target_shape));
    open.levels.frames += 1;
    let frames = open.levels.frames;

    // the base lies under everything, unless it is the grid the view wants, which lies on top
    let mut layers = Vec::new();
    if target.is_some() {
        let base_filter = filter(zoom, &open.base.shape, false);
        layers.push(layer(&open.base, &placement, focus, base_filter));
    }
    if !(still && open.settled) {
        let mut stand_ins: Vec<&Screen> = open
            .levels
            .grids
            .values()
            .chain(&open.exact)
            .chain(&open.earlier)
            .filter(|screen| Some(screen.id) != target && screen.id != open.base.id)
            .filter(|screen| !screen.made.is_empty())
            .filter(|screen| misfit(zoom, &screen.shape) <= 1.0)
            .collect();
        // worst first, and of two as far, the finer last, so the best lies on top
        stand_ins.sort_by(|a, b| {
            let (a_off, b_off) = (misfit(zoom, &a.shape), misfit(zoom, &b.shape));
            b_off
                .total_cmp(&a_off)
                .then(a.shape.factor().total_cmp(&b.shape.factor()))
        });
        let best = stand_ins.len().saturating_sub(STAND_INS);
        for screen in &stand_ins[best..] {
            layers.push(layer(
                screen,
                &placement,
                focus,
                filter(zoom, &screen.shape, false),
            ));
        }
    }
    let wanted = open.target().unwrap_or(&open.base);
    layers.push(layer(
        wanted,
        &placement,
        focus,
        filter(zoom, &wanted.shape, still),
    ));
    let complete = still && covers(wanted, &placement, focus);

    let listed: BTreeSet<TileKey> = layers
        .iter()
        .flat_map(|layer| layer.tiles.iter().map(|tile| tile.key))
        .collect();
    let mut keep = Vec::new();
    for (&level, grid) in &open.levels.grids {
        for &coord in grid.made.keys() {
            let key = TileKey {
                grid: grid.id,
                coord,
                version: 0,
            };
            if listed.contains(&key) {
                open.levels.shown.insert((level, coord), frames);
            } else {
                keep.push(key);
            }
        }
    }
    let base_keys = open.base.made.keys().map(|&coord| TileKey {
        grid: open.base.id,
        coord,
        version: 0,
    });
    keep.extend(base_keys.filter(|key| !listed.contains(key)));

    let glass = open.glass.made.values().next().map(|tile| GlassTile {
        key: TileKey {
            grid: open.glass.id,
            coord: ScreenTileCoord { x: 0, y: 0 },
            version: 0,
        },
        area: placement.glass_area(&open.glass.shape),
        tile: tile.clone(),
    });
    Frame {
        layers,
        canvas: placement.canvas(),
        checker: pattern(checker, placement.canvas()),
        keep,
        glass,
        complete,
    }
}

/// Whether every tile of `screen` in view is made.
fn covers(screen: &Screen, placement: &Placement, focus: Spot) -> bool {
    placement
        .visible(&screen.shape, focus)
        .iter()
        .all(|coord| screen.made.contains_key(coord))
}

/// The checkerboard anchored at `canvas`'s corner, moved by whole pairs of squares to lie near
/// the viewport's origin.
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
