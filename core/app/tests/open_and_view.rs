// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! End-to-end tests for opening documents, viewing, gestures, memory budget, and status.

#![expect(clippy::unwrap_used, reason = "a panic fails the test")]

use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use photolith_app::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith_app::{
    App, Change, Command, DocumentId, Environment, FileToken, Filter, Frame, FrameState, JobState,
    LayerTile, MenuNode, Position, Setup, Step, Stepper, SystemClock, Topic, TypedZoom, ZoomChange,
};

/// Longer than a view takes to settle: a zoom step after this comes on its own.
const APART: Duration = Duration::from_millis(500);

/// The tiles of the frame's last layer: the grid the view wants.
fn shown(frame: &Frame) -> &[LayerTile] {
    frame.layers.last().map_or(&[], |layer| &layer.tiles)
}

/// Still, and the wanted grid whole: 1:1, or the document's pixels enlarged unfiltered.
fn sharp(frame: &Frame) -> bool {
    frame.state == FrameState::Complete
        && frame
            .layers
            .last()
            .is_some_and(|layer| matches!(layer.filter, Filter::Exact | Filter::Nearest))
}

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
    clock: Arc<ManualClock>,
    files: Arc<MemoryFiles>,
}

impl Scenario {
    fn new() -> Self {
        Self::with_memory(8 << 30)
    }

    /// A scenario on a machine with `memory` bytes.
    fn with_memory(memory: u64) -> Self {
        let files = Arc::new(MemoryFiles::default());
        files.insert("/pictures/wide.png", png(700, 300));
        files.insert("/pictures/small.png", png(20, 10));
        let mut damaged = png(20, 10);
        damaged.truncate(damaged.len() - 30);
        files.insert("/pictures/damaged.png", damaged);
        files.insert("/pictures/notes.txt", b"not an image".to_vec());

        let changes = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&changes);
        let clock = Arc::new(ManualClock::default());
        let (app, stepper) = App::stepped(Setup {
            files: Arc::clone(&files) as _,
            store: Arc::new(MemoryStore::default()),
            clock: Arc::clone(&clock) as _,
            memory,
            environment: Environment::default(),
            log: "/logs/photolith.log".to_owned(),
            signal: Arc::new(move |change| seen.lock().unwrap().push(change)),
        });
        Self {
            app,
            stepper,
            changes,
            clock,
            files,
        }
    }

    /// Moves the clock on by `time` and handles what came due.
    fn advance(&mut self, time: Duration) {
        self.clock.advance(time);
        self.settle();
    }

    /// The active document's frame.
    fn frame(&self) -> Arc<Frame> {
        self.app.board().frame(self.active()).unwrap()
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
        (entry.name.as_str(), entry.size, entry.work.clone()),
        ("wide.png", Some((700, 300)), None)
    );
    assert_eq!(documents.active, Some(entry.id));
    assert_eq!(scenario.last_job(), JobState::Done);

    scenario.send(Command::ViewResize {
        document: entry.id,
        width: 500,
        height: 400,
        scale: 1.0,
    });
    scenario.settle();
    // 700 pixels fit into 500 at five sevenths; the view needs two tiles
    // across and one down.
    let frame = scenario.app.board().frame(entry.id).unwrap();
    assert!(sharp(&frame));
    // the base under the view's own grid, and nothing standing in
    assert_eq!(frame.layers.len(), 2);
    assert_eq!(shown(&frame).len(), 2);
    let changes = scenario.changes.lock().unwrap();
    assert!(changes.contains(&Change::Topic(Topic::Documents)));
    assert!(changes.contains(&Change::Frame(entry.id)));
}

#[test]
fn the_checkerboards_squares_follow_the_displays_scale() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    for (scale, square) in [(1.0, 8), (2.0, 16), (1.25, 10)] {
        scenario.send(Command::ViewResize {
            document,
            width: 500,
            height: 400,
            scale,
        });
        scenario.settle();
        let frame = scenario.app.board().frame(document).unwrap();
        assert_eq!(frame.checker.square.get(), square, "{scale}");
    }
}

#[test]
fn each_document_keeps_the_scale_of_its_own_view() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let first = scenario.active();
    let resize = |document, scale| Command::ViewResize {
        document,
        width: 500,
        height: 400,
        scale,
    };
    scenario.send(resize(first, 2.0));
    scenario.settle();
    // one that no document has leaves no trace, in the next document either
    scenario.send(resize(photolith_app::DocumentId(9999), 3.0));
    scenario.settle();
    scenario.open("/pictures/small.png");
    let second = scenario.active();
    let square = |scenario: &Scenario, document| {
        let frame = scenario.app.board().frame(document).unwrap();
        frame.checker.square.get()
    };
    assert_eq!(square(&scenario, second), 16);
    scenario.send(resize(second, 1.0));
    scenario.settle();
    assert_eq!(square(&scenario, second), 8);
    scenario.send(Command::DocumentActivate { document: first });
    scenario.settle();
    assert_eq!(square(&scenario, first), 16);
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
fn a_file_asked_for_again_while_its_opening_is_cancelled_opens() {
    let mut scenario = Scenario::new();
    let wide = ask_for(&mut scenario, "/pictures/wide.png");
    let job = scenario.app.board().jobs().state.jobs[0].id;
    scenario.send(Command::JobCancel { job });
    scenario.send(Command::DocumentOpen {
        file: FileToken("/pictures/wide.png".to_owned()),
    });
    scenario.settle();
    assert_eq!(names(&scenario), ["wide.png"]);
    assert_ne!(scenario.active(), wide);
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
fn a_zoom_step_shows_the_earlier_grid_stretched_until_the_new_one_is_made() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 500,
        height: 400,
        scale: 1.0,
    });
    scenario.settle();
    let before = scenario.frame();
    let earlier = before.layers.last().unwrap().grid;

    // a step to a zoom no reduced level has, whose grid must be made
    scenario.advance(APART);
    scenario.send(Command::ViewZoom {
        document,
        change: ZoomChange::Scale { factor: 1.2 },
        anchor: Some(Position { x: 250.0, y: 200.0 }),
    });
    scenario.stepper.step();
    let during = scenario.frame();
    assert!(sharp(&before) && during.state == FrameState::Waiting);
    // the new grid, with nothing made yet, over the earlier one, stretched
    let [_, stand_in, new] = &during.layers[..] else {
        panic!("{:?}", during.layers.len());
    };
    assert_eq!(stand_in.grid, earlier);
    assert_eq!(stand_in.tiles.len(), shown(&before).len());
    assert_ne!(new.grid, earlier);
    assert!(new.tiles.is_empty());

    // once complete, nothing stands in: the base and the new grid
    scenario.settle();
    let after = scenario.frame();
    assert!(sharp(&after));
    assert!(!shown(&after).is_empty());
    assert!(scenario.zoom() > 5.0 / 7.0);
    assert_eq!(after.layers.len(), 2);
}

