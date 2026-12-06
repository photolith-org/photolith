// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The application's state and what each input does to it. Everything here
//! runs on the actor; anything slow is handed to the pool.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use photolith_document::Document;
use photolith_render::{
    Frame, FrameTile, GridId, Margins, Pyramid, RenderError, ScreenGrid, ScreenTile,
    ScreenTileCoord, Spot, StaleTile, View, ViewportSize, Zoom, produce,
};
use toml::Table;

use crate::actor::{Flow, Machine, Mailbox};
use crate::app::Setup;
use crate::appearance::{Mode, Tokens};
use crate::board::Board;
use crate::budget::{self, Budget, Reservation};
use crate::catalog::Catalog;
use crate::command::{
    COMMANDS, Command, Covered, Direction, DocumentId, Environment, FileToken, JobId, Needs,
    Position, Ticket, ZoomChange,
};
use crate::error::Error;
use crate::input::{InputEvent, KeyPress, Phase, Scroll, ScrollUnit};
use crate::layout;
use crate::menu;
use crate::open::{self, Ending, Loaded, Stage, render_error};
use crate::pool::{Pool, Urgency};
use crate::preferences::{PreferenceValue, Preferences, Refusal};
use crate::services::{Files, Store};
use crate::settings::{self, Found, PREFERENCES_FILE, STATE_FILE, Save, Saver, WORKSPACE_FILE};
use crate::text::Message;
use crate::toolbox::Toolbox;
use crate::topics::{
    CommandEntry, CommandsState, DocumentEntry, DocumentsState, EmptyState, JobEntry, JobKind,
    JobState, JobsState, NoticeEntry, NoticeId, NoticesState, Rejection, RejectionEntry,
    RejectionsState, ScrollSpan, StatusState, ViewEntry, ViewState, WorkEntry, ZoomEntry,
};
use crate::workspace::{self, Workspace};

/// How many ended jobs stay on the board, so that a user interface that
/// looks late still sees how they ended. Chosen; nothing depends on it.
const ENDED_JOBS_KEPT: usize = 8;

/// How many notices stay on the board. Chosen; nothing depends on it.
const NOTICES_KEPT: usize = 8;

/// What the actor is sent.
pub(crate) enum Input {
    /// A command from outside the core.
    Command { ticket: Ticket, command: Command },
    /// Input on a document's view.
    View {
        document: DocumentId,
        events: Vec<InputEvent>,
    },
    /// A key was pressed.
    Key(KeyPress),
    /// An open job reached a stage or advanced within it.
    JobAdvanced {
        job: JobId,
        stage: Stage,
        progress: Option<f64>,
    },
    /// An open job ended.
    Opened { job: JobId, ending: Ending },
    /// A screen tile was made, or could not be.
    TileMade {
        document: DocumentId,
        grid: GridId,
        coord: ScreenTileCoord,
        tile: Result<ScreenTile, RenderError>,
    },
    /// A settings file could not be written.
    NotSaved { detail: String },
    /// The app is closing.
    Stop,
}

/// A number field that is not finite or is out of range.
fn bad(field: &str) -> Rejection {
    Rejection::BadNumber {
        field: field.to_owned(),
    }
}

/// How many rejections stay on the board.
const REJECTIONS_KEPT: usize = 16;

/// How many earlier grids stay under the current one while it is made:
/// enough for a quick run of zoom steps to keep what each showed, past
/// which the base covers. Chosen.
const STALE_GRIDS: usize = 2;

/// What a view does when its viewport changes size.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    /// Keeps the whole canvas in view: a new document, or after Fit.
    Fit,
    /// Stays where the user put it.
    Free,
}

/// The screen tiles of one grid that the actor knows about.
struct Screen {
    id: GridId,
    shape: ScreenGrid,
    made: BTreeMap<ScreenTileCoord, ScreenTile>,
    asked: Vec<ScreenTileCoord>,
}

