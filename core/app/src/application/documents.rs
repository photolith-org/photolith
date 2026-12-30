// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Documents and their order, the jobs that open them, and what the interface shows of both.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use photolith_render::{GridId, Pyramid, ScreenGrid, View, Zoom, produce};

use super::{Application, Hold, Input, Job, Levels, Listed, Motion, Open, Opening, Screen};
use crate::command::{DocumentId, FileToken, JobId};
use crate::error::Error;
use crate::menu::{self, Front};
use crate::open::{self, Ending, Loaded, Stage};
use crate::panics::caught;
use crate::pool::Urgency;
use crate::text::{Message, Percent};
use crate::topics::{
    DocumentEntry, DocumentsState, EmptyState, JobEntry, JobKind, JobState, JobsState, Rejection,
    StatusState, WorkEntry, ZoomEntry,
};

/// Ended jobs kept so a UI that looks late still sees how they ended. Chosen; nothing
/// depends on it.
const ENDED_JOBS_KEPT: usize = 8;

/// How long work runs before it shows. Chosen: a spinner that is gone at once only disturbs.
const WORTH_SHOWING: Duration = Duration::from_secs(1);

impl Job {
    /// When it is to show, if it does not yet.
    pub(super) fn due(&self) -> Option<Duration> {
        let waits = !self.shown && !self.entry.state.ended();
        waits.then(|| self.started + WORTH_SHOWING)
    }
}

impl Application {
    pub(super) fn find(&self, document: DocumentId) -> Result<&Open, Rejection> {
        let open = self.documents.iter().find(|open| open.id == document);
        open.ok_or(Rejection::UnknownDocument { document })
    }

    pub(super) fn find_mut(&mut self, document: DocumentId) -> Option<&mut Open> {
        self.documents.iter_mut().find(|open| open.id == document)
    }

    /// The place of a document in their order.
    pub(super) fn place(&self, document: DocumentId) -> Result<usize, Rejection> {
        let place = self.listed.iter().position(|one| one.id == document);
        place.ok_or(Rejection::UnknownDocument { document })
    }

    /// The document in front, once it is open.
    pub(super) fn shown(&self) -> Option<&Open> {
        self.active.and_then(|active| self.find(active).ok())
    }

    pub(super) fn front(&self) -> Front {
        Front {
            document: self.active,
            open: self.shown().map(|open| open.id),
        }
    }

    /// Whether the opening of `one` was cancelled and only has to end.
    fn given_up(&self, one: &Listed) -> bool {
        let Some(Opening { job, .. }) = one.opening else {
            return false;
        };
        let mut jobs = self.jobs.iter();
        jobs.any(|known| known.entry.id == job && known.entry.state == JobState::Cancelling)
    }

