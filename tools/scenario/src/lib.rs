// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Headless scenario harness driving the core strictly through serialized JSON
//! commands, topic snapshots, and tile handles.

use std::sync::Arc;
use std::time::Duration;

use photolith::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith::{
    App, CheckerData, Command, DocumentId, Environment, FilterData, FrameData, FrameStateData,
    Setup, Step, Stepper, Ticket, TokenValue, Topic,
};
use photolith_golden::Picture;
use serde_json::Value;

/// Time [`Scenario::settle`] lets pass when idle: past any core wait, such as a zoom settling.
const WAIT: Duration = Duration::from_secs(10);

/// Stepped core instance backed by in-memory platform services.
pub struct Scenario {
    app: App,
    stepper: Stepper,
    files: Arc<MemoryFiles>,
    clock: Arc<ManualClock>,
}

/// Error returned when a scenario step fails.
#[derive(Debug)]
pub struct Trouble(pub String);

impl Default for Scenario {
    fn default() -> Self {
        Self::new()
    }
}

impl Scenario {
    /// Creates an English scenario with 8 GiB simulated RAM and no files.
    #[must_use]
    pub fn new() -> Self {
        let files = Arc::new(MemoryFiles::default());
        let clock = Arc::new(ManualClock::default());
        let (app, stepper) = App::stepped(Setup {
            files: Arc::clone(&files) as _,
            store: Arc::new(MemoryStore::default()),
            clock: Arc::clone(&clock) as _,
            memory: 8 << 30,
            environment: Environment::default(),
            log: "/logs/photolith.log".to_owned(),
            signal: Arc::new(|_| {}),
        });
        Self {
            app,
            stepper,
            files,
            clock,
        }
    }

    /// Registers `content` under file token `token`.
    pub fn add_file(&self, token: &str, content: Vec<u8>) {
        self.files.insert(token, content);
    }

    /// Parses and sends a JSON-encoded command.
    ///
    /// # Errors
    ///
    /// Returns [`Trouble`] if JSON parsing fails or the core refuses the command.
    pub fn send(&self, json: &str) -> Result<Ticket, Trouble> {
        let command: Command =
            serde_json::from_str(json).map_err(|error| Trouble(format!("{json}: {error}")))?;
        self.app
            .send(command)
            .map_err(|refused| Trouble(format!("{json}: {refused:?}")))
    }

    /// Steps the core until no work remains, letting time pass while it waits (a view settling),
    /// so each command comes apart from the one before.
    pub fn settle(&mut self) {
        loop {
            while self.stepper.step() == Step::Worked {}
            self.clock.advance(WAIT);
            if self.stepper.step() != Step::Worked {
                break;
            }
        }
    }

    /// Returns a topic's current snapshot as JSON.
    ///
    /// # Errors
    ///
    /// Returns [`Trouble`] if serialization fails.
    pub fn topic(&self, topic: Topic) -> Result<Value, Trouble> {
        let snapshot = self.app.board().snapshot(topic);
        serde_json::to_value(snapshot).map_err(|error| Trouble(error.to_string()))
    }

    /// Returns the active document ID from the `Documents` topic.
    ///
    /// # Errors
    ///
    /// Returns [`Trouble`] if no document is active or topic serialization fails.
    pub fn active(&self) -> Result<DocumentId, Trouble> {
        let topic = self.topic(Topic::Documents)?;
        let active = topic["state"]["state"]["active"].as_u64();
        active
            .map(DocumentId)
            .ok_or_else(|| Trouble(format!("no active document in {topic}")))
    }