/// One open document and its tab.
struct Open {
    /// The grid now shown, read by queued tile tasks so that they skip
    /// their work once it is no longer wanted.
    shown: Arc<AtomicU64>,
    /// Given back to the budget when the document is freed.
    _memory: Reservation,
    id: DocumentId,
    file: FileToken,
    name: String,
    document: Document,
    pyramid: Arc<Pyramid>,
    view: View,
    screen: Screen,
    /// The whole canvas at a low resolution, made once, under every view.
    base: Screen,
    /// Grids of earlier zooms that showed something, the oldest first,
    /// shown stretched until the current one covers the view.
    stale: Vec<Screen>,
    /// What the view does when its viewport changes size.
    hold: Hold,
    /// Where the current drag was last, and the pinch's scale so far.
    dragged: Option<Position>,
    pinched: Option<f64>,
    /// Wheel notches not yet a whole step; fine wheels send fractions.
    notches: f64,
}

struct Job {
    entry: JobEntry,
    /// The messages behind the entry's texts, to say them again in another
    /// language: the label, and the stage or the reason for failing.
    label: Message,
    said: Option<Message>,
    file: FileToken,
    cancel: Arc<AtomicBool>,
}

/// The parts of the core the application is connected to.
pub(crate) struct Wiring {
    pub(crate) board: Arc<Board>,
    pub(crate) pool: Arc<Pool>,
    pub(crate) mailbox: Mailbox<Input>,
}

pub(crate) struct Application {
    board: Arc<Board>,
    pool: Arc<Pool>,
    mailbox: Mailbox<Input>,
    files: Arc<dyn Files>,
    store: Arc<dyn Store>,
    preferences: Preferences,
    preferences_saver: Saver,
    tokens: Tokens,
    /// The machine's memory in bytes.
    memory: u64,
    budget: Arc<Budget>,
    catalog: Catalog,
    /// The languages the catalog was chosen for.
    languages: Vec<String>,
    /// Which way the user's text runs.
    direction: Direction,
    /// Where the panels are.
    workspace: Workspace,
    /// The workspace file: where the panels are, and keys this build does
    /// not know.
    places: Table,
    places_saver: Saver,
    /// The state file: the dock's sizes, and keys this build does not know.
    state: Table,
    state_saver: Saver,
    /// Which tool is in use.
    toolbox: Toolbox,
    /// The system's own mode; matters under the system theme only.
    platform_dark: bool,
    log: String,
    next_id: u64,
    documents: Vec<Open>,
    active: Option<DocumentId>,
    jobs: Vec<Job>,
    /// The notices on the board, each with the message behind its text.
    notices: VecDeque<(NoticeEntry, Message)>,
    rejections: VecDeque<RejectionEntry>,
    /// The size of the last view the user interface reported, for the next
    /// document to fit into.
    viewport: ViewportSize,
    /// What floating bars cover in the views; a fit keeps clear of it.
    covered: Margins,
}