    pub(super) fn open(&mut self, file: FileToken) {
        let mut listed = self.listed.iter();
        if let Some(one) = listed.find(|one| one.file == file && !self.given_up(one)) {
            self.activate(one.id);
            return;
        }
        let (document, job) = (DocumentId(self.new_id()), JobId(self.new_id()));
        let name = self.files.name(&file);
        let label = Message::JobOpen { name: name.clone() };
        self.listed.push(Listed {
            id: document,
            file: file.clone(),
            name,
            opening: Some(Opening {
                job,
                from: self.active,
            }),
        });
        let cancel = Arc::new(AtomicBool::new(false));
        self.jobs.push(Job {
            entry: JobEntry {
                id: job,
                kind: JobKind::Open,
                label: self.catalog.text(&label),
                state: JobState::Queued,
                document: Some(document),
                cancellable: true,
            },
            label,
            said: None,
            started: self.now,
            shown: false,
            cancel: Arc::clone(&cancel),
        });
        self.publish_jobs();
        self.activate(document);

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
            let ending = caught(|| open::open(&*files, &file, &budget, &cancel, &mut report));
            let ending = ending.unwrap_or_else(|detail| Ending::Failed(Error::Defect { detail }));
            mailbox.deliver(Input::Opened { job, ending });
        });
    }

    /// Shows the jobs that have run long enough.
    pub(super) fn show_due(&mut self) {
        let mut shown = false;
        for job in &mut self.jobs {
            if job.due().is_some_and(|due| due <= self.now) {
                job.shown = true;
                shown = true;
            }
        }
        if shown {
            self.publish_documents();
        }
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
        let shown = job.shown;
        job.entry.state = match progress {
            None => JobState::Preparing { stage },
            Some(progress) => JobState::Running {
                stage,
                progress: Some(progress),
            },
        };
        self.publish_jobs();
        if shown {
            self.publish_documents();
        }
    }

    pub(super) fn opened(&mut self, job: JobId, ending: Ending) {
        let Some(index) = self.jobs.iter().position(|known| known.entry.id == job) else {
            return;
        };
        let cancelled = self.jobs[index].cancel.load(Ordering::Relaxed);
        let document = self.jobs[index].entry.document;
        let state = match ending {
            Ending::Loaded(loaded) if cancelled => {
                self.free(loaded);
                JobState::Cancelled
            }
            Ending::Loaded(loaded) => {
                if let Some(document) = document {
                    self.show(document, *loaded);
                }
                JobState::Done
            }
            Ending::Cancelled => JobState::Cancelled,
            Ending::Failed(_) if cancelled => JobState::Cancelled,
            Ending::Failed(error) => {
                log::warn!("opening failed: {error}");
                let message = error.message(&self.log);
                let reason = self.catalog.text(&message);
                self.jobs[index].said = Some(message);
                self.notify(&error);
                JobState::Failed { reason }
            }
        };
        if state != JobState::Done
            && let Some(place) = document.and_then(|document| self.place(document).ok())
        {
            self.unlist(place);
        }
        let job = &mut self.jobs[index].entry;
        job.state = state;
        job.cancellable = false;
        self.trim_jobs();
        self.publish_jobs();
        self.publish_documents();
        self.publish_view();
        self.publish_commands();
        if let Some(active) = self.active {
            self.refresh(active);
        }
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
            self.publish_documents();
            self.publish_commands();
        }
        Ok(())
    }

    /// Offload large drops to a worker so freeing gigabytes never stalls the actor.
    pub(super) fn free<T: Send + 'static>(&self, value: T) {
        self.pool.submit(Urgency::Background, move || drop(value));
    }

    /// Fills the one of `id` with its image.
    fn show(&mut self, id: DocumentId, loaded: Loaded) {
        if let Some(one) = self.listed.iter_mut().find(|one| one.id == id) {
            one.opening = None;
        }
        let canvas = loaded.document.canvas();
        let view = View::fit(canvas, self.viewport);
        let base = Screen::new(GridId(self.new_id()), ScreenGrid::base(canvas));
        self.make_base(id, &base, &loaded.pyramid);
        self.documents.push(Open {
            generation: Arc::new(AtomicU64::new(0)),
            targeted: None,
            id,
            document: loaded.document,
            pyramid: loaded.pyramid,
            _memory: loaded.memory,
            view,
            scale: self.scale,
            base,
            levels: Levels::default(),
            exact: None,
            earlier: None,
            motion: Motion::Still,
            hold: Hold::Fit,
            dragged: None,
            pinch: None,
            notches: 0.0,
            stepped: None,
            dirty: true,
        });
    }

    /// Interactive: the base lies under every zoom, and is a small image's grid from 100% up.
    fn make_base(&self, document: DocumentId, base: &Screen, pyramid: &Arc<Pyramid>) {
        for coord in base.shape.every() {
            let (pyramid, mailbox) = (Arc::clone(pyramid), self.mailbox.clone());
            let (grid, shape) = (base.id, base.shape);
            self.pool.submit(Urgency::Interactive, move || {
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

    pub(super) fn activate(&mut self, document: DocumentId) {
        let left = self.active.filter(|&active| active != document);
        if let Some(open) = left.and_then(|left| self.find_mut(left)) {
            let dropped = open.leave();
            self.free(dropped);
        }
        self.active = Some(document);
        self.publish_documents();
        self.publish_commands();
        self.refresh(document);
    }

    pub(super) fn close(&mut self, document: DocumentId) -> Result<(), Rejection> {
        let place = self.place(document)?;
        if let Some(Opening { job, .. }) = self.listed[place].opening {
            self.cancel(job)?;
        }
        self.unlist(place);
        if let Some(index) = self.documents.iter().position(|open| open.id == document) {
            let closed = self.documents.swap_remove(index);
            closed.generation.fetch_add(1, Ordering::Relaxed);
            // Clear the board's frame Arcs first so the worker drops the last reference to tiles.
            self.board.publish_frame(document, None);
            self.free(closed);
        }
        self.publish_documents();
        self.publish_view();
        self.publish_commands();
        if let Some(active) = self.active {
            self.refresh(active);
        }
        Ok(())
    }

    /// Takes the one at `place` away. From the front, it gives way to the document that was there
    /// before it, if it was still opening, or to the next.
    fn unlist(&mut self, place: usize) {
        let one = self.listed.remove(place);
        if self.active == Some(one.id) {
            let before = one.opening.and_then(|opening| opening.from);
            let before = before.filter(|from| self.place(*from).is_ok());
            let next = self.listed.get(place).or_else(|| self.listed.last());
            self.active = before.or(next.map(|one| one.id));
        }
    }

    pub(super) fn move_document(
        &mut self,
        document: DocumentId,
        index: usize,
    ) -> Result<(), Rejection> {
        let current = self.place(document)?;
        let target = index.min(self.listed.len() - 1);
        if current != target {
            let moved = self.listed.remove(current);
            self.listed.insert(target, moved);
            self.publish_documents();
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
            .listed
            .iter()
            .map(|one| {
                let open = self.find(one.id).ok();
                let on = Front {
                    document: Some(one.id),
                    open: open.map(|open| open.id),
                };
                DocumentEntry {
                    id: one.id,
                    name: one.name.clone(),
                    size: open.map(|open| {
                        let canvas = open.document.canvas();
                        (canvas.width(), canvas.height())
                    }),
                    work: self.work(one.id),
                    menu: menu::document_items(on, &self.catalog),
                }
            })
            .collect();
        let front = self.front();
        let title = match self
            .listed
            .iter()
            .find(|one| Some(one.id) == front.document)
        {
            Some(one) => Message::WindowTitle {
                name: one.name.clone(),
            },
            None => Message::AppTitle {},
        };
        self.board.publish_documents(DocumentsState {
            documents,
            active: front.document,
            title: self.catalog.text(&title),
            app: self.catalog.text(&Message::AppTitle {}),
            empty: EmptyState {
                icon: "image".to_owned(),
                title: self.catalog.text(&Message::EmptyTitle {}),
                hint: self.catalog.text(&Message::EmptyHint {}),
                actions: menu::empty_items(&self.catalog),
            },
        });
        self.publish_status();
    }

    pub(super) fn publish_status(&self) {
        let shown = self.shown();
        let zoom = shown.map(|open| ZoomEntry {
            document: open.id,
            percent: self.catalog.text(&Message::StatusZoom {
                percent: percent(open.view.zoom()),
            }),
            name: self.catalog.text(&Message::CommandViewZoom {}),
            items: menu::zoom_items(self.front(), &self.catalog),
        });
        let size = shown.map(|open| {
            let canvas = open.document.canvas();
            self.catalog.text(&Message::StatusSize {
                width: canvas.width().to_string(),
                height: canvas.height().to_string(),
            })
        });
        self.board.publish_status(StatusState {
            name: self.catalog.text(&Message::RegionStatus {}),
            zoom,
            size,
        });
    }

    /// The job that works on `document`, once it has run long enough to show.
    fn work(&self, document: DocumentId) -> Option<WorkEntry> {
        let jobs = self.jobs.iter().filter(|job| job.shown);
        let mut jobs = jobs.map(|job| &job.entry);
        let job = jobs.find(|job| job.document == Some(document) && !job.state.ended())?;
        let waiting = |message| (self.catalog.text(&message), None);
        let (stage, progress) = match &job.state {
            JobState::Preparing { stage } => (stage.clone(), None),
            JobState::Running { stage, progress } => (stage.clone(), *progress),
            JobState::Cancelling => waiting(Message::JobStageStopping {}),
            JobState::Queued | JobState::Done | JobState::Failed { .. } | JobState::Cancelled => {
                waiting(Message::JobStageWaiting {})
            }
        };
        Some(WorkEntry {
            label: job.label.clone(),
            stage,
            progress,
        })
    }

    pub(super) fn publish_jobs(&self) {
        let jobs = self.jobs.iter().map(|job| job.entry.clone()).collect();
        self.board.publish_jobs(JobsState { jobs });
    }
}

/// `zoom` as a percentage, rounded to hundredths of a percent.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a zoom lies between Zoom::MIN and Zoom::MAX, 1% to 6400%"
)]
pub(super) fn percent(zoom: Zoom) -> Percent {
    Percent {
        hundredths: (zoom.factor() * 10_000.0).round_ties_even() as u32,
    }
}
