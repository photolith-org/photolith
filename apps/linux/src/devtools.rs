// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Development tools, never in a release build. `--screenshot <out.png>
//! [--open <file>] [--size WxH] [--arrange <steps>]` shows the window,
//! rearranges it by the comma-separated steps named in [`step`] (or opens
//! the preferences, step `preferences`, sets one, step `set:<key>=<value>`,
//! or turns the window right to left, step `right-to-left`), waits until it
//! has painted what
//! the core published, writes it to a PNG and quits. The PNG has the
//! display's own pixels, so its size follows the display's scale.
//! `--measure-pan <image> <other image>` measures frames: see [`measure`].

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a development tool: the terminal is its interface"
)]

mod measure;

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use photolith::{
    Command, DockItem, DockPlace, Edge, Fold, Holds, Lanes, Panel, PreferenceValue, ZoomChange,
};

use crate::bridge;
use crate::canvas::{device, narrow, rect};

/// How long a screenshot run may wait for the window to settle.
const PATIENCE: Duration = Duration::from_secs(20);
/// How often it looks.
const LOOK: Duration = Duration::from_millis(50);
/// How long it must stay settled first, so that libadwaita's animations,
/// such as a toast sliding in, have ended. Chosen, with room to spare.
const QUIET: Duration = Duration::from_secs(1);

/// What a screenshot run was asked for.
struct Screenshot {
    out: PathBuf,
    open: Option<PathBuf>,
    size: Option<(i32, i32)>,
    arrange: Vec<String>,
}

impl Screenshot {
    /// The screenshot asked for on the command line, if any.
    ///
    /// # Errors
    ///
    /// When the options are malformed.
    fn from_args(args: &[String]) -> Result<Option<Self>, String> {
        let mut out = None;
        let mut open = None;
        let mut size = None;
        let mut arrange = Vec::new();
        let mut words = args.iter();
        while let Some(word) = words.next() {
            let mut value = || words.next().cloned().ok_or(format!("{word} needs a value"));
            match word.as_str() {
                "--screenshot" => out = Some(PathBuf::from(value()?)),
                "--open" => open = Some(PathBuf::from(value()?)),
                "--arrange" => {
                    for name in value()?.split(',') {
                        if !STEPS.contains(&name) && preference(name).is_none() {
                            return Err(format!("no arrangement step {name}"));
                        }
                        arrange.push(name.to_owned());
                    }
                }
                "--size" => {
                    let text = value()?;
                    let parsed = text.split_once('x').and_then(|(width, height)| {
                        Some((width.parse().ok()?, height.parse().ok()?))
                    });
                    size = Some(parsed.ok_or(format!("--size takes WxH, not {text}"))?);
                }
                other => return Err(format!("unknown option {other}")),
            }
        }
        match out {
            Some(out) => Ok(Some(Self {
                out,
                open,
                size,
                arrange,
            })),
            None if open.is_some() || size.is_some() || !arrange.is_empty() => {
                Err("--open, --size and --arrange need --screenshot".to_owned())
            }
            None => Ok(None),
        }
    }

    /// Runs `app` until the screenshot is written.
    fn run(self, app: &adw::Application) -> glib::ExitCode {
        // a separate instance, so a running Photolith is left alone
        app.set_flags(gio::ApplicationFlags::NON_UNIQUE);
        let failed = Rc::new(Cell::new(false));
        let outcome = Rc::clone(&failed);
        let shot = Rc::new(self);
        app.connect_activate(move |app| {
            if let Some(path) = &shot.open {
                bridge::open(&gio::File::for_path(path));
            }
            if let (Some((width, height)), Some(window)) = (shot.size, app.active_window()) {
                window.unmaximize();
                window.set_default_size(width, height);
            }
            wait(app, Rc::clone(&shot), Rc::clone(&outcome));
        });
        let program = std::env::args().next().unwrap_or_default();
        let code = app.run_with_args(&[program]);
        if failed.get() {
            glib::ExitCode::FAILURE
        } else {
            code
        }
    }
}

/// Does what `args` ask for; `None` when that is a normal run, as one
/// with files to open and no option is.
pub(crate) fn run(app: &adw::Application, args: &[String]) -> Option<glib::ExitCode> {
    if !args.iter().any(|arg| arg.starts_with("--")) {
        return None;
    }
    if let [option, images @ ..] = args
        && option == "--measure-pan"
    {
        return Some(match images {
            [image, other] => measure::run(app, image, other),
            _ => refuse("--measure-pan takes two images"),
        });
    }
    match Screenshot::from_args(args) {
        Ok(shot) => shot.map(|shot| shot.run(app)),
        Err(problem) => Some(refuse(&problem)),
    }
}