/// Whether every canvas pixel in a `width` by `height` view lies in some tile's clip.
fn covered(frame: &Frame, width: u32, height: u32) -> bool {
    let edges = |rect: &photolith_app::LayerTile| {
        let clip = rect.clip;
        (clip.left(), clip.top(), clip.right(), clip.bottom())
    };
    let canvas = frame.canvas;
    let canvas = (canvas.left(), canvas.top(), canvas.right(), canvas.bottom());
    let clips: Vec<_> = frame
        .layers
        .iter()
        .flat_map(|layer| layer.tiles.iter().map(edges))
        .collect();
    let inside = |(left, top, right, bottom): (i32, i32, i32, i32), x: i32, y: i32| {
        (left..right).contains(&x) && (top..bottom).contains(&y)
    };
    let (width, height) = (
        i32::try_from(width).unwrap(),
        i32::try_from(height).unwrap(),
    );
    (0..height).all(|y| {
        (0..width).all(|x| !inside(canvas, x, y) || clips.iter().any(|&clip| inside(clip, x, y)))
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
        scale: 1.0,
    });
    scenario.settle();
    let center = Some(Position { x: 250.0, y: 200.0 });
    for _ in 0..8 {
        scenario.advance(APART);
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::StepIn,
            anchor: center,
        });
        scenario.settle();
    }
    // a quick run of steps, each looked at before any of its tiles is made
    for _ in 0..8 {
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::StepOut,
            anchor: center,
        });
        scenario.stepper.step();
        let frame = scenario.app.board().frame(document).unwrap();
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
        scale: 1.0,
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
        if change == Change::Topic(Topic::Status) && app.board().status().state.zoom.is_some() {
            break;
        }
    }
    let document = app.board().documents().state.active.unwrap();
    app.send(Command::ViewResize {
        document,
        width: 100,
        height: 100,
        scale: 1.0,
    })
    .unwrap();
    loop {
        received.recv_timeout(deadline).unwrap();
        if app
            .board()
            .frame(document)
            .is_some_and(|frame| sharp(&frame) && shown(&frame).len() == 1)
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
        scale: 1.0,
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
    assert_eq!(after.canvas.left(), before.canvas.left() - 30);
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
fn the_docks_sides_are_the_screens_when_the_reading_direction_changes() {
    let mut scenario = Scenario::new();
    let left = |scenario: &Scenario| {
        let layout = scenario.app.board().layout().state;
        let MenuNode::Menu(moves) = &layout.start[0].menu[1][0] else {
            panic!("the tools' second section moves them");
        };
        let mut items = moves.sections.iter().flatten();
        items.find_map(|node| match node {
            MenuNode::Item(item) if item.id == "column-left" => Some(item.enabled),
            _ => None,
        })
    };
    scenario.settle();
    // the tools stand at the start: at the left, then at the right
    assert_eq!(left(&scenario), Some(false));
    scenario.send(Command::EnvironmentChange {
        environment: Environment {
            direction: photolith_app::Direction::RightToLeft,
            ..Environment::default()
        },
    });
    scenario.settle();
    assert_eq!(left(&scenario), Some(true));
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
fn a_tabs_menu_closes_its_own_document_in_front_or_not() {
    let mut scenario = Scenario::new();
    for name in ["/pictures/small.png", "/pictures/wide.png"] {
        scenario.open(name);
    }
    let documents = scenario.app.board().documents().state;
    assert_eq!(documents.documents.len(), 2);
    for entry in &documents.documents {
        let commands = entry.menu.iter().map(|item| item.command.clone());
        assert_eq!(
            commands.collect::<Vec<_>>(),
            [Some(Command::DocumentClose { document: entry.id }), None]
        );
    }
}

#[test]
fn the_window_title_names_the_document_shown() {
    let mut scenario = Scenario::new();
    scenario.settle();
    let plain = |text: &photolith_app::Text| text.as_str().replace(['\u{2068}', '\u{2069}'], "");
    let documents = scenario.app.board().documents().state;
    assert_eq!(plain(&documents.title), "Photolith");
    assert_eq!(documents.empty.title.id(), "empty-title");
    let start = &documents.empty.actions[0];
    assert_eq!((start.id.as_str(), start.enabled), ("open", true));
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

    /// How far the platform scrolls for a notch, in device pixels.
    const NOTCH_ACROSS: f64 = 60.0;
    const NOTCH_DOWN: f64 = 50.0;
    const WHEEL: ScrollUnit = ScrollUnit::Wheel {
        across: NOTCH_ACROSS,
        down: NOTCH_DOWN,
    };

    /// How far Shift and a notch scroll the 500 x 400 view: a screenful less 16 pixels.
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
            scale: 1.0,
        });
        scenario.send(Command::ViewActualSize { document });
        scenario.settle();
        (scenario, document)
    }

    fn left_edge(scenario: &Scenario, document: photolith_app::DocumentId) -> i32 {
        scenario.app.board().frame(document).unwrap().canvas.left()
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
            unit: WHEEL,
            dx: 0.0,
            dy,
            at: POINTER,
            modifiers,
        })
    }

    fn tilt(dx: f64, modifiers: Modifiers) -> InputEvent {
        InputEvent::Scroll(Scroll {
            unit: WHEEL,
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
    fn at_scale_2_the_same_motion_goes_twice_as_many_device_pixels() {
        let (mut scenario, document) = actual_size();
        let resize = |width, height, scale| Command::ViewResize {
            document,
            width,
            height,
            scale,
        };
        scenario.send(resize(1000, 800, 2.0));
        scenario.settle();
        // the fingers move 100 pixels of the desktop's, 200 of the display's: half a doubling
        input(&mut scenario, vec![swipe(0.0, -200.0, ALT)]);
        assert_zoom(&scenario, 2.0_f64.sqrt());

        let mut scenario = zoomed_in();
        let document = scenario.active();
        scenario.send(Command::ViewResize {
            document,
            width: 500,
            height: 400,
            scale: 2.0,
        });
        scenario.settle();
        let down = moved(&mut scenario, vec![wheel(1.0, SHIFT)]);
        assert_near(down, (0.0, 400.0 - 32.0));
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
                scale: 1.0,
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
        let notch = |across, down| {
            InputEvent::Scroll(Scroll {
                unit: ScrollUnit::Wheel { across, down },
                dx: 0.0,
                dy: 1.0,
                at: POINTER,
                modifiers: Modifiers::default(),
            })
        };
        let drag = InputEvent::Drag {
            phase: Phase::Update,
            at: at(f64::NAN, 0.0),
        };
        for bad in [drag, notch(80.0, -80.0), notch(f64::INFINITY, 80.0)] {
            scenario.app.input(document, vec![bad]).unwrap();
            scenario.settle();
            assert_eq!(scenario.app.board().view().version, before);
        }
        assert!((scenario.zoom() - 1.0).abs() < 1e-9);
    }
}

#[test]
fn the_zoom_and_size_shown_are_those_of_the_document_in_front() {
    let mut scenario = Scenario::new();
    scenario.settle();
    let plain = |text: &photolith_app::Text| text.as_str().replace(['\u{2068}', '\u{2069}'], "");
    let status = scenario.app.board().status().state;
    assert_eq!((&status.zoom, &status.size), (&None, &None));

    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 500,
        height: 400,
        scale: 1.0,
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
    let view = menu.menus.iter().find(|menu| menu.id == "view").unwrap();
    let in_view = photolith_app::MenuNode::Item(fit.clone());
    assert!(view.sections.iter().flatten().any(|node| *node == in_view));
    assert_eq!(fit.command, Some(Command::ViewFit { document }));
    scenario.send(fit.command.clone().unwrap());
    scenario.settle();
    let zoom = scenario.app.board().status().state.zoom.clone().unwrap();
    assert_eq!(plain(&zoom.percent), "71.43%");
}

#[test]
fn the_zoom_is_shown_rounded_to_two_decimals() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/small.png");
    let document = scenario.active();
    let shown = |scenario: &mut Scenario, command| {
        scenario.send(command);
        scenario.settle();
        let zoom = scenario.app.board().status().state.zoom.clone().unwrap();
        zoom.percent.as_str().to_owned()
    };
    let zoom = |change| Command::ViewZoom {
        document,
        change,
        anchor: None,
    };
    assert_eq!(
        shown(&mut scenario, Command::ViewActualSize { document }),
        "100%"
    );
    // the stops below 100%
    for stop in [
        "66.67%", "50%", "33.33%", "25%", "16.67%", "12.5%", "8.33%", "6.25%", "5%",
    ] {
        assert_eq!(shown(&mut scenario, zoom(ZoomChange::StepOut)), stop);
    }
    for (percent, text) in [(6399.994, "6399.99%"), (6399.996, "6400%")] {
        let typed = zoom(ZoomChange::To { percent });
        assert_eq!(shown(&mut scenario, typed), text);
    }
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
        scale: 1.0,
    });
    scenario.send(Command::ViewFit { document });
    scenario.settle();
    let shown = |scenario: &Scenario| {
        let zoom = scenario.app.board().status().state.zoom.clone().unwrap();
        zoom.percent.as_str().to_owned()
    };
    // a mark between the number and the sign would show the sign first
    assert_eq!(shown(&scenario), "71.43%");

    let TypedZoom::Change { change } = ZoomChange::typed(&shown(&scenario), "100%") else {
        panic!("{} is a zoom", shown(&scenario));
    };
    scenario.send(Command::ViewZoom {
        document,
        change,
        anchor: None,
    });
    scenario.settle();
    assert!((scenario.zoom() - 0.7143).abs() < 1e-9);
    assert_eq!(shown(&scenario), "71.43%");
}

