// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Headless core latency benchmark via the `photolith` facade (`photolith-bench <image>`).

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a development tool: the terminal is its interface"
)]

use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use photolith::memory::MemoryStore;
use photolith::{
    App, Change, Command, DocumentId, Environment, FileToken, Files, Frame, FrameState, InputEvent,
    Modifiers, Pinch, Position, Scroll, ScrollUnit, Setup, SystemClock, ZoomChange,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Plan {
    viewport: [u32; 2],
    runs: usize,
    pans: usize,
    /// Pinch updates on the way in, and as many on the way back out.
    sweep: u32,
    /// Wheel notches in a spin.
    spin: u32,
}

/// 4K viewport, odd run count for exact median, full round-trip pan count, a pinch of half a
/// second each way and a spin of half a second.
const PLAN: Plan = Plan {
    viewport: [3840, 2160],
    runs: 7,
    pans: 4 * TURN,
    sweep: 120,
    spin: 15,
};

/// Zoom percentages spanning >100%, 100%, exact mip levels, and in-between levels.
const ZOOMS: [f64; 8] = [400.0, 200.0, 100.0, 67.0, 50.0, 33.0, 25.0, 10.0];
/// Starting zoom disjoint from `ZOOMS` so every zoom step forces fresh tiles.
const AWAY: f64 = 75.0;
/// Device pixels per pan step. Chosen: a fast drag, ~1 screen width/s at 60 Hz.
const STEP: f64 = 64.0;
/// Steps before reversing direction so panning stays over the image.
const TURN: usize = 80;
/// A fast pointer's pace, 250 Hz. Chosen.
const PACE: Duration = Duration::from_millis(4);
/// How far a pinch zooms in before it comes back: two octaves. Chosen.
const REACH: f64 = 4.0;
/// Where a pinch ends, as a share of its start: below 100% from `AWAY`, a new exact grid. Chosen.
const PINCH_END: f64 = 0.85;
/// Time between the notches of a quick spin of the wheel. Chosen.
const SPIN_PACE: Duration = Duration::from_millis(30);
const PATIENCE: Duration = Duration::from_secs(60);
/// Simulated 16 GiB RAM (fits two 80 MP test images).
const MEMORY: u64 = 16 << 30;

/// Serves the same file on disk for every open token.
struct Disk(PathBuf);

impl Files for Disk {
    fn read(&self, _: &FileToken) -> std::result::Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|error| error.to_string())
    }

    fn name(&self, file: &FileToken) -> String {
        file.0.clone()
    }
}

struct Line {
    what: String,
    times: Vec<Duration>,
}

impl Line {
    fn new(what: impl Into<String>, mut times: Vec<Duration>) -> Self {
        times.sort_unstable();
        Self {
            what: what.into(),
            times,
        }
    }

    fn at(&self, percent: usize) -> Duration {
        let last = self.times.len().saturating_sub(1);
        let time = self.times.get((last * percent).div_ceil(100));
        time.copied().unwrap_or_default()
    }

    fn row(&self) -> String {
        let [median, most, worst] =
            [50, 99, 100].map(|percent| 1000.0 * self.at(percent).as_secs_f64());
        let (what, count) = (&self.what, self.times.len());
        format!("| {what} | {count} | {median:.2} | {most:.2} | {worst:.2} |")
    }
}

struct Shown {
    first: Duration,
    sharp: Duration,
}

struct Bench {
    app: App,
    changes: Receiver<Change>,
    opens: usize,
}

impl Bench {
    fn start(files: Arc<dyn Files>) -> Self {
        let (sender, changes) = mpsc::channel();
        let app = App::start(Setup {
            files,
            store: Arc::new(MemoryStore::default()),
            clock: Arc::new(SystemClock::new()),
            memory: MEMORY,
            environment: Environment::default(),
            log: String::new(),
            signal: Arc::new(move |change| {
                let _ = sender.send(change);
            }),
        });
        Self {
            app,
            changes,
            opens: 0,
        }
    }