impl Application {
    /// Reads the settings from the store on the calling thread: small
    /// files, read once, before anything else happens.
    pub(crate) fn new(wiring: Wiring, setup: Setup) -> Self {
        let direction = setup.environment.direction;
        let platform_dark = setup.environment.dark;
        let languages = setup.environment.languages;
        let tags: Vec<&str> = languages.iter().map(String::as_str).collect();
        let catalog = Catalog::new(&tags);
        let (table, found) = settings::load(&*setup.store, &PREFERENCES_FILE);
        let preferences_saver = Saver::new(&PREFERENCES_FILE, &table, &found);
        let preferences = Preferences::from_table(table);
        let (places, places_found) = settings::load(&*setup.store, &WORKSPACE_FILE);
        let (state, state_found) = settings::load(&*setup.store, &STATE_FILE);
        let mut workspace = workspace::file::read(&places).unwrap_or_else(|problem| {
            log::warn!("a newer build's arrangement cannot be shown: {problem}");
            Workspace::default()
        });
        workspace::file::read_sizes(&mut workspace, &state);
        let budget = Budget::new(budget::share(setup.memory, preferences.memory_limit()));
        let mut application = Self {
            board: wiring.board,
            pool: wiring.pool,
            mailbox: wiring.mailbox,
            files: setup.files,
            store: setup.store,
            preferences,
            memory: setup.memory,
            budget,
            preferences_saver,
            tokens: Tokens::compiled(),
            catalog,
            languages,
            direction,
            workspace,
            places_saver: Saver::new(&WORKSPACE_FILE, &places, &places_found),
            places,
            state_saver: Saver::new(&STATE_FILE, &state, &state_found),
            state,
            toolbox: Toolbox::default(),
            platform_dark,
            log: setup.log,
            next_id: 1,
            documents: Vec::new(),
            active: None,
            jobs: Vec::new(),
            notices: VecDeque::new(),
            rejections: VecDeque::new(),
            viewport: ViewportSize {
                width: 0,
                height: 0,
            },
            covered: Margins::NONE,
        };
        application.publish_documents();
        application.publish_commands();
        application.publish_preferences();
        application.publish_layout();
        application.publish_tools();
        application.publish_appearance();
        for found in [found, places_found, state_found] {
            if let Found::Damaged { kept } = found {
                application.notify(&Error::SettingsDamaged { kept });
            }
        }
        application
    }

    fn set_preference(&mut self, key: &str, value: PreferenceValue) -> Result<(), Rejection> {
        let key = key.to_owned();
        let changed = self
            .preferences
            .set(&key, value)
            .map_err(|refusal| match refusal {
                Refusal::UnknownKey => Rejection::UnknownPreference { key: key.clone() },
                Refusal::OutOfRange => Rejection::BadPreferenceValue { key: key.clone() },
            })?;
        if changed {
            self.budget
                .set_limit(budget::share(self.memory, self.preferences.memory_limit()));
            self.publish_preferences();
            if key.starts_with("appearance.") {
                self.publish_appearance();
            }
            let save = self
                .preferences_saver
                .save(self.preferences.table(), &self.store);
            self.write(save);
        }
        Ok(())
    }

    fn publish_preferences(&self) {
        self.board.publish_preferences(self.preferences.state(
            &self.catalog,
            &self.tokens,
            self.platform(),
        ));
    }

    /// Does `save`, if there is one, on a worker, which reports back when
    /// it fails.
    fn write(&self, save: Option<Save>) {
        let Some(save) = save else {
            return;
        };
        let mailbox = self.mailbox.clone();
        self.pool.submit(Urgency::Background, move || {
            if let Err(detail) = save() {
                mailbox.deliver(Input::NotSaved { detail });
            }
        });
    }

    /// Does what `pressed` is for, as the command a click would send.
    fn key(&mut self, pressed: &KeyPress) {
        if let Some(tool) = self.toolbox.chosen_by(pressed)
            && let Err(rejection) = self.command(Command::ToolSelect { tool })
        {
            log::error!("a key chose a tool that cannot be used: {rejection:?}");
        }
    }

    fn not_saved(&mut self, detail: String) {
        let error = Error::NotSaved { detail };
        log::warn!("{error}");
        self.notify(&error);
    }

    fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn command(&mut self, command: Command) -> Result<(), Rejection> {
        match command {
            Command::DocumentOpen { file } => {
                self.open(file);
                Ok(())
            }
            Command::DocumentClose { document } => self.close(document),
            Command::DocumentActivate { document } => {
                self.find(document)?;
                self.activate(document);
                Ok(())
            }
            Command::ViewZoom {
                document,
                change,
                anchor,
            } => self.zoom(document, change, anchor),
            Command::ViewPan {
                document,
                right,
                down,
            } => {
                if !(right.is_finite() && down.is_finite()) {
                    return Err(bad("right, down"));
                }
                let view = self.find(document)?.view;
                self.move_view(document, view.panned(right, down))
            }
            Command::ViewScroll {
                document,
                across,
                down,
            } => {
                if !(across.is_finite() && down.is_finite()) {
                    return Err(bad("across, down"));
                }
                let view = self.find(document)?.view;
                self.move_view(document, view.scrolled_to(across, down))
            }
            Command::ViewFit { document } => {
                let open = self.find(document)?;
                let fitted =
                    View::fit_clear_of(open.document.canvas(), open.view.viewport(), self.covered);
                self.change_view(document, fitted, Hold::Fit)
            }
            Command::ViewActualSize { document } => {
                let view = self.find(document)?.view;
                self.change_view(
                    document,
                    view.zoomed(Zoom::ACTUAL, view.center()),
                    Hold::Free,
                )
            }
            Command::ViewResize {
                document,
                width,
                height,
            } => self.resize(document, ViewportSize { width, height }),
            Command::ViewCover { document, covered } => self.cover(document, covered),
            Command::JobCancel { job } => self.cancel(job),
            Command::PreferenceSet { key, value } => self.set_preference(&key, value),
            Command::EnvironmentChange { environment } => {
                let scale = environment.text_scale;
                if !(scale.is_finite() && scale > 0.0) {
                    return Err(bad("text_scale"));
                }
                self.environment(&environment);
                Ok(())
            }
            Command::DockSelect { panel } => self.arrange(|dock| dock.select(panel)),
            Command::DockCollapse { group, collapsed } => {
                self.arrange(|dock| dock.collapse(group, collapsed))
            }
            Command::DockFold { column, fold } => self.arrange(|dock| dock.fold(column, fold)),
            Command::DockLanes { lanes } => self.arrange(|dock| {
                dock.arrange_tools(lanes);
                Ok(())
            }),
            Command::DockResizeColumn { column, size } => {
                self.arrange(|dock| dock.resize_column(column, size))
            }
            Command::DockResizeGroup { group, size } => {
                self.arrange(|dock| dock.resize_group(group, size))
            }
            Command::DockMove { item, to } => self.arrange(|dock| dock.place(item, to)),
            Command::DockClose { panel } => self.change_dock(|dock| dock.close(panel)),
            Command::DockCloseGroup { group } => self.change_dock(|dock| dock.close_group(group)),
            Command::DockShow { panel } => self.change_dock(|dock| {
                dock.show(panel);
                Ok(())
            }),
            Command::DockReset => self.change_dock(|dock| {
                *dock = Workspace::default();
                Ok(())
            }),
            Command::ToolSelect { tool } => {
                self.toolbox.select(tool)?;
                self.publish_tools();
                Ok(())
            }
        }
    }

