// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Measures how quickly the core answers, through the facade as a user
//! interface does: `photolith-bench <image>`. Drawing the tiles in a window
//! is not part of it.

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
    App, Change, Command, DocumentId, Environment, FileToken, Files, Setup, SystemClock, ZoomChange,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// How much is measured, and in what view.
struct Plan {
    /// The view's width and height in device pixels.
    viewport: [u32; 2],
    /// How often each thing but a pan is measured.
    runs: usize,
    /// How many pans are measured while nothing else is going on.
    pans: usize,
}

/// A 4K screen, as the targets have it. The counts are chosen: an odd
/// number of runs has one in the middle, and the pans end where they began.
const PLAN: Plan = Plan {
    viewport: [3840, 2160],
    runs: 7,
    pans: 4 * TURN,
};

/// The zooms measured, in percent: above actual size, at it, at reduced
/// copies of the image, and between them.
const ZOOMS: [f64; 8] = [400.0, 200.0, 100.0, 67.0, 50.0, 33.0, 25.0, 10.0];

/// Where each zoom starts from, in percent: none of [`ZOOMS`], so every one
/// needs new tiles.
const AWAY: f64 = 75.0;

/// How far one pan goes, in device pixels: a fast drag on a 60 Hz screen,
/// about a screen's width a second. Chosen.
const STEP: f64 = 64.0;

/// After how many pans they turn round. They go as far to either side of
/// the middle, and stay over a large image, where they need new tiles.
const TURN: usize = 80;

/// Between two pans, as from a fast pointer. Chosen.
const PACE: Duration = Duration::from_millis(4);

/// How long anything may take before the run is given up.
const PATIENCE: Duration = Duration::from_secs(60);

/// Memory the core is told the machine has: room for two large images.
const MEMORY: u64 = 16 << 30;

/// One image, whatever the token, so that it can be opened again and again.
struct Disk(PathBuf);

impl Files for Disk {
    fn read(&self, _: &FileToken) -> std::result::Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|error| error.to_string())
    }

    fn name(&self, file: &FileToken) -> String {
        file.0.clone()
    }
}

/// How long something took, each time it was measured.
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

    /// The time that `percent` of the others are no longer than.
    fn at(&self, percent: usize) -> Duration {
        let last = self.times.len().saturating_sub(1);
        let time = self.times.get((last * percent).div_ceil(100));
        time.copied().unwrap_or_default()
    }

    /// The line as a row of a Markdown table, in milliseconds.
    fn row(&self) -> String {
        let [median, most, worst] =
            [50, 99, 100].map(|percent| 1000.0 * self.at(percent).as_secs_f64());
        let (what, count) = (&self.what, self.times.len());
        format!("| {what} | {count} | {median:.2} | {most:.2} | {worst:.2} |")
    }
}

/// How long a change took to show, and to show sharp.
struct Shown {
    first: Duration,
    sharp: Duration,
}

/// A running core, and what it signals.
struct Bench {
    app: App,
    changes: Receiver<Change>,
    /// How many opens were asked for, which names each.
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
                // nobody listens once the run is over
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

    /// Waits for `what`, until `done` holds.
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

    fn active(&self) -> Option<DocumentId> {
        self.app.board().documents().state.active
    }

    /// Whether `document` shows every tile in its view, and there are some.
    fn sharp(&self, document: DocumentId) -> bool {
        let frame = self.app.board().frame(document);
        frame.is_some_and(|frame| frame.complete && !frame.tiles.is_empty())
    }

    /// Asks for the image to be opened once more.
    fn ask_to_open(&mut self) -> Result<()> {
        self.opens += 1;
        let file = FileToken(format!("image {}", self.opens));
        self.send(Command::DocumentOpen { file })
    }

    /// Opens the image into a view of `viewport`, which every later one
    /// gets too.
    fn open_first(&mut self, [width, height]: [u32; 2]) -> Result<DocumentId> {
        self.ask_to_open()?;
        self.wait("the first document", || self.active().is_some())?;
        let document = self.active().ok_or("no document is shown")?;
        self.send(Command::ViewResize {
            document,
            width,
            height,
        })?;
        self.wait("the first image", || self.sharp(document))?;
        Ok(document)
    }

    /// Opens the image beside `kept`, closes it again, and says how long
    /// it took to show sharp.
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

    /// Closes the document shown, and waits for `kept` in its place.
    fn close_beside(&self, kept: DocumentId) -> Result<()> {
        let document = self.active().ok_or("no document is shown")?;
        self.send(Command::DocumentClose { document })?;
        self.wait("the document kept", || {
            self.active() == Some(kept) && self.sharp(kept)
        })
    }