    fn send(&self, command: Command) -> Result<()> {
        let id = command.id();
        match self.app.send(command) {
            Ok(_) => Ok(()),
            Err(refused) => Err(format!("`{id}` was refused: {refused:?}").into()),
        }
    }

    fn wait(&self, what: &str, mut done: impl FnMut() -> bool) -> Result<()> {
        let started = Instant::now();
        while !done() {
            let left = PATIENCE.saturating_sub(started.elapsed());
            self.changes
                .recv_timeout(left)
                .map_err(|_| format!("{what} did not come within {PATIENCE:?}"))?;
        }
        Ok(())
    }

    /// The document in front, once it is open.
    fn active(&self) -> Option<DocumentId> {
        let status = self.app.board().status().state;
        status.zoom.as_ref().map(|zoom| zoom.document)
    }

    fn opening(&self) -> bool {
        let jobs = self.app.board().jobs().state;
        jobs.jobs.iter().any(|job| !job.state.ended())
    }

    /// Whether `document`'s frame is no longer `before`.
    fn replaced(&self, document: DocumentId, before: &Arc<Frame>) -> bool {
        let frame = self.app.board().frame(document);
        frame.is_some_and(|frame| !Arc::ptr_eq(&frame, before))
    }

    fn sharp(&self, document: DocumentId) -> bool {
        let frame = self.app.board().frame(document);
        frame.is_some_and(|frame| frame.state == FrameState::Complete)
    }

    fn ask_to_open(&mut self) -> Result<()> {
        self.opens += 1;
        let file = FileToken(format!("image {}", self.opens));
        self.send(Command::DocumentOpen { file })
    }

    fn open_first(&mut self, [width, height]: [u32; 2]) -> Result<DocumentId> {
        self.ask_to_open()?;
        self.wait("the first document", || self.active().is_some())?;
        let document = self.active().ok_or("no document is shown")?;
        self.send(Command::ViewResize {
            document,
            width,
            height,
            scale: 1.0,
        })?;
        self.wait("the first image", || self.sharp(document))?;
        Ok(document)
    }

    fn open(&mut self, kept: DocumentId) -> Result<Duration> {
        let start = Instant::now();
        self.ask_to_open()?;
        self.wait("an opened image", || {
            self.active()
                .is_some_and(|active| active != kept && self.sharp(active))
        })?;
        let time = start.elapsed();
        self.close_beside(kept)?;
        Ok(time)
    }

    fn close_beside(&self, kept: DocumentId) -> Result<()> {
        let documents = self.app.board().documents().state;
        let mut others = documents.documents.iter().map(|entry| entry.id);
        let document = others.find(|other| *other != kept);
        let document = document.ok_or("no other document is open")?;
        self.send(Command::DocumentClose { document })?;
        self.wait("the document kept", || {
            self.active() == Some(kept) && self.sharp(kept)
        })
    }

    fn zoom(&self, document: DocumentId, percent: f64) -> Result<Shown> {
        let board = self.app.board();
        let before = board.frame(document).ok_or("nothing is shown")?;
        let start = Instant::now();
        self.send(Command::ViewZoom {
            document,
            change: ZoomChange::To { percent },
            anchor: None,
        })?;
        self.wait("a zoom", || self.replaced(document, &before))?;
        let first = start.elapsed();
        self.wait("a zoom's tiles", || self.sharp(document))?;
        let sharp = start.elapsed();
        Ok(Shown { first, sharp })
    }

    fn pan(&self, document: DocumentId, index: usize) -> Result<Shown> {
        let board = self.app.board();
        let before = board.frame(document).ok_or("nothing is shown")?;
        // Detect the frame produced by this pan via Arc identity rather than View state.
        let frame = || {
            let frame = board.frame(document);
            frame.filter(|frame| !Arc::ptr_eq(frame, &before))
        };
        let there = (index + TURN / 2) % (2 * TURN) < TURN;
        let start = Instant::now();
        self.send(Command::ViewPan {
            document,
            right: if there { -STEP } else { STEP },
            down: 0.0,
        })?;
        self.wait("a pan", || frame().is_some())?;
        let first = start.elapsed();
        self.wait("a pan's tiles", || {
            frame().is_some_and(|frame| frame.state == FrameState::Complete)
        })?;
        let sharp = start.elapsed();
        Ok(Shown { first, sharp })
    }