/// Asks for `path` and stops before a worker starts on it.
fn ask_for(scenario: &mut Scenario, path: &str) -> DocumentId {
    scenario.send(Command::DocumentOpen {
        file: FileToken(path.to_owned()),
    });
    scenario.stepper.step();
    scenario.active()
}

fn names(scenario: &Scenario) -> Vec<String> {
    let documents = scenario.app.board().documents().state;
    let names = documents.documents.iter().map(|entry| entry.name.clone());
    names.collect()
}

#[test]
fn a_document_has_its_tab_while_it_opens() {
    let mut scenario = Scenario::new();
    let document = ask_for(&mut scenario, "/pictures/wide.png");
    let documents = scenario.app.board().documents().state;
    let entry = documents.documents[0].clone();
    assert_eq!((entry.id, entry.name.as_str()), (document, "wide.png"));
    assert_eq!((entry.size, entry.work), (None, None));
    // what takes no longer than a moment shows no work; this waits for a worker
    scenario.clock.advance(Duration::from_secs(1));
    let shows = |scenario: &Scenario| {
        let documents = scenario.app.board().documents().state;
        documents.documents[0].work.clone()
    };
    while shows(&scenario).is_none() {
        assert_eq!(scenario.stepper.step(), Step::Worked);
    }
    let work = shows(&scenario).unwrap();
    assert_eq!(work.label.id(), "job-open");
    assert_eq!(work.stage.id(), "job-stage-waiting");
    // it can be closed, and has no view yet
    let enabled = |scenario: &Scenario, id: &str| {
        let commands = scenario.app.board().commands().state;
        let mut commands = commands.commands.iter();
        commands.any(|command| command.id == id && command.enabled)
    };
    assert!(enabled(&scenario, "document.close"));
    assert!(!enabled(&scenario, "view.fit"));
    assert!(enabled(&scenario, "view.resize"));
    assert!(scenario.app.board().status().state.zoom.is_none());

    // it opens to the size the interface has given it meanwhile
    scenario.send(Command::ViewResize {
        document,
        width: 350,
        height: 900,
        scale: 1.0,
    });
    scenario.settle();
    let documents = scenario.app.board().documents().state;
    assert_eq!(documents.documents[0].id, document);
    assert_eq!(documents.documents[0].size, Some((700, 300)));
    assert_eq!(documents.documents[0].work, None);
    assert!(enabled(&scenario, "view.fit"));
    assert!((scenario.zoom() - 0.5).abs() < 1e-9);
}

