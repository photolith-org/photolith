// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! End-to-end tests for opening documents, viewing, gestures, memory budget, and status.

#![expect(clippy::unwrap_used, reason = "a panic fails the test")]

use std::sync::{Arc, Mutex};

use photolith_app::memory::{MemoryFiles, MemoryStore};
use photolith_app::{
    App, Change, Command, DocumentId, Environment, FileToken, JobState, Position, Setup, Step,
    Stepper, SystemClock, Topic, ZoomChange,
};

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let pixels: Vec<u8> = (0..width * height)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    bytes
}

struct Scenario {
    app: App,
    stepper: Stepper,
    changes: Arc<Mutex<Vec<Change>>>,
}

impl Scenario {
    fn new() -> Self {
        let files = MemoryFiles::default();
        files.insert("/pictures/wide.png", png(700, 300));
        files.insert("/pictures/small.png", png(20, 10));
        let mut damaged = png(20, 10);
        damaged.truncate(damaged.len() - 30);
        files.insert("/pictures/damaged.png", damaged);
        files.insert("/pictures/notes.txt", b"not an image".to_vec());

        let changes = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&changes);
        let (app, stepper) = App::stepped(Setup {
            files: Arc::new(files),
            store: Arc::new(MemoryStore::default()),
            clock: Arc::new(SystemClock::new()),
            memory: 8 << 30,
            environment: Environment::default(),
            log: "/logs/photolith.log".to_owned(),
            signal: Arc::new(move |change| seen.lock().unwrap().push(change)),
        });
        Self {
            app,
            stepper,
            changes,
        }
    }

    fn send(&self, command: Command) {
        self.app.send(command).unwrap();
    }

    fn settle(&mut self) {
        while self.stepper.step() == Step::Worked {}
    }

    fn open(&mut self, path: &str) {
        self.send(Command::DocumentOpen {
            file: FileToken(path.to_owned()),
        });
        self.settle();
    }

    fn active(&self) -> DocumentId {
        self.app.board().documents().state.active.unwrap()
    }

    fn last_job(&self) -> JobState {
        self.app
            .board()
            .jobs()
            .state
            .jobs
            .last()
            .unwrap()
            .state
            .clone()
    }

    fn notice_ids(&self) -> Vec<String> {
        let notices = self.app.board().notices().state;
        notices
            .notices
            .iter()
            .map(|notice| notice.text.id().to_owned())
            .collect()
    }

    fn zoom(&self) -> f64 {
        self.app
            .board()
            .view()
            .state
            .views
            .iter()
            .find(|view| view.document == self.active())
            .unwrap()
            .zoom
    }
}

#[test]
fn an_opened_image_becomes_the_active_document_and_fills_its_view() {
    let mut scenario = Scenario::new();
    let document = DocumentId(0);
    assert!(scenario.app.board().frame(document).is_none());
    scenario.open("/pictures/wide.png");

    let documents = scenario.app.board().documents().state;
    assert_eq!(documents.documents.len(), 1);
    let entry = &documents.documents[0];
    assert_eq!(
        (entry.name.as_str(), entry.width, entry.height),
        ("wide.png", 700, 300)
    );
    assert_eq!(documents.active, Some(entry.id));
    assert_eq!(scenario.last_job(), JobState::Done);

    scenario.send(Command::ViewResize {
        document: entry.id,
        width: 500,
        height: 400,
    });
    scenario.settle();
    // 700 pixels fit into 500 at five sevenths; the view needs two tiles
    // across and one down.
    let frame = scenario.app.board().frame(entry.id).unwrap();
    assert!(frame.stale.is_empty());
    assert_eq!(frame.tiles.len(), 2);
    let changes = scenario.changes.lock().unwrap();
    assert!(changes.contains(&Change::Topic(Topic::Documents)));
    assert!(changes.contains(&Change::Frame(entry.id)));
}

#[test]
fn the_commands_that_need_a_document_are_enabled_once_one_is_open() {
    let mut scenario = Scenario::new();
    let enabled = |scenario: &Scenario, id: &str| {
        let commands = scenario.app.board().commands().state;
        commands
            .commands
            .iter()
            .find(|command| command.id == id)
            .unwrap()
            .enabled
    };
    assert!(enabled(&scenario, "document.open"));
    assert!(!enabled(&scenario, "view.fit"));
    scenario.open("/pictures/small.png");
    assert!(enabled(&scenario, "view.fit"));
    assert!(!enabled(&scenario, "job.cancel"));

    let commands = scenario.app.board().commands().state;
    let fit = commands
        .commands
        .iter()
        .find(|command| command.id == "view.fit")
        .unwrap();
    assert_eq!(fit.name.as_str(), "Fit on Screen");
}

#[test]
fn a_damaged_file_fails_with_a_notice_and_opens_nothing() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/damaged.png");
    assert!(scenario.app.board().documents().state.documents.is_empty());
    assert!(matches!(scenario.last_job(), JobState::Failed { .. }));
    assert_eq!(scenario.notice_ids(), ["error-damaged"]);
}

#[test]
fn a_file_that_is_not_an_image_or_cannot_be_read_says_so() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/notes.txt");
    scenario.open("/pictures/missing.png");
    assert_eq!(
        scenario.notice_ids(),
        ["error-unrecognized", "error-unreadable"]
    );
    let notices = scenario.app.board().notices().state;
    assert!(notices.notices[0].text.as_str().contains("notes.txt"));
}

#[test]
fn a_cancelled_open_leaves_no_trace() {
    let mut scenario = Scenario::new();
    scenario.send(Command::DocumentOpen {
        file: FileToken("/pictures/wide.png".to_owned()),
    });
    // A step with a command waiting handles only the command: the open is
    // queued and has not started.
    scenario.stepper.step();
    let job = scenario.app.board().jobs().state.jobs[0].clone();
    assert!(job.cancellable);
    scenario.send(Command::JobCancel { job: job.id });
    scenario.settle();

    assert_eq!(scenario.last_job(), JobState::Cancelled);
    assert!(scenario.app.board().documents().state.documents.is_empty());
    assert!(scenario.notice_ids().is_empty());
}