    fn pan_while_opening(&mut self, document: DocumentId) -> Result<Vec<Shown>> {
        let started = Instant::now();
        self.ask_to_open()?;
        self.wait("the other's tab", || self.opening())?;
        // back to the document that is open
        self.send(Command::DocumentActivate { document })?;
        self.wait("the document again", || self.sharp(document))?;
        let mut shown = Vec::new();
        while self.opening() {
            shown.push(self.pan(document, shown.len())?);
            if started.elapsed() > PATIENCE {
                return Err(format!("nothing opened within {PATIENCE:?}").into());
            }
            thread::sleep(PACE);
        }
        self.close_beside(document)?;
        Ok(shown)
    }

    fn input(&self, document: DocumentId, event: InputEvent) -> Result<()> {
        match self.app.input(document, vec![event]) {
            Ok(()) => Ok(()),
            Err(refused) => Err(format!("input was refused: {refused:?}").into()),
        }
    }

    fn zoom_of(&self, document: DocumentId) -> Option<f64> {
        let views = self.app.board().view().state;
        let view = views.views.iter().find(|view| view.document == document)?;
        Some(view.zoom)
    }

    /// Zooms to `AWAY`, by way of 100% when the view is there already, so the zoom changes.
    fn away(&self, document: DocumentId) -> Result<()> {
        let there = |zoom: f64| (zoom * 100.0 - AWAY).abs() < 1e-9;
        if self.zoom_of(document).is_some_and(there) {
            self.zoom(document, 100.0)?;
        }
        self.zoom(document, AWAY)?;
        Ok(())
    }

    /// A pinch in by `REACH` and out to `PINCH_END`: each update until shown, the end until sharp.
    fn pinch(
        &self,
        document: DocumentId,
        center: Position,
        sweep: u32,
    ) -> Result<(Vec<Duration>, Duration)> {
        let board = self.app.board();
        self.input(document, InputEvent::Pinch(Pinch::Begin))?;
        let mut updates = Vec::new();
        for step in 1..=2 * sweep {
            // even in octaves
            let scale = if step <= sweep {
                REACH.powf(f64::from(step) / f64::from(sweep))
            } else {
                let out = f64::from(step - sweep) / f64::from(sweep);
                REACH.powf(1.0 - out) * PINCH_END.powf(out)
            };
            let before = board.frame(document).ok_or("nothing is shown")?;
            let start = Instant::now();
            self.input(document, InputEvent::Pinch(Pinch::Update { scale, center }))?;
            self.wait("a pinch's update", || self.replaced(document, &before))?;
            updates.push(start.elapsed());
            thread::sleep(PACE);
        }
        let start = Instant::now();
        self.input(document, InputEvent::Pinch(Pinch::End))?;
        self.wait("a pinch's sharp image", || self.sharp(document))?;
        Ok((updates, start.elapsed()))
    }

    /// One notch of the wheel zooming in about `center`, until shown and until sharp.
    fn notch(&self, document: DocumentId, center: Position) -> Result<Shown> {
        let board = self.app.board();
        let before: Arc<Frame> = board.frame(document).ok_or("nothing is shown")?;
        let start = Instant::now();
        self.input(document, zoom_notch(center, -1.0))?;
        self.wait("a notch's zoom", || self.replaced(document, &before))?;
        let first = start.elapsed();
        self.wait("a notch's sharp image", || self.sharp(document))?;
        let sharp = start.elapsed();
        Ok(Shown { first, sharp })
    }