    /// Zooms a document's view by `change`, keeping the document point
    /// under `anchor`, or under the view's center, where it is.
    fn zoom(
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

    /// Takes a document's view to a new size; a fitted one stays fitted.
    fn resize(&mut self, document: DocumentId, size: ViewportSize) -> Result<(), Rejection> {
        let open = self.find(document)?;
        let view = match open.hold {
            Hold::Fit => View::fit_clear_of(open.document.canvas(), size, self.covered),
            Hold::Free => open.view.resized(size),
        };
        let hold = open.hold;
        self.viewport = size;
        self.change_view(document, view, hold)
    }

    /// Takes on what floating bars cover: a fitted view refits clear of
    /// it, and every view scrolls within what it leaves clear.
    fn cover(&mut self, document: DocumentId, covered: Covered) -> Result<(), Rejection> {
        let margins = Margins {
            top: covered.top,
            bottom: covered.bottom,
            left: covered.left,
            right: covered.right,
        };
        let open = self.find(document)?;
        // a fitted view fits again; any other keeps its canvas in sight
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

    fn find(&self, document: DocumentId) -> Result<&Open, Rejection> {
        let open = self.documents.iter().find(|open| open.id == document);
        open.ok_or(Rejection::UnknownDocument { document })
    }

    fn find_mut(&mut self, document: DocumentId) -> Option<&mut Open> {
        self.documents.iter_mut().find(|open| open.id == document)
    }

    fn open(&mut self, file: FileToken) {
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

    fn job_advanced(&mut self, job: JobId, stage: Stage, progress: Option<f64>) {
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

    fn opened(&mut self, job: JobId, ending: Ending) {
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

    fn cancel(&mut self, job: JobId) -> Result<(), Rejection> {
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

    /// Lets go of a large value on a worker: freeing gigabytes takes time
    /// the actor does not have.
    fn free<T: Send + 'static>(&self, value: T) {
        self.pool.submit(Urgency::Background, move || drop(value));
    }

    fn add(&mut self, file: FileToken, loaded: Loaded) -> DocumentId {
        let id = DocumentId(self.new_id());
        let view = View::fit_clear_of(loaded.document.canvas(), self.viewport, self.covered);
        let screen = Screen {
            id: GridId(self.new_id()),
            shape: view.grid(),
            made: BTreeMap::new(),
            asked: Vec::new(),
        };
        let base = Screen {
            id: GridId(self.new_id()),
            shape: ScreenGrid::base(loaded.document.canvas()),
            made: BTreeMap::new(),
            asked: Vec::new(),
        };
        self.make_base(id, &base, &loaded.pyramid);
        self.documents.push(Open {
            shown: Arc::new(AtomicU64::new(screen.id.0)),
            id,
            name: self.files.name(&file),
            file,
            document: loaded.document,
            pyramid: loaded.pyramid,
            _memory: loaded.memory,
            view,
            screen,
            base,
            stale: Vec::new(),
            hold: Hold::Fit,
            dragged: None,
            pinched: None,
            notches: 0.0,
        });
        self.publish_view();
        self.activate(id);
        id
    }

    /// Asks for every tile of `base`, which no zoom makes useless, after
    /// whatever is on screen.
    fn make_base(&self, document: DocumentId, base: &Screen, pyramid: &Arc<Pyramid>) {
        let checker = self.tokens.checker();
        for coord in base.shape.every() {
            let (pyramid, mailbox) = (Arc::clone(pyramid), self.mailbox.clone());
            let (grid, shape) = (base.id, base.shape);
            self.pool.submit(Urgency::Background, move || {
                let tile = produce(&*pyramid, &shape, coord, checker);
                mailbox.deliver(Input::TileMade {
                    document,
                    grid,
                    coord,
                    tile,
                });
            });
        }
    }

    fn activate(&mut self, document: DocumentId) {
        self.active = Some(document);
        self.publish_documents();
        self.publish_commands();
        self.refresh(document);
    }

    fn close(&mut self, document: DocumentId) -> Result<(), Rejection> {
        let index = self
            .documents
            .iter()
            .position(|open| open.id == document)
            .ok_or(Rejection::UnknownDocument { document })?;
        let closed = self.documents.remove(index);
        self.free(closed);
        self.board.publish_frame(document, None);
        if self.active == Some(document) {
            // The tab that takes the closed one's place, or else the one
            // before it.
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

    /// What input on a view means: a drag pans; a wheel steps the zoom at
    /// the pointer; a touchpad pans, or zooms with the primary modifier; a
    /// pinch zooms about its center.
    fn input(&mut self, document: DocumentId, events: &[InputEvent]) {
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
                    let factor = if phase == Phase::Begin {
                        1.0
                    } else {
                        scale / before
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

    /// Takes a document's view to where a pan, a scroll or input left it.
    /// One that did not move, as after a click, stays fitted if it was.
    fn move_view(&mut self, document: DocumentId, view: View) -> Result<(), Rejection> {
        let open = self.find(document)?;
        let hold = if open.view == view {
            open.hold
        } else {
            Hold::Free
        };
        self.change_view(document, view, hold)
    }

    fn change_view(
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
        // a pan moves the scroll bars; only a zoom changes the status
        if moved {
            self.publish_views();
        }
        if zoomed {
            self.publish_status();
        }
        self.refresh(document);
        Ok(())
    }

    /// Asks for the visible tiles that are missing and publishes what can be
    /// shown now. Only the active document's view is shown.
    fn refresh(&mut self, document: DocumentId) {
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
                    asked: Vec::new(),
                },
            );
            // The tiles shown so far stay under the new ones until those
            // cover the view; a grid that never showed anything is no help,
            // and past the last few the base covers enough.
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
        // Only what is in view is kept; panning back makes tiles again.
        open.screen.made.retain(|coord, _| visible.contains(coord));
        open.screen.asked.retain(|coord| visible.contains(coord));
        for &coord in &visible {
            if open.screen.made.contains_key(&coord) || open.screen.asked.contains(&coord) {
                continue;
            }
            open.screen.asked.push(coord);
            let pyramid = Arc::clone(&open.pyramid);
            let mailbox = self.mailbox.clone();
            let grid = open.screen.id;
            let shown = Arc::clone(&open.shown);
            let checker = self.tokens.checker();
            self.pool.submit(Urgency::Interactive, move || {
                // A newer zoom has made this tile useless.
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
        if visible
            .iter()
            .all(|coord| open.screen.made.contains_key(coord))
        {
            open.stale.clear();
        }
        let frame = frame(open, &visible);
        if used_id {
            self.next_id += 1;
        }
        self.board.publish_frame(document, Some(frame));
    }

    fn tile_made(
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
        } else {
            return;
        };
        screen.asked.retain(|asked| *asked != coord);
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

    fn notify(&mut self, error: &Error) {
        let id = NoticeId(self.new_id());
        let message = error.message(&self.log);
        let text = self.catalog.text(&message);
        self.notices.push_back((NoticeEntry { id, text }, message));
        while self.notices.len() > NOTICES_KEPT {
            self.notices.pop_front();
        }
        self.publish_notices();
    }

    fn reject(&mut self, ticket: Ticket, command: &str, rejection: Rejection) {
        log::warn!("`{command}` rejected: {rejection}");
        self.rejections.push_back(RejectionEntry {
            ticket,
            command: command.to_owned(),
            rejection,
        });
        while self.rejections.len() > REJECTIONS_KEPT {
            self.rejections.pop_front();
        }
        let rejections = self.rejections.iter().cloned().collect();
        self.board
            .publish_rejections(RejectionsState { rejections });
    }

    fn publish_notices(&self) {
        let notices = self
            .notices
            .iter()
            .map(|(entry, _)| entry.clone())
            .collect();
        self.board.publish_notices(NoticesState { notices });
    }

    /// Takes on the user's settings. A change of language says every
    /// published text again in the new language.
    fn environment(&mut self, environment: &Environment) {
        if environment.direction != self.direction {
            self.direction = environment.direction;
            self.publish_layout();
        }
        if environment.dark != self.platform_dark {
            self.platform_dark = environment.dark;
            self.publish_appearance();
            // the accents offered are in the shades for the mode in use
            self.publish_preferences();
        }
        if environment.languages == self.languages {
            return;
        }
        self.languages.clone_from(&environment.languages);
        let languages: Vec<&str> = self.languages.iter().map(String::as_str).collect();
        self.catalog = Catalog::new(&languages);
        for job in &mut self.jobs {
            job.entry.label = self.catalog.text(&job.label);
            let said = job.said.as_ref().map(|message| self.catalog.text(message));
            match (&mut job.entry.state, said) {
                (JobState::Preparing { stage } | JobState::Running { stage, .. }, Some(said)) => {
                    *stage = said;
                }
                (JobState::Failed { reason }, Some(said)) => *reason = said,
                _ => {}
            }
        }
        for (entry, message) in &mut self.notices {
            entry.text = self.catalog.text(message);
        }
        self.publish_documents();
        self.publish_jobs();
        self.publish_notices();
        self.publish_commands();
        self.publish_preferences();
        self.publish_layout();
        self.publish_tools();
    }

    /// The system's own mode.
    const fn platform(&self) -> Mode {
        if self.platform_dark {
            Mode::Dark
        } else {
            Mode::Light
        }
    }

    fn publish_appearance(&self) {
        let state = self.tokens.state(
            &self.preferences.theme(),
            &self.preferences.accent(),
            self.preferences.transparency(),
            self.platform(),
        );
        self.board.publish_appearance(state);
    }

    /// Changes how the dock stands, shows it and saves it.
    fn arrange(
        &mut self,
        change: impl FnOnce(&mut Workspace) -> Result<(), Rejection>,
    ) -> Result<(), Rejection> {
        change(&mut self.workspace)?;
        self.publish_layout();
        self.save_workspace();
        Ok(())
    }

    /// Saves where the panels are and the dock's sizes, each in its file.
    fn save_workspace(&mut self) {
        match workspace::file::write(&self.workspace, &mut self.places) {
            Ok(()) => {
                let save = self.places_saver.save(&self.places, &self.store);
                self.write(save);
            }
            Err(detail) => self.not_saved(detail),
        }
        workspace::file::write_sizes(&self.workspace, &mut self.state);
        let save = self.state_saver.save(&self.state, &self.store);
        self.write(save);
    }

    /// Changes which panels the dock holds, and shows the result: the dock
    /// and the Window menu's checks.
    fn change_dock(
        &mut self,
        change: impl FnOnce(&mut Workspace) -> Result<(), Rejection>,
    ) -> Result<(), Rejection> {
        self.arrange(change)?;
        self.publish_menu();
        Ok(())
    }

    fn publish_tools(&self) {
        self.board.publish_tools(self.toolbox.state(&self.catalog));
    }

    fn publish_layout(&self) {
        self.board.publish_layout(layout::desktop(
            &self.workspace,
            self.direction,
            &self.catalog,
        ));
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

    fn publish_documents(&self) {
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

    fn publish_menu(&self) {
        self.board
            .publish_menu(menu::menu(self.active, &self.workspace, &self.catalog));
    }

    /// The zoom and size of the document shown and the work in progress, as
    /// the status bar says them.
    fn publish_status(&self) {
        let shown = self
            .documents
            .iter()
            .find(|open| Some(open.id) == self.active);
        let zoom = shown.map(|open| ZoomEntry {
            document: open.id,
            percent: self.catalog.text(&Message::StatusZoom {
                percent: percent(open.view.zoom().factor()),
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

    /// A job as the status bar shows it; `None` once it has ended.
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

    /// Each view's zoom and its place over its canvas, and the status that
    /// says the zoom.
    fn publish_view(&self) {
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

    fn publish_jobs(&self) {
        let jobs = self.jobs.iter().map(|job| job.entry.clone()).collect();
        self.board.publish_jobs(JobsState { jobs });
        self.publish_status();
    }

    fn publish_commands(&self) {
        let cancellable = self.jobs.iter().any(|job| job.entry.cancellable);
        let commands = COMMANDS
            .iter()
            .map(|(id, name, needs)| CommandEntry {
                id: (*id).to_owned(),
                name: self.catalog.text(name),
                enabled: match needs {
                    Needs::Nothing => true,
                    Needs::Document => self.active.is_some(),
                    Needs::CancellableJob => cancellable,
                },
            })
            .collect();
        self.board.publish_commands(CommandsState { commands });
        self.publish_menu();
    }
}

/// A zoom factor as a whole percent for the status bar; never 0%, so 1%
/// shows as 1%.
fn percent(factor: f64) -> String {
    format!("{:.0}", (factor * 100.0).max(1.0))
}

/// Device pixels of touchpad scrolling that double or halve the zoom.
/// Chosen to feel like the platform's own image viewers.
const PIXELS_PER_DOUBLING: f64 = 200.0;

/// A scroll's effect on `view`. `notches` carries wheel fractions over.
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
        // each whole notch up is one stop in, down one stop out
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
        // content follows the fingers
        ScrollUnit::Surface => view.panned(-dx, -dy),
    }
}

/// What the presenter draws for `open` now: the tiles of the current grid
/// that are made, over those of earlier grids, over the base.
fn frame(open: &Open, visible: &[ScreenTileCoord]) -> Frame {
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
    let complete = visible
        .iter()
        .all(|coord| open.screen.made.contains_key(coord));
    Frame {
        grid: open.screen.id,
        tiles,
        base: stretched(&open.base),
        stale: open.stale.iter().flat_map(stretched).collect(),
        canvas: open.view.canvas_area(),
        complete,
    }
}

impl Machine for Application {
    type Input = Input;

    fn handle(&mut self, input: Input) -> Flow {
        match input {
            Input::Command { ticket, command } => {
                let id = command.id();
                if let Err(rejection) = self.command(command) {
                    self.reject(ticket, id, rejection);
                }
            }
            Input::View { document, events } => self.input(document, &events),
            Input::Key(pressed) => self.key(&pressed),
            Input::JobAdvanced {
                job,
                stage,
                progress,
            } => self.job_advanced(job, stage, progress),
            Input::Opened { job, ending } => self.opened(job, ending),
            Input::TileMade {
                document,
                grid,
                coord,
                tile,
            } => self.tile_made(document, grid, coord, tile),
            Input::NotSaved { detail } => self.not_saved(detail),
            Input::Stop => return Flow::Stop,
        }
        Flow::Continue
    }

    fn label(input: &Input) -> &'static str {
        match input {
            Input::Command { command, .. } => command.id(),
            Input::View { .. } => "view input",
            Input::Key(_) => "key",
            Input::JobAdvanced { .. } => "job advanced",
            Input::Opened { .. } => "opened",
            Input::TileMade { .. } => "tile made",
            Input::NotSaved { .. } => "not saved",
            Input::Stop => "stop",
        }
    }

    /// Pans of one view add up, a later size of one view replaces an
    /// earlier one, and pinch steps about one point multiply. Nothing else
    /// is merged: every other input means something on its own.
    fn merge(earlier: &mut Input, later: Input) -> Option<Input> {
        // input on one view joins up, in order
        if let (Input::View { document, events }, Input::View { document: same, .. }) =
            (&mut *earlier, &later)
            && document == same
        {
            if let Input::View { events: more, .. } = later {
                events.extend(more);
            }
            return None;
        }
        let (
            Input::Command { command: first, .. },
            Input::Command {
                command: second, ..
            },
        ) = (&mut *earlier, &later)
        else {
            return Some(later);
        };
        // a bad value is rejected on its own, under its own ticket
        let finite = |values: &[f64]| values.iter().all(|value| value.is_finite());
        match (first, second) {
            (
                Command::ViewPan {
                    document,
                    right,
                    down,
                },
                Command::ViewPan {
                    document: same,
                    right: more_right,
                    down: more_down,
                },
            ) if document == same && finite(&[*right, *down, *more_right, *more_down]) => {
                *right += more_right;
                *down += more_down;
                None
            }
            (
                Command::ViewResize {
                    document,
                    width,
                    height,
                },
                Command::ViewResize {
                    document: same,
                    width: new_width,
                    height: new_height,
                },
            ) if document == same => {
                *width = *new_width;
                *height = *new_height;
                None
            }
            (
                Command::ViewZoom {
                    document,
                    change: ZoomChange::Scale { factor },
                    anchor,
                },
                Command::ViewZoom {
                    document: same,
                    change: ZoomChange::Scale { factor: more },
                    anchor: same_anchor,
                },
            ) if document == same
                && anchor == same_anchor
                && finite(&[*factor, *more])
                && *factor > 0.0
                && *more > 0.0 =>
            {
                *factor *= more;
                None
            }
            _ => Some(later),
        }
    }

    fn crashed(&mut self, panic: &str) {
        self.notify(&Error::Defect {
            detail: panic.to_owned(),
        });
    }
}
