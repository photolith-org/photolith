// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Bad input for every command: each is turned down with a typed reason
//! under its ticket, and nothing changes.

#![expect(
    clippy::unwrap_used,
    reason = "the lint guards code that handles input; a test that panics has simply failed"
)]

use std::collections::BTreeSet;
use std::sync::Arc;

use photolith_app::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith_app::{
    App, Command, DocumentId, Environment, FileToken, JobId, JobState, Position, PreferenceValue,
    Rejection, Setup, Step, Stepper, Topic, ZoomChange,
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

/// A core with one small document open.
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

/// Every command with a bad value, and the reason it must be turned down.
fn bad_commands(document: DocumentId) -> Vec<(Command, Rejection)> {
    let mut cases = unknown_targets();
    cases.splice(2..2, bad_numbers(document));
    cases.extend(bad_settings());
    cases
}

/// Commands naming a document or job that does not exist.
fn unknown_targets() -> Vec<(Command, Rejection)> {
    let missing = DocumentId(999);
    let unknown = || Rejection::UnknownDocument { document: missing };
    vec![
        (Command::DocumentClose { document: missing }, unknown()),
        (Command::DocumentActivate { document: missing }, unknown()),
        (Command::ViewFit { document: missing }, unknown()),
        (Command::ViewActualSize { document: missing }, unknown()),
        (
            Command::ViewResize {
                document: missing,
                width: 10,
                height: 10,
            },
            unknown(),
        ),
        (
            Command::JobCancel { job: JobId(999) },
            Rejection::UnknownJob { job: JobId(999) },
        ),
    ]
}

/// View commands with a number that is not finite or out of range.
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
        (anchor, number("anchor")),
        (pan, number("right, down")),
    ]
}

/// Preferences and settings the core does not take.
fn bad_settings() -> Vec<(Command, Rejection)> {
    let set = |key: &str, value| Command::PreferenceSet {
        key: key.to_owned(),
        value,
    };
    let environment = Environment {
        text_scale: -1.0,
        ..Environment::default()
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
        (
            Command::EnvironmentChange { environment },
            number("text_scale"),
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

    let cases = bad_commands(document);
    let mut expected = Vec::new();
    for (command, rejection) in cases {
        let id = command.id().to_owned();
        let ticket = app.send(command).unwrap();
        expected.push((ticket, id, rejection));
        // one at a time, so no two pans or pinches are merged
        while stepper.step() == Step::Worked {}
    }

    let rejections = app.board().rejections().state.rejections.clone();
    let got: Vec<_> = rejections
        .into_iter()
        .map(|entry| (entry.ticket, entry.command, entry.rejection))
        .collect();
    assert_eq!(got, expected);

    let after: Vec<u64> = Topic::ALL
        .iter()
        .filter(|topic| **topic != Topic::Rejections)
        .map(|topic| app.board().snapshot(*topic).version)
        .collect();
    assert_eq!(after, before);
}

#[test]
fn the_table_covers_every_command_but_open() {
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
    let missing: Vec<&&str> = every.difference(&covered).collect();
    assert_eq!(missing, [&"document.open"]);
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
fn a_bad_pan_is_not_merged_into_a_good_one() {
    let (app, mut stepper, document) = core();
    let pan = |right| Command::ViewPan {
        document,
        right,
        down: 0.0,
    };
    app.send(pan(-1.0)).unwrap();
    let bad = app.send(pan(f64::NAN)).unwrap();
    while stepper.step() == Step::Worked {}
    let rejections = app.board().rejections().state;
    assert_eq!(rejections.rejections.len(), 1);
    assert_eq!(rejections.rejections[0].ticket, bad);
}