    /// A quick wheel spin out about `center`, from its last notch until sharp: it ends below 100%,
    /// with an exact grid to make. The zoom and frame read before the last notch are the earlier
    /// notches'; a zoom is published before its frame.
    fn spin(&self, document: DocumentId, center: Position, notches: u32) -> Result<Duration> {
        for _ in 1..notches {
            self.input(document, zoom_notch(center, 1.0))?;
            thread::sleep(SPIN_PACE);
        }
        let board = self.app.board();
        let zoom = self.zoom_of(document);
        let frame: Arc<Frame> = board.frame(document).ok_or("nothing is shown")?;
        let start = Instant::now();
        self.input(document, zoom_notch(center, 1.0))?;
        self.wait("a spin's last zoom", || {
            self.zoom_of(document) != zoom && self.replaced(document, &frame)
        })?;
        self.wait("a spin's sharp image", || self.sharp(document))?;
        Ok(start.elapsed())
    }
}

/// A notch of the wheel with Alt, which zooms about `at`: in for a `dy` of -1, out for 1.
fn zoom_notch(at: Position, dy: f64) -> InputEvent {
    InputEvent::Scroll(Scroll {
        unit: ScrollUnit::Wheel {
            across: 0.0,
            down: 0.0,
        },
        dx: 0.0,
        dy,
        at,
        modifiers: Modifiers {
            alt: true,
            ..Modifiers::default()
        },
    })
}

fn measure(files: Arc<dyn Files>, plan: &Plan) -> Result<Vec<Line>> {
    let mut bench = Bench::start(files);
    let document = bench.open_first(plan.viewport)?;

    let opens = (0..plan.runs).map(|_| bench.open(document));
    let opens: Vec<Duration> = opens.collect::<Result<_>>()?;
    let mut lines = vec![Line::new("Open, until sharp", opens)];

    for percent in ZOOMS {
        let mut zooms = Vec::new();
        for _ in 0..plan.runs {
            bench.zoom(document, AWAY)?;
            zooms.push(bench.zoom(document, percent)?);
        }
        lines.extend(both(&format!("Zoom to {percent}%"), &zooms));
    }

    bench.zoom(document, AWAY)?;
    bench.zoom(document, 100.0)?;
    let mut pans = Vec::new();
    for index in 0..plan.pans {
        pans.push(bench.pan(document, index)?);
        thread::sleep(PACE);
    }
    lines.extend(both("Pan at 100%", &pans));

    let mut busy = Vec::new();
    for _ in 0..plan.runs {
        busy.extend(bench.pan_while_opening(document)?);
        // Re-center before the next run.
        bench.zoom(document, AWAY)?;
        bench.send(Command::ViewFit { document })?;
        bench.zoom(document, 100.0)?;
    }
    lines.extend(both("Pan at 100% while opening", &busy));

    let [width, height] = plan.viewport;
    let center = Position {
        x: f64::from(width) / 2.0,
        y: f64::from(height) / 2.0,
    };
    let mut updates = Vec::new();
    let mut ends = Vec::new();
    for _ in 0..plan.runs {
        bench.away(document)?;
        let (each, end) = bench.pinch(document, center, plan.sweep)?;
        updates.extend(each);
        ends.push(end);
    }
    lines.push(Line::new("Pinch update, until shown", updates));
    lines.push(Line::new("Pinch end, until sharp", ends));

    let mut notches = Vec::new();
    let mut spins = Vec::new();
    for _ in 0..plan.runs {
        bench.away(document)?;
        notches.push(bench.notch(document, center)?);
        bench.away(document)?;
        spins.push(bench.spin(document, center, plan.spin)?);
    }
    lines.extend(both("Wheel notch", &notches));
    lines.push(Line::new("Wheel spin's last notch, until sharp", spins));
    Ok(lines)
}

fn both(what: &str, shown: &[Shown]) -> [Line; 2] {
    let times = |time: fn(&Shown) -> Duration| shown.iter().map(time).collect();
    [
        Line::new(format!("{what}, until shown"), times(|shown| shown.first)),
        Line::new(format!("{what}, until sharp"), times(|shown| shown.sharp)),
    ]
}

