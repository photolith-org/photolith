// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Viewport navigation, gesture handling, and screen-tile frame assembly.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use photolith_render::{
    Frame, FrameTile, GridId, Margins, RenderError, ScreenTile, ScreenTileCoord, Span, Spot,
    StaleTile, View, ViewportSize, Zoom, produce,
};

use super::{Application, Hold, Input, Open, Screen, bad};
use crate::command::{Corner, Covered, DocumentId, Position, StepSize, Toward, ZoomChange};
use crate::input::{InputEvent, Phase, Pinch, Scroll, ScrollUnit, Wheel};
use crate::open::render_error;
use crate::pool::Urgency;
use crate::topics::{Rejection, ScrollSpan, ViewEntry, ViewState};

/// Earlier zoom grids kept under the current one while it renders: enough for a quick
/// run of zoom steps, past which the base covers. Chosen.
const STALE_GRIDS: usize = 2;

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
        self.change_view(document, view.zoomed(zoom, anchor), Hold::Free)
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
        self.move_view(document, view.panned(right, down))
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
        self.move_view(document, view.scrolled_to(across, down))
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
        self.move_view(document, view.stepped(right, down))
    }

    pub(super) fn corner(&mut self, document: DocumentId, corner: Corner) -> Result<(), Rejection> {
        let view = self.find(document)?.view;
        let shown = match corner {
            Corner::TopLeft => view.at_start(),
            Corner::BottomRight => view.at_end(),
        };
        self.move_view(document, shown)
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
        self.change_view(document, view, hold)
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
        self.change_view(document, view, hold)
    }

    pub(super) fn input(&mut self, document: DocumentId, events: &[InputEvent]) {
        let wheel = self.preferences.wheel();
        let Some(open) = self.find_mut(document) else {
            log::warn!("input for document {} that is not open", document.0);
            return;
        };
        let mut view = open.view;
        for event in events {
            if !event.finite() {
                log::warn!("input with a number that is not finite: {event:?}");
                continue;
            }
            view = match *event {
                InputEvent::Drag { phase, at } => {
                    let from = open.dragged.unwrap_or(at);
                    open.dragged = (phase != Phase::End).then_some(at);
                    view.panned(at.x - from.x, at.y - from.y)
                }
                InputEvent::Scroll(scroll) => scrolled(view, wheel, &mut open.notches, &scroll),
                InputEvent::Pinch(Pinch::Begin | Pinch::End) => {
                    open.pinched = None;
                    view
                }
                InputEvent::Pinch(Pinch::Update { scale, center }) => {
                    let before = open.pinched.replace(scale).unwrap_or(1.0);
                    // only a zoom past the largest overflows
                    let zoom =
                        Zoom::clamped(view.zoom().factor() * (scale / before)).unwrap_or(Zoom::MAX);
                    view.zoomed(
                        zoom,
                        Spot {
                            x: center.x,
                            y: center.y,
                        },
                    )
                }
            };
        }
        if let Err(rejection) = self.move_view(document, view) {
            log::error!("input lost its view: {rejection}");
        }
    }

    /// Keeps `Hold::Fit` if a no-op gesture (e.g. a plain click) did not move the view.
    pub(super) fn move_view(&mut self, document: DocumentId, view: View) -> Result<(), Rejection> {
        let open = self.find(document)?;
        let hold = if open.view == view {
            open.hold
        } else {
            Hold::Free
        };
        self.change_view(document, view, hold)
    }

    pub(super) fn change_view(
        &mut self,
        document: DocumentId,
        view: View,
        hold: Hold,
    ) -> Result<(), Rejection> {
        let open = self
            .find_mut(document)
            .ok_or(Rejection::UnknownDocument { document })?;
        let (moved, zoomed) = (open.view != view, open.view.zoom() != view.zoom());
        open.view = view;
        open.hold = hold;
        if moved {
            self.publish_views();
        }
        if zoomed {
            self.publish_status();
        }
        self.refresh(document);
        Ok(())
    }

    pub(super) fn refresh(&mut self, document: DocumentId) {
        if self.active != Some(document) {
            return;
        }
        let new_grid = GridId(self.next_id);
        let Some(open) = self.documents.iter_mut().find(|open| open.id == document) else {
            return;
        };
        let shape = open.view.grid();
        let mut used_id = false;
        if open.screen.shape != shape {
            let replaced = std::mem::replace(
                &mut open.screen,
                Screen {
                    id: new_grid,
                    shape,
                    made: BTreeMap::new(),
                    asked: BTreeSet::new(),
                },
            );
            if !replaced.made.is_empty() {
                open.stale.push(replaced);
                if open.stale.len() > STALE_GRIDS {
                    let oldest = open.stale.remove(0);
                    self.pool.submit(Urgency::Background, move || drop(oldest));
                }
            }
            open.shown.store(new_grid.0, Ordering::Relaxed);
            used_id = true;
        }
        let visible = open.view.visible();
        let checker = self.tokens.checker();
        // Evict off-screen tiles immediately; panning back re-renders them.
        open.screen.made.retain(|coord, _| visible.contains(coord));
        open.screen.asked.retain(|coord| visible.contains(coord));
        for &coord in &visible {
            if open.screen.made.contains_key(&coord) || !open.screen.asked.insert(coord) {
                continue;
            }
            let pyramid = Arc::clone(&open.pyramid);
            let mailbox = self.mailbox.clone();
            let grid = open.screen.id;
            let shown = Arc::clone(&open.shown);
            self.pool.submit(Urgency::Interactive, move || {
                // Skip if a newer zoom already superseded this grid.
                if shown.load(Ordering::Relaxed) != grid.0 {
                    return;
                }
                let tile = produce(&*pyramid, &shape, coord, checker);
                mailbox.deliver(Input::TileMade {
                    document,
                    grid,
                    coord,
                    tile,
                });
            });
        }
        let complete = visible
            .iter()
            .all(|coord| open.screen.made.contains_key(coord));
        let stale = (complete && !open.stale.is_empty()).then(|| std::mem::take(&mut open.stale));
        let frame = frame(open, &visible, complete);
        if used_id {
            self.next_id += 1;
        }
        self.board.publish_frame(document, Some(frame));
        if let Some(stale) = stale {
            self.free(stale);
        }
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
        let screen = if open.screen.id == grid {
            &mut open.screen
        } else if open.base.id == grid {
            &mut open.base
        } else if open.glass.id == grid {
            &mut open.glass
        } else {
            return;
        };
        screen.asked.remove(&coord);
        match tile {
            Ok(tile) => {
                screen.made.insert(coord, tile);
                self.refresh(document);
            }
            Err(error) => {
                log::error!("a screen tile could not be made: {error}");
                if let Some(error) = render_error(error) {
                    self.notify(&error);
                }
            }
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

fn frame(open: &Open, visible: &[ScreenTileCoord], complete: bool) -> Frame {
    let tiles = visible
        .iter()
        .filter_map(|coord| {
            let tile = open.screen.made.get(coord)?;
            Some(FrameTile {
                coord: *coord,
                version: 0,
                position: open.view.position(*coord),
                tile: tile.clone(),
            })
        })
        .collect();
    let stretched = |screen: &Screen| -> Vec<StaleTile> {
        screen
            .made
            .iter()
            .map(|(coord, tile)| StaleTile {
                grid: screen.id,
                coord: *coord,
                version: 0,
                area: open.view.stale_area(&screen.shape, *coord),
                tile: tile.clone(),
            })
            .collect()
    };
    let glass = open.glass.made.values().next().map(|tile| StaleTile {
        grid: open.glass.id,
        coord: ScreenTileCoord { x: 0, y: 0 },
        version: 0,
        area: open.view.glass_area(&open.glass.shape),
        tile: tile.clone(),
    });
    Frame {
        grid: open.screen.id,
        tiles,
        base: stretched(&open.base),
        stale: open.stale.iter().flat_map(stretched).collect(),
        canvas: open.view.canvas_area(),
        glass,
        complete,
    }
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
