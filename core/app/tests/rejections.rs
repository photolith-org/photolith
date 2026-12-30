// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Command rejection tests covering invalid inputs across every command.

#![expect(clippy::unwrap_used, reason = "a panic fails the test")]

use std::collections::BTreeSet;
use std::sync::Arc;

use photolith_app::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith_app::{
    App, ColumnId, Command, Corner, DockItem, DockPlace, DocumentId, Environment, FileToken, Fold,
    GroupId, JobId, JobState, Panel, Position, PreferenceValue, Rejection, Setup, Step, StepSize,
    Stepper, Topic, Toward, ZoomChange,
};

fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 4, 4);
    encoder.set_color(png::ColorType::Grayscale);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[7; 16]).unwrap();
    writer.finish().unwrap();
    bytes
}

fn core() -> (App, Stepper, DocumentId) {
    let files = MemoryFiles::default();
    files.insert("/a.png", png());
    let (app, mut stepper) = App::stepped(Setup {
        files: Arc::new(files),
        store: Arc::new(MemoryStore::default()),
        clock: Arc::new(ManualClock::default()),
        memory: 8 << 30,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(|_| {}),
    });
    app.send(Command::DocumentOpen {
        file: FileToken("/a.png".to_owned()),
    })
    .unwrap();
    while stepper.step() == Step::Worked {}
    let document = app.board().documents().state.active.unwrap();
    (app, stepper, document)
}

fn number(field: &str) -> Rejection {
    Rejection::BadNumber {
        field: field.to_owned(),
    }
}

fn bad_commands(document: DocumentId) -> Vec<(Command, Rejection)> {
    let mut cases = unknown_targets();
    cases.splice(2..2, bad_numbers(document));
    cases.extend(bad_settings());
    cases.extend(bad_dock());
    cases
}

fn bad_dock() -> Vec<(Command, Rejection)> {
    let missing = Panel::Info;
    let not_docked = || Rejection::NotDocked { panel: missing };
    let group = GroupId(999);
    let column = ColumnId(999);
    vec![
        (Command::DockSelect { panel: missing }, not_docked()),
        (
            Command::DockCollapse {
                group,
                collapsed: true,
            },
            Rejection::UnknownGroup { group },
        ),
        (
            Command::DockFold {
                column,
                fold: Fold::Icons,
            },
            Rejection::UnknownColumn { column },
        ),
        (
            Command::DockResizeColumn { column, size: 300 },
            Rejection::UnknownColumn { column },
        ),
        (
            Command::DockResizeGroup { group, size: 300 },
            Rejection::UnknownGroup { group },
        ),
        (
            Command::DockResizeColumn { column, size: 0 },
            number("size"),
        ),
        (Command::DockResizeGroup { group, size: 0 }, number("size")),
        (
            Command::DockMove {
                item: DockItem::Panel {
                    panel: Panel::Layers,
                },
                to: DockPlace::Tab { group, index: 0 },
            },
            Rejection::UnknownGroup { group },
        ),
        (Command::DockClose { panel: missing }, not_docked()),
        (
            Command::DockCloseGroup { group },
            Rejection::UnknownGroup { group },
        ),
        (
            Command::ToolSelect {
                tool: photolith_app::Tool::SpotHealingBrush,
            },
            Rejection::ToolUnavailable {
                tool: photolith_app::Tool::SpotHealingBrush,
            },
        ),
    ]
}

fn unknown_targets() -> Vec<(Command, Rejection)> {
    let missing = DocumentId(999);
    let unknown = || Rejection::UnknownDocument { document: missing };
    vec![
        (Command::DocumentClose { document: missing }, unknown()),
        (Command::DocumentActivate { document: missing }, unknown()),
        (
            Command::DocumentMove {
                document: missing,
                index: 0,
            },
            unknown(),
        ),
        (
            Command::ViewStep {
                document: missing,
                toward: Toward::Down,
                size: StepSize::Screenful,
            },
            unknown(),
        ),
        (
            Command::ViewCorner {
                document: missing,
                corner: Corner::TopLeft,
            },
            unknown(),
        ),
        (Command::ViewFit { document: missing }, unknown()),
        (Command::ViewActualSize { document: missing }, unknown()),
        (
            Command::ViewResize {
                document: missing,
                width: 10,
                height: 10,
                scale: 1.0,
            },
            unknown(),
        ),
        (
            Command::JobCancel { job: JobId(999) },
            Rejection::UnknownJob { job: JobId(999) },
        ),
    ]
}