    /// Composites `document`'s complete frame into a `width` by `height` [`Picture`] through JSON
    /// and tile handles, as a presenter shows it still: the wanted grid, sampled nearest, each
    /// tile in its clip over the checkerboard.
    ///
    /// # Errors
    ///
    /// Returns [`Trouble`] if no frame exists, the view still moves or waits
    /// for tiles, or a tile handle is missing.
    pub fn picture(
        &self,
        document: DocumentId,
        width: u32,
        height: u32,
    ) -> Result<Picture, Trouble> {
        let board = self.app.board();
        let frame = board
            .frame_data(document)
            .ok_or_else(|| Trouble("no frame".to_owned()))?;
        let text = serde_json::to_string(&frame).map_err(|error| Trouble(error.to_string()))?;
        let frame: FrameData =
            serde_json::from_str(&text).map_err(|error| Trouble(error.to_string()))?;
        let still = frame
            .layers
            .last()
            .filter(|layer| matches!(layer.filter, FilterData::Exact | FilterData::Nearest));
        let (Some(still), FrameStateData::Complete) = (still, frame.state) else {
            return Err(Trouble(
                "the view still moves or waits for tiles; settle first".to_owned(),
            ));
        };
        let mut picture = Picture::filled(width, height, self.surround()?);
        for tile in &still.tiles {
            let pixels = board
                .pixels(&tile.tile)
                .ok_or_else(|| Trouble(format!("{:?} is gone", tile.tile)))?;
            let clip = tile.clip;
            // the tile pixel under each device pixel's center
            let (columns, rows) = (tile.width.cast_signed(), tile.height.cast_signed());
            let pick = |at: i32, from: f64, across: f64, count: i32| {
                let stretch = across / f64::from(count);
                floor((f64::from(at) + 0.5 - from) / stretch).clamp(0, count - 1)
            };
            let mut laid = Vec::new();
            for y in clip.top..clip.bottom {
                let row = index(pick(y, tile.dest.top, tile.dest.down, rows));
                for x in clip.left..clip.right {
                    let column = index(pick(x, tile.dest.left, tile.dest.across, columns));
                    let pixel = pixels.as_chunks::<4>().0[row * index(columns) + column];
                    laid.extend(over_checker(pixel, &frame.checker, x, y));
                }
            }
            let across = u32::try_from(clip.right - clip.left).unwrap_or(0);
            picture.place(clip.left, clip.top, across, &laid);
        }
        Ok(picture)
    }

    fn surround(&self) -> Result<[u8; 4], Trouble> {
        let topic = self.topic(Topic::Appearance)?;
        let tokens = topic["state"]["state"]["tokens"].clone();
        let tokens: Vec<photolith::TokenEntry> =
            serde_json::from_value(tokens).map_err(|error| Trouble(error.to_string()))?;
        let surround = tokens.iter().find(|token| token.key == "surface.surround");
        match surround.map(|token| token.value) {
            Some(TokenValue::Color(color)) => Ok(color),
            _ => Err(Trouble("no surround in the appearance topic".to_owned())),
        }
    }
}

/// The largest whole number at most `value`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "pixels of a picture, far inside i32"
)]
fn floor(value: f64) -> i32 {
    value.floor() as i32
}

fn index(value: i32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// A premultiplied pixel over the checkerboard at (`x`, `y`), rounded as a presenter rounds.
fn over_checker(pixel: [u8; 4], checker: &CheckerData, x: i32, y: i32) -> [u8; 4] {
    let square = i32::try_from(checker.square.get()).unwrap_or(i32::MAX);
    let parity = (x - checker.left).div_euclid(square) + (y - checker.top).div_euclid(square);
    let behind = if parity % 2 == 0 {
        checker.light
    } else {
        checker.dark
    };
    let uncovered = 255 - u32::from(pixel[3]);
    let mix = |color: u8, under: u8| {
        let under = (u32::from(under) * uncovered + 127) / 255;
        u8::try_from(u32::from(color) + under).unwrap_or(u8::MAX)
    };
    [
        mix(pixel[0], behind[0]),
        mix(pixel[1], behind[1]),
        mix(pixel[2], behind[2]),
        255,
    ]
}

/// Encodes a synthetic `width` by `height` RGBA test PNG (gradient, 1px red border,
/// and central alpha vignette).
///
/// # Errors
///
/// Returns [`Trouble`] if PNG encoding fails.
pub fn test_image(width: u32, height: u32) -> Result<Vec<u8>, Trouble> {
    let byte = |value: u32| u8::try_from(value.min(255)).unwrap_or(u8::MAX);
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let edge = x == 0 || y == 0 || x + 1 == width || y + 1 == height;
            let (across, down) = (x.abs_diff(width / 2), y.abs_diff(height / 2));
            let radius = width.min(height) / 3;
            let alpha = byte((across * across + down * down) * 255 / (radius * radius).max(1));
            let pixel = if edge {
                [255, 0, 0, 255]
            } else {
                [byte(x * 255 / width), byte(y * 255 / height), 128, alpha]
            };
            pixels.extend(pixel);
        }
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder
        .write_header()
        .map_err(|error| Trouble(error.to_string()))?;
    writer
        .write_image_data(&pixels)
        .map_err(|error| Trouble(error.to_string()))?;
    writer
        .finish()
        .map_err(|error| Trouble(error.to_string()))?;
    Ok(bytes)
}
