// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Headless scenario harness driving the core strictly through serialized JSON
//! commands, topic snapshots, and tile handles.

use std::sync::Arc;

use photolith::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith::{
    App, Command, DocumentId, Environment, FrameData, Setup, Step, Stepper, Ticket, TokenValue,
    Topic,
};
use photolith_golden::Picture;
use serde_json::Value;

/// Stepped core instance backed by in-memory platform services.
pub struct Scenario {
    app: App,
    stepper: Stepper,
    files: Arc<MemoryFiles>,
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
        let (app, stepper) = App::stepped(Setup {
            files: Arc::clone(&files) as _,
            store: Arc::new(MemoryStore::default()),
            clock: Arc::new(ManualClock::default()),
            memory: 8 << 30,
            environment: Environment::default(),
            log: "/logs/photolith.log".to_owned(),
            signal: Arc::new(|_| {}),
        });
        Self {
            app,
            stepper,
            files,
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

    /// Advances the core stepper until no pending work remains.
    pub fn settle(&mut self) {
        while self.stepper.step() == Step::Worked {}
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

    /// Composites `document`'s completed frame into a `width` by `height`
    /// [`Picture`] via JSON frame data and tile handles.
    ///
    /// # Errors
    ///
    /// Returns [`Trouble`] if no frame exists, the frame is incomplete or has
    /// stale stand-ins, or a tile handle is missing.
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
        if !frame.complete || !frame.stale.is_empty() {
            return Err(Trouble(
                "the frame still waits for tiles; settle first".to_owned(),
            ));
        }
        let mut picture = Picture::filled(width, height, self.surround()?);
        for tile in &frame.tiles {
            let pixels = board
                .pixels(&tile.tile)
                .ok_or_else(|| Trouble(format!("{:?} is gone", tile.tile)))?;
            picture.place(tile.x, tile.y, tile.width, &pixels);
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
