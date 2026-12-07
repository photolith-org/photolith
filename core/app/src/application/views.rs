// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Viewport navigation, gesture handling, and screen-tile frame assembly.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use photolith_render::{
    Frame, FrameTile, GridId, Margins, RenderError, ScreenTile, ScreenTileCoord, Spot, StaleTile,
    View, ViewportSize, Zoom, produce,
};

use super::{Application, Hold, Input, Open, Screen, bad};
use crate::command::{Covered, DocumentId, Position, ZoomChange};
use crate::input::{InputEvent, Phase, Scroll, ScrollUnit};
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
                InputEvent::Scroll(scroll) => scrolled(view, &mut open.notches, &scroll),
                InputEvent::Pinch {
                    phase,
                    scale,
                    center,
                } => {
                    let before = open.pinched.unwrap_or(1.0);
                    open.pinched = (phase != Phase::End).then_some(scale);
                    // The updates carry every change; GTK reports a scale of 1 once a pinch is over.
                    let factor = match phase {
                        Phase::Update => scale / before,
                        Phase::Begin | Phase::End => 1.0,
                    };
                    let zoom = Zoom::clamped(view.zoom().factor() * factor).unwrap_or(view.zoom());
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

/// Touchpad scroll distance in device pixels per 2x zoom change. Chosen to feel like
/// the platform's image viewers.
const PIXELS_PER_DOUBLING: f64 = 200.0;

fn scrolled(view: View, notches: &mut f64, scroll: &Scroll) -> View {
    let Scroll {
        unit,
        dx,
        dy,
        at,
        modifiers,
    } = *scroll;
    let anchor = Spot { x: at.x, y: at.y };
    match unit {
        ScrollUnit::Wheel => {
            *notches += dy;
            let mut zoom = view.zoom();
            while notches.abs() >= 1.0 {
                zoom = if *notches < 0.0 {
                    zoom.stepped_in()
                } else {
                    zoom.stepped_out()
                };
                *notches -= notches.signum();
            }
            view.zoomed(zoom, anchor)
        }
        ScrollUnit::Surface if modifiers.primary => {
            let factor = (-dy / PIXELS_PER_DOUBLING).exp2();
            let zoom = Zoom::clamped(view.zoom().factor() * factor).unwrap_or(view.zoom());
            view.zoomed(zoom, anchor)
        }
        // Natural scrolling: canvas moves in the direction of finger motion.
        ScrollUnit::Surface => view.panned(-dx, -dy),
    }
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
