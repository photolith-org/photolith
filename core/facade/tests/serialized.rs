// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Serialization round-trip tests for facade boundary types.

#![expect(clippy::unwrap_used, reason = "a panic fails the test")]

use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use photolith::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith::{
    App, Command, DocumentId, Environment, FileToken, FrameData, JobId, Position, PreferenceValue,
    Setup, Step, Stepper, Topic, ZoomChange,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T) {
    let text = serde_json::to_string(value).unwrap();
    let back: T = serde_json::from_str(&text).unwrap();
    assert_eq!(&back, value, "{text}");
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&vec![120; (width * height * 4) as usize])
        .unwrap();
    writer.finish().unwrap();
    bytes
}

fn busy_core() -> (App, Stepper, DocumentId) {
    let files = MemoryFiles::default();
    files.insert("/a.png", png(600, 300));
    files.insert("/b.txt", b"not an image".to_vec());
    let clock = Arc::new(ManualClock::default());
    let (app, mut stepper) = App::stepped(Setup {
        files: Arc::new(files),
        store: Arc::new(MemoryStore::default()),
        clock: Arc::clone(&clock) as _,
        memory: 8 << 30,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(|_| {}),
    });
    let settle = |stepper: &mut Stepper| while stepper.step() == Step::Worked {};
    for file in ["/a.png", "/b.txt"] {
        app.send(Command::DocumentOpen {
            file: FileToken(file.to_owned()),
        })
        .unwrap();
        settle(&mut stepper);
    }
    let document = app.board().documents().state.active.unwrap();
    app.send(Command::ViewResize {
        document,
        width: 400,
        height: 300,
    })
    .unwrap();
    settle(&mut stepper);
    // the resize was a zoom step; the next comes after a burst's time
    clock.advance(Duration::from_millis(500));
    // not 100%, where the base would be the wanted grid
    app.send(Command::ViewZoom {
        document,
        change: ZoomChange::Scale { factor: 1.2 },
        anchor: Some(Position { x: 10.0, y: 10.0 }),
    })
    .unwrap();
    app.send(Command::JobCancel { job: JobId(999) }).unwrap();
    // Process the zoom and rejection, then render one tile of the new grid.
    stepper.step();
    stepper.step();
    stepper.step();
    (app, stepper, document)
}

#[test]
fn every_topic_survives_serialization() {
    let (app, _stepper, _) = busy_core();
    for topic in Topic::ALL {
        let snapshot = app.board().snapshot(topic);
        assert!(snapshot.version > 0, "{topic:?} was never published");
        round_trip(&snapshot);
    }
}

#[test]
fn a_frame_survives_serialization_and_its_pixels_come_by_handle() {
    let (app, _stepper, document) = busy_core();
    let frame: FrameData = app.board().frame_data(document).unwrap();
    // the base, the previous grid standing in, the new one with its first tile
    let [_, stand_in, target] = &frame.layers[..] else {
        panic!("{frame:?}");
    };
    assert!(
        !stand_in.tiles.is_empty() && !target.tiles.is_empty(),
        "{frame:?}"
    );
    round_trip(&frame);

    let native = app.board().frame(document).unwrap();
    let first = &target.tiles[0];
    let pixels = app.board().pixels(&first.tile).unwrap();
    let shown = &native.layers[2].tiles[0].tile.pixels;
    assert_eq!(pixels.as_ptr(), shown.as_ptr(), "shared, not copied");
    assert_eq!(pixels.len(), (first.width * first.height * 4) as usize);
    assert!(app.board().pixels(&stand_in.tiles[0].tile).is_some());

    let mut gone = first.tile;
    gone.version += 1;
    assert!(app.board().pixels(&gone).is_none());
}

#[test]
fn tiles_ahead_survive_serialization_and_their_pixels_come_by_handle() {
    // past the base's extent, so at 100% the tiles around the view are made ahead
    let files = MemoryFiles::default();
    files.insert("/large.png", png(2100, 1200));
    let (app, mut stepper) = App::stepped(Setup {
        files: Arc::new(files),
        store: Arc::new(MemoryStore::default()),
        clock: Arc::new(ManualClock::default()),
        memory: 8 << 30,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(|_| {}),
    });
    let settle = |stepper: &mut Stepper| while stepper.step() == Step::Worked {};
    app.send(Command::DocumentOpen {
        file: FileToken("/large.png".to_owned()),
    })
    .unwrap();
    settle(&mut stepper);
    let document = app.board().documents().state.active.unwrap();
    for command in [
        Command::ViewResize {
            document,
            width: 500,
            height: 400,
        },
        Command::ViewActualSize { document },
    ] {
        app.send(command).unwrap();
        settle(&mut stepper);
    }
    let frame: FrameData = app.board().frame_data(document).unwrap();
    assert!(!frame.ahead.is_empty());
    round_trip(&frame);
    let ahead = frame.ahead[0];
    let pixels = app.board().pixels(&ahead.tile).unwrap();
    assert_eq!(pixels.len(), (ahead.width * ahead.height * 4) as usize);
}

#[test]
fn a_command_in_serialized_form_drives_the_core() {
    let (app, mut stepper, _) = busy_core();
    let text = r#"{"command":"preference.set","key":"memory.limit","value":40}"#;
    let command: Command = serde_json::from_str(text).unwrap();
    app.send(command).unwrap();
    while stepper.step() == Step::Worked {}
    let state = app.board().preferences().state;
    let limit = state
        .entries()
        .find(|entry| entry.key == "memory.limit")
        .unwrap();
    assert_eq!(limit.value, PreferenceValue::Number(40));
}

#[test]
fn input_events_survive_serialization() {
    use photolith::{InputEvent, Modifiers, Phase, Pinch, Scroll, ScrollUnit};
    let at = Position { x: 12.5, y: 40.0 };
    let events = vec![
        InputEvent::Drag {
            phase: Phase::Begin,
            at,
        },
        InputEvent::Scroll(Scroll {
            unit: ScrollUnit::Surface,
            dx: -3.0,
            dy: 7.5,
            at,
            modifiers: Modifiers {
                primary: true,
                shift: false,
                alt: true,
            },
        }),
        InputEvent::Pinch(Pinch::Begin),
        InputEvent::Pinch(Pinch::Update {
            scale: 1.75,
            center: at,
        }),
        InputEvent::Pinch(Pinch::End),
        InputEvent::ScrollEnd,
    ];
    round_trip(&events);
}

#[test]
fn a_named_key_survives_serialization_by_its_name() {
    use photolith::{KeyLayout, KeyPress, Modifiers, NamedKey};
    let pressed = KeyPress {
        typed: None,
        layout: KeyLayout::Latin,
        place: None,
        named: Some(NamedKey::PageDown),
        modifiers: Modifiers {
            primary: true,
            shift: true,
            alt: false,
        },
        repeated: true,
    };
    round_trip(&pressed);
    let text = serde_json::to_string(&pressed).unwrap();
    assert!(text.contains(r#""named":"page-down""#), "{text}");
}
