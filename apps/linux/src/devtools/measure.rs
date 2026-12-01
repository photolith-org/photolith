// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Measures how evenly the window shows its frames while the view pans, on
//! the display it is on: first with nothing else going on, then while
//! another image opens. How long a pan takes from the pointer to the
//! display is not part of it.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use photolith::{Command, DocumentId};

use super::{LOOK, PATIENCE, QUIET};
use crate::bridge;

/// How long the view pans with nothing else going on. Chosen: hundreds of
/// frames on any display.
const LENGTH: Duration = Duration::from_secs(10);

/// Between two pans, as from a fast pointer. They keep their own time, as a
/// pointer does: one sent while a frame is made could only be in the next.
/// At most 250 frames a second show something new, so a display with more
/// refreshes has some that none could fill.
const PACE: Duration = Duration::from_millis(4);

/// How far one pan goes, in device pixels: about 4000 a second. Chosen.
const STEP: f64 = 16.0;

/// After how many pans they turn round. They go as far to either side of
/// the middle, and stay over a large image, where they need new tiles.
const TURN: usize = 240;

/// How long the display may take to say when it showed the last frames.
const REPORT: Duration = Duration::from_millis(500);

/// Opens `image`, measures, and quits; `other` is opened meanwhile.
pub(super) fn run(app: &adw::Application, image: &str, other: &str) -> glib::ExitCode {
    // a separate instance, so a running Photolith is left alone
    app.set_flags(gio::ApplicationFlags::NON_UNIQUE);
    let failed = Rc::new(Cell::new(false));
    let files = [image, other].map(|file| gio::File::for_path(Path::new(file)));
    let outcome = Rc::clone(&failed);
    app.connect_activate(move |app| {
        let (app, outcome) = (app.clone(), Rc::clone(&outcome));
        let [image, other] = files.clone();
        glib::spawn_future_local(async move {
            if let Err(problem) = measure(&app, &image, &other).await {
                eprintln!("error: {problem}");
                outcome.set(true);
            }
            app.quit();
        });
    });
    let program = std::env::args().next().unwrap_or_default();
    let code = app.run_with_args(&[program]);
    if failed.get() {
        glib::ExitCode::FAILURE
    } else {
        code
    }
}

async fn measure(
    app: &adw::Application,
    image: &gio::File,
    other: &gio::File,
) -> Result<(), String> {
    let window = app.active_window().ok_or("there is no window")?;
    window.maximize();
    bridge::open(image);
    until("the image", || bridge::jobs() > 0).await?;
    settle().await?;
    let document = active().ok_or("the image did not open")?;
    bridge::send(Command::ViewActualSize { document });
    settle().await?;

    let end = Instant::now() + LENGTH;
    let alone = pan(&window, document, || Instant::now() < end).await;
    let before = bridge::jobs();
    bridge::open(other);
    until("the other image", || bridge::jobs() > before).await?;
    let opening = pan(&window, document, || active() == Some(document)).await;
    if active() == Some(document) {
        return Err(format!("the other image did not open within {PATIENCE:?}"));
    }

    let surface = window.surface().ok_or("the window has no surface")?;
    let renderer = window.renderer().ok_or("the window has no renderer")?;
    println!(
        "{} × {} window at scale {}, drawn by {}",
        window.width(),
        window.height(),
        surface.scale(),
        renderer.type_().name()
    );
    println!(
        "\n| | Seconds | Refreshes a second | Frames | Moved | Refreshes missed | Longest gap, ms |"
    );
    println!("|---|---|---|---|---|---|---|");
    for (what, frames) in [("Pan", alone), ("Pan while opening", opening)] {
        println!("| {what} | {} |", frames.row()?);
    }
    Ok(())
}

fn active() -> Option<DocumentId> {
    bridge::read(|board| board.documents().state.active).flatten()
}

/// Waits for `what`, until `done` holds.
async fn until(what: &str, done: impl Fn() -> bool) -> Result<(), String> {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > PATIENCE {
            return Err(format!("{what} did not come within {PATIENCE:?}"));
        }
        glib::timeout_future(LOOK).await;
    }
    Ok(())
}

/// Waits until the core has had nothing left to do for a while.
async fn settle() -> Result<(), String> {
    let started = Instant::now();
    let mut quiet_since = Instant::now();
    while quiet_since.elapsed() < QUIET {
        if started.elapsed() > PATIENCE {
            return Err(format!("the window did not settle within {PATIENCE:?}"));
        }
        glib::timeout_future(LOOK).await;
        if !bridge::settled() {
            quiet_since = Instant::now();
        }
    }
    Ok(())
}

/// Pans `document` while `going` holds, for as long as anything may take at
/// most, and gives the frames `window` showed meanwhile.
async fn pan(window: &gtk::Window, document: DocumentId, going: impl Fn() -> bool) -> Frames {
    let frames = Rc::new(RefCell::new(Frames::default()));
    let recorded = Rc::clone(&frames);
    let tick = window.add_tick_callback(move |_, clock| {
        recorded.borrow_mut().record(clock, position(document));
        glib::ControlFlow::Continue
    });
    let started = Instant::now();
    let mut index = 0;
    while going() && started.elapsed() < PATIENCE {
        let there = (index + TURN / 2) % (2 * TURN) < TURN;
        bridge::send(Command::ViewPan {
            document,
            right: if there { -STEP } else { STEP },
            down: 0.0,
        });
        index += 1;
        glib::timeout_future(PACE).await;
    }
    tick.remove();
    glib::timeout_future(REPORT).await;
    let mut frames = frames.take();
    if let Some(clock) = window.frame_clock() {
        frames.collect(&clock);
    }
    frames.shown.sort_unstable();
    frames
}