#[test]
fn documents_stand_in_the_order_they_were_asked_for() {
    let mut scenario = Scenario::new();
    let wide = ask_for(&mut scenario, "/pictures/wide.png");
    let small = ask_for(&mut scenario, "/pictures/small.png");
    // one asked for again while it opens stays one
    assert_eq!(ask_for(&mut scenario, "/pictures/wide.png"), wide);
    assert_eq!(names(&scenario), ["wide.png", "small.png"]);
    scenario.settle();
    assert_eq!(names(&scenario), ["wide.png", "small.png"]);
    // what finishes later does not come to the front
    assert_eq!(scenario.active(), wide);
    assert_ne!(small, wide);
}

#[test]
fn closing_a_tab_that_opens_cancels_it() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/small.png");
    let small = scenario.active();
    let wide = ask_for(&mut scenario, "/pictures/wide.png");
    scenario.send(Command::DocumentClose { document: wide });
    scenario.stepper.step();
    assert_eq!(names(&scenario), ["small.png"]);
    assert_eq!(scenario.active(), small);
    scenario.settle();
    assert_eq!(scenario.last_job(), JobState::Cancelled);
    assert_eq!(names(&scenario), ["small.png"]);
    assert!(scenario.notice_ids().is_empty());
}

/// A reader whose file cannot be read, and whose user gives up while it tries.
#[derive(Default)]
struct GivenUp(OnceLock<Weak<App>>);

impl photolith_app::Files for GivenUp {
    fn read(&self, _: &FileToken) -> Result<Vec<u8>, String> {
        let app = self.0.get().and_then(Weak::upgrade).unwrap();
        let job = app.board().jobs().state.jobs[0].id;
        app.send(Command::JobCancel { job }).unwrap();
        Err("the disk is gone".to_owned())
    }

    fn name(&self, file: &FileToken) -> String {
        file.0.clone()
    }
}

#[test]
fn an_open_that_fails_after_it_was_cancelled_leaves_no_trace_either() {
    let files = Arc::new(GivenUp::default());
    let (app, mut stepper) = App::stepped(Setup {
        files: Arc::clone(&files) as _,
        store: Arc::new(MemoryStore::default()),
        clock: Arc::new(ManualClock::default()),
        memory: 8 << 30,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(|_| {}),
    });
    let app = Arc::new(app);
    files.0.set(Arc::downgrade(&app)).unwrap();
    app.send(Command::DocumentOpen {
        file: FileToken("any.png".to_owned()),
    })
    .unwrap();
    while stepper.step() == Step::Worked {}
    assert_eq!(app.board().jobs().state.jobs[0].state, JobState::Cancelled);
    assert!(app.board().documents().state.documents.is_empty());
    assert!(app.board().notices().state.notices.is_empty());
}

/// A reader that fails in a way its writer did not foresee.
struct Broken;

impl photolith_app::Files for Broken {
    fn read(&self, _: &FileToken) -> Result<Vec<u8>, String> {
        panic!("a mistake in the reader")
    }

    fn name(&self, file: &FileToken) -> String {
        file.0.clone()
    }
}

#[test]
fn a_crash_while_opening_ends_with_a_notice_and_no_tab() {
    let (app, mut stepper) = App::stepped(Setup {
        files: Arc::new(Broken),
        store: Arc::new(MemoryStore::default()),
        clock: Arc::new(ManualClock::default()),
        memory: 8 << 30,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(|_| {}),
    });
    app.send(Command::DocumentOpen {
        file: FileToken("any.png".to_owned()),
    })
    .unwrap();
    while stepper.step() == Step::Worked {}
    assert!(app.board().documents().state.documents.is_empty());
    let notices = app.board().notices().state;
    assert_eq!(notices.notices[0].text.id(), "error-defect");
}