#[test]
fn opening_an_open_file_again_switches_to_its_tab() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/small.png");
    let first = scenario.active();
    scenario.open("/pictures/wide.png");
    assert_ne!(scenario.active(), first);
    scenario.open("/pictures/small.png");
    assert_eq!(scenario.active(), first);
    assert_eq!(scenario.app.board().documents().state.documents.len(), 2);
}

#[test]
fn zooming_shows_the_old_tiles_stretched_until_the_new_ones_are_made() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 500,
        height: 400,
    });
    scenario.settle();
    let before = scenario.app.board().frame(document).unwrap();

    scenario.send(Command::ViewZoom {
        document,
        change: ZoomChange::StepIn,
        anchor: Some(Position { x: 250.0, y: 200.0 }),
    });
    scenario.stepper.step();
    let during = scenario.app.board().frame(document).unwrap();
    assert_ne!(during.grid, before.grid);
    assert!(before.complete && !during.complete);
    assert!(during.tiles.is_empty());
    assert_eq!(during.stale.len(), before.tiles.len());
    assert!(during.stale.iter().all(|tile| tile.grid == before.grid));

    scenario.settle();
    let after = scenario.app.board().frame(document).unwrap();
    assert!(after.complete);
    assert!(after.stale.is_empty());
    assert!(!after.tiles.is_empty());
    assert!(scenario.zoom() > 5.0 / 7.0);
}

#[test]
fn the_glass_lies_over_the_canvas_and_its_margin_and_moves_with_the_view() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 500,
        height: 400,
    });
    scenario.settle();
    let frame = scenario.app.board().frame(document).unwrap();
    let glass = frame.glass.clone().expect("a glass once the image is open");
    let canvas = frame.canvas;
    // beyond the canvas on every side, as far on one side as on the other
    let (left, right) = (
        canvas.x - glass.area.x,
        glass.area.x + glass.area.width - canvas.x - canvas.width,
    );
    let (top, bottom) = (
        canvas.y - glass.area.y,
        glass.area.y + glass.area.height - canvas.y - canvas.height,
    );
    assert!(left > 0.0 && top > 0.0, "{glass:?} {canvas:?}");
    assert!((left - right).abs() < 1e-9 && (top - bottom).abs() < 1e-9);
    // as far across as down, up to the rounding of the glass's size
    assert!((left - top).abs() / left < 0.02, "{left} {top}");

    // panned, it moves with the canvas
    scenario.send(Command::ViewPan {
        document,
        right: 40.0,
        down: 10.0,
    });
    scenario.settle();
    let panned = scenario.app.board().frame(document).unwrap();
    let moved = panned.glass.clone().unwrap();
    assert!((moved.area.x - glass.area.x - (panned.canvas.x - canvas.x)).abs() < 1e-9);
    assert!((moved.area.y - glass.area.y - (panned.canvas.y - canvas.y)).abs() < 1e-9);
}

fn covered(frame: &photolith_app::Frame, width: u32, height: u32) -> bool {
    let canvas = frame.canvas;
    let stretched = frame.base.iter().chain(&frame.stale).map(|tile| tile.area);
    let unscaled = frame.tiles.iter().map(|tile| photolith_app::Area {
        x: f64::from(tile.position.x),
        y: f64::from(tile.position.y),
        width: f64::from(tile.tile.width),
        height: f64::from(tile.tile.height),
    });
    let areas: Vec<photolith_app::Area> = stretched.chain(unscaled).collect();
    let inside = |area: &photolith_app::Area, x: f64, y: f64| {
        (area.x..area.x + area.width).contains(&x) && (area.y..area.y + area.height).contains(&y)
    };
    (0..height).all(|row| {
        (0..width).all(|column| {
            let (x, y) = (f64::from(column) + 0.5, f64::from(row) + 0.5);
            !inside(&canvas, x, y) || areas.iter().any(|area| inside(area, x, y))
        })
    })
}

#[test]
fn zooming_out_quickly_from_far_in_leaves_no_part_of_the_canvas_empty() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 500,
        height: 400,
    });
    scenario.settle();
    let center = Some(Position { x: 250.0, y: 200.0 });
    for _ in 0..8 {
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::StepIn,
            anchor: center,
        });
        scenario.settle();
    }
    // each step looked at before any of its tiles is made
    for _ in 0..8 {
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::StepOut,
            anchor: center,
        });
        scenario.stepper.step();
        let frame = scenario.app.board().frame(document).unwrap();
        assert!(frame.tiles.is_empty());
        assert!(covered(&frame, 500, 400), "at {}", scenario.zoom());
    }
}

#[test]
fn a_typed_zoom_is_taken_and_kept_in_range() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/small.png");
    let document = scenario.active();
    let typed = |percent| Command::ViewZoom {
        document,
        change: ZoomChange::To { percent },
        anchor: None,
    };
    scenario.send(typed(250.0));
    scenario.settle();
    assert!((scenario.zoom() - 2.5).abs() < 1e-9);
    // past the largest zoom, the largest
    scenario.send(typed(1_000_000.0));
    scenario.settle();
    assert!((scenario.zoom() - 64.0).abs() < 1e-9);
}

#[test]
fn fit_and_actual_size_set_the_zoom() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/small.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 400,
        height: 400,
    });
    scenario.send(Command::ViewFit { document });
    scenario.settle();
    assert!((scenario.zoom() - 20.0).abs() < 1e-9);
    scenario.send(Command::ViewActualSize { document });
    scenario.settle();
    assert!((scenario.zoom() - 1.0).abs() < 1e-9);
}

#[test]
fn closing_the_active_document_shows_the_next_one() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/small.png");
    let first = scenario.active();
    scenario.open("/pictures/wide.png");
    let second = scenario.active();
    scenario.send(Command::DocumentActivate { document: first });
    scenario.send(Command::DocumentClose { document: first });
    scenario.settle();

    assert_eq!(scenario.active(), second);
    assert!(scenario.app.board().frame(first).is_none());
    scenario.send(Command::DocumentClose { document: second });
    scenario.settle();
    assert_eq!(scenario.app.board().documents().state.active, None);
}