/// Where the view of `document` stands across its canvas.
fn position(document: DocumentId) -> Option<f64> {
    bridge::read(|board| {
        let views = board.view().state;
        let view = views.views.iter().find(|view| view.document == document)?;
        Some(view.across.position)
    })?
}

/// The frames of a window while it was watched.
#[derive(Default)]
struct Frames {
    /// Frames the display has not said it showed.
    waiting: VecDeque<i64>,
    /// When each was shown, in microseconds; in order once all are there.
    shown: Vec<i64>,
    /// Between two refreshes of the display, in microseconds.
    refresh: i64,
    /// Frames begun with the view elsewhere than at the one before.
    moved: usize,
    last: Option<f64>,
}

impl Frames {
    /// Takes note of the frame `clock` is at, with the view at `position`.
    fn record(&mut self, clock: &gdk::FrameClock, position: Option<f64>) {
        self.waiting.push_back(clock.frame_counter());
        let moved = self.last.is_some() && self.last != position;
        self.moved += usize::from(moved);
        self.last = position;
        self.collect(clock);
    }

    /// Takes what is known by now of the frames waited for. One that is
    /// never shown holds up none of those after it, so they may come out of
    /// order; GTK forgets it in the end.
    fn collect(&mut self, clock: &gdk::FrameClock) {
        let (shown, refresh) = (&mut self.shown, &mut self.refresh);
        self.waiting.retain(|frame| {
            let Some(timings) = clock.timings(*frame) else {
                return false;
            };
            // 0 where the display does not say
            if timings.is_complete() && timings.presentation_time() > 0 {
                shown.push(timings.presentation_time());
                *refresh = timings.refresh_interval();
            }
            !timings.is_complete()
        });
    }

    /// The numbers for a row of a Markdown table.
    fn row(&self) -> Result<String, String> {
        let gaps = Gaps::of(&self.shown, self.refresh)
            .ok_or("the display did not say when it showed the frames")?;
        let (frames, moved, missed) = (self.shown.len(), self.moved, gaps.missed);
        let rate = 1_000_000.0 / micros(self.refresh);
        let longest = micros(gaps.longest) / 1000.0;
        let seconds = micros(gaps.whole) / 1_000_000.0;
        Ok(format!(
            "{seconds:.2} | {rate:.1} | {frames} | {moved} | {missed} | {longest:.1}"
        ))
    }
}

/// How far apart frames were shown.
#[derive(Debug, PartialEq)]
struct Gaps {
    /// From the first frame to the last, in microseconds.
    whole: i64,
    /// Refreshes of the display between the first and the last frame that
    /// showed no new one.
    missed: i64,
    /// The longest time between two frames, in microseconds.
    longest: i64,
}

impl Gaps {
    /// For frames shown at the times in `shown`, in order, on a display
    /// with `refresh` between its refreshes, all in microseconds; `None`
    /// without two frames or a refresh.
    fn of(shown: &[i64], refresh: i64) -> Option<Self> {
        if refresh <= 0 || shown.len() < 2 {
            return None;
        }
        let gaps = shown.windows(2).map(|pair| pair[1] - pair[0]);
        let whole: i64 = gaps.clone().sum();
        // counted over the whole time: rounded one by one, gaps that are no
        // whole number of refreshes would lose some
        let refreshes = (whole + refresh / 2) / refresh;
        let frames = i64::try_from(shown.len() - 1).ok()?;
        Some(Self {
            whole,
            missed: (refreshes - frames).max(0),
            longest: gaps.max()?,
        })
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a time between frames is far inside what f64 holds exactly"
)]
fn micros(time: i64) -> f64 {
    time as f64
}

#[cfg(test)]
mod tests {
    use super::{Frames, Gaps};

    #[test]
    fn a_refresh_without_a_frame_is_missed() {
        let gaps = |shown: &[i64]| Gaps::of(shown, 10_000).unwrap();
        let even = gaps(&[0, 10_000, 20_000]);
        assert_eq!((even.missed, even.longest), (0, 10_000));
        // a little early or late is still the next refresh
        let uneven = gaps(&[0, 10_900, 19_200, 30_000]);
        assert_eq!((uneven.missed, uneven.longest), (0, 10_900));
        let late = gaps(&[0, 20_100, 30_000, 69_800]);
        assert_eq!((late.missed, late.longest), (1 + 3, 39_800));
        // 2.4 refreshes apart, as where frames and refreshes do not line up
        let between: Vec<i64> = (0..=10).map(|frame| frame * 24_000).collect();
        assert_eq!(gaps(&between).missed, 24 - 10);
        // two frames shown at once miss nothing
        assert_eq!(gaps(&[0, 0, 10_000]).missed, 0);
    }

    #[test]
    fn nothing_to_compare_gives_no_numbers() {
        for (shown, refresh) in [(&[][..], 10_000), (&[5], 10_000), (&[0, 10_000], 0)] {
            assert_eq!(Gaps::of(shown, refresh), None);
        }
        assert!(Frames::default().row().is_err());
    }

    #[test]
    fn a_row_has_the_rate_the_frames_and_the_gaps() {
        let frames = Frames {
            shown: vec![0, 10_000, 40_000],
            refresh: 10_000,
            moved: 2,
            ..Frames::default()
        };
        assert_eq!(frames.row().unwrap(), "0.04 | 100.0 | 3 | 2 | 2 | 30.0");
    }
}
