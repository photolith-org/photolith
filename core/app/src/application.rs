// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Actor state machine owning mutable application state; slow work runs on the pool.

mod dock;
mod documents;
mod preferences;
mod views;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use photolith_document::Document;
use photolith_render::{
    GridId, Pyramid, RenderError, ScreenGrid, ScreenTile, ScreenTileCoord, Spot, View,
    ViewportSize, Zoom,
};
use toml::Table;

use crate::actor::{Flow, Machine, Mailbox};
use crate::app::Setup;
use crate::appearance::{Contrast, Tokens};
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
    AboutInfo, CommandEntry, CommandsState, FilesToOpen, JobEntry, NoticeEntry, NoticeId,
    NoticesState, OpenedType, Rejection, RejectionEntry, RejectionsState, WindowGeometry,
    WindowState,
};
use crate::workspace::{self, Workspace};
use views::Pace;

/// Notices kept on the board. Chosen; nothing depends on it.
const NOTICES_KEPT: usize = 8;

pub(crate) enum Input {
    Command {
        ticket: Ticket,
        command: Command,
    },
    View {
        document: DocumentId,
        events: Vec<InputEvent>,
    },
    Key(KeyPress),
    JobAdvanced {
        job: JobId,
        stage: Stage,
        progress: Option<f64>,
    },
    Opened {
        job: JobId,
        ending: Ending,
    },
    TileMade {
        document: DocumentId,
        grid: GridId,
        coord: ScreenTileCoord,
        tile: Result<ScreenTile, RenderError>,
    },
    NotSaved {
        detail: String,
    },
    Stop,
}

fn opened_type(file: photolith_codecs::FileType) -> OpenedType {
    OpenedType {
        media: file.media.to_owned(),
        extensions: file.extensions.iter().map(|&it| it.to_owned()).collect(),
    }
}

fn bad(field: &str) -> Rejection {
    Rejection::BadNumber {
        field: field.to_owned(),
    }
}

const REJECTIONS_KEPT: usize = 16;

/// Viewport resize policy: Fit re-fits the canvas; Free preserves the user's zoom/pan.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    Fit,
    Free,
}

/// A grid's tiles made so far, and those asked of the pool.
struct Screen {
    id: GridId,
    shape: ScreenGrid,
    made: BTreeMap<ScreenTileCoord, ScreenTile>,
    asked: BTreeSet<ScreenTileCoord>,
}

impl Screen {
    /// Grid `shape` named `id`, empty.
    fn new(id: GridId, shape: ScreenGrid) -> Self {
        Self {
            id,
            shape,
            made: BTreeMap::new(),
            asked: BTreeSet::new(),
        }
    }
}

/// Reduced levels finer than the base, kept across gestures; least recently shown tiles go first.
#[derive(Default)]
struct Levels {
    /// By level.
    grids: BTreeMap<u32, Screen>,
    /// The frame that last showed each tile, or counted it as made ahead, counted by `frames`.
    shown: BTreeMap<(u32, ScreenTileCoord), u64>,
    frames: u64,
}

/// How the view's zoom is moving.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    /// Still: the view wants its zoom's grid.
    Still,
    /// Zooming: `level` shows until `until` or the gesture's end; tiles made nearest `focus` first.
    Moving {
        until: Duration,
        level: u32,
        focus: Spot,
    },
}

/// A document in their order, from the moment it starts to open.
struct Listed {
    id: DocumentId,
    file: FileToken,
    name: String,
    /// Until it is open.
    opening: Option<Opening>,
}

#[derive(Clone, Copy)]
struct Opening {
    job: JobId,
    /// The document that was in front, which comes back if this one does not open.
    from: Option<DocumentId>,
}

/// An open document: its pixels, and how its view shows them.
struct Open {
    /// Generation of the tiles wanted now; workers skip tasks of an earlier one.
    generation: Arc<AtomicU64>,
    /// The grid the generation is for.
    targeted: Option<GridId>,
    /// Releases memory budget on drop.
    _memory: Reservation,
    id: DocumentId,
    document: Document,
    pyramid: Arc<Pyramid>,
    view: View,
    /// Device pixels per device-independent pixel where the view shows.
    scale: f64,
    /// Drawn under every other layer, made once.
    base: Screen,
    levels: Levels,
    /// The exact grid of the view's zoom, made once still below 100%.
    exact: Option<Screen>,
    /// The previous exact grid, standing in while a new one is made.
    earlier: Option<Screen>,
    motion: Motion,
    hold: Hold,
    dragged: Option<Position>,
    /// The zoom factor a pinch started from: its scale multiplies it.
    pinch: Option<f64>,
    /// The part of a wheel notch Shift has not yet turned into a zoom stop.
    notches: f64,
    /// When the last zoom step came.
    stepped: Option<Duration>,
    /// Rebuild the frame at the next flush.
    dirty: bool,
}