#[test]
fn on_its_own_threads_the_core_opens_a_file_and_signals_each_change() {
    let (changes, received) = std::sync::mpsc::channel();
    let files = MemoryFiles::default();
    files.insert("/pictures/small.png", png(20, 10));
    let app = App::start(Setup {
        files: Arc::new(files),
        store: Arc::new(MemoryStore::default()),
        clock: Arc::new(SystemClock::new()),
        memory: 8 << 30,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(move |change| {
            // The test may have finished and dropped the receiver.
            let _ = changes.send(change);
        }),
    });
    app.send(Command::DocumentOpen {
        file: FileToken("/pictures/small.png".to_owned()),
    })
    .unwrap();

    let deadline = std::time::Duration::from_secs(10);
    loop {
        let change = received.recv_timeout(deadline).unwrap();
        if change == Change::Topic(Topic::Documents)
            && app.board().documents().state.active.is_some()
        {
            break;
        }
    }
    let document = app.board().documents().state.active.unwrap();
    app.send(Command::ViewResize {
        document,
        width: 100,
        height: 100,
    })
    .unwrap();
    loop {
        received.recv_timeout(deadline).unwrap();
        if app
            .board()
            .frame(document)
            .is_some_and(|frame| frame.tiles.len() == 1)
        {
            break;
        }
    }
    drop(app);
}

#[test]
fn pans_that_wait_together_move_the_view_once_by_their_sum() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 300,
        height: 300,
    });
    scenario.send(Command::ViewActualSize { document });
    scenario.settle();
    let before = scenario.app.board().frame(document).unwrap();
    scenario.changes.lock().unwrap().clear();

    for _ in 0..10 {
        scenario.send(Command::ViewPan {
            document,
            right: -3.0,
            down: 0.0,
        });
    }
    scenario.stepper.step();
    let frames = scenario
        .changes
        .lock()
        .unwrap()
        .iter()
        .filter(|change| **change == Change::Frame(document))
        .count();
    assert_eq!(frames, 1);
    scenario.settle();
    let after = scenario.app.board().frame(document).unwrap();
    let left = |frame: &photolith_render::Frame| {
        frame
            .tiles
            .iter()
            .map(|tile| tile.position.x)
            .min()
            .unwrap()
    };
    assert_eq!(left(&after), left(&before) - 30);
}

#[test]
fn a_change_of_language_says_the_published_texts_again() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/damaged.png");
    let versions = |scenario: &Scenario| {
        let board = scenario.app.board();
        (board.commands().version, board.notices().version)
    };
    let before = versions(&scenario);

    scenario.send(Command::EnvironmentChange {
        environment: Environment::default(),
    });
    scenario.settle();
    assert_eq!(versions(&scenario), before);

    let german = Environment {
        languages: vec!["de".to_owned()],
        ..Environment::default()
    };
    scenario.send(Command::EnvironmentChange {
        environment: german,
    });
    scenario.settle();
    let after = versions(&scenario);
    assert!(after.0 > before.0 && after.1 > before.1);
    // Only English exists, so the texts themselves stay English.
    assert_eq!(scenario.notice_ids(), ["error-damaged"]);
}

#[test]
fn the_layout_mirrors_when_text_runs_from_right_to_left() {
    let mut scenario = Scenario::new();
    // whether the tools stand at the window's left
    let tools_at_left = |scenario: &Scenario| {
        let layout = scenario.app.board().layout().state;
        let tools = |columns: &[photolith_app::ColumnEntry]| {
            columns
                .iter()
                .any(|column| matches!(column.holds, photolith_app::Holds::Tools { .. }))
        };
        assert_ne!(tools(&layout.left), tools(&layout.right));
        tools(&layout.left)
    };
    scenario.settle();
    assert!(tools_at_left(&scenario));
    scenario.send(Command::EnvironmentChange {
        environment: Environment {
            direction: photolith_app::Direction::RightToLeft,
            ..Environment::default()
        },
    });
    scenario.settle();
    assert!(!tools_at_left(&scenario));
}

#[test]
fn the_app_starts_in_the_dark_palette_whatever_the_system_uses() {
    let mut scenario = Scenario::new();
    scenario.settle();
    let appearance = scenario.app.board().appearance().state;
    assert_eq!(appearance.theme, "dark");
    assert_eq!(appearance.mode, Some(photolith_app::Mode::Dark));
    let token = |state: &photolith_app::AppearanceState, key: &str| {
        state
            .tokens
            .iter()
            .find(|token| token.key == key)
            .map(|token| token.value)
    };
    let gray = |level| Some(photolith_app::TokenValue::Color([level, level, level, 255]));
    // libadwaita's dark levels without their blue: around the canvas its
    // view's, the window's its own
    assert_eq!(token(&appearance, "surface.surround"), gray(0x1d));
    assert_eq!(token(&appearance, "surface.window"), gray(0x22));
    assert_eq!(token(&appearance, "accent.background"), None);

    // the system turning light changes nothing
    scenario.send(Command::EnvironmentChange {
        environment: Environment::default(),
    });
    scenario.settle();
    assert_eq!(
        scenario.app.board().appearance().state.mode,
        Some(photolith_app::Mode::Dark)
    );

    // a light palette with the white accent: black on light
    for (key, value) in [
        ("appearance.theme", "light"),
        ("appearance.accent", "white"),
    ] {
        scenario.send(Command::PreferenceSet {
            key: key.to_owned(),
            value: photolith_app::PreferenceValue::Choice(value.to_owned()),
        });
    }
    scenario.settle();
    let light = scenario.app.board().appearance().state;
    assert_eq!(light.mode, Some(photolith_app::Mode::Light));
    assert_eq!(token(&light, "surface.window"), gray(0xf9));
    assert_eq!(token(&light, "accent.background"), gray(0));
}

#[test]
fn the_system_theme_leaves_colors_and_mode_to_the_platform() {
    let mut scenario = Scenario::new();
    for (key, value) in [
        ("appearance.theme", "system"),
        ("appearance.accent", "blue"),
    ] {
        scenario.send(Command::PreferenceSet {
            key: key.to_owned(),
            value: photolith_app::PreferenceValue::Choice(value.to_owned()),
        });
    }
    scenario.send(Command::EnvironmentChange {
        environment: Environment {
            dark: true,
            ..Environment::default()
        },
    });
    scenario.settle();
    let system = scenario.app.board().appearance().state;
    assert_eq!(system.mode, None);
    assert!(
        system
            .tokens
            .iter()
            .all(|token| !token.key.starts_with("surface."))
    );
    // the accent follows the platform's mode: blue's text tone for dark
    let text = system
        .tokens
        .iter()
        .find(|token| token.key == "accent.text")
        .map(|token| token.value);
    assert_eq!(
        text,
        Some(photolith_app::TokenValue::Color([0xb4, 0xd4, 0xff, 255]))
    );
}