/// Says what is wrong with the options, on the terminal: the log is not
/// there yet.
fn refuse(problem: &str) -> glib::ExitCode {
    eprintln!("error: {problem}");
    glib::ExitCode::FAILURE
}

/// The steps `--arrange` takes.
const STEPS: [&str; 12] = [
    "preferences",
    "right-to-left",
    "tools-right",
    "tools-top",
    "two-lanes",
    "history-left",
    "history-bottom",
    "fold-panels",
    "show-info",
    "zoom-in",
    "actual-size",
    "scroll-end",
];

/// The preference a step `set:<key>=<value>` sets: `on` and `off` a
/// switch, digits a number, anything else a choice.
fn preference(step: &str) -> Option<Command> {
    let (key, value) = step.strip_prefix("set:")?.split_once('=')?;
    let value = match value {
        "on" => PreferenceValue::Switch(true),
        "off" => PreferenceValue::Switch(false),
        _ => value.parse().map_or_else(
            |_| PreferenceValue::Choice(value.to_owned()),
            PreferenceValue::Number,
        ),
    };
    Some(Command::PreferenceSet {
        key: key.to_owned(),
        value,
    })
}

/// The command for the arrangement step `name` in the window as `board`
/// has it; `None` when it has nothing to act on.
fn step(name: &str, board: &photolith::Board) -> Option<Command> {
    if let Some(command) = preference(name) {
        return Some(command);
    }
    let layout = board.layout().state;
    let column = |wanted: fn(&Holds) -> bool| {
        layout
            .left
            .iter()
            .chain(&layout.right)
            .chain(&layout.top)
            .chain(&layout.bottom)
            .find(|column| wanted(&column.holds))
            .map(|column| column.id)
    };
    let command = match name {
        "tools-right" => Command::DockMove {
            item: DockItem::Column {
                column: column(|holds| matches!(holds, Holds::Tools { .. }))?,
            },
            to: DockPlace::Column {
                edge: Edge::End,
                index: usize::MAX,
            },
        },
        "tools-top" => Command::DockMove {
            item: DockItem::Column {
                column: column(|holds| matches!(holds, Holds::Tools { .. }))?,
            },
            to: DockPlace::Column {
                edge: Edge::Top,
                index: 0,
            },
        },
        "two-lanes" => Command::DockLanes { lanes: Lanes::Two },
        "history-left" => Command::DockMove {
            item: DockItem::Panel {
                panel: Panel::History,
            },
            to: DockPlace::Column {
                edge: Edge::Start,
                index: 0,
            },
        },
        "history-bottom" => Command::DockMove {
            item: DockItem::Panel {
                panel: Panel::History,
            },
            to: DockPlace::Column {
                edge: Edge::Bottom,
                index: 0,
            },
        },
        "fold-panels" => Command::DockFold {
            column: column(|holds| {
                matches!(
                    holds,
                    Holds::Panels {
                        fold: Fold::Open,
                        ..
                    }
                )
            })?,
            fold: Fold::Icons,
        },
        "show-info" => Command::DockShow { panel: Panel::Info },
        "scroll-end" => {
            let document = board.documents().state.active?;
            let views = board.view();
            let view = views
                .state
                .views
                .iter()
                .find(|view| view.document == document)?;
            Command::ViewScroll {
                document,
                across: view.across.end - view.across.page,
                down: view.down.end - view.down.page,
            }
        }
        "actual-size" => Command::ViewActualSize {
            document: board.documents().state.active?,
        },
        "zoom-in" => Command::ViewZoom {
            document: board.documents().state.active?,
            change: ZoomChange::StepIn,
            anchor: None,
        },
        _ => return None,
    };
    Some(command)
}