struct Job {
    entry: JobEntry,
    /// Retained message keys so live jobs can be re-localized on language change.
    label: Message,
    said: Option<Message>,
    started: Duration,
    /// Whether it has run long enough to show.
    shown: bool,
    cancel: Arc<AtomicBool>,
}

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
    memory: u64,
    budget: Arc<Budget>,
    catalog: Catalog,
    languages: Vec<String>,
    direction: Direction,
    workspace: Workspace,
    places: Table,
    places_saver: Saver,
    state: Table,
    state_saver: Saver,
    window: WindowGeometry,
    toolbox: Toolbox,
    platform_dark: bool,
    contrast: Contrast,
    log: String,
    next_id: u64,
    /// The documents in their order.
    listed: Vec<Listed>,
    /// Those of them that are open.
    documents: Vec<Open>,
    /// The one in front.
    active: Option<DocumentId>,
    jobs: Vec<Job>,
    notices: VecDeque<(NoticeEntry, Message)>,
    rejections: VecDeque<RejectionEntry>,
    /// The last size and scale a view had, for one that has not said its own.
    viewport: ViewportSize,
    scale: f64,
    /// Clock time of the input or wake being handled.
    now: Duration,
}

/// Whether `scale` is one a display can have.
fn usable(scale: f64) -> bool {
    scale.is_finite() && scale > 0.0
}