fn with_memory(memory: u64) -> (App, Stepper) {
    let files = MemoryFiles::default();
    files.insert("/pictures/wide.png", png(700, 300));
    files.insert("/pictures/small.png", png(20, 10));
    App::stepped(Setup {
        files: Arc::new(files),
        store: Arc::new(MemoryStore::default()),
        clock: Arc::new(SystemClock::new()),
        memory,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(|_| {}),
    })
}

fn open_in(app: &App, stepper: &mut Stepper, path: &str) {
    app.send(Command::DocumentOpen {
        file: FileToken(path.to_owned()),
    })
    .unwrap();
    while stepper.step() == Step::Worked {}
}

#[test]
fn an_image_too_large_for_the_memory_limit_is_refused_with_the_numbers() {
    // 75% of 1 MB is less than the image and its reduced copies need
    let (app, mut stepper) = with_memory(1_000_000);
    open_in(&app, &mut stepper, "/pictures/wide.png");

    assert!(app.board().documents().state.documents.is_empty());
    let notices = app.board().notices().state;
    let told = &notices.notices[0].text;
    assert_eq!(told.id(), "error-too-large");
    let plain = told.as_str().replace(['\u{2068}', '\u{2069}'], "");
    assert!(
        plain.contains("needs 1.1 MB of memory and 750 kB is available"),
        "{plain}"
    );
    let jobs = app.board().jobs().state;
    assert!(matches!(jobs.jobs[0].state, JobState::Failed { .. }));
}

#[test]
fn closing_a_document_gives_its_memory_back() {
    // 75% of 2 MB holds the 1.1 MB image once, not twice
    let (app, mut stepper) = with_memory(2_000_000);
    open_in(&app, &mut stepper, "/pictures/wide.png");
    let first = app.board().documents().state.active.unwrap();
    app.send(Command::DocumentClose { document: first })
        .unwrap();
    while stepper.step() == Step::Worked {}
    open_in(&app, &mut stepper, "/pictures/wide.png");
    assert_eq!(app.board().documents().state.documents.len(), 1);
    assert!(app.board().notices().state.notices.is_empty());
}

#[test]
fn a_higher_limit_lets_a_refused_image_open() {
    // the image needs about 1.1 MB: 75% of 1.4 MB is too little, 90% enough
    let (app, mut stepper) = with_memory(1_400_000);
    open_in(&app, &mut stepper, "/pictures/wide.png");
    assert!(app.board().documents().state.documents.is_empty());

    app.send(Command::PreferenceSet {
        key: "memory.limit".to_owned(),
        value: photolith_app::PreferenceValue::Number(90),
    })
    .unwrap();
    open_in(&app, &mut stepper, "/pictures/wide.png");
    assert_eq!(app.board().documents().state.documents.len(), 1);
}

#[test]
fn the_window_title_names_the_document_shown() {
    let mut scenario = Scenario::new();
    scenario.settle();
    let plain = |text: &photolith_app::Text| text.as_str().replace(['\u{2068}', '\u{2069}'], "");
    let documents = scenario.app.board().documents().state;
    assert_eq!(plain(&documents.title), "Photolith");
    assert_eq!(documents.empty.title.id(), "empty-title");
    let manifest: toml::Table = include_str!("../../../design/icons/manifest.toml")
        .parse()
        .unwrap();
    assert!(manifest["icons"].get(&documents.empty.icon).is_some());

    scenario.open("/pictures/small.png");
    let documents = scenario.app.board().documents().state;
    assert_eq!(plain(&documents.title), "small.png – Photolith");
}

mod input {
    use photolith_app::{
        InputEvent, KeyLayout, KeyPress, Modifiers, NamedKey, Phase, Pinch, Position,
        PreferenceValue, Scroll, ScrollUnit,
    };

    use super::{Command, Scenario, ZoomChange};

    /// How far a notch scrolls the 500 x 400 view (0030): a page to the power 2/3, so 63.00
    /// device pixels of its 500 across and 54.29 of its 400 down.
    const NOTCH_ACROSS: f64 = 62.996;
    const NOTCH_DOWN: f64 = 54.288;

    /// How far Shift and a notch scroll the same view: a screenful less 16 device pixels.
    const SCREENFUL_ACROSS: f64 = 484.0;
    const SCREENFUL_DOWN: f64 = 384.0;

    const POINTER: Position = Position { x: 100.0, y: 100.0 };

    const PRIMARY: Modifiers = Modifiers {
        primary: true,
        shift: false,
        alt: false,
    };
    const ALT: Modifiers = Modifiers {
        primary: false,
        shift: false,
        alt: true,
    };
    const SHIFT: Modifiers = Modifiers {
        primary: false,
        shift: true,
        alt: false,
    };
    const SHIFT_ALT: Modifiers = Modifiers {
        primary: false,
        shift: true,
        alt: true,
    };

    fn at(x: f64, y: f64) -> Position {
        Position { x, y }
    }

    fn actual_size() -> (Scenario, photolith_app::DocumentId) {
        let mut scenario = Scenario::new();
        scenario.open("/pictures/wide.png");
        let document = scenario.active();
        scenario.send(Command::ViewResize {
            document,
            width: 500,
            height: 400,
        });
        scenario.send(Command::ViewActualSize { document });
        scenario.settle();
        (scenario, document)
    }

    fn left_edge(scenario: &Scenario, document: photolith_app::DocumentId) -> i32 {
        let frame = scenario.app.board().frame(document).unwrap();
        frame
            .tiles
            .iter()
            .map(|tile| tile.position.x)
            .min()
            .unwrap()
    }

    /// How far the active view is scrolled, across and down, in device pixels.
    fn scrolled(scenario: &Scenario) -> (f64, f64) {
        let published = scenario.app.board().view();
        let view = published
            .state
            .views
            .iter()
            .find(|view| view.document == scenario.active())
            .unwrap();
        (view.across.position, view.down.position)
    }

