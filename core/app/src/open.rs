// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The work of opening a file, done on a worker: read, decode, and prepare
//! the reduced copies the view is made from.

use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use photolith_codecs::{DecodeError, ImageInfo};
use photolith_document::{CanvasSize, Document};
use photolith_pixels::{Canvas, Progress, TileGrid};
use photolith_render::{Pyramid, RenderError, pyramid_bytes};

use crate::budget::{Budget, Reservation};
use crate::command::FileToken;
use crate::error::Error;
use crate::services::Files;
use crate::text::Bytes;

/// The stages of opening, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Reading,
    Decoding,
    Preparing,
}

/// An opened file.
pub(crate) struct Loaded {
    pub(crate) document: Document,
    pub(crate) pyramid: Arc<Pyramid>,
    /// The document's memory; held as long as the document is open.
    pub(crate) memory: Reservation,
}

/// How opening ended.
pub(crate) enum Ending {
    Loaded(Box<Loaded>),
    Failed(Error),
    Cancelled,
}

/// Turns the progress of a stage into reports, one each time the shown
/// percentage changes, and stops the work once `cancel` is set.
struct Reporter<'a> {
    cancel: &'a AtomicBool,
    report: &'a mut dyn FnMut(Stage, Option<f64>),
    percent: Option<u64>,
}

impl Reporter<'_> {
    fn stage(&mut self, stage: Stage) -> ControlFlow<()> {
        self.percent = None;
        (self.report)(stage, None);
        self.check()
    }

    fn check(&self) -> ControlFlow<()> {
        if self.cancel.load(Ordering::Relaxed) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a whole percentage is exact in a float"
    )]
    fn advance(&mut self, stage: Stage, progress: Progress) -> ControlFlow<()> {
        let percent = progress
            .done
            .saturating_mul(100)
            .checked_div(progress.total)
            .unwrap_or(100);
        if self.percent != Some(percent) {
            self.percent = Some(percent);
            (self.report)(stage, Some(percent as f64 / 100.0));
        }
        self.check()
    }
}

/// Opens `file` if its memory fits `budget`. `report` hears each stage and
/// its progress; the work stops once `cancel` is set.
pub(crate) fn open(
    files: &dyn Files,
    file: &FileToken,
    budget: &Arc<Budget>,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(Stage, Option<f64>),
) -> Ending {
    let name = files.name(file);
    let mut reporter = Reporter {
        cancel,
        report,
        percent: None,
    };
    match load(files, file, &name, budget, &mut reporter) {
        Ok(loaded) => Ending::Loaded(Box::new(loaded)),
        Err(None) => Ending::Cancelled,
        Err(Some(error)) => Ending::Failed(error),
    }
}

/// Opens `file`, failing with the error, or with nothing when cancelled.
fn load(
    files: &dyn Files,
    file: &FileToken,
    name: &str,
    budget: &Arc<Budget>,
    reporter: &mut Reporter<'_>,
) -> Result<Loaded, Option<Error>> {
    let stopped = |flow: ControlFlow<()>| if flow.is_break() { Err(None) } else { Ok(()) };
    stopped(reporter.stage(Stage::Reading))?;
    let bytes = files.read(file).map_err(|detail| {
        Some(Error::Unreadable {
            name: name.to_owned(),
            detail,
        })
    })?;
    stopped(reporter.check())?;

    let decoding = |error| decode_error(error, name);
    let image = photolith_codecs::open(&bytes).map_err(decoding)?;
    let info = image.info();
    let canvas = CanvasSize::new(info.width, info.height).ok_or_else(|| {
        Some(Error::Damaged {
            name: name.to_owned(),
            detail: format!("a canvas of {}x{} pixels", info.width, info.height),
        })
    })?;
    let estimate = Estimate::new(canvas, &info, &bytes);
    let mut memory = budget.reserve(estimate.peak).map_err(|available| {
        Some(Error::TooLarge {
            name: name.to_owned(),
            needed: Bytes(estimate.peak),
            limit: Bytes(available),
        })
    })?;
    stopped(reporter.stage(Stage::Decoding))?;
    let image = image
        .decode(&mut |progress| reporter.advance(Stage::Decoding, progress))
        .map_err(decoding)?;
    drop(bytes);

    let document = Document::from_image(canvas, image.pixels, image.profile.map(Into::into));
    stopped(reporter.stage(Stage::Preparing))?;
    let layer = Arc::clone(document.layer());
    let pyramid = Pyramid::build(canvas, layer, &mut |progress| {
        reporter.advance(Stage::Preparing, progress)
    })
    .map_err(render_error)?;
    memory.shrink_to(estimate.kept);
    Ok(Loaded {
        document,
        pyramid: Arc::new(pyramid),
        memory,
    })
}

/// The memory opening an image takes.
struct Estimate {
    /// At the worst moment: the file, the pixels and the decoder's working
    /// memory, or later the pixels and the reduced copies.
    peak: u64,
    /// For as long as the document stays open.
    kept: u64,
}

impl Estimate {
    fn new(canvas: CanvasSize, info: &ImageInfo, file: &[u8]) -> Self {
        let pixels = TileGrid::<Canvas>::bytes_to_hold(info.format, canvas.rect());
        let reduced = pyramid_bytes(canvas, info.format);
        let file = u64::try_from(file.len()).unwrap_or(u64::MAX);
        let decoding = file
            .saturating_add(pixels)
            .saturating_add(info.working_bytes);
        let kept = pixels.saturating_add(reduced);
        Self {
            peak: decoding.max(kept),
            kept,
        }
    }
}

fn decode_error(error: DecodeError, name: &str) -> Option<Error> {
    let name = name.to_owned();
    match error {
        DecodeError::Unrecognized => Some(Error::Unrecognized { name }),
        DecodeError::Damaged(detail) => Some(Error::Damaged { name, detail }),
        DecodeError::Memory(error) => Some(Error::OutOfMemory {
            needed: Bytes(error.bytes),
        }),
        DecodeError::Cancelled => None,
        DecodeError::Defect(detail) => Some(Error::Defect { detail }),
    }
}

pub(crate) fn render_error(error: RenderError) -> Option<Error> {
    match error {
        RenderError::Memory(error) => Some(Error::OutOfMemory {
            needed: Bytes(error.bytes),
        }),
        RenderError::Cancelled => None,
        other => Some(Error::Defect {
            detail: other.to_string(),
        }),
    }
}
