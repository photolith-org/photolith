// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Concurrency test verifying interactive tile rendering during blocked background I/O.

#![expect(clippy::unwrap_used, reason = "a panic fails the test")]

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use photolith_app::memory::MemoryStore;
use photolith_app::{
    App, Change, Command, DocumentId, Environment, FileToken, Files, Frame, FrameState, LayerTile,
    Setup, SystemClock,
};

/// Blocks `read("slow.png")` until released by the test.
struct Held {
    image: Vec<u8>,
    release: Mutex<Receiver<()>>,
}

impl Files for Held {
    fn read(&self, file: &FileToken) -> Result<Vec<u8>, String> {
        if file.0 == "slow.png" {
            self.release
                .lock()
                .unwrap()
                .recv()
                .map_err(|error| error.to_string())?;
        }
        Ok(self.image.clone())
    }

    fn name(&self, file: &FileToken) -> String {
        file.0.clone()
    }
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Grayscale);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&vec![90; (width * height) as usize])
        .unwrap();
    writer.finish().unwrap();
    bytes
}

const WAIT: Duration = Duration::from_secs(10);

/// The tiles of the grid a still view shows: the frame's last layer.
fn shown(frame: &Frame) -> &[LayerTile] {
    frame.layers.last().map_or(&[], |layer| &layer.tiles)
}

fn wait_until(changes: &Receiver<Change>, mut done: impl FnMut() -> bool) {
    while !done() {
        changes.recv_timeout(WAIT).unwrap();
    }
}

#[test]
fn panning_goes_on_while_a_file_is_opening() {
    let (release, released) = mpsc::channel();
    let (changes, received) = mpsc::channel();
    let app = App::start(Setup {
        files: Arc::new(Held {
            // past the base's extent, so at 100% the view's tiles are made as it pans
            image: png(2100, 2100),
            release: Mutex::new(released),
        }),
        store: Arc::new(MemoryStore::default()),
        clock: Arc::new(SystemClock::new()),
        memory: 8 << 30,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(move |change| {
            let _ = changes.send(change);
        }),
    });
    let board = app.board();

    app.send(Command::DocumentOpen {
        file: FileToken("quick.png".to_owned()),
    })
    .unwrap();
    wait_until(&received, || board.status().state.zoom.is_some());
    let document: DocumentId = board.documents().state.active.unwrap();
    app.send(Command::ViewResize {
        document,
        width: 300,
        height: 300,
        scale: 1.0,
    })
    .unwrap();
    app.send(Command::ViewActualSize { document }).unwrap();
    wait_until(&received, || {
        board
            .frame(document)
            .is_some_and(|frame| frame.state == FrameState::Complete && shown(&frame).len() == 4)
    });

    // Another open is stuck on a worker, as a large file would be.
    app.send(Command::DocumentOpen {
        file: FileToken("slow.png".to_owned()),
    })
    .unwrap();
    wait_until(&received, || board.jobs().state.jobs.len() == 2);
    app.send(Command::DocumentActivate { document }).unwrap();

    // Pan far enough that new tiles are needed, and see them arrive while
    // the open is still running.
    let before = shown(&board.frame(document).unwrap())
        .iter()
        .map(|tile| tile.key.coord)
        .max()
        .unwrap();
    app.send(Command::ViewPan {
        document,
        right: -400.0,
        down: -400.0,
    })
    .unwrap();
    wait_until(&received, || {
        let frame = board.frame(document).unwrap();
        let tiles = shown(&frame);
        frame.state == FrameState::Complete
            && tiles.len() == 4
            && tiles.iter().map(|tile| tile.key.coord).max().unwrap() > before
    });
    let opening = &board.jobs().state.jobs[1];
    assert!(!opening.state.ended(), "{:?}", opening.state);

    release.send(()).unwrap();
    wait_until(&received, || board.jobs().state.jobs[1].state.ended());
    assert_eq!(board.documents().state.documents.len(), 2);
    assert_eq!(board.notices().state.notices, []);
}
