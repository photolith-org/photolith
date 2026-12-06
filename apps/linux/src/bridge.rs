// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The only code that talks to the core: starts it with the platform's
//! services, sends commands, and brings its change signals onto the GTK
//! main loop.

use std::cell::RefCell;
use std::mem;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use gtk::prelude::*;
use gtk::{gio, glib};
use photolith::{App, Change, Command, FileToken, KeyPress, Setup, Signal, SystemClock};

use crate::services::{self, GioFiles, LogFile, XdgStore};
use crate::window::Window;

/// The running core and the window that shows it.
struct Bridge {
    core: App,
    window: RefCell<Option<Rc<Window>>>,
    changes: Arc<Mutex<Vec<Change>>>,
}

thread_local! {
    // GTK lives on this thread only; the core's signal finds the bridge here
    static BRIDGE: RefCell<Option<Rc<Bridge>>> = const { RefCell::new(None) };
}

fn current() -> Option<Rc<Bridge>> {
    BRIDGE.with_borrow(Clone::clone)
}

/// Starts the core. Runs once, before the first window.
pub(crate) fn start(_: &adw::Application) {
    let clock = Arc::new(SystemClock::new());
    let log = match LogFile::open() {
        Ok((sink, location)) => {
            let level = if cfg!(debug_assertions) {
                log::LevelFilter::Debug
            } else {
                log::LevelFilter::Info
            };
            if let Err(error) = photolith::log_to(Arc::new(sink), Arc::clone(&clock) as _, level) {
                // a logger was set already; it gets this line
                log::warn!("{error}");
            }
            photolith::log_panics();
            services::follow_toolkit_log();
            location
        }
        Err(error) => format!("(no log: {error})"),
    };
    let memory = services::memory().unwrap_or_else(|| {
        log::error!("the machine's memory is unknown; no image will fit");
        0
    });

    let changes = Arc::new(Mutex::new(Vec::new()));
    let core = App::start(Setup {
        files: Arc::new(GioFiles),
        store: Arc::new(XdgStore),
        clock,
        memory,
        environment: services::environment(),
        log,
        signal: signal(Arc::clone(&changes)),
    });
    BRIDGE.set(Some(Rc::new(Bridge {
        core,
        window: RefCell::new(None),
        changes,
    })));
    follow_environment();
}

/// Queues each change and wakes the main loop once per batch.
fn signal(changes: Arc<Mutex<Vec<Change>>>) -> Signal {
    let waiting = Arc::new(AtomicBool::new(false));
    let context = glib::MainContext::default();
    Arc::new(move |change| {
        changes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(change);
        if !waiting.swap(true, Ordering::AcqRel) {
            let waiting = Arc::clone(&waiting);
            context.invoke(move || {
                waiting.store(false, Ordering::Release);
                deliver();
            });
        }
    })
}

/// Hands the queued changes to the window, on the main loop.
fn deliver() {
    let Some(bridge) = current() else { return };
    let changes = mem::take(
        &mut *bridge
            .changes
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
    );
    let window = bridge.window.borrow().clone();
    if let Some(window) = window {
        window.update(bridge.core.board(), &changes);
    }
}

/// Shows the window, making it on first use.
pub(crate) fn activate(app: &adw::Application) {
    let Some(bridge) = current() else { return };
    let existing = bridge.window.borrow().clone();
    let window = existing.unwrap_or_else(|| {
        let window = Window::new(app, bridge.core.board());
        bridge.window.replace(Some(Rc::clone(&window)));
        window
    });
    window.present();
}

/// Stops the core as the app ends.
pub(crate) fn stop() {
    BRIDGE.set(None);
}

/// Reads the published state, if the core is running.
pub(crate) fn read<T>(read: impl FnOnce(&photolith::Board) -> T) -> Option<T> {
    current().map(|bridge| read(bridge.core.board()))
}

/// Sends input on `document`'s view to the core.
pub(crate) fn input(document: photolith::DocumentId, events: Vec<photolith::InputEvent>) {
    let Some(bridge) = current() else { return };
    if let Err(refused) = bridge.core.input(document, events) {
        log::warn!("input was refused: {refused:?}");
    }
}

/// Sends a key press to the core.
pub(crate) fn key(pressed: KeyPress) {
    let Some(bridge) = current() else { return };
    if let Err(refused) = bridge.core.key(pressed) {
        log::warn!("a key was refused: {refused:?}");
    }
}

/// Sends `command` to the core.
pub(crate) fn send(command: Command) {
    let Some(bridge) = current() else { return };
    let id = command.id();
    if let Err(refused) = bridge.core.send(command) {
        log::warn!("`{id}` was refused: {refused:?}");
    }
}

/// Opens `file`, however the user chose it.
pub(crate) fn open(file: &gio::File) {
    send(Command::DocumentOpen {
        file: FileToken(file.uri().to_string()),
    });
}

/// How many jobs the core has published; until there is one, an open just
/// asked for has not started.
#[cfg(feature = "devtools")]
pub(crate) fn jobs() -> usize {
    current().map_or(0, |bridge| bridge.core.board().jobs().state.jobs.len())
}

/// Whether the core is idle: no job running, and the document shown, if
/// any, with every tile of its view made.
#[cfg(feature = "devtools")]
pub(crate) fn settled() -> bool {
    let Some(bridge) = current() else {
        return false;
    };
    let board = bridge.core.board();
    let idle = board.jobs().state.jobs.iter().all(|job| job.state.ended());
    let drawn = board
        .documents()
        .state
        .active
        .is_none_or(|document| board.frame(document).is_some_and(|frame| frame.complete));
    idle && drawn
}

/// Reports the user's settings whenever GTK or libadwaita says one changed.
fn follow_environment() {
    let report = || {
        send(Command::EnvironmentChange {
            environment: services::environment(),
        });
    };
    let style = adw::StyleManager::default();
    style.connect_dark_notify(move |_| report());
    style.connect_high_contrast_notify(move |_| report());
    if let Some(settings) = gtk::Settings::default() {
        settings.connect_gtk_enable_animations_notify(move |_| report());
        settings.connect_gtk_xft_dpi_notify(move |_| report());
    }
}
