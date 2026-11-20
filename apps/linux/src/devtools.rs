// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Development tools, never in a release build. `--screenshot <out.png>
//! [--open <file>] [--size WxH]` shows the window, waits until it has
//! painted what the core published, writes it to a PNG and quits.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a development tool: the terminal is its interface"
)]

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use photolith::{Command, FileToken};

use crate::bridge;

/// How long a screenshot run may wait for the window to settle.
const PATIENCE: Duration = Duration::from_secs(20);
/// How often it looks.
const LOOK: Duration = Duration::from_millis(50);
/// How long it must stay settled first, so that libadwaita's animations,
/// such as a toast sliding in, have ended. Chosen, with room to spare.
const QUIET: Duration = Duration::from_secs(1);

/// What a screenshot run was asked for.
pub(crate) struct Screenshot {
    out: PathBuf,
    open: Option<PathBuf>,
    size: Option<(i32, i32)>,
}

impl Screenshot {
    /// The screenshot asked for on the command line, if any.
    ///
    /// # Errors
    ///
    /// When the options are malformed.
    pub(crate) fn from_args(args: &[String]) -> Result<Option<Self>, String> {
        let mut out = None;
        let mut open = None;
        let mut size = None;
        let mut words = args.iter();
        while let Some(word) = words.next() {
            let mut value = || words.next().cloned().ok_or(format!("{word} needs a value"));
            match word.as_str() {
                "--screenshot" => out = Some(PathBuf::from(value()?)),
                "--open" => open = Some(PathBuf::from(value()?)),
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
            Some(out) => Ok(Some(Self { out, open, size })),
            None if open.is_some() || size.is_some() => {
                Err("--open and --size need --screenshot".to_owned())
            }
            None => Ok(None),
        }
    }

    /// Runs `app` until the screenshot is written.
    pub(crate) fn run(self, app: &adw::Application) -> glib::ExitCode {
        // a separate instance, so a running Photolith is left alone
        app.set_flags(gio::ApplicationFlags::NON_UNIQUE);
        let failed = Rc::new(Cell::new(false));
        let outcome = Rc::clone(&failed);
        let shot = Rc::new(self);
        app.connect_activate(move |app| {
            if let Some(path) = &shot.open {
                bridge::send(Command::DocumentOpen {
                    file: FileToken(gio::File::for_path(path).uri().to_string()),
                });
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

/// Looks until the window is up and the core has had nothing left to do
/// for a while, then takes the picture on the next paint.
fn wait(app: &adw::Application, shot: Rc<Screenshot>, failed: Rc<Cell<bool>>) {
    let started = Instant::now();
    let mut quiet_since = None;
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

/// Renders `window` as it is now into a PNG at `out`.
fn picture(window: &gtk::Window, out: &PathBuf) -> Result<(), String> {
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(
        &snapshot,
        f64::from(window.width()),
        f64::from(window.height()),
    );
    let node = snapshot.to_node().ok_or("the window drew nothing")?;
    let renderer = window.renderer().ok_or("the window has no renderer")?;
    let texture = renderer.render_texture(&node, None);
    texture
        .save_to_png(out)
        .map_err(|error| format!("{}: {error}", out.display()))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::Screenshot;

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
}
