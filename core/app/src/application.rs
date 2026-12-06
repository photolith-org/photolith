// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The application's state and what each input does to it. Everything here
//! runs on the actor; anything slow is handed to the pool.

mod dock;
mod documents;
mod preferences;
mod views;

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64};

use photolith_document::Document;
use photolith_render::{
    GridId, Margins, Pyramid, RenderError, ScreenGrid, ScreenTile, ScreenTileCoord, View,
    ViewportSize, Zoom,
};
use toml::Table;

use crate::actor::{Flow, Machine, Mailbox};
use crate::app::Setup;
use crate::appearance::Tokens;
use crate::board::Board;
use crate::budget::{self, Budget, Reservation};
use crate::catalog::Catalog;
use crate::command::{
    COMMANDS, Command, Direction, DocumentId, FileToken, JobId, Needs, Position, Ticket, ZoomChange,
};
use crate::error::Error;
use crate::input::{InputEvent, KeyPress};
use crate::menu;
use crate::open::{Ending, Stage};
use crate::pool::{Pool, Urgency};
use crate::preferences::Preferences;
use crate::services::{Files, Store};
use crate::settings::{self, Found, PREFERENCES_FILE, STATE_FILE, Save, Saver, WORKSPACE_FILE};
use crate::text::Message;
use crate::toolbox::Toolbox;
use crate::topics::{
    CommandEntry, CommandsState, JobEntry, NoticeEntry, NoticeId, NoticesState, Rejection,
    RejectionEntry, RejectionsState,
};
use crate::workspace::{self, Workspace};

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
    /// The whole canvas very small and blurred, made once, which shows
    /// through the chrome with transparency effects on.
    glass: Screen,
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

    fn publish_menu(&self) {
        self.board
            .publish_menu(menu::menu(self.active, &self.workspace, &self.catalog));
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