fn bad_numbers(document: DocumentId) -> Vec<(Command, Rejection)> {
    let scale = |factor| Command::ViewZoom {
        document,
        change: ZoomChange::Scale { factor },
        anchor: None,
    };
    let anchor = Command::ViewZoom {
        document,
        change: ZoomChange::StepIn,
        anchor: Some(Position {
            x: f64::NAN,
            y: 0.0,
        }),
    };
    let pan = Command::ViewPan {
        document,
        right: f64::INFINITY,
        down: 0.0,
    };
    vec![
        (scale(0.0), number("factor")),
        (scale(f64::NAN), number("factor")),
        (scale(f64::INFINITY), number("factor")),
        (
            Command::ViewZoom {
                document,
                change: ZoomChange::To { percent: -50.0 },
                anchor: None,
            },
            number("percent"),
        ),
        (anchor, number("anchor")),
        (pan, number("right, down")),
        (
            Command::ViewScroll {
                document,
                across: f64::NAN,
                down: 0.0,
            },
            number("across, down"),
        ),
        (
            Command::ViewResize {
                document,
                width: 10,
                height: 10,
                scale: 0.0,
            },
            number("scale"),
        ),
        (
            Command::WindowGeometry {
                width: 0,
                height: 600,
                maximized: false,
            },
            number("width, height"),
        ),
    ]
}

fn bad_settings() -> Vec<(Command, Rejection)> {
    let set = |key: &str, value| Command::PreferenceSet {
        key: key.to_owned(),
        value,
    };
    vec![
        (
            set("memory.speed", PreferenceValue::Number(1)),
            Rejection::UnknownPreference {
                key: "memory.speed".to_owned(),
            },
        ),
        (
            set("memory.limit", PreferenceValue::Choice("lots".to_owned())),
            Rejection::BadPreferenceValue {
                key: "memory.limit".to_owned(),
            },
        ),
    ]
}

#[test]
fn every_bad_command_is_turned_down_with_its_reason_and_changes_nothing() {
    let (app, mut stepper, document) = core();
    let before: Vec<u64> = Topic::ALL
        .iter()
        .filter(|topic| **topic != Topic::Rejections)
        .map(|topic| app.board().snapshot(*topic).version)
        .collect();

    // Send sequentially to avoid coalescing and check each before ring-buffer eviction.
    for (command, rejection) in bad_commands(document) {
        let id = command.id().to_owned();
        let ticket = app.send(command).unwrap();
        while stepper.step() == Step::Worked {}
        let latest = app
            .board()
            .rejections()
            .state
            .rejections
            .last()
            .cloned()
            .unwrap();
        assert_eq!(
            (latest.ticket, latest.command, latest.rejection),
            (ticket, id, rejection)
        );
    }

    let after: Vec<u64> = Topic::ALL
        .iter()
        .filter(|topic| **topic != Topic::Rejections)
        .map(|topic| app.board().snapshot(*topic).version)
        .collect();
    assert_eq!(after, before);
}

/// Commands whose inputs are always valid at dispatch time.
const ALWAYS_TAKEN: [&str; 5] = [
    "dock.lanes",
    "dock.reset",
    "dock.show",
    "document.open",
    "environment.change",
];

#[test]
fn the_table_covers_every_command_that_can_be_wrong() {
    let (app, _, document) = core();
    let covered: BTreeSet<&str> = bad_commands(document)
        .iter()
        .map(|(command, _)| command.id())
        .collect();
    let state = app.board().commands().state;
    let every: BTreeSet<&str> = state
        .commands
        .iter()
        .map(|entry| entry.id.as_str())
        .collect();
    let missing: Vec<&str> = every.difference(&covered).copied().collect();
    assert_eq!(missing, ALWAYS_TAKEN);
}

#[test]
fn a_file_that_cannot_be_opened_fails_its_job_instead() {
    // any token is a valid command; what it names is the job's business
    let (app, mut stepper, _) = core();
    app.send(Command::DocumentOpen {
        file: FileToken(String::new()),
    })
    .unwrap();
    while stepper.step() == Step::Worked {}
    let jobs = app.board().jobs().state;
    assert!(matches!(
        jobs.jobs.last().unwrap().state,
        JobState::Failed { .. }
    ));
    assert_eq!(app.board().rejections().version, 0);
}

#[test]
fn a_bad_pan_or_scroll_is_not_merged_into_a_good_one() {
    let (app, mut stepper, document) = core();
    let pan = |right| Command::ViewPan {
        document,
        right,
        down: 0.0,
    };
    app.send(pan(-1.0)).unwrap();
    let bad_pan = app.send(pan(f64::NAN)).unwrap();
    let scroll = |across| Command::ViewScroll {
        document,
        across,
        down: 0.0,
    };
    app.send(scroll(10.0)).unwrap();
    let bad_scroll = app.send(scroll(f64::INFINITY)).unwrap();
    while stepper.step() == Step::Worked {}
    let rejections = app.board().rejections().state;
    assert_eq!(rejections.rejections.len(), 2);
    assert_eq!(rejections.rejections[0].ticket, bad_pan);
    assert_eq!(rejections.rejections[1].ticket, bad_scroll);
}
