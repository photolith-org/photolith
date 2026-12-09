// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Document lifecycle, open jobs, and status bar publishing.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use photolith_render::{GridId, Pyramid, ScreenGrid, ScreenTileCoord, View, Zoom, produce};

use super::{Application, Hold, Input, Job, Levels, Motion, Open, Screen};
use crate::command::{DocumentId, FileToken, JobId};
use crate::menu;
use crate::open::{self, Ending, Loaded, Stage};
use crate::pool::Urgency;
use crate::text::{Message, Percent};
use crate::topics::{
    DocumentEntry, DocumentsState, EmptyState, JobEntry, JobKind, JobState, JobsState, Rejection,
    StatusState, WorkEntry, ZoomEntry,
};

/// Ended jobs kept so a UI that looks late still sees how they ended. Chosen; nothing
/// depends on it.
const ENDED_JOBS_KEPT: usize = 8;

impl Application {
    pub(super) fn find(&self, document: DocumentId) -> Result<&Open, Rejection> {
        let open = self.documents.iter().find(|open| open.id == document);
        open.ok_or(Rejection::UnknownDocument { document })
    }

    pub(super) fn find_mut(&mut self, document: DocumentId) -> Option<&mut Open> {
        self.documents.iter_mut().find(|open| open.id == document)
    }

    pub(super) fn open(&mut self, file: FileToken) {
        if let Some(open) = self.documents.iter().find(|open| open.file == file) {
            let document = open.id;
            self.activate(document);
            return;
        }
        let job = JobId(self.new_id());
        let label = Message::JobOpen {
            name: self.files.name(&file),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.jobs.push(Job {
            entry: JobEntry {
                id: job,
                kind: JobKind::Open,
                label: self.catalog.text(&label),
                state: JobState::Queued,
                document: None,
                cancellable: true,
            },
            label,
            said: None,
            file: file.clone(),
            cancel: Arc::clone(&cancel),
        });
        self.publish_jobs();

        let files = Arc::clone(&self.files);
        let budget = Arc::clone(&self.budget);
        let mailbox = self.mailbox.clone();
        self.pool.submit(Urgency::Background, move || {
            let mut report = |stage, progress| {
                mailbox.deliver(Input::JobAdvanced {
                    job,
                    stage,
                    progress,
                });
            };
            let ending = open::open(&*files, &file, &budget, &cancel, &mut report);
            mailbox.deliver(Input::Opened { job, ending });
        });
    }

    pub(super) fn job_advanced(&mut self, job: JobId, stage: Stage, progress: Option<f64>) {
        let message = match stage {
            Stage::Reading => Message::JobStageReading {},
            Stage::Decoding => Message::JobStageDecoding {},
            Stage::Preparing => Message::JobStagePreparing {},
        };
        let stage = self.catalog.text(&message);
        let Some(job) = self.jobs.iter_mut().find(|known| known.entry.id == job) else {
            return;
        };
        if job.entry.state.ended() || job.entry.state == JobState::Cancelling {
            return;
        }
        job.said = Some(message);
        job.entry.state = match progress {
            None => JobState::Preparing { stage },
            Some(progress) => JobState::Running {
                stage,
                progress: Some(progress),
            },
        };
        self.publish_jobs();
    }

    pub(super) fn opened(&mut self, job: JobId, ending: Ending) {
        let Some(index) = self.jobs.iter().position(|known| known.entry.id == job) else {
            return;
        };
        let cancelled = self.jobs[index].cancel.load(Ordering::Relaxed);
        let state = match ending {
            Ending::Loaded(loaded) if cancelled => {
                self.free(loaded);
                JobState::Cancelled
            }
            Ending::Loaded(loaded) => {
                let file = self.jobs[index].file.clone();
                let document = self.add(file, *loaded);
                self.jobs[index].entry.document = Some(document);
                JobState::Done
            }
            Ending::Cancelled => JobState::Cancelled,
            Ending::Failed(error) => {
                log::warn!("opening failed: {error}");
                let message = error.message(&self.log);
                let reason = self.catalog.text(&message);
                self.jobs[index].said = Some(message);
                self.notify(&error);
                JobState::Failed { reason }
            }
        };
        let job = &mut self.jobs[index].entry;
        job.state = state;
        job.cancellable = false;
        self.trim_jobs();
        self.publish_jobs();
        self.publish_commands();
    }

    pub(super) fn cancel(&mut self, job: JobId) -> Result<(), Rejection> {
        let job = self
            .jobs
            .iter_mut()
            .find(|known| known.entry.id == job)
            .ok_or(Rejection::UnknownJob { job })?;
        if job.entry.cancellable {
            job.cancel.store(true, Ordering::Relaxed);
            job.entry.state = JobState::Cancelling;
            job.entry.cancellable = false;
            self.publish_jobs();
            self.publish_commands();
        }
        Ok(())
    }

    /// Offload large drops to a worker so freeing gigabytes never stalls the actor.
    pub(super) fn free<T: Send + 'static>(&self, value: T) {
        self.pool.submit(Urgency::Background, move || drop(value));
    }

