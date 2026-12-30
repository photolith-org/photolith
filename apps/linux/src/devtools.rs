// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Development-only CLI modes, excluded from release builds.
//!
//! - `--screenshot <out.png> [--open <file>] [--size WxH] [--arrange <steps>]`
//!   (`STEPS`, `set:<key>=<value>` or `preferences:<category>`)
//! - `--measure <image> <other>` (see [`measure`])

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
use gtk::{gio, glib, graphene};
use photolith::{
    Command, DockItem, DockPlace, Edge, Fold, Holds, Lanes, Panel, PreferenceValue, ZoomChange,
};

use crate::application::{open, read, send};
use crate::canvas::{narrow, rect};
use crate::window::Window;

const PATIENCE: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_millis(50);
/// Quiet time so libadwaita transitions (e.g. toasts) finish before capture. Chosen, with room to spare.
const QUIET: Duration = Duration::from_secs(1);

struct Screenshot {
    out: PathBuf,
    open: Option<PathBuf>,
    size: Option<(i32, i32)>,
    arrange: Vec<String>,
}

impl Screenshot {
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
                        if !STEPS.contains(&name)
                            && preference(name).is_none()
                            && category(name).is_none()
                        {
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

    fn run(self, app: &adw::Application) -> glib::ExitCode {
        // Separate instance so a running Photolith is untouched.
        app.set_flags(gio::ApplicationFlags::NON_UNIQUE);
        let failed = Rc::new(Cell::new(false));
        let outcome = Rc::clone(&failed);
        let shot = Rc::new(self);
        app.connect_local("activate", true, move |values| {
            let app: adw::Application = values.first()?.get().ok()?;
            let app = &app;
            if let Some(path) = &shot.open {
                open(&gio::File::for_path(path));
            }
            if let (Some((width, height)), Some(window)) = (shot.size, app.active_window()) {
                window.unmaximize();
                window.set_default_size(width, height);
            }
            wait(app, Rc::clone(&shot), Rc::clone(&outcome));
            None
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

/// Returns `None` when `args` has no `--` flags (normal app launch).
pub(crate) fn run(app: &adw::Application, args: &[String]) -> Option<glib::ExitCode> {
    if !args.iter().any(|arg| arg.starts_with("--")) {
        return None;
    }
    if let [option, images @ ..] = args
        && option == "--measure"
    {
        return Some(match images {
            [image, other] => measure::run(app, image, other),
            _ => refuse("--measure takes two images"),
        });
    }
    match Screenshot::from_args(args) {
        Ok(shot) => shot.map(|shot| shot.run(app)),
        Err(problem) => Some(refuse(&problem)),
    }
}

fn refuse(problem: &str) -> glib::ExitCode {
    eprintln!("error: {problem}");
    glib::ExitCode::FAILURE
}

const STEPS: [&str; 14] = [
    "preferences",
    "right-to-left",
    "focus-visible",
    "tools-right",
    "tools-top",
    "two-lanes",
    "reset-workspace",
    "history-left",
    "history-bottom",
    "fold-panels",
    "show-info",
    "zoom-in",
    "actual-size",
    "scroll-end",
];

/// Parses `set:<key>=<value>` (`on`/`off` -> Switch, digits -> Number, else -> Choice).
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

/// Parses `preferences:<category>`, which opens the preferences at that category's page.
fn category(step: &str) -> Option<&str> {
    step.strip_prefix("preferences:")
        .filter(|id| !id.is_empty())
}

/// Opens the preferences, at the page of the category `id` when one is given.
fn open_preferences(window: &gtk::Window, id: Option<&str>) -> Result<(), String> {
    let window = window.downcast_ref::<Window>();
    let window = window.ok_or("the preferences are open already")?;
    window.show_preferences();
    if let Some(id) = id {
        window.preferences().turn_to_category(id);
    }
    Ok(())
}

fn step(name: &str, board: &photolith::Board) -> Option<Command> {
    if let Some(command) = preference(name) {
        return Some(command);
    }
    let layout = board.layout().state;
    let column = |wanted: fn(&Holds) -> bool| {
        layout
            .start
            .iter()
            .chain(&layout.end)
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
        "reset-workspace" => Command::DockReset,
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

fn wait(app: &adw::Application, shot: Rc<Screenshot>, failed: Rc<Cell<bool>>) {
    let started = Instant::now();
    let mut quiet_since = None;
    let mut steps = 0;
    let app = app.clone();
    glib::timeout_add_local(LOOK, move || {
        let Some(window) = app.active_window() else {
            return glib::ControlFlow::Continue;
        };
        // Failed opens also settle once their notice is shown.
        let opened = shot.open.is_none() || jobs() > 0;
        let settled = window.is_mapped() && opened && settled();
        if !settled {
            quiet_since = None;
        }
        let quiet = settled && quiet_since.get_or_insert_with(Instant::now).elapsed() >= QUIET;
        if quiet && let Some(name) = shot.arrange.get(steps) {
            // Apply one step per quiet window so each sees the settled state of the last.
            steps += 1;
            quiet_since = None;
            if name == "preferences" || category(name).is_some() {
                if let Err(problem) = open_preferences(&window, category(name)) {
                    eprintln!("{problem}");
                    failed.set(true);
                }
            } else if name == "focus-visible" {
                // As when a key brought the focus; a GTK timeout hides the rings again, so take it
                // last.
                window.set_focus_visible(true);
                if let Some(focus) = RootExt::focus(&window) {
                    GtkWindowExt::set_focus(&window, None::<&gtk::Widget>);
                    focus.grab_focus();
                }
            } else if name == "right-to-left" {
                // Simulate an RTL locale without loading translations.
                gtk::Widget::set_default_direction(gtk::TextDirection::Rtl);
            } else if let Some(command) = read(|board| step(name, board)).flatten() {
                send(command);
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

fn picture(window: &gtk::Window, out: &PathBuf) -> Result<(), String> {
    let surface = window.surface().ok_or("the window has no surface")?;
    let scale = surface.scale();
    let (width, height) = (window.width(), window.height());
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    // as far between two device pixels as beside its shadow on the display
    let past = |at: f64| narrow(at * scale - (at * scale).round());
    let (left, top) = window.surface_transform();
    snapshot.translate(&graphene::Point::new(past(left), past(top)));
    snapshot.scale(narrow(scale), narrow(scale));
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let node = snapshot.to_node().ok_or("the window drew nothing")?;
    let renderer = window.renderer().ok_or("the window has no renderer")?;
    let [across, down] = [width, height].map(|side| (f64::from(side) * scale).round());
    let whole = rect(0.0, 0.0, across, down);
    let texture = renderer.render_texture(&node, Some(&whole));
    texture
        .save_to_png(out)
        .map_err(|error| format!("{}: {error}", out.display()))
}

/// How many jobs the core lists, ended ones too.
fn jobs() -> usize {
    read(|board| board.jobs().state.jobs.len()).unwrap_or_default()
}

/// Whether nothing runs and the active document's frame is complete.
fn settled() -> bool {
    read(|board| {
        let idle = board.jobs().state.jobs.iter().all(|job| job.state.ended());
        let active = board.documents().state.active;
        let drawn = active.is_none_or(|document| {
            let frame = board.frame(document);
            frame.is_some_and(|frame| frame.state == photolith::FrameState::Complete)
        });
        idle && drawn
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use photolith::{Command, PreferenceValue};

    use super::{Screenshot, category, preference};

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
            "set:appearance.theme=light,set:tools.wheel-zoom=on,zoom-in",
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

    #[test]
    fn a_step_can_open_the_preferences_at_a_category() {
        let shot = Screenshot::from_args(&args(&[
            "--screenshot",
            "a.png",
            "--arrange",
            "preferences:tools",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(shot.arrange, ["preferences:tools"]);
        assert_eq!(category("preferences:tools"), Some("tools"));
        assert!(category("preferences:").is_none());
        let empty = args(&["--screenshot", "a.png", "--arrange", "preferences:"]);
        assert!(Screenshot::from_args(&empty).is_err());
    }
}