#[test]
fn a_document_that_does_not_open_gives_way_to_the_one_before_it() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/small.png");
    let first = scenario.active();
    scenario.open("/pictures/wide.png");
    scenario.send(Command::DocumentActivate { document: first });
    scenario.open("/pictures/damaged.png");
    assert_eq!(names(&scenario), ["small.png", "wide.png"]);
    assert_eq!(scenario.active(), first);
    assert_eq!(scenario.notice_ids(), ["error-damaged"]);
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
            scale: 1.0,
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
        scale: 1.0,
    });
    scenario.settle();
    assert!((scenario.zoom() - 1.0).abs() < 1e-9);

    scenario.send(Command::ViewFit { document });
    scenario.send(Command::ViewResize {
        document,
        width: 1400,
        height: 600,
        scale: 1.0,
    });
    scenario.settle();
    assert!((scenario.zoom() - 2.0).abs() < 1e-9);
}

#[test]
fn waiting_scrolls_and_resizes_keep_only_the_latest() {
    let mut scenario = Scenario::new();
    scenario.open("/pictures/wide.png");
    let document = scenario.active();
    scenario.send(Command::ViewResize {
        document,
        width: 200,
        height: 200,
        scale: 1.0,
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
    for height in [180, 160, 100] {
        scenario.send(Command::ViewResize {
            document,
            width: 300,
            height,
            scale: 1.0,
        });
    }
    scenario.settle();
    let views = scenario.app.board().view();
    assert_eq!(views.version, before + 1);
    assert!((views.state.views[0].zoom - 1.0 / 3.0).abs() < 1e-9);
}

/// Moving and still views.
mod motion {
    use std::sync::Arc;
    use std::time::Duration;

    use photolith_app::{
        DocumentId, Filter, Frame, FrameState, InputEvent, Modifiers, Pinch, Position, Scroll,
        ScrollUnit,
    };

    use super::{APART, Command, Scenario, ZoomChange, sharp};

    /// The pause that settles a moving zoom.
    const SETTLE: Duration = Duration::from_millis(80);

    const ALT: Modifiers = Modifiers {
        primary: false,
        shift: false,
        alt: true,
    };

    /// The view's center, where gestures happen.
    fn center() -> Position {
        Position { x: 250.0, y: 200.0 }
    }

    /// The wide picture fitted in a 500 by 400 view, still and sharp.
    fn fitted() -> (Scenario, DocumentId) {
        let mut scenario = Scenario::new();
        scenario.open("/pictures/wide.png");
        let document = scenario.active();
        scenario.send(Command::ViewResize {
            document,
            width: 500,
            height: 400,
            scale: 1.0,
        });
        scenario.settle();
        scenario.advance(APART);
        (scenario, document)
    }

    /// Sends `event` and settles.
    fn input(scenario: &mut Scenario, event: InputEvent) {
        scenario.app.input(scenario.active(), vec![event]).unwrap();
        scenario.settle();
    }

    /// Begins a pinch and moves it through `scales`, without ending it.
    fn pinch(scenario: &mut Scenario, scales: &[f64]) {
        input(scenario, InputEvent::Pinch(Pinch::Begin));
        for &scale in scales {
            let center = center();
            input(scenario, InputEvent::Pinch(Pinch::Update { scale, center }));
        }
    }

    /// `dy` wheel notches with Alt, which zoom.
    fn notch(dy: f64) -> InputEvent {
        InputEvent::Scroll(Scroll {
            unit: ScrollUnit::Wheel {
                across: 60.0,
                down: 60.0,
            },
            dx: 0.0,
            dy,
            at: center(),
            modifiers: ALT,
        })
    }

    /// The wanted grid's filter and the frame's state.
    fn wanted(frame: &Frame) -> (Filter, FrameState) {
        let last = frame.layers.last().unwrap();
        (last.filter, frame.state)
    }

    #[test]
    fn the_updates_of_a_pinch_make_no_exact_grid_until_it_ends() {
        let (mut scenario, _) = fitted();
        let exact = scenario.frame().layers.last().unwrap().grid;
        pinch(&mut scenario, &[1.05, 1.1, 1.2, 1.3]);
        let moving = scenario.frame();
        // a level stretched over the earlier exact grid; nothing exact
        assert!(!sharp(&moving), "{:?}", wanted(&moving));
        assert_ne!(moving.layers.last().unwrap().grid, exact);
        assert!(moving.layers.iter().any(|layer| layer.grid == exact));

        input(&mut scenario, InputEvent::Pinch(Pinch::End));
        assert!(sharp(&scenario.frame()));
    }

    #[test]
    fn a_pinch_that_pauses_gets_its_exact_grid() {
        let (mut scenario, _) = fitted();
        pinch(&mut scenario, &[1.2, 1.3]);
        scenario.advance(SETTLE.saturating_sub(Duration::from_millis(1)));
        assert!(!sharp(&scenario.frame()));
        scenario.advance(Duration::from_millis(1));
        assert!(sharp(&scenario.frame()));
        // moving again, it waits again
        let center = center();
        input(
            &mut scenario,
            InputEvent::Pinch(Pinch::Update { scale: 1.4, center }),
        );
        assert!(!sharp(&scenario.frame()));
    }

    #[test]
    fn a_touchpad_zoom_settles_when_the_fingers_lift() {
        let (mut scenario, _) = fitted();
        let swipe = InputEvent::Scroll(Scroll {
            unit: ScrollUnit::Surface,
            dx: 0.0,
            dy: -40.0,
            at: center(),
            modifiers: ALT,
        });
        input(&mut scenario, swipe);
        input(&mut scenario, swipe);
        assert!(!sharp(&scenario.frame()));
        input(&mut scenario, InputEvent::ScrollEnd);
        assert!(sharp(&scenario.frame()));
    }

    #[test]
    fn a_lone_notch_is_exact_at_once_and_a_spin_after_its_last_notch() {
        let (mut scenario, _) = fitted();
        input(&mut scenario, notch(-1.0));
        assert!(sharp(&scenario.frame()));
        // a spin's notches, closer than the pause that settles them
        for _ in 0..3 {
            scenario.advance(Duration::from_millis(40));
            input(&mut scenario, notch(-1.0));
            assert!(!sharp(&scenario.frame()));
        }
        scenario.advance(SETTLE.saturating_sub(Duration::from_millis(1)));
        assert!(!sharp(&scenario.frame()));
        scenario.advance(Duration::from_millis(1));
        assert!(sharp(&scenario.frame()));
    }

    #[test]
    fn a_high_resolution_wheel_moves_like_a_gesture() {
        let (mut scenario, _) = fitted();
        input(&mut scenario, notch(-0.25));
        assert!(!sharp(&scenario.frame()));
        scenario.advance(SETTLE);
        assert!(sharp(&scenario.frame()));
    }

    #[test]
    fn held_zoom_keys_settle_after_the_last_repeat() {
        let (mut scenario, document) = fitted();
        let step = || Command::ViewZoom {
            document,
            change: ZoomChange::StepOut,
            anchor: None,
        };
        scenario.send(step());
        scenario.settle();
        assert!(sharp(&scenario.frame()));
        scenario.advance(Duration::from_millis(30));
        scenario.send(step());
        scenario.settle();
        assert!(!sharp(&scenario.frame()));
        scenario.advance(SETTLE);
        assert!(sharp(&scenario.frame()));
    }

    #[test]
    fn the_end_of_a_scroll_on_a_still_view_makes_no_new_frame() {
        let (mut scenario, _) = fitted();
        let before = scenario.frame();
        input(&mut scenario, InputEvent::ScrollEnd);
        assert!(Arc::ptr_eq(&before, &scenario.frame()));
    }

    #[test]
    fn fit_and_actual_size_are_exact_at_once_even_while_moving() {
        let jumps = [
            |document| Command::ViewFit { document },
            |document| Command::ViewActualSize { document },
        ];
        for jump in jumps {
            let (mut scenario, document) = fitted();
            pinch(&mut scenario, &[1.3]);
            scenario.send(jump(document));
            scenario.settle();
            assert!(sharp(&scenario.frame()));
        }
    }

    #[test]
    fn at_100_percent_and_above_a_moving_view_keeps_pixels_hard() {
        let (mut scenario, document) = fitted();
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::To { percent: 200.0 },
            anchor: None,
        });
        scenario.settle();
        pinch(&mut scenario, &[1.3]);
        let frame = scenario.frame();
        let last = frame.layers.last().unwrap();
        assert_eq!(last.filter, Filter::Nearest);
    }

    #[test]
    fn a_pinch_counts_from_its_start_so_it_comes_back_exactly() {
        let (mut scenario, _) = fitted();
        let start = scenario.zoom();
        let there_and_back: Vec<f64> = (1..=40)
            .map(|step| 1.0 + f64::from(step) * 0.037)
            .chain((0..40).rev().map(|step| 1.0 + f64::from(step) * 0.037))
            .collect();
        pinch(&mut scenario, &there_and_back);
        assert!(
            (scenario.zoom() - start).abs() < 1e-12,
            "{} {start}",
            scenario.zoom()
        );
    }

    #[test]
    fn the_status_is_published_only_when_the_shown_percentage_changes() {
        let (mut scenario, _) = fitted();
        // 71.428571...% and all three updates show as 71.43%
        pinch(&mut scenario, &[1.000_01]);
        let before = scenario.app.board().status().version;
        pinch(&mut scenario, &[1.000_02, 1.000_03]);
        assert_eq!(scenario.app.board().status().version, before);
        pinch(&mut scenario, &[1.5]);
        assert!(scenario.app.board().status().version > before);
    }

    #[test]
    fn a_document_left_for_another_stops_moving() {
        let (mut scenario, first) = fitted();
        pinch(&mut scenario, &[1.3]);
        scenario.open("/pictures/small.png");
        scenario.send(Command::DocumentActivate { document: first });
        scenario.settle();
        // back on it: still and sharp at once
        assert!(sharp(&scenario.frame()));
    }

    /// A picture larger than the base, so level 0 is a grid of its own; fitted in 500 by 400.
    fn large(scenario: Scenario) -> (Scenario, DocumentId) {
        picture(scenario, "/pictures/large.png", 2100, 1200)
    }

    /// A picture whose level 1 is finer than the base too.
    fn huge(scenario: Scenario) -> (Scenario, DocumentId) {
        picture(scenario, "/pictures/huge.png", 4200, 2400)
    }

    /// `path`, a `width` by `height` picture, opened and fitted in a 500 by 400 view.
    fn picture(
        mut scenario: Scenario,
        path: &str,
        width: u32,
        height: u32,
    ) -> (Scenario, DocumentId) {
        scenario.files.insert(path, super::png(width, height));
        scenario.open(path);
        let document = scenario.active();
        scenario.send(Command::ViewResize {
            document,
            width: 500,
            height: 400,
            scale: 1.0,
        });
        scenario.settle();
        scenario.advance(APART);
        (scenario, document)
    }

    /// Sends `command` and handles it, making no tile.
    fn take(scenario: &mut Scenario, command: Command) {
        scenario.send(command);
        scenario.stepper.step();
    }

    /// The wanted grid: the frame's last layer.
    fn top(frame: &Frame) -> photolith_app::GridId {
        frame.layers.last().unwrap().grid
    }

    #[test]
    fn a_zoom_that_stops_above_100_percent_keeps_showing_the_documents_own_pixels() {
        let (mut scenario, _) = large(Scenario::new());
        pinch(&mut scenario, &[2.0, 4.0, 8.0]);
        let moving = scenario.frame();
        assert_eq!(wanted(&moving), (Filter::Nearest, FrameState::Moving));
        input(&mut scenario, InputEvent::Pinch(Pinch::End));
        let still = scenario.frame();
        // same grid, same sampling: nothing changes when the zoom stops
        assert_eq!(top(&still), top(&moving));
        assert_eq!(wanted(&still), (Filter::Nearest, FrameState::Complete));
    }

    #[test]
    fn at_100_percent_a_still_view_draws_the_documents_own_pixels_one_to_one() {
        let (mut scenario, document) = large(Scenario::new());
        scenario.send(Command::ViewActualSize { document });
        scenario.settle();
        let frame = scenario.frame();
        assert_eq!(wanted(&frame), (Filter::Exact, FrameState::Complete));
        let tile = &frame.layers.last().unwrap().tiles[0];
        assert!((tile.dest.width - f64::from(tile.tile.width)).abs() < 1e-9);
    }

    #[test]
    fn a_jump_keeps_the_grid_before_it_under_the_new_one_until_that_is_complete() {
        let (mut scenario, document) = large(Scenario::new());
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::To { percent: 67.0 },
            anchor: None,
        });
        scenario.settle();
        // complete: the base and the exact grid only
        let settled = scenario.frame();
        assert_eq!(settled.layers.len(), 2);
        let before = top(&settled);

        take(&mut scenario, Command::ViewActualSize { document });
        let jumped = scenario.frame();
        assert!(jumped.layers.iter().any(|layer| layer.grid == before));
        scenario.settle();
        let complete = scenario.frame();
        assert!(sharp(&complete));
        assert!(complete.layers.iter().all(|layer| layer.grid != before));
    }

    #[test]
    fn a_move_past_the_tiles_made_brings_the_stand_ins_back() {
        let (mut scenario, document) = huge(Scenario::new());
        // through level 1 to level 0
        pinch(&mut scenario, &[5.0, 13.0]);
        input(&mut scenario, InputEvent::Pinch(Pinch::End));
        assert_eq!(scenario.frame().layers.len(), 2);

        // past the wanted grid's tiles, within those level 1 made around it: level 1 stands in
        take(
            &mut scenario,
            Command::ViewPan {
                document,
                right: -1000.0,
                down: 0.0,
            },
        );
        let frame = scenario.frame();
        assert_eq!(frame.state, FrameState::Waiting);
        assert_eq!(frame.layers.len(), 3);
        assert!(!frame.layers[1].tiles.is_empty());
    }

    #[test]
    fn a_stand_in_has_tiles_in_view_however_near_another_grid_is_in_zoom() {
        let (mut scenario, document) = huge(Scenario::new());
        // the document's own pixels and level 1, made on the left
        let left = Some(Position { x: 50.0, y: 200.0 });
        for percent in [100.0, 50.0] {
            scenario.send(Command::ViewZoom {
                document,
                change: ZoomChange::To { percent },
                anchor: left,
            });
            scenario.settle();
        }
        // an exact grid at a third, made on the right
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::To { percent: 33.0 },
            anchor: None,
        });
        scenario.settle();
        scenario.send(Command::ViewPan {
            document,
            right: -1000.0,
            down: 0.0,
        });
        scenario.settle();
        let right = top(&scenario.frame());

        // nearer both levels in zoom, which have nothing on the right
        take(
            &mut scenario,
            Command::ViewZoom {
                document,
                change: ZoomChange::To { percent: 60.0 },
                anchor: None,
            },
        );
        let frame = scenario.frame();
        let grids: Vec<_> = frame.layers.iter().map(|layer| layer.grid).collect();
        let stand_ins = &frame.layers[1..frame.layers.len() - 1];
        assert!(
            stand_ins.iter().any(|layer| layer.grid == right),
            "{grids:?}"
        );
        assert!(stand_ins.iter().all(|layer| !layer.tiles.is_empty()));
    }

    #[test]
    fn a_document_left_for_another_keeps_only_the_tiles_its_still_view_shows() {
        let (mut scenario, first) = large(Scenario::new());
        scenario.send(Command::ViewActualSize { document: first });
        scenario.settle();
        // the document's own pixels made along a pan, beside and around the view
        for _ in 0..3 {
            scenario.send(Command::ViewPan {
                document: first,
                right: -300.0,
                down: 0.0,
            });
            scenario.settle();
        }
        let own = top(&scenario.frame());
        assert!(scenario.frame().keep.iter().any(|key| key.grid == own));

        scenario.open("/pictures/small.png");
        take(&mut scenario, Command::DocumentActivate { document: first });
        let frame = scenario.frame();
        assert!(sharp(&frame));
        assert!(
            frame.keep.iter().all(|key| key.grid != own),
            "{}",
            frame.keep.len()
        );
    }

    #[test]
    fn stand_ins_lie_worst_first_and_the_wanted_grid_last() {
        let (mut scenario, _) = huge(Scenario::new());
        let fitted = top(&scenario.frame());
        input(&mut scenario, InputEvent::Pinch(Pinch::Begin));
        let mut grid_at = |scale: f64| {
            let center = center();
            input(
                &mut scenario,
                InputEvent::Pinch(Pinch::Update { scale, center }),
            );
            top(&scenario.frame())
        };
        let first_level = grid_at(5.0);
        let own_pixels = grid_at(7.5);
        let grids: Vec<_> = scenario
            .frame()
            .layers
            .iter()
            .map(|layer| layer.grid)
            .collect();
        // the base, the fitted grid (worse fit), level 1, the wanted grid
        assert_eq!(grids[1..], [fitted, first_level, own_pixels]);
    }

    #[test]
    fn coming_back_to_a_document_above_100_percent_shows_it_whole_at_once() {
        let (mut scenario, first) = large(Scenario::new());
        scenario.send(Command::ViewZoom {
            document: first,
            change: ZoomChange::To { percent: 400.0 },
            anchor: None,
        });
        scenario.settle();
        scenario.open("/pictures/small.png");
        take(&mut scenario, Command::DocumentActivate { document: first });
        assert!(sharp(&scenario.frame()));
    }

    #[test]
    fn the_tiles_around_the_view_are_made_ahead_and_kept() {
        let (mut scenario, document) = large(Scenario::new());
        scenario.send(Command::ViewActualSize { document });
        scenario.settle();
        let frame = scenario.frame();
        // made, and not listed: the ring a pan shows next
        let wanted = top(&frame);
        assert!(frame.keep.iter().any(|key| key.grid == wanted));
    }

    #[test]
    fn a_whole_view_below_100_percent_has_the_level_a_zoom_shows_first_made_ahead() {
        let (mut scenario, document) = huge(Scenario::new());
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::To { percent: 67.0 },
            anchor: None,
        });
        scenario.settle();
        let frame = scenario.frame();
        assert!(sharp(&frame));
        let (base, wanted) = (frame.layers[0].grid, top(&frame));
        let ahead = frame
            .keep
            .iter()
            .map(|key| key.grid)
            .find(|&grid| grid != base && grid != wanted)
            .unwrap();

        // a step out finds that level made
        scenario.advance(APART);
        let anchor = center();
        take(
            &mut scenario,
            Command::ViewZoom {
                document,
                change: ZoomChange::StepOut,
                anchor: Some(anchor),
            },
        );
        assert!(
            scenario
                .frame()
                .layers
                .iter()
                .any(|layer| layer.grid == ahead && !layer.tiles.is_empty())
        );
    }

    #[test]
    fn a_lower_memory_limit_trims_the_reduced_levels_but_never_what_the_view_shows() {
        let (mut scenario, document) = large(Scenario::with_memory(400_000_000));
        scenario.send(Command::ViewActualSize { document });
        scenario.settle();
        for _ in 0..6 {
            scenario.send(Command::ViewPan {
                document,
                right: -300.0,
                down: 0.0,
            });
            scenario.settle();
        }
        let cached = |frame: &Frame| {
            let listed: usize = frame.layers[1..]
                .iter()
                .map(|layer| layer.tiles.len())
                .sum();
            frame.keep.len() + listed
        };
        let before = cached(&scenario.frame());
        scenario.send(Command::PreferenceSet {
            key: "memory.limit".to_owned(),
            value: photolith_app::PreferenceValue::Number(10),
        });
        scenario.settle();
        let frame = scenario.frame();
        assert!(cached(&frame) < before, "{} {before}", cached(&frame));
        assert!(sharp(&frame));
    }

    #[test]
    fn fit_or_100_percent_makes_a_moving_view_still_where_the_zoom_stays() {
        let jumps = [
            |document| Command::ViewFit { document },
            |document| Command::ViewActualSize { document },
        ];
        for jump in jumps {
            let (mut scenario, document) = fitted();
            // start at the jump's zoom, so the pinch returns to it
            scenario.send(jump(document));
            scenario.settle();
            scenario.advance(APART);
            pinch(&mut scenario, &[1.2, 1.0]);
            assert!(!sharp(&scenario.frame()));
            scenario.send(jump(document));
            scenario.settle();
            assert!(sharp(&scenario.frame()));
        }
    }

    #[test]
    fn the_level_ahead_is_made_even_once_the_cache_is_full() {
        let (mut scenario, document) = huge(Scenario::with_memory(300_000_000));
        scenario.send(Command::ViewActualSize { document });
        scenario.settle();
        let own = top(&scenario.frame());
        // fill the cache with level 0 tiles
        for _ in 0..12 {
            scenario.send(Command::ViewPan {
                document,
                right: -400.0,
                down: -150.0,
            });
            scenario.settle();
        }
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::To { percent: 67.0 },
            anchor: None,
        });
        scenario.settle();
        let frame = scenario.frame();
        assert!(sharp(&frame));
        // kept: tiles of a grid that is neither shown nor the cached level 0
        let (base, wanted) = (frame.layers[0].grid, top(&frame));
        assert!(
            frame
                .keep
                .iter()
                .any(|key| ![base, wanted, own].contains(&key.grid))
        );
    }

    #[test]
    fn at_a_reduced_levels_own_zoom_nothing_is_made_ahead_past_the_cap() {
        // a cache too small for level 1's ring
        let (mut scenario, document) = huge(Scenario::with_memory(173_000_000));
        scenario.send(Command::ViewZoom {
            document,
            change: ZoomChange::To { percent: 50.0 },
            anchor: None,
        });
        scenario.settle();
        let frame = scenario.frame();
        assert_eq!(wanted(&frame), (Filter::Exact, FrameState::Complete));
        // no ring: every tile of the level made is in view
        let level = top(&frame);
        assert!(
            frame.keep.iter().all(|key| key.grid != level),
            "{}",
            frame.keep.len()
        );
    }
}