    fn add(&mut self, file: FileToken, loaded: Loaded) -> DocumentId {
        let id = DocumentId(self.new_id());
        let canvas = loaded.document.canvas();
        let view = View::fit_clear_of(canvas, self.viewport, self.covered);
        let base = Screen::new(GridId(self.new_id()), ScreenGrid::base(canvas));
        self.make_base(id, &base, &loaded.pyramid);
        let glass = Screen::new(GridId(self.new_id()), ScreenGrid::glass(canvas));
        self.make_glass(id, &glass, &loaded.pyramid);
        self.documents.push(Open {
            wanted: Arc::new(AtomicU64::new(0)),
            aim: None,
            id,
            name: self.files.name(&file),
            file,
            document: loaded.document,
            pyramid: loaded.pyramid,
            _memory: loaded.memory,
            view,
            base,
            levels: Levels::default(),
            exact: None,
            earlier: None,
            release: None,
            settled: false,
            glass,
            motion: Motion::Still,
            hold: Hold::Fit,
            dragged: None,
            pinch: None,
            notches: 0.0,
            stepped: None,
            dirty: true,
        });
        self.publish_view();
        self.activate(id);
        id
    }

    /// Background urgency so visible interactive tiles render first; valid across all zooms.
    fn make_base(&self, document: DocumentId, base: &Screen, pyramid: &Arc<Pyramid>) {
        for coord in base.shape.every() {
            let (pyramid, mailbox) = (Arc::clone(pyramid), self.mailbox.clone());
            let (grid, shape) = (base.id, base.shape);
            self.pool.submit(Urgency::Background, move || {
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

    /// Background urgency so visible interactive tiles render first; valid across all zooms.
    fn make_glass(&self, document: DocumentId, glass: &Screen, pyramid: &Arc<Pyramid>) {
        let checker = self.tokens.checker();
        let (pyramid, mailbox, grid) = (Arc::clone(pyramid), self.mailbox.clone(), glass.id);
        self.pool.submit(Urgency::Background, move || {
            let tile = photolith_render::glass(&*pyramid, checker);
            mailbox.deliver(Input::TileMade {
                document,
                grid,
                coord: ScreenTileCoord { x: 0, y: 0 },
                tile,
            });
        });
    }

    pub(super) fn activate(&mut self, document: DocumentId) {
        let left = self.active.filter(|&active| active != document);
        if let Some(open) = left.and_then(|left| self.find_mut(left)) {
            // a document out of view moves no more, makes no tiles and keeps no stand-ins
            open.motion = Motion::Still;
            open.pinch = None;
            open.release = None;
            open.wanted.fetch_add(1, Ordering::Relaxed);
            open.aim = None;
            let levels = std::mem::take(&mut open.levels);
            let earlier = open.earlier.take();
            if let Some(exact) = &mut open.exact {
                exact.asked.clear();
            }
            self.free((levels, earlier));
        }
        self.active = Some(document);
        self.publish_documents();
        self.publish_commands();
        self.refresh(document);
    }

    pub(super) fn close(&mut self, document: DocumentId) -> Result<(), Rejection> {
        let index = self
            .documents
            .iter()
            .position(|open| open.id == document)
            .ok_or(Rejection::UnknownDocument { document })?;
        let closed = self.documents.remove(index);
        closed.wanted.fetch_add(1, Ordering::Relaxed);
        // Clear the board's frame Arcs first so the worker drops the last reference to tiles.
        self.board.publish_frame(document, None);
        self.free(closed);
        if self.active == Some(document) {
            let next = self.documents.get(index).or_else(|| self.documents.last());
            self.active = next.map(|open| open.id);
        }
        self.publish_documents();
        self.publish_view();
        self.publish_commands();
        if let Some(active) = self.active {
            self.refresh(active);
        }
        Ok(())
    }

    fn trim_jobs(&mut self) {
        let ended = self
            .jobs
            .iter()
            .filter(|job| job.entry.state.ended())
            .count();
        let mut surplus = ended.saturating_sub(ENDED_JOBS_KEPT);
        self.jobs.retain(|job| {
            let dropped = surplus > 0 && job.entry.state.ended();
            surplus -= usize::from(dropped);
            !dropped
        });
    }

    pub(super) fn publish_documents(&self) {
        let documents = self
            .documents
            .iter()
            .map(|open| DocumentEntry {
                id: open.id,
                name: open.name.clone(),
                width: open.document.canvas().width(),
                height: open.document.canvas().height(),
            })
            .collect();
        let shown = self
            .documents
            .iter()
            .find(|open| Some(open.id) == self.active);
        let title = match shown {
            Some(open) => Message::WindowTitle {
                name: open.name.clone(),
            },
            None => Message::AppTitle {},
        };
        self.board.publish_documents(DocumentsState {
            documents,
            active: self.active,
            title: self.catalog.text(&title),
            app: self.catalog.text(&Message::AppTitle {}),
            empty: EmptyState {
                icon: "image".to_owned(),
                title: self.catalog.text(&Message::EmptyTitle {}),
                hint: self.catalog.text(&Message::EmptyHint {}),
            },
        });
        self.publish_status();
    }

    pub(super) fn publish_status(&self) {
        let shown = self
            .documents
            .iter()
            .find(|open| Some(open.id) == self.active);
        let zoom = shown.map(|open| ZoomEntry {
            document: open.id,
            percent: self.catalog.text(&Message::StatusZoom {
                percent: percent(open.view.zoom()),
            }),
            name: self.catalog.text(&Message::CommandViewZoom {}),
            items: menu::zoom_items(self.active, &self.catalog),
        });
        let size = shown.map(|open| {
            let canvas = open.document.canvas();
            self.catalog.text(&Message::StatusSize {
                width: canvas.width().to_string(),
                height: canvas.height().to_string(),
            })
        });
        let work = self
            .jobs
            .iter()
            .filter_map(|job| self.work(&job.entry))
            .collect();
        self.board.publish_status(StatusState { zoom, size, work });
    }

    fn work(&self, job: &JobEntry) -> Option<WorkEntry> {
        let (stage, progress) = match &job.state {
            JobState::Queued => (self.catalog.text(&Message::JobStageWaiting {}), None),
            JobState::Preparing { stage } => (stage.clone(), None),
            JobState::Running { stage, progress } => (stage.clone(), *progress),
            JobState::Cancelling => (self.catalog.text(&Message::JobStageStopping {}), None),
            JobState::Done | JobState::Failed { .. } | JobState::Cancelled => return None,
        };
        Some(WorkEntry {
            job: job.id,
            label: job.label.clone(),
            stage,
            progress,
            cancel: job
                .cancellable
                .then(|| self.catalog.text(&Message::CommandJobCancel {})),
        })
    }

    pub(super) fn publish_jobs(&self) {
        let jobs = self.jobs.iter().map(|job| job.entry.clone()).collect();
        self.board.publish_jobs(JobsState { jobs });
        self.publish_status();
    }
}

/// `zoom` as a whole percentage.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a zoom lies between Zoom::MIN and Zoom::MAX, 1% to 6400%"
)]
pub(super) fn percent(zoom: Zoom) -> Percent {
    Percent((zoom.factor() * 100.0).round_ties_even() as u32)
}
