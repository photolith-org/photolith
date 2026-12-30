// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Frame pacing while the view pans (alone, then while another image opens) and while a pinch
//! zooms, and the time from the end of a pinch until the canvas shows the sharp image.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use photolith::{Command, DocumentId, InputEvent, Pinch, Position};

use super::{LOOK, PATIENCE, QUIET, jobs, settled};
use crate::application::{input, open, read, send};
use crate::canvas::Canvas;

/// Time each run pans or pinches. Chosen: hundreds of frames on any display.
const LENGTH: Duration = Duration::from_secs(10);
/// A fast pointer's pace, 250 Hz; displays above it have refreshes no pan fills.
const PACE: Duration = Duration::from_millis(4);
/// Device pixels per pan step (~4000 px/s). Chosen.
const STEP: f64 = 16.0;
/// Steps before reversing direction so panning stays over the image.
const TURN: usize = 240;
/// How far a pinch zooms in before it comes back: two octaves. Chosen.
const REACH: f64 = 4.0;
/// Time a pinch takes to zoom in by `REACH` and back out: two octaves a second. Chosen.
const SWEEP: Duration = Duration::from_secs(2);
/// Short pinches timed until sharp. Chosen.
const ENDS: usize = 7;
/// Length of each. Chosen.
const SHORT: Duration = Duration::from_millis(500);
/// Grace period for the compositor to report final presentation timings.
const REPORT: Duration = Duration::from_millis(500);

pub(super) fn run(app: &adw::Application, image: &str, other: &str) -> glib::ExitCode {
    // Separate instance so a running Photolith is untouched.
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
    open(image);
    until("the image", || jobs() > 0).await?;
    settle().await?;
    let document = active().ok_or("the image did not open")?;
    send(Command::ViewActualSize { document });
    settle().await?;

    let end = Instant::now() + LENGTH;
    let alone = pan(&window, document, || Instant::now() < end).await;
    let before = jobs();
    open(other);
    until("the other image", || jobs() > before).await?;
    let second = active().ok_or("the other image has no tab")?;
    // back to the image that is open
    send(Command::DocumentActivate { document });
    let end = Instant::now() + PATIENCE;
    let opening = pan(&window, document, || busy() && Instant::now() < end).await;
    if busy() {
        return Err(format!("the other image did not open within {PATIENCE:?}"));
    }
    send(Command::DocumentActivate { document: second });
    settle().await?;
    let canvas = canvas_of(window.upcast_ref(), second).ok_or("no canvas shows the image")?;
    let surface = window.surface().ok_or("the window has no surface")?;
    let scale = surface.scale();
    let center = Position {
        x: f64::from(canvas.width()) * scale / 2.0,
        y: f64::from(canvas.height()) * scale / 2.0,
    };
    let zooming = pinch(&window, second, center).await;
    settle().await?;
    let sharp = ends(second, &canvas, center).await?;

    let renderer = window.renderer().ok_or("the window has no renderer")?;
    println!(
        "{} × {} window at scale {scale}, drawn by {}",
        window.width(),
        window.height(),
        renderer.type_().name()
    );
    println!(
        "\n| | Seconds | Refreshes a second | Frames | Moved | Refreshes missed | Longest gap, ms |"
    );
    println!("|---|---|---|---|---|---|---|");
    let runs = [
        ("Pan", alone),
        ("Pan while opening", opening),
        ("Pinch", zooming),
    ];
    for (what, frames) in runs {
        println!("| {what} | {} |", frames.row()?);
    }
    println!("\n| Milliseconds | Times | Median | Worst |\n|---|---|---|---|");
    println!("| Pinch end, until drawn sharp | {} |", spread(sharp));
    Ok(())
}

/// The canvas inside `widget` that shows `document`, depth first.
fn canvas_of(widget: &gtk::Widget, document: DocumentId) -> Option<Canvas> {
    std::iter::successors(widget.first_child(), gtk::Widget::next_sibling).find_map(|child| {
        match child.clone().downcast::<Canvas>() {
            Ok(canvas) if canvas.document() == Some(document) => Some(canvas),
            _ => canvas_of(&child, document),
        }
    })
}

/// The pinch's scale `elapsed` into it: in by `REACH` and back out every `SWEEP`.
fn swept(elapsed: Duration) -> f64 {
    let phase = (elapsed.as_secs_f64() / SWEEP.as_secs_f64()).fract();
    REACH.powf(1.0 - (2.0 * phase - 1.0).abs())
}

/// Sends one pinch step.
fn pinched(document: DocumentId, step: Pinch) {
    input(document, InputEvent::Pinch(step));
}

/// The frames of a pinch swept in and out for `LENGTH`.
async fn pinch(window: &gtk::Window, document: DocumentId, center: Position) -> Frames {
    pinched(document, Pinch::Begin);
    let started = Instant::now();
    let frames = drive(
        window,
        move || view_reading(document, |view| view.zoom),
        || started.elapsed() < LENGTH,
        |_| {
            let scale = swept(started.elapsed());
            pinched(document, Pinch::Update { scale, center });
        },
    )
    .await;
    pinched(document, Pinch::End);
    frames
}

