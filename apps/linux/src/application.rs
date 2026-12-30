// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The application: it holds the core, hands its changes to the window, and is the one way to
//! reach it.

use std::sync::{Arc, Mutex, PoisonError};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use photolith::{
    App, Board, Change, Command, DocumentId, Environment, FileToken, InputEvent, KeyPress, Setup,
    Signal, SystemClock, Topic,
};

use crate::services::{self, GioFiles, LogFile, XdgStore};
use crate::theme::Theme;
use crate::window::Window;

pub(crate) const APP_ID: &str = "org.photolith.editor";

/// The core's changes that the window has yet to show.
type Waiting = Arc<Mutex<Vec<Change>>>;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::{gio, glib};
    use photolith::App;

    use crate::theme::Theme;

    #[derive(Default)]
    pub(crate) struct Application {
        pub(super) core: RefCell<Option<App>>,
        pub(super) waiting: super::Waiting,
        /// Whether the desktop prefers dark, as far as libadwaita last said.
        pub(super) dark: Cell<bool>,
        /// Made once GTK runs.
        pub(super) theme: OnceCell<Theme>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Application {
        const NAME: &'static str = "PhotolithApplication";
        type Type = super::Application;
        type ParentType = adw::Application;
    }

    impl ObjectImpl for Application {}

    impl ApplicationImpl for Application {
        fn startup(&self) {
            self.parent_startup();
            // For runs without an installed desktop entry.
            gtk::Window::set_default_icon_name(super::APP_ID);
            self.obj().start();
        }

        fn activate(&self) {
            self.obj().window().present();
        }

        fn open(&self, files: &[gio::File], _hint: &str) {
            self.activate();
            files.iter().for_each(super::open);
        }

        fn shutdown(&self) {
            self.core.take();
            self.parent_shutdown();
        }
    }

    impl GtkApplicationImpl for Application {}
    impl AdwApplicationImpl for Application {}
}

glib::wrapper! {
    pub(crate) struct Application(ObjectSubclass<imp::Application>)
        @extends adw::Application, gtk::Application, gio::Application,
        @implements gio::ActionGroup, gio::ActionMap;
}

impl Application {
    pub(crate) fn new() -> Self {
        glib::Object::builder()
            .property("application-id", APP_ID)
            .property("flags", gio::ApplicationFlags::HANDLES_OPEN)
            .build()
    }

    fn running() -> Option<Self> {
        gio::Application::default().and_downcast()
    }

    /// The app's window, made when there is none.
    fn window(&self) -> Window {
        self.shown_window().unwrap_or_else(|| {
            let window = Window::new(self);
            // It shows all there is, or it would be styled and filled twice as the app starts.
            take(&self.imp().waiting);
            self.deliver(&Topic::ALL.map(Change::Topic));
            window
        })
    }

    fn shown_window(&self) -> Option<Window> {
        self.windows()
            .into_iter()
            .find_map(|window| window.downcast().ok())
    }

    fn start(&self) {
        let clock = Arc::new(SystemClock::new());
        let log = match LogFile::open() {
            Ok((sink, location)) => {
                let level = if cfg!(debug_assertions) {
                    log::LevelFilter::Debug
                } else {
                    log::LevelFilter::Info
                };
                let sink = Arc::new(sink);
                if let Err(error) = photolith::log_to(sink, Arc::clone(&clock) as _, level) {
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
        let core = App::start(Setup {
            files: Arc::new(GioFiles),
            store: Arc::new(XdgStore),
            clock,
            memory,
            environment: self.environment(),
            log,
            signal: signal(&self.imp().waiting),
        });
        self.imp().core.replace(Some(core));

        if let Some(display) = gdk::Display::default() {
            self.imp().theme.get_or_init(|| Theme::new(&display));
        }
        let style = adw::StyleManager::default();
        style.connect_dark_notify(|_| report_environment());
        style.connect_color_scheme_notify(|_| report_environment());
        style.connect_high_contrast_notify(|_| report_environment());
    }

    /// Under a dark or a light theme of the app's, libadwaita answers with that instead of what the
    /// desktop prefers.
    fn environment(&self) -> Environment {
        let style = adw::StyleManager::default();
        let forced = [adw::ColorScheme::ForceDark, adw::ColorScheme::ForceLight];
        if !forced.contains(&style.color_scheme()) {
            self.imp().dark.set(style.is_dark());
        }
        services::environment(self.imp().dark.get())
    }

    /// Brings the theme and the window up to date with `changes`.
    fn deliver(&self, changes: &[Change]) {
        read(|board| {
            if changes.contains(&Change::Topic(Topic::Appearance))
                && let Some(theme) = self.imp().theme.get()
            {
                theme.apply(&board.appearance().state);
            }
            if let Some(window) = self.shown_window() {
                window.update(board, changes);
            }
        });
    }
}

/// Collects the core's changes in `waiting`, from any of its threads, and delivers them on GTK's.
fn signal(waiting: &Waiting) -> Signal {
    let waiting = Arc::clone(waiting);
    Arc::new(move |change| {
        let mut changes = waiting.lock().unwrap_or_else(PoisonError::into_inner);
        changes.push(change);
        // the first of a batch wakes GTK, which then takes them all
        if changes.len() == 1 {
            let waiting = Arc::clone(&waiting);
            glib::idle_add_once(move || {
                let changes = take(&waiting);
                if let Some(app) = Application::running() {
                    app.deliver(&changes);
                }
            });
        }
    })
}

fn take(waiting: &Waiting) -> Vec<Change> {
    std::mem::take(&mut *waiting.lock().unwrap_or_else(PoisonError::into_inner))
}

fn with_core<T>(act: impl FnOnce(&App) -> T) -> Option<T> {
    let app = Application::running()?;
    let core = app.imp().core.borrow();
    core.as_ref().map(act)
}

/// Reads what the core published.
pub(crate) fn read<T>(read: impl FnOnce(&Board) -> T) -> Option<T> {
    with_core(|core| read(core.board()))
}

pub(crate) fn send(command: Command) {
    let id = command.id();
    if let Some(Err(refused)) = with_core(|core| core.send(command)) {
        log::warn!("`{id}` was refused: {refused:?}");
    }
}

pub(crate) fn input(document: DocumentId, event: InputEvent) {
    if let Some(Err(refused)) = with_core(|core| core.input(document, vec![event])) {
        log::warn!("input was refused: {refused:?}");
    }
}

pub(crate) fn key(pressed: KeyPress) {
    if let Some(Err(refused)) = with_core(|core| core.key(pressed)) {
        log::warn!("a key was refused: {refused:?}");
    }
}

pub(crate) fn open(file: &gio::File) {
    send(Command::DocumentOpen {
        file: FileToken(file.uri().to_string()),
    });
}

pub(crate) fn report_environment() {
    if let Some(app) = Application::running() {
        send(Command::EnvironmentChange {
            environment: app.environment(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use photolith::memory::{ManualClock, MemoryFiles, MemoryStore};
    use photolith::{App, Environment, Setup, Step};

    /// A core that has published what it starts with.
    pub(crate) fn core() -> App {
        let (app, mut stepper) = App::stepped(Setup {
            files: Arc::new(MemoryFiles::default()),
            store: Arc::new(MemoryStore::default()),
            clock: Arc::new(ManualClock::default()),
            memory: 1 << 30,
            environment: Environment::default(),
            log: "/logs/photolith.log".to_owned(),
            signal: Arc::new(|_| {}),
        });
        while stepper.step() == Step::Worked {}
        app
    }
}