    /// The document point under [`POINTER`].
    fn under_the_pointer(scenario: &Scenario) -> (f64, f64) {
        let (across, down) = scrolled(scenario);
        let zoom = scenario.zoom();
        ((POINTER.x + across) / zoom, (POINTER.y + down) / zoom)
    }

    fn input(scenario: &mut Scenario, events: Vec<InputEvent>) {
        scenario.app.input(scenario.active(), events).unwrap();
        scenario.settle();
    }

    /// How far `events` scroll the view, across and down.
    fn moved(scenario: &mut Scenario, events: Vec<InputEvent>) -> (f64, f64) {
        let before = scrolled(scenario);
        input(scenario, events);
        let after = scrolled(scenario);
        (after.0 - before.0, after.1 - before.1)
    }

    fn assert_near(actual: (f64, f64), expected: (f64, f64)) {
        let near = |actual: f64, expected: f64| (actual - expected).abs() < 1e-3;
        assert!(
            near(actual.0, expected.0) && near(actual.1, expected.1),
            "{actual:?}, not {expected:?}"
        );
    }

    fn assert_zoom(scenario: &Scenario, zoom: f64) {
        assert!((scenario.zoom() - zoom).abs() < 1e-9, "{}", scenario.zoom());
    }

    /// The wide picture at 400%, where a screenful's scroll stops short of the canvas's edge.
    fn zoomed_in() -> Scenario {
        let (mut scenario, document) = actual_size();
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::To { percent: 400.0 },
            anchor: None,
        });
        scenario.settle();
        scenario
    }

    fn wheel(dy: f64, modifiers: Modifiers) -> InputEvent {
        InputEvent::Scroll(Scroll {
            unit: ScrollUnit::Wheel,
            dx: 0.0,
            dy,
            at: POINTER,
            modifiers,
        })
    }

    fn tilt(dx: f64, modifiers: Modifiers) -> InputEvent {
        InputEvent::Scroll(Scroll {
            unit: ScrollUnit::Wheel,
            dx,
            dy: 0.0,
            at: POINTER,
            modifiers,
        })
    }

    fn swipe(dx: f64, dy: f64, modifiers: Modifiers) -> InputEvent {
        InputEvent::Scroll(Scroll {
            unit: ScrollUnit::Surface,
            dx,
            dy,
            at: POINTER,
            modifiers,
        })
    }

    #[test]
    fn a_drag_pans_by_the_pointer_movement() {
        let (mut scenario, document) = actual_size();
        let before = left_edge(&scenario, document);
        let drag = |phase, x| InputEvent::Drag {
            phase,
            at: at(x, 100.0),
        };
        scenario
            .app
            .input(
                document,
                vec![
                    drag(Phase::Begin, 300.0),
                    drag(Phase::Update, 280.0),
                    drag(Phase::End, 250.0),
                ],
            )
            .unwrap();
        scenario.settle();
        assert_eq!(left_edge(&scenario, document), before - 50);
    }

    #[test]
    fn a_wheel_notch_scrolls_down_and_with_the_primary_modifier_sideways() {
        let (mut scenario, _) = actual_size();
        let down = moved(&mut scenario, vec![wheel(1.0, Modifiers::default())]);
        assert_near(down, (0.0, NOTCH_DOWN));
        let sideways = moved(&mut scenario, vec![wheel(1.0, PRIMARY)]);
        assert_near(sideways, (NOTCH_ACROSS, 0.0));
        assert_zoom(&scenario, 1.0);
    }

    #[test]
    fn a_tilt_of_the_wheel_scrolls_sideways_and_with_the_primary_modifier_down() {
        let (mut scenario, _) = actual_size();
        let sideways = moved(&mut scenario, vec![tilt(1.0, Modifiers::default())]);
        assert_near(sideways, (NOTCH_ACROSS, 0.0));
        let down = moved(&mut scenario, vec![tilt(1.0, PRIMARY)]);
        assert_near(down, (0.0, NOTCH_DOWN));
    }

    #[test]
    fn a_sideways_motion_with_alt_neither_scrolls_nor_zooms() {
        let (mut scenario, _) = actual_size();
        let sideways = vec![tilt(1.0, ALT), swipe(30.0, 0.0, ALT)];
        assert_near(moved(&mut scenario, sideways), (0.0, 0.0));
        assert_zoom(&scenario, 1.0);
    }

    #[test]
    fn alt_with_the_wheel_zooms_by_a_tenth_a_notch_about_the_pointer() {
        let (mut scenario, _) = actual_size();
        let before = under_the_pointer(&scenario);
        input(&mut scenario, vec![wheel(-1.0, ALT)]);
        assert_zoom(&scenario, 1.1);
        assert_near(under_the_pointer(&scenario), before);
        input(&mut scenario, vec![wheel(2.0, ALT)]);
        assert_zoom(&scenario, 1.0 / 1.1);
    }

    #[test]
    fn fractions_of_a_notch_scroll_and_zoom_by_their_share() {
        let (mut scenario, _) = actual_size();
        let quarters = vec![wheel(0.25, Modifiers::default()); 4];
        assert_near(moved(&mut scenario, quarters), (0.0, NOTCH_DOWN));
        input(&mut scenario, vec![wheel(-0.25, ALT); 4]);
        assert_zoom(&scenario, 1.1);
    }

    #[test]
    fn shift_with_the_wheel_scrolls_a_screenful_a_notch() {
        let mut scenario = zoomed_in();
        let down = moved(&mut scenario, vec![wheel(1.0, SHIFT)]);
        assert_near(down, (0.0, SCREENFUL_DOWN));
        let both = Modifiers {
            primary: true,
            shift: true,
            alt: false,
        };
        let sideways = moved(&mut scenario, vec![wheel(1.0, both)]);
        assert_near(sideways, (SCREENFUL_ACROSS, 0.0));
    }

    #[test]
    fn shift_with_alt_and_the_wheel_zooms_to_the_next_stop_a_notch() {
        let (mut scenario, _) = actual_size();
        input(&mut scenario, vec![wheel(-1.0, SHIFT_ALT)]);
        assert_zoom(&scenario, 2.0);
        // from between two stops a notch goes to the next one its way
        input(&mut scenario, vec![wheel(-1.0, ALT)]);
        input(&mut scenario, vec![wheel(1.0, SHIFT_ALT)]);
        assert_zoom(&scenario, 2.0);
        // quarters of a notch add up to a stop
        input(&mut scenario, vec![wheel(-0.25, SHIFT_ALT); 3]);
        assert_zoom(&scenario, 2.0);
        input(&mut scenario, vec![wheel(-0.25, SHIFT_ALT)]);
        assert_zoom(&scenario, 3.0);
    }

    #[test]
    fn a_part_of_a_notch_toward_a_stop_is_dropped_by_any_other_scroll() {
        let (mut scenario, _) = actual_size();
        input(&mut scenario, vec![wheel(-0.75, SHIFT_ALT)]);
        assert_zoom(&scenario, 1.0);
        input(&mut scenario, vec![wheel(1.0, Modifiers::default())]);
        input(&mut scenario, vec![wheel(-0.25, SHIFT_ALT)]);
        assert_zoom(&scenario, 1.0);
    }

    #[test]
    fn shift_changes_nothing_a_touchpad_does() {
        let (mut scenario, _) = actual_size();
        let pan = moved(&mut scenario, vec![swipe(0.0, 20.0, SHIFT)]);
        assert_near(pan, (0.0, 20.0));
        // 100 device pixels up zoom by the square root of 2, past no stop
        input(&mut scenario, vec![swipe(0.0, -100.0, SHIFT_ALT)]);
        assert_zoom(&scenario, 2.0_f64.sqrt());
    }

    #[test]
    fn a_zoom_past_the_largest_lands_on_it() {
        let largest = 64.0;
        let (mut scenario, _) = actual_size();
        input(&mut scenario, vec![wheel(-10_000.0, ALT)]);
        assert_zoom(&scenario, largest);

        let (mut scenario, _) = actual_size();
        input(&mut scenario, vec![wheel(-1e300, SHIFT_ALT)]);
        assert_zoom(&scenario, largest);

        let (mut scenario, _) = actual_size();
        let spread = vec![
            InputEvent::Pinch(Pinch::Begin),
            pinch_to(1e-300),
            pinch_to(1e300),
        ];
        input(&mut scenario, spread);
        assert_zoom(&scenario, largest);
    }

    #[test]
    fn a_touchpad_pans_sideways_with_the_primary_modifier_and_zooms_with_alt() {
        let (mut scenario, _) = actual_size();
        let pan = moved(&mut scenario, vec![swipe(30.0, 0.0, Modifiers::default())]);
        assert_near(pan, (30.0, 0.0));
        let sideways = moved(&mut scenario, vec![swipe(0.0, 20.0, PRIMARY)]);
        assert_near(sideways, (20.0, 0.0));
        // 200 device pixels up double the zoom
        input(&mut scenario, vec![swipe(0.0, -200.0, ALT)]);
        assert_zoom(&scenario, 2.0);
    }

    #[test]
    fn the_wheel_zoom_preference_swaps_scrolling_and_zooming() {
        let (mut scenario, _) = actual_size();
        scenario.send(Command::PreferenceSet {
            key: "tools.wheel-zoom".to_owned(),
            value: PreferenceValue::Switch(true),
        });
        scenario.settle();
        let down = moved(&mut scenario, vec![wheel(1.0, ALT)]);
        assert_near(down, (0.0, NOTCH_DOWN));
        let both = Modifiers {
            primary: true,
            shift: false,
            alt: true,
        };
        let sideways = moved(&mut scenario, vec![wheel(1.0, both)]);
        assert_near(sideways, (NOTCH_ACROSS, 0.0));
        input(&mut scenario, vec![wheel(-1.0, Modifiers::default())]);
        assert_zoom(&scenario, 1.1);
        // a two-finger scroll zooms too
        input(
            &mut scenario,
            vec![swipe(0.0, -200.0, Modifiers::default())],
        );
        assert_zoom(&scenario, 2.2);
        // and Shift steps to the next stop
        input(&mut scenario, vec![wheel(-1.0, SHIFT)]);
        assert_zoom(&scenario, 3.0);
    }

    fn key(named: NamedKey, modifiers: Modifiers) -> KeyPress {
        KeyPress {
            typed: None,
            layout: KeyLayout::Latin,
            place: None,
            named: Some(named),
            modifiers,
            repeated: false,
        }
    }

    /// How far `pressed` scrolls the view, across and down.
    fn keyed(scenario: &mut Scenario, pressed: KeyPress) -> (f64, f64) {
        let before = scrolled(scenario);
        scenario.app.key(pressed).unwrap();
        scenario.settle();
        let after = scrolled(scenario);
        (after.0 - before.0, after.1 - before.1)
    }

    #[test]
    fn a_page_key_scrolls_a_screenful_with_the_primary_modifier_sideways() {
        let mut scenario = zoomed_in();
        let down = keyed(&mut scenario, key(NamedKey::PageDown, Modifiers::default()));
        assert_near(down, (0.0, SCREENFUL_DOWN));
        let up = keyed(&mut scenario, key(NamedKey::PageUp, Modifiers::default()));
        assert_near(up, (0.0, -SCREENFUL_DOWN));
        let right = keyed(&mut scenario, key(NamedKey::PageDown, PRIMARY));
        assert_near(right, (SCREENFUL_ACROSS, 0.0));
        let left = keyed(&mut scenario, key(NamedKey::PageUp, PRIMARY));
        assert_near(left, (-SCREENFUL_ACROSS, 0.0));
        assert_zoom(&scenario, 4.0);
    }

    #[test]
    fn shift_with_a_page_key_scrolls_ten_document_pixels() {
        let both = Modifiers {
            primary: true,
            shift: true,
            alt: false,
        };
        // at 400% ten document pixels are 40 device pixels
        let mut scenario = zoomed_in();
        for (named, held, moved) in [
            (NamedKey::PageDown, SHIFT, (0.0, 40.0)),
            (NamedKey::PageUp, SHIFT, (0.0, -40.0)),
            (NamedKey::PageDown, both, (40.0, 0.0)),
            (NamedKey::PageUp, both, (-40.0, 0.0)),
        ] {
            assert_near(keyed(&mut scenario, key(named, held)), moved);
        }
    }

    #[test]
    fn a_step_stops_at_the_canvas_edge_and_moves_nothing_where_it_fits() {
        // at 100% the canvas is 700 x 300 in the 500 x 400 view, scrolled 100 across
        let (mut scenario, _) = actual_size();
        let down = keyed(&mut scenario, key(NamedKey::PageDown, Modifiers::default()));
        assert_near(down, (0.0, 0.0));
        assert_near(moved(&mut scenario, vec![wheel(1.0, SHIFT)]), (0.0, 0.0));
        let right = keyed(&mut scenario, key(NamedKey::PageDown, PRIMARY));
        assert_near(right, (100.0, 0.0));
        let more = keyed(&mut scenario, key(NamedKey::PageDown, PRIMARY));
        assert_near(more, (0.0, 0.0));
    }

    #[test]
    fn home_and_end_show_the_canvas_corners() {
        let mut scenario = zoomed_in();
        keyed(&mut scenario, key(NamedKey::End, Modifiers::default()));
        // the canvas is 2800 x 1200 at 400%, the view 500 x 400
        assert_near(scrolled(&scenario), (2300.0, 800.0));
        keyed(&mut scenario, key(NamedKey::Home, Modifiers::default()));
        assert_near(scrolled(&scenario), (0.0, 0.0));
    }

    #[test]
    fn home_and_end_leave_an_axis_the_canvas_fits_on() {
        // 300 of the canvas's height fit in the view's 400
        let (mut scenario, _) = actual_size();
        let (_, down) = scrolled(&scenario);
        keyed(&mut scenario, key(NamedKey::End, Modifiers::default()));
        assert_near(scrolled(&scenario), (200.0, down));
        keyed(&mut scenario, key(NamedKey::Home, Modifiers::default()));
        assert_near(scrolled(&scenario), (0.0, down));
    }

    #[test]
    fn a_held_page_key_scrolls_again_with_each_repeat() {
        let mut scenario = zoomed_in();
        keyed(&mut scenario, key(NamedKey::Home, Modifiers::default()));
        let repeat = KeyPress {
            repeated: true,
            ..key(NamedKey::PageDown, Modifiers::default())
        };
        assert_near(keyed(&mut scenario, repeat.clone()), (0.0, SCREENFUL_DOWN));
        assert_near(keyed(&mut scenario, repeat), (0.0, SCREENFUL_DOWN));
    }

    #[test]
    fn a_key_outside_the_keymap_scrolls_nothing() {
        let mut scenario = zoomed_in();
        let alt = keyed(&mut scenario, key(NamedKey::PageDown, ALT));
        assert_near(alt, (0.0, 0.0));
        let primary = keyed(&mut scenario, key(NamedKey::Home, PRIMARY));
        assert_near(primary, (0.0, 0.0));
        assert_eq!(scenario.app.board().rejections().version, 0);
    }

    fn pinch_to(scale: f64) -> InputEvent {
        InputEvent::Pinch(Pinch::Update {
            scale,
            center: at(250.0, 200.0),
        })
    }

    #[test]
    fn a_pinch_zooms_by_its_scale() {
        let (mut scenario, document) = actual_size();
        let gesture = vec![
            InputEvent::Pinch(Pinch::Begin),
            pinch_to(1.5),
            pinch_to(3.0),
            InputEvent::Pinch(Pinch::End),
        ];
        scenario.app.input(document, gesture).unwrap();
        scenario.settle();
        assert!((scenario.zoom() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_pinch_ends_where_its_last_update_left_the_view() {
        let (mut scenario, document) = actual_size();
        let begin = vec![
            InputEvent::Pinch(Pinch::Begin),
            pinch_to(1.5),
            pinch_to(2.0),
        ];
        scenario.app.input(document, begin).unwrap();
        scenario.settle();
        let before = scenario.app.board().view().version;

        // the end arrives on its own, as a toolkit delivers it
        let end = vec![InputEvent::Pinch(Pinch::End)];
        scenario.app.input(document, end).unwrap();
        scenario.settle();
        assert_eq!(scenario.app.board().view().version, before);
        assert!((scenario.zoom() - 2.0).abs() < 1e-9);

        // the next pinch starts from there
        let next = vec![
            InputEvent::Pinch(Pinch::Begin),
            pinch_to(1.5),
            InputEvent::Pinch(Pinch::End),
        ];
        scenario.app.input(document, next).unwrap();
        scenario.settle();
        assert!((scenario.zoom() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn input_that_moves_nothing_leaves_the_view_fitted() {
        let spot = at(33.3, 47.7);
        let press = |phase| InputEvent::Drag { phase, at: spot };
        // a touchpad ends a scroll with a report of no motion
        let still = |modifiers| {
            InputEvent::Scroll(Scroll {
                unit: ScrollUnit::Surface,
                dx: 0.0,
                dy: 0.0,
                at: spot,
                modifiers,
            })
        };
        for events in [
            vec![press(Phase::Begin), press(Phase::End)],
            vec![still(Modifiers::default())],
            // with Alt held it zooms by a factor of 1
            vec![still(ALT)],
            vec![
                InputEvent::Pinch(Pinch::Begin),
                InputEvent::Pinch(Pinch::End),
            ],
        ] {
            let mut scenario = Scenario::new();
            scenario.open("/pictures/wide.png");
            let document = scenario.active();
            let resize = |width, height| Command::ViewResize {
                document,
                width,
                height,
            };
            scenario.send(resize(611, 433));
            scenario.settle();
            scenario.app.input(document, events.clone()).unwrap();
            scenario.send(resize(350, 150));
            scenario.settle();
            assert!((scenario.zoom() - 0.5).abs() < 1e-9, "{events:?}");
        }
    }

    #[test]
    fn input_with_a_bad_number_is_left_out() {
        let (mut scenario, document) = actual_size();
        let before = scenario.app.board().view().version;
        let bad = InputEvent::Drag {
            phase: Phase::Update,
            at: at(f64::NAN, 0.0),
        };
        scenario.app.input(document, vec![bad]).unwrap();
        scenario.settle();
        assert_eq!(scenario.app.board().view().version, before);
        assert!((scenario.zoom() - 1.0).abs() < 1e-9);
    }
}

#[test]
fn the_status_bar_says_the_zoom_and_size_of_the_document_shown() {
    let mut scenario = Scenario::new();
    scenario.settle();
    let plain = |text: &photolith_app::Text| text.as_str().replace(['\u{2068}', '\u{2069}'], "");
    assert!(scenario.app.board().status().state.is_empty());

    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 500,
        height: 400,
    });
    scenario.send(Command::ViewActualSize { document });
    scenario.settle();
    let status = scenario.app.board().status().state;
    let zoom = status.zoom.clone().unwrap();
    assert_eq!(plain(&zoom.percent), "100%");
    assert_eq!(status.size.as_ref().map(plain).unwrap(), "700 × 300 px");

    // the zoom control offers the menu's items, with the command for this
    // document
    let menu = scenario.app.board().menu().state;
    let fit = zoom.items.iter().find(|item| item.id == "fit").unwrap();
    let view = menu.bar.iter().find(|menu| menu.id == "view").unwrap();
    let in_view = photolith_app::MenuNode::Item(fit.clone());
    assert!(view.sections.iter().flatten().any(|node| *node == in_view));
    assert_eq!(fit.command, Some(Command::ViewFit { document }));
    scenario.send(fit.command.clone().unwrap());
    scenario.settle();
    let zoom = scenario.app.board().status().state.zoom.clone().unwrap();
    assert_eq!(plain(&zoom.percent), "71%");
}

#[test]
fn in_right_to_left_text_the_zoom_keeps_its_sign_and_types_back_as_shown() {
    let mut scenario = Scenario::new();
    scenario.send(Command::EnvironmentChange {
        environment: Environment {
            languages: vec!["he".to_owned()],
            direction: photolith_app::Direction::RightToLeft,
            ..Environment::default()
        },
    });
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 500,
        height: 400,
    });
    scenario.send(Command::ViewFit { document });
    scenario.settle();
    let shown = |scenario: &Scenario| {
        let zoom = scenario.app.board().status().state.zoom.clone().unwrap();
        zoom.percent.as_str().to_owned()
    };
    // a mark between the number and the sign would show the sign first
    assert_eq!(shown(&scenario), "71%");

    let typed = ZoomChange::typed(&shown(&scenario)).unwrap();
    scenario.send(Command::ViewZoom {
        document,
        change: typed,
        anchor: None,
    });
    scenario.settle();
    assert!((scenario.zoom() - 0.71).abs() < 1e-9);
    assert_eq!(shown(&scenario), "71%");
}

#[test]
fn the_status_bar_shows_a_job_until_it_ends() {
    let mut scenario = Scenario::new();
    scenario.send(Command::DocumentOpen {
        file: FileToken("/pictures/wide.png".to_owned()),
    });
    // the command alone: the open waits for a worker
    scenario.stepper.step();
    let status = scenario.app.board().status().state;
    assert!(!status.is_empty());
    let work = status.work[0].clone();
    assert_eq!(work.label.id(), "job-open");
    assert_eq!(work.stage.id(), "job-stage-waiting");
    assert_eq!(
        work.cancel.as_ref().map(photolith_app::Text::id),
        Some("command-job-cancel")
    );

    scenario.send(Command::JobCancel { job: work.job });
    scenario.stepper.step();
    let work = scenario.app.board().status().state.work[0].clone();
    assert_eq!(work.stage.id(), "job-stage-stopping");
    assert_eq!(work.cancel, None);

    scenario.settle();
    assert!(scenario.app.board().status().state.is_empty());
}

#[test]
fn a_fitted_view_keeps_clear_of_what_floating_bars_cover() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 700,
        height: 500,
    });
    scenario.settle();
    assert!((scenario.zoom() - 1.0).abs() < 1e-9);
    // bars over 100 rows at the top and 100 at the foot leave 300 clear
    scenario.send(Command::ViewCover {
        document,
        covered: photolith_app::Covered {
            top: 100,
            bottom: 100,
            left: 0,
            right: 0,
        },
    });
    scenario.settle();
    assert!((scenario.zoom() - 1.0).abs() < 1e-9);
    scenario.send(Command::ViewCover {
        document,
        covered: photolith_app::Covered {
            top: 200,
            bottom: 150,
            left: 0,
            right: 0,
        },
    });
    scenario.settle();
    // 150 rows clear for 300: half size
    assert!((scenario.zoom() - 0.5).abs() < 1e-9);
}