/// Milliseconds from the end of each of `ENDS` short pinches from fit until the canvas is sharp.
async fn ends(document: DocumentId, canvas: &Canvas, center: Position) -> Result<Vec<f64>, String> {
    let mut times = Vec::new();
    for _ in 0..ENDS {
        // from fit, so each ends below 100%, with an exact grid to make
        send(Command::ViewFit { document });
        settle().await?;
        pinched(document, Pinch::Begin);
        let started = Instant::now();
        while started.elapsed() < SHORT {
            let scale = swept(started.elapsed());
            pinched(document, Pinch::Update { scale, center });
            glib::timeout_future(PACE).await;
        }
        let ended = Instant::now();
        pinched(document, Pinch::End);
        let drawn = || canvas.sharp_since().filter(|since| *since > ended);
        until("the sharp image", || drawn().is_some()).await?;
        if let Some(since) = drawn() {
            times.push(since.duration_since(ended).as_secs_f64() * 1000.0);
        }
        settle().await?;
    }
    Ok(times)
}

/// `times` as a table's count, median and worst.
fn spread(mut times: Vec<f64>) -> String {
    times.sort_by(f64::total_cmp);
    let median = times.get(times.len() / 2).copied().unwrap_or_default();
    let worst = times.last().copied().unwrap_or_default();
    format!("{} | {median:.1} | {worst:.1}", times.len())
}

/// Whether a job runs.
fn busy() -> bool {
    let running = read(|board| {
        let jobs = board.jobs().state;
        jobs.jobs.iter().any(|job| !job.state.ended())
    });
    running == Some(true)
}

fn active() -> Option<DocumentId> {
    read(|board| board.documents().state.active).flatten()
}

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

async fn settle() -> Result<(), String> {
    let started = Instant::now();
    let mut quiet_since = Instant::now();
    while quiet_since.elapsed() < QUIET {
        if started.elapsed() > PATIENCE {
            return Err(format!("the window did not settle within {PATIENCE:?}"));
        }
        glib::timeout_future(LOOK).await;
        if !settled() {
            quiet_since = Instant::now();
        }
    }
    Ok(())
}

async fn pan(window: &gtk::Window, document: DocumentId, going: impl Fn() -> bool) -> Frames {
    let step = |index: usize| {
        let there = (index + TURN / 2) % (2 * TURN) < TURN;
        send(Command::ViewPan {
            document,
            right: if there { -STEP } else { STEP },
            down: 0.0,
        });
    };
    drive(
        window,
        move || view_reading(document, |view| view.across.position),
        going,
        step,
    )
    .await
}

/// The frames shown while `act` runs every `PACE` as long as `going` holds; `reading` changes
/// when the view moves.
async fn drive(
    window: &gtk::Window,
    reading: impl Fn() -> Option<f64> + 'static,
    going: impl Fn() -> bool,
    act: impl Fn(usize),
) -> Frames {
    let frames = Rc::new(RefCell::new(Frames::default()));
    let recorded = Rc::clone(&frames);
    let tick = window.add_tick_callback(move |_, clock| {
        recorded.borrow_mut().record(clock, reading());
        glib::ControlFlow::Continue
    });
    let started = Instant::now();
    let mut index = 0;
    while going() && started.elapsed() < PATIENCE {
        act(index);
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

/// `read` of `document`'s published view.
fn view_reading(document: DocumentId, value: fn(&photolith::ViewEntry) -> f64) -> Option<f64> {
    read(|board| {
        let views = board.view().state;
        let view = views.views.iter().find(|view| view.document == document)?;
        Some(value(view))
    })?
}

/// Presentation timestamps (`shown`) and `refresh` interval are in microseconds.
#[derive(Default)]
struct Frames {
    waiting: VecDeque<i64>,
    shown: Vec<i64>,
    refresh: i64,
    moved: usize,
    last: Option<f64>,
}

impl Frames {
    /// Notes the frame `clock` shows, and whether `reading` moved.
    fn record(&mut self, clock: &gdk::FrameClock, reading: Option<f64>) {
        self.waiting.push_back(clock.frame_counter());
        let moved = self.last.is_some() && self.last != reading;
        self.moved += usize::from(moved);
        self.last = reading;
        self.collect(clock);
    }

    /// Drain completed frames; dropped frames never block later ones, so timestamps may arrive out of order.
    fn collect(&mut self, clock: &gdk::FrameClock) {
        let (shown, refresh) = (&mut self.shown, &mut self.refresh);
        self.waiting.retain(|frame| {
            let Some(timings) = clock.timings(*frame) else {
                return false;
            };
            // 0 means the compositor did not report a presentation time.
            if timings.is_complete() && timings.presentation_time() > 0 {
                shown.push(timings.presentation_time());
                *refresh = timings.refresh_interval();
            }
            !timings.is_complete()
        });
    }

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

/// Frame spacing summary (`whole` and `longest` in microseconds).
#[derive(Debug, PartialEq)]
struct Gaps {
    whole: i64,
    missed: i64,
    longest: i64,
}

impl Gaps {
    fn of(shown: &[i64], refresh: i64) -> Option<Self> {
        if refresh <= 0 || shown.len() < 2 {
            return None;
        }
        let gaps = shown.windows(2).map(|pair| pair[1] - pair[0]);
        let whole: i64 = gaps.clone().sum();
        // Count refreshes across the full span to avoid per-gap rounding drift.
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
        // Minor jitter within one refresh interval does not count as missed.
        let uneven = gaps(&[0, 10_900, 19_200, 30_000]);
        assert_eq!((uneven.missed, uneven.longest), (0, 10_900));
        let late = gaps(&[0, 20_100, 30_000, 69_800]);
        assert_eq!((late.missed, late.longest), (1 + 3, 39_800));
        // Non-integer cadence (2.4 refreshes per frame).
        let between: Vec<i64> = (0..=10).map(|frame| frame * 24_000).collect();
        assert_eq!(gaps(&between).missed, 24 - 10);
        // Simultaneous timestamps miss nothing.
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