fn processor() -> Option<String> {
    let info = fs::read_to_string("/proc/cpuinfo").ok()?;
    let line = info.lines().find(|line| line.starts_with("model name"))?;
    Some(line.split_once(':')?.1.trim().to_owned())
}

fn run(args: &[String]) -> Result<()> {
    let [image] = args else {
        return Err("usage: photolith-bench <image>".into());
    };
    if cfg!(debug_assertions) {
        return Err("a debug build says nothing about speed; build with --release".into());
    }
    let lines = measure(Arc::new(Disk(PathBuf::from(image))), &PLAN)?;
    let [width, height] = PLAN.viewport;
    let processor = processor().unwrap_or_else(|| "unknown processor".to_owned());
    let threads = thread::available_parallelism()?;
    println!("{processor}, {threads} threads; release build; {image}; {width} × {height} view");
    println!("\n| Milliseconds | Times | Median | 99% | Worst |\n|---|---|---|---|---|");
    for line in &lines {
        println!("{}", line.row());
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use photolith::{FileToken, Files};

    use super::{AWAY, Line, Plan, ZOOMS, measure};

    struct Image(Vec<u8>);

    impl Files for Image {
        fn read(&self, _: &FileToken) -> Result<Vec<u8>, String> {
            Ok(self.0.clone())
        }

        fn name(&self, file: &FileToken) -> String {
            file.0.clone()
        }
    }

    #[test]
    fn everything_is_measured_as_often_as_planned() {
        let image = photolith_scenario::test_image(1500, 900).unwrap();
        let plan = Plan {
            viewport: [400, 300],
            runs: 2,
            pans: 5,
            sweep: 3,
            spin: 3,
        };
        let lines = measure(Arc::new(Image(image)), &plan).unwrap();
        let times = |what: &str| {
            let line = lines.iter().find(|line| line.what == what);
            line.unwrap_or_else(|| panic!("no line {what}")).times.len()
        };
        assert_eq!(times("Open, until sharp"), 2);
        for percent in ZOOMS {
            assert_eq!(times(&format!("Zoom to {percent}%, until sharp")), 2);
        }
        assert_eq!(times("Pan at 100%, until sharp"), 5);
        assert_eq!(
            times("Pan at 100% while opening, until shown"),
            times("Pan at 100% while opening, until sharp")
        );
        assert_eq!(times("Pinch update, until shown"), 2 * 2 * 3);
        assert_eq!(times("Pinch end, until sharp"), 2);
        assert_eq!(times("Wheel notch, until sharp"), 2);
        assert_eq!(times("Wheel spin's last notch, until sharp"), 2);
        // "until shown" and "until sharp" lines of one event
        let paired = |(shown, sharp): &(&Line, &Line)| {
            let event = shown.what.strip_suffix("until shown");
            event.is_some() && event == sharp.what.strip_suffix("until sharp")
        };
        let pairs: Vec<_> = lines.iter().zip(&lines[1..]).filter(paired).collect();
        assert_eq!(pairs.len(), ZOOMS.len() + 3);
        for (shown, sharp) in pairs {
            assert!(shown.at(50) <= sharp.at(50), "{}", shown.what);
        }
        assert!(lines[0].at(0) > Duration::ZERO);
    }

    #[test]
    fn a_line_gives_the_middle_the_most_and_the_worst() {
        let times = (1..=101).rev().map(Duration::from_millis).collect();
        let line = Line::new("Pan", times);
        assert_eq!(line.row(), "| Pan | 101 | 51.00 | 100.00 | 101.00 |");
        let line = Line::new("Open", [3, 1, 2].map(Duration::from_millis).into());
        assert_eq!(line.row(), "| Open | 3 | 2.00 | 3.00 | 3.00 |");
        assert_eq!(
            Line::new("None", Vec::new()).row(),
            "| None | 0 | 0.00 | 0.00 | 0.00 |"
        );
    }

    #[test]
    fn every_zoom_measured_is_a_change() {
        assert!(ZOOMS.iter().all(|zoom| (zoom - AWAY).abs() > 1.0));
    }
}