#[test]
fn a_view_stays_fitted_as_it_resizes_until_the_user_moves_it() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    // sizes come and go while a window settles
    for (width, height) in [(1, 1), (350, 900), (700, 300)] {
        scenario.send(Command::ViewResize {
            document,
            width,
            height,
        });
    }
    scenario.settle();
    assert!((scenario.zoom() - 1.0).abs() < 1e-9);

    scenario.send(Command::ViewPan {
        document,
        right: 10.0,
        down: 0.0,
    });
    scenario.send(Command::ViewResize {
        document,
        width: 350,
        height: 150,
    });
    scenario.settle();
    assert!((scenario.zoom() - 1.0).abs() < 1e-9);

    scenario.send(Command::ViewFit { document });
    scenario.send(Command::ViewResize {
        document,
        width: 1400,
        height: 600,
    });
    scenario.settle();
    assert!((scenario.zoom() - 2.0).abs() < 1e-9);
}

#[test]
fn waiting_scrolls_and_covers_keep_only_the_latest() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 200,
        height: 200,
    });
    scenario.send(Command::ViewActualSize { document });
    scenario.settle();

    let before = scenario.app.board().view().version;
    for across in [20.0, 40.0, 120.0] {
        scenario.send(Command::ViewScroll {
            document,
            across,
            down: 50.0,
        });
    }
    scenario.settle();
    let views = scenario.app.board().view();
    assert_eq!(views.version, before + 1);
    assert!((views.state.views[0].across.position - 120.0).abs() < 1e-9);
    assert!((views.state.views[0].down.position - 50.0).abs() < 1e-9);

    scenario.send(Command::ViewFit { document });
    scenario.settle();
    let before = scenario.app.board().view().version;
    for top in [20, 40, 100] {
        scenario.send(Command::ViewCover {
            document,
            covered: photolith_app::Covered {
                top,
                bottom: 0,
                left: 0,
                right: 0,
            },
        });
    }
    scenario.settle();
    let views = scenario.app.board().view();
    assert_eq!(views.version, before + 1);
    assert!((views.state.views[0].zoom - 200.0 / 700.0).abs() < 1e-9);
}