impl Application {
    /// Loads small config/state TOML files once on startup before the actor loop runs.
    pub(crate) fn new(wiring: Wiring, setup: Setup) -> Self {
        let direction = setup.environment.direction;
        let platform_dark = setup.environment.dark;
        let contrast = Contrast::from(&setup.environment);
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
        let window = settings::read_window(&state);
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
            window,
            toolbox: Toolbox::default(),
            platform_dark,
            contrast,
            log: setup.log,
            next_id: 1,
            listed: Vec::new(),
            documents: Vec::new(),
            active: None,
            jobs: Vec::new(),
            notices: VecDeque::new(),
            rejections: VecDeque::new(),
            viewport: ViewportSize {
                width: 0,
                height: 0,
            },
            scale: 1.0,
            now: Duration::ZERO,
        };
        application.publish_documents();
        application.publish_commands();
        application.publish_preferences();
        application.publish_layout();
        application.publish_tools();
        application.publish_appearance();
        application.publish_window();
        for found in [found, places_found, state_found] {
            if let Found::Damaged { kept } = found {
                application.notify(&Error::SettingsDamaged { kept });
            }
        }
        application
    }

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

    #[expect(clippy::too_many_lines, reason = "one arm for each command")]
    fn command(&mut self, command: Command) -> Result<(), Rejection> {
        match command {
            Command::DocumentOpen { file } => {
                self.open(file);
                Ok(())
            }
            Command::DocumentClose { document } => self.close(document),
            Command::DocumentActivate { document } => {
                self.place(document)?;
                self.activate(document);
                Ok(())
            }
            Command::DocumentMove { document, index } => self.move_document(document, index),
            Command::ViewZoom {
                document,
                change,
                anchor,
            } => self.zoom(document, change, anchor),
            Command::ViewPan {
                document,
                right,
                down,
            } => self.pan(document, right, down),
            Command::ViewScroll {
                document,
                across,
                down,
            } => self.scroll(document, across, down),
            Command::ViewStep {
                document,
                toward,
                size,
            } => self.step(document, toward, size),
            Command::ViewCorner { document, corner } => self.corner(document, corner),
            Command::ViewFit { document } => {
                let open = self.find(document)?;
                let fitted = View::fit(open.document.canvas(), open.view.viewport());
                self.change_view(document, fitted, Hold::Fit, Some(Pace::Jump))
            }
            Command::ViewActualSize { document } => {
                let view = self.find(document)?.view;
                self.change_view(
                    document,
                    view.zoomed(Zoom::ACTUAL, view.center()),
                    Hold::Free,
                    Some(Pace::Jump),
                )
            }
            Command::ViewResize {
                document,
                width,
                height,
                scale,
            } => {
                if !usable(scale) {
                    return Err(bad("scale"));
                }
                self.resize(document, ViewportSize { width, height }, scale)
            }
            Command::JobCancel { job } => self.cancel(job),
            Command::PreferenceSet { key, value } => self.set_preference(&key, value),
            Command::EnvironmentChange { environment } => {
                self.environment(&environment);
                Ok(())
            }
            Command::WindowGeometry {
                width,
                height,
                maximized,
            } => self.set_window_geometry(width, height, maximized),
            Command::ToolSelect { tool } => {
                self.toolbox.select(tool)?;
                self.publish_tools();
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
            Command::DockResizeColumn { size: 0, .. }
            | Command::DockResizeGroup { size: 0, .. } => Err(bad("size")),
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
        }
    }

    fn notify(&mut self, error: &Error) {
        let id = NoticeId(self.new_id());
        let kind = error.kind();
        let message = error.message(&self.log);
        let text = self.catalog.text(&message);
        self.notices
            .push_back((NoticeEntry { id, kind, text }, message));
        while self.notices.len() > NOTICES_KEPT {
            self.notices.pop_front();
        }
        self.publish_notices();
    }

    fn set_window_geometry(
        &mut self,
        width: u16,
        height: u16,
        maximized: bool,
    ) -> Result<(), Rejection> {
        if width == 0 || height == 0 {
            return Err(bad("width, height"));
        }
        let geometry = WindowGeometry {
            width,
            height,
            maximized,
        };
        if self.window != geometry {
            self.window = geometry;
            settings::write_window(geometry, &mut self.state);
            let save = self.state_saver.save(&self.state, &self.store);
            self.write(save);
            self.publish_window();
        }
        Ok(())
    }

    pub(super) fn publish_window(&self) {
        self.board.publish_window(WindowState {
            geometry: self.window,
            about: AboutInfo {
                name: self.catalog.text(&Message::AppTitle {}),
                version: env!("CARGO_PKG_VERSION").to_owned(),
                developer: self.catalog.text(&Message::AboutDeveloper {}),
                website: env!("CARGO_PKG_REPOSITORY").to_owned(),
                issues: concat!(env!("CARGO_PKG_REPOSITORY"), "/issues").to_owned(),
                copyright: self.catalog.text(&Message::AboutCopyright {}),
            },
            opening: FilesToOpen {
                title: self.catalog.text(&Message::OpenTitle {}),
                supported: self.catalog.text(&Message::OpenSupported {}),
                all: self.catalog.text(&Message::OpenAll {}),
                drop: self.catalog.text(&Message::OpenDrop {}),
                types: photolith_codecs::file_types().map(opened_type).collect(),
            },
        });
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
            .publish_menu(menu::menu(self.front(), &self.workspace, &self.catalog));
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
                    Needs::View => self.shown().is_some(),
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

    fn handle(&mut self, input: Input, now: Duration) -> Flow {
        self.now = now;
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
            Input::Stop => {
                // so that quitting does not wait for what they read
                for job in &self.jobs {
                    job.cancel.store(true, Ordering::Relaxed);
                }
                return Flow::Stop;
            }
        }
        Flow::Continue
    }

    fn due(&self) -> Option<Duration> {
        let views = self.documents.iter().filter_map(Open::due);
        views.chain(self.jobs.iter().filter_map(Job::due)).min()
    }

    fn wake(&mut self, now: Duration) -> Flow {
        self.now = now;
        self.settle_due();
        self.show_due();
        Flow::Continue
    }

    fn flush(&mut self) {
        self.publish_frames();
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

    /// Coalesce adjacent high-frequency view commands; invalid numbers stay separate so each rejects
    /// under its own ticket.
    fn merge(earlier: &mut Input, later: Input) -> Option<Input> {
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
        if merge_command(first, second) {
            None
        } else {
            Some(later)
        }
    }

    fn crashed(&mut self, panic: &str) {
        self.notify(&Error::Defect {
            detail: panic.to_owned(),
        });
    }
}

fn merge_command(first: &mut Command, second: &Command) -> bool {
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
            true
        }
        (
            Command::ViewScroll {
                document,
                across,
                down,
            },
            Command::ViewScroll {
                document: same,
                across: new_across,
                down: new_down,
            },
        ) if document == same && finite(&[*across, *down, *new_across, *new_down]) => {
            *across = *new_across;
            *down = *new_down;
            true
        }
        (
            Command::ViewResize {
                document,
                width,
                height,
                scale,
            },
            Command::ViewResize {
                document: same,
                width: new_width,
                height: new_height,
                scale: new_scale,
            },
        ) if document == same && usable(*scale) && usable(*new_scale) => {
            *width = *new_width;
            *height = *new_height;
            *scale = *new_scale;
            true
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
            true
        }
        (
            Command::WindowGeometry {
                width,
                height,
                maximized,
            },
            Command::WindowGeometry {
                width: new_width,
                height: new_height,
                maximized: new_maximized,
            },
        ) if *width > 0 && *height > 0 && *new_width > 0 && *new_height > 0 => {
            *width = *new_width;
            *height = *new_height;
            *maximized = *new_maximized;
            true
        }
        _ => false,
    }
}