    /// Zooms `document` to `percent`, another zoom than it has.
    fn zoom(&self, document: DocumentId, percent: f64) -> Result<Shown> {
        let board = self.app.board();
        let before = board.frame(document).map(|frame| frame.grid);
        let grid = || board.frame(document).map(|frame| frame.grid);
        let start = Instant::now();
        self.send(Command::ViewZoom {
            document,
            change: ZoomChange::To { percent },
            anchor: None,
        })?;
        self.wait("a zoom", || grid() != before)?;
        let first = start.elapsed();
        self.wait("a zoom's tiles", || self.sharp(document))?;
        let sharp = start.elapsed();
        Ok(Shown { first, sharp })
    }

    /// Pans `document` for the `index`th time; `None` when another document
    /// took its place meanwhile.
    fn pan(&self, document: DocumentId, index: usize) -> Result<Option<Shown>> {
        let board = self.app.board();
        let before = board.frame(document).ok_or("nothing is shown")?;
        // the view is published before its frame, so only a frame that is
        // another one than before shows the pan
        let frame = || {
            let frame = board.frame(document);
            frame.filter(|frame| !Arc::ptr_eq(frame, &before))
        };
        let replaced = || self.active() != Some(document);
        let there = (index + TURN / 2) % (2 * TURN) < TURN;
        let start = Instant::now();
        self.send(Command::ViewPan {
            document,
            right: if there { -STEP } else { STEP },
            down: 0.0,
        })?;
        self.wait("a pan", || frame().is_some() || replaced())?;
        let first = start.elapsed();
        self.wait("a pan's tiles", || {
            frame().is_some_and(|frame| frame.complete) || replaced()
        })?;
        let sharp = start.elapsed();
        Ok((!replaced()).then_some(Shown { first, sharp }))
    }

    /// Pans `document` from when the image is opened again until that is
    /// shown, then closes it.
    fn pan_while_opening(&mut self, document: DocumentId) -> Result<Vec<Shown>> {
        let started = Instant::now();
        self.ask_to_open()?;
        let mut shown = Vec::new();
        while let Some(pan) = self.pan(document, shown.len())? {
            shown.push(pan);
            if started.elapsed() > PATIENCE {
                return Err(format!("nothing opened within {PATIENCE:?}").into());
            }
            thread::sleep(PACE);
        }
        self.close_beside(document)?;
        Ok(shown)
    }
}

/// Measures everything in `plan` with the image in `files`.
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
        pans.extend(bench.pan(document, index)?);
        thread::sleep(PACE);
    }
    lines.extend(both("Pan at 100%", &pans));

    let mut busy = Vec::new();
    for _ in 0..plan.runs {
        busy.extend(bench.pan_while_opening(document)?);
        // each starts in the middle, wherever the one before ended
        bench.zoom(document, AWAY)?;
        bench.send(Command::ViewFit { document })?;
        bench.zoom(document, 100.0)?;
    }
    lines.extend(both("Pan at 100% while opening", &busy));
    Ok(lines)
}

/// The lines for `what`: until it shows, and until it shows sharp.
fn both(what: &str, shown: &[Shown]) -> [Line; 2] {
    let times = |time: fn(&Shown) -> Duration| shown.iter().map(time).collect();
    [
        Line::new(format!("{what}, until shown"), times(|shown| shown.first)),
        Line::new(format!("{what}, until sharp"), times(|shown| shown.sharp)),
    ]
}

/// The processor's name where the system says it in `/proc`.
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

    /// An image in memory, whatever the token.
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
        };
        let lines = measure(Arc::new(Image(image)), &plan).unwrap();
        let (busy, planned) = lines.split_at(1 + 2 * ZOOMS.len() + 2);
        for line in busy.iter().take(1 + 2 * ZOOMS.len()) {
            assert_eq!(line.times.len(), 2, "{}", line.what);
        }
        for line in &busy[1 + 2 * ZOOMS.len()..] {
            assert_eq!(line.times.len(), 5, "{}", line.what);
        }
        // how many fit in while a file opens depends on the machine
        let [shown, sharp] = planned else {
            panic!("{} lines for pans while opening", planned.len());
        };
        assert_eq!(shown.times.len(), sharp.times.len());
        // what is sharp was shown first, and nothing takes no time
        for pair in lines[1..].chunks(2) {
            assert!(pair[0].at(50) <= pair[1].at(50), "{}", pair[0].what);
        }
        assert!(lines[0].at(0) > Duration::ZERO);
    }

    #[test]
    fn a_line_gives_the_middle_the_most_and_the_worst() {
        let times = (1..=101).rev().map(Duration::from_millis).collect();
        let line = Line::new("Pan", times);
        assert_eq!(line.row(), "| Pan | 101 | 51.00 | 100.00 | 101.00 |");
        // of a few, the worst is most of them too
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