/// Looks until the window is up and the core has had nothing left to do
/// for a while, then takes the picture on the next paint.
fn wait(app: &adw::Application, shot: Rc<Screenshot>, failed: Rc<Cell<bool>>) {
    let started = Instant::now();
    let mut quiet_since = None;
    let mut steps = 0;
    let app = app.clone();
    glib::timeout_add_local(LOOK, move || {
        let Some(window) = app.active_window() else {
            return glib::ControlFlow::Continue;
        };
        // an open that fails is settled too, with its notice shown
        let opened = shot.open.is_none() || bridge::jobs() > 0;
        let settled = window.is_mapped() && opened && bridge::settled();
        if !settled {
            quiet_since = None;
        }
        let quiet = settled && quiet_since.get_or_insert_with(Instant::now).elapsed() >= QUIET;
        if quiet && let Some(name) = shot.arrange.get(steps) {
            // one step each time the window is quiet, so each reads the
            // window as the steps before it left it
            steps += 1;
            quiet_since = None;
            if name == "preferences" {
                if let Err(error) = WidgetExt::activate_action(&window, "win.preferences", None) {
                    eprintln!("the preferences did not open: {error}");
                }
            } else if name == "right-to-left" {
                // as a right-to-left language would, without its locale
                gtk::Widget::set_default_direction(gtk::TextDirection::Rtl);
                bridge::send(Command::EnvironmentChange {
                    environment: crate::services::environment(),
                });
            } else if let Some(command) = bridge::read(|board| step(name, board)).flatten() {
                bridge::send(command);
            }
            return glib::ControlFlow::Continue;
        }
        if !quiet {
            if started.elapsed() > PATIENCE {
                eprintln!("the window did not settle within {PATIENCE:?}");
                failed.set(true);
                app.quit();
                return glib::ControlFlow::Break;
            }
            return glib::ControlFlow::Continue;
        }
        let (app, shot, failed) = (app.clone(), Rc::clone(&shot), Rc::clone(&failed));
        if let Some(clock) = window.frame_clock() {
            let handler = Rc::new(Cell::new(None));
            let own = Rc::clone(&handler);
            let id = clock.connect_after_paint(move |clock| {
                if let Some(id) = own.take() {
                    clock.disconnect(id);
                }
                match picture(&window, &shot.out) {
                    Ok(()) => println!("{}", shot.out.display()),
                    Err(problem) => {
                        eprintln!("{problem}");
                        failed.set(true);
                    }
                }
                app.quit();
            });
            handler.set(Some(id));
            clock.request_phase(gtk::gdk::FrameClockPhase::PAINT);
        }
        glib::ControlFlow::Break
    });
}

/// Renders `window` as it is now into a PNG at `out`, in the pixels of the
/// display it is on.
fn picture(window: &gtk::Window, out: &PathBuf) -> Result<(), String> {
    let surface = window.surface().ok_or("the window has no surface")?;
    let scale = surface.scale();
    let (width, height) = (window.width(), window.height());
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    snapshot.scale(narrow(scale), narrow(scale));
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let node = snapshot.to_node().ok_or("the window drew nothing")?;
    let renderer = window.renderer().ok_or("the window has no renderer")?;
    let [across, down] = [width, height].map(|side| f64::from(device(side, scale)));
    let whole = rect(0.0, 0.0, across, down);
    let texture = renderer.render_texture(&node, Some(&whole));
    texture
        .save_to_png(out)
        .map_err(|error| format!("{}: {error}", out.display()))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use photolith::{Command, PreferenceValue};

    use super::{Screenshot, preference};

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_screenshot_takes_its_options() {
        let shot = Screenshot::from_args(&args(&[
            "--screenshot",
            "a.png",
            "--size",
            "800x600",
            "--open",
            "b.png",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(shot.out, PathBuf::from("a.png"));
        assert_eq!(shot.open, Some(PathBuf::from("b.png")));
        assert_eq!(shot.size, Some((800, 600)));
    }

    #[test]
    fn no_options_is_a_normal_run_and_bad_ones_fail() {
        assert!(Screenshot::from_args(&[]).unwrap().is_none());
        assert!(Screenshot::from_args(&args(&["--size", "800x600"])).is_err());
        assert!(Screenshot::from_args(&args(&["--screenshot"])).is_err());
        assert!(Screenshot::from_args(&args(&["--screenshot", "a.png", "--size", "800"])).is_err());
        assert!(Screenshot::from_args(&args(&["--frobnicate"])).is_err());
    }

    #[test]
    fn a_step_can_set_a_preference() {
        let shot = Screenshot::from_args(&args(&[
            "--screenshot",
            "a.png",
            "--arrange",
            "set:appearance.theme=light,set:appearance.transparency=on,zoom-in",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(shot.arrange.len(), 3);
        assert!(matches!(
            preference("set:memory.limit=50"),
            Some(Command::PreferenceSet {
                value: PreferenceValue::Number(50),
                ..
            })
        ));
        assert!(preference("set:appearance.theme").is_none());
        assert!(
            Screenshot::from_args(&args(&["--screenshot", "a.png", "--arrange", "set:"])).is_err()
        );
    }
}
