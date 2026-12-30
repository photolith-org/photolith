// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The main window: libadwaita's bars around the dock and the documents.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use photolith::{Board, Change, Command, NoticeKind, NoticesState, ToolsState, Topic, WorkEntry};

use crate::application::{self, Application};
use crate::canvas::Canvas;
use crate::dock::Dock;
use crate::documents::Documents;
use crate::menu::MenuBar;
use crate::preferences::Preferences;
use crate::{icon, keys};

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::rc::Rc;

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;
    use photolith::NoticeId;

    use crate::dock::Dock;
    use crate::menu::MenuBar;
    use crate::preferences::Preferences;
    use crate::status::StatusBar;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/org/photolith/editor/ui/window.ui")]
    pub(crate) struct Window {
        #[template_child]
        pub(super) toasts: TemplateChild<adw::ToastOverlay>,
        #[template_child]
        pub(super) menu_bar: TemplateChild<gtk::PopoverMenuBar>,
        #[template_child]
        pub(super) title: TemplateChild<gtk::Label>,
        /// How far the work on the document in front is.
        #[template_child]
        pub(super) progress: TemplateChild<gtk::ProgressBar>,
        /// The active tool and its options.
        #[template_child]
        pub(super) options: TemplateChild<gtk::Box>,
        #[template_child]
        pub(super) tool_icon: TemplateChild<gtk::Image>,
        #[template_child]
        pub(super) tool_name: TemplateChild<gtk::Label>,
        #[template_child]
        pub(super) tabs: TemplateChild<adw::TabBar>,
        #[template_child]
        pub(super) status: TemplateChild<StatusBar>,
        /// Holds the mark of where a dragged part of the dock lands.
        #[template_child]
        pub(super) over: TemplateChild<gtk::Overlay>,
        #[template_child]
        pub(super) start: TemplateChild<adw::OverlaySplitView>,
        #[template_child]
        pub(super) end: TemplateChild<adw::OverlaySplitView>,
        pub(super) dock: OnceCell<Rc<Dock>>,
        pub(super) menu: OnceCell<MenuBar>,
        /// The preferences while they are open.
        pub(super) preferences: glib::WeakRef<Preferences>,
        /// Moves the progress bar while nothing says how far the work is.
        pub(super) pulse: RefCell<Option<glib::SourceId>>,
        /// The last notice shown.
        pub(super) notice: Cell<Option<NoticeId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Window {
        const NAME: &'static str = "PhotolithWindow";
        type Type = super::Window;
        type ParentType = adw::ApplicationWindow;

        fn class_init(class: &mut Self::Class) {
            // A template finds only a type that exists.
            StatusBar::static_type();
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for Window {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().build();
        }

        fn dispose(&self) {
            self.dispose_template();
        }
    }

    impl WidgetImpl for Window {}

    impl WindowImpl for Window {
        fn close_request(&self) -> glib::Propagation {
            self.obj().keep_size();
            self.parent_close_request()
        }
    }
    impl ApplicationWindowImpl for Window {}
    impl AdwApplicationWindowImpl for Window {}
}

glib::wrapper! {
    pub(crate) struct Window(ObjectSubclass<imp::Window>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
                    gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl Window {
    pub(crate) fn new(app: &Application) -> Self {
        glib::Object::builder().property("application", app).build()
    }

    fn build(&self) {
        let imp = self.imp();
        if let Some(size) = application::read(|board| board.window().state.geometry) {
            self.set_default_size(size.width.into(), size.height.into());
            self.set_maximized(size.maximized);
        }
        imp.menu.get_or_init(|| MenuBar::new(self, &imp.menu_bar));
        self.add_controller(keys::forwarded(self));
        self.documents().have_tabs(self, &imp.tabs);
        self.take_dropped_files();
        // Or libadwaita's bars would take them to move and size the window.
        let press = gtk::GestureClick::builder().button(0).build();
        press.connect_pressed(|press, _, _, _| {
            press.set_state(gtk::EventSequenceState::Claimed);
        });
        imp.options.add_controller(press);
        self.connect_direction_changed(|_, _| application::report_environment());
        // The canvas's ring goes when GTK takes its own away.
        self.connect_focus_visible_notify(|window| {
            if let Some(canvas) = window.documents().canvas()
                && !window.gets_focus_visible()
            {
                canvas.hide_focus();
            }
        });
        self.connect_map(|window| window.documents().take_keyboard());
        self.keep_keyboard_through_menus();
    }

    fn dock(&self) -> &Rc<Dock> {
        let imp = self.imp();
        imp.dock
            .get_or_init(|| Dock::new(self, &imp.over, &imp.start, &imp.end))
    }

    fn documents(&self) -> &Documents {
        self.dock().documents()
    }

    /// Gives the keyboard back to what had it before a menu opened, once that closes. GTK gives it to
    /// the menu's button, which Space would then press, or to the start of the window.
    fn keep_keyboard_through_menus(&self) {
        let before: RefCell<Option<glib::WeakRef<gtk::Widget>>> = RefCell::default();
        let in_popover = Cell::new(false);
        self.connect_focus_widget_notify(move |window| {
            let focus = RootExt::focus(window);
            let within = |kind| is_within(focus.as_ref(), kind);
            let left_popover = in_popover.replace(within(gtk::Popover::static_type()));
            if in_popover.get() {
                return;
            }
            if left_popover {
                // After GTK's own move, and before a change of the dock looks for the focus.
                let (window, before) = (window.downgrade(), before.borrow().clone());
                glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
                    if let Some(window) = window.upgrade() {
                        window.give_keyboard_back(before.as_ref());
                    }
                    glib::ControlFlow::Break
                });
            } else if !within(gtk::PopoverMenuBar::static_type()) {
                before.replace(focus.as_ref().map(ObjectExt::downgrade));
            }
        });
    }

    /// To `before`, unless what was chosen took it.
    fn give_keyboard_back(&self, before: Option<&glib::WeakRef<gtk::Widget>>) {
        let focus = RootExt::focus(self);
        let taken = [gtk::Popover::static_type(), adw::Dialog::static_type()]
            .into_iter()
            .any(|kind| is_within(focus.as_ref(), kind));
        if taken {
            return;
        }
        let given = before.is_some_and(|before| {
            let before = before.upgrade();
            // The document in front may be another one.
            if before.as_ref().is_some_and(ObjectExt::is::<Canvas>) {
                return false;
            }
            // Gone with a part of the dock, whose place the dock has given it to.
            let moved =
                focus.is_some() && !is_within(focus.as_ref(), gtk::PopoverMenuBar::static_type());
            before.is_some_and(|before| before.grab_focus()) || moved
        });
        if !given {
            self.documents().take_keyboard();
        }
    }

    pub(crate) fn update(&self, board: &Board, changes: &[Change]) {
        let imp = self.imp();
        let touched = |topic| changes.contains(&Change::Topic(topic));
        if touched(Topic::Documents) {
            let state = board.documents().state;
            self.set_title(Some(state.title.as_str()));
            let mut documents = state.documents.iter();
            let front = documents.find(|entry| Some(entry.id) == state.active);
            let title = front.map_or(state.app.as_str(), |entry| &entry.name);
            imp.title.set_label(title);
            self.show_progress(front.and_then(|entry| entry.work.as_ref()));
            self.documents().show(&state);
        }
        if touched(Topic::Menu)
            && let Some(menu) = imp.menu.get()
        {
            menu.show(&board.menu().state);
        }
        if touched(Topic::Status) {
            imp.status.show(&board.status().state);
        }
        if touched(Topic::Preferences)
            && let Some(preferences) = imp.preferences.upgrade()
        {
            preferences.show(&board.preferences().state);
        }
        if touched(Topic::View) || touched(Topic::Documents) {
            self.documents().show_views(&board.view().state);
        }
        if touched(Topic::Tools) {
            let tools = board.tools().state;
            self.dock().show_tools(&tools);
            self.show_options(&tools);
        }
        if touched(Topic::Layout) {
            self.dock().show(&board.layout().state);
        }
        if touched(Topic::Notices) {
            self.show_notices(&board.notices().state);
        }
        for change in changes {
            if let Change::Frame(document) = change {
                self.documents().redraw(*document);
            }
        }
    }

    /// At the foot of the title bar and the tabs, which name the document. One open alone has no tab
    /// to spin.
    fn show_progress(&self, work: Option<&WorkEntry>) {
        let imp = self.imp();
        let progress = &imp.progress;
        progress.set_visible(work.is_some());
        let done = work.map(|work| work.progress);
        if done == Some(None) {
            imp.pulse
                .borrow_mut()
                .get_or_insert_with(|| pulse(progress));
        } else {
            if let Some(pulse) = imp.pulse.take() {
                pulse.remove();
            }
            progress.set_fraction(done.flatten().unwrap_or_default());
        }
        if let Some(work) = work {
            progress.update_property(&[
                gtk::accessible::Property::Label(work.label.as_str()),
                gtk::accessible::Property::Description(work.stage.as_str()),
            ]);
        }
    }

    fn show_options(&self, state: &ToolsState) {
        let imp = self.imp();
        let mut tools = state.slots.iter().flat_map(|slot| &slot.tools);
        if let Some(tool) = tools.find(|entry| Some(entry.tool) == state.active) {
            icon::show(&imp.tool_icon, &tool.icon);
            imp.tool_name.set_label(tool.name.as_str());
        }
        let name = gtk::accessible::Property::Label(state.options.as_str());
        imp.options.update_property(&[name]);
    }

    fn show_notices(&self, state: &NoticesState) {
        for notice in &state.notices {
            if Some(notice.id) <= self.imp().notice.get() {
                continue;
            }
            self.imp().notice.set(Some(notice.id));
            let toast = adw::Toast::builder()
                .title(notice.text.as_str())
                // A file's name may hold what markup would read.
                .use_markup(false)
                .build();
            if notice.kind == NoticeKind::Fatal {
                toast.set_priority(adw::ToastPriority::High);
                toast.set_timeout(0);
            }
            self.imp().toasts.add_toast(toast);
        }
    }

    /// GTK keeps the size the window has when it is not maximized as its default one.
    fn keep_size(&self) {
        let (width, height) = self.default_size();
        if let (Ok(width), Ok(height)) = (u16::try_from(width), u16::try_from(height)) {
            application::send(Command::WindowGeometry {
                width,
                height,
                maximized: self.is_maximized(),
            });
        }
    }

    pub(crate) fn show_about(&self) {
        let Some(about) = application::read(|board| board.window().state.about.clone()) else {
            return;
        };
        let dialog = adw::AboutDialog::builder()
            .application_icon(application::APP_ID)
            .application_name(about.name.as_str())
            .debug_info(debug_info(self, &about.version))
            .version(about.version)
            .developer_name(about.developer.as_str())
            .website(about.website)
            .issue_url(about.issues)
            .copyright(about.copyright.as_str())
            .license_type(gtk::License::Gpl30)
            .build();
        dialog.present(Some(self));
    }

    pub(crate) fn show_preferences(&self) {
        self.preferences().present();
    }

    /// The window of the preferences, a new one if none is open.
    pub(crate) fn preferences(&self) -> Preferences {
        let open = &self.imp().preferences;
        open.upgrade().unwrap_or_else(|| {
            let preferences = Preferences::new(self);
            open.set(Some(&preferences));
            if let Some(menu) = self.imp().menu.get() {
                menu.serve_quit(&preferences);
            }
            preferences
        })
    }

    pub(crate) fn choose_files(&self) {
        let Some(opening) = application::read(|board| board.window().state.opening.clone()) else {
            return;
        };
        let supported = gtk::FileFilter::new();
        supported.set_name(Some(opening.supported.as_str()));
        for kind in &opening.types {
            supported.add_mime_type(&kind.media);
            for extension in &kind.extensions {
                supported.add_suffix(extension);
            }
        }
        // Files are told by content, so one with any name can be chosen.
        let all = gtk::FileFilter::new();
        all.set_name(Some(opening.all.as_str()));
        all.add_pattern("*");
        let filters: gio::ListStore = [supported.clone(), all].into_iter().collect();
        let dialog = gtk::FileDialog::builder()
            .title(opening.title.as_str())
            .filters(&filters)
            .default_filter(&supported)
            .build();
        dialog.open_multiple(Some(self), gio::Cancellable::NONE, |chosen| match chosen {
            Ok(files) => files
                .iter::<gio::File>()
                .flatten()
                .for_each(|file| application::open(&file)),
            Err(error) if error.matches(gtk::DialogError::Dismissed) => {}
            Err(error) => log::warn!("the file dialog failed: {error}"),
        });
    }

    /// Opens files that are dropped anywhere on the window, and says so while they are held over it.
    fn take_dropped_files(&self) {
        let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        // Before a text field, which would take the file's address as text.
        target.set_propagation_phase(gtk::PropagationPhase::Capture);
        target.connect_drop(|_, value, _, _| {
            let Ok(dropped) = value.get::<gdk::FileList>() else {
                return false;
            };
            dropped.files().iter().for_each(application::open);
            true
        });
        target.connect_current_drop_notify(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |target| {
                let held = target.current_drop();
                let what = held.and_then(|_| {
                    application::read(|board| board.window().state.opening.drop.clone())
                });
                window.documents().show_drop(what.as_ref());
            }
        ));
        self.add_controller(target);
    }
}

/// Moves a block along `progress`, which GTK smooths between two steps.
fn pulse(progress: &gtk::ProgressBar) -> glib::SourceId {
    const STEP: Duration = Duration::from_millis(200);
    progress.pulse();
    let progress = progress.downgrade();
    glib::timeout_add_local(STEP, move || {
        let progress = progress.upgrade();
        progress.map_or(glib::ControlFlow::Break, |progress| {
            progress.pulse();
            glib::ControlFlow::Continue
        })
    })
}

/// What a report of a problem needs to know, for the About dialog to copy.
fn debug_info(window: &Window, version: &str) -> String {
    let gtk = [
        gtk::major_version(),
        gtk::minor_version(),
        gtk::micro_version(),
    ];
    let adwaita = [
        adw::major_version(),
        adw::minor_version(),
        adw::micro_version(),
    ];
    let numbers = |version: [u32; 3]| version.map(|part| part.to_string()).join(".");
    let renderer = window.renderer();
    let renderer = renderer.map_or("", |renderer| renderer.type_().name());
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    [
        ("Photolith", version.to_owned()),
        ("GTK", numbers(gtk)),
        ("libadwaita", numbers(adwaita)),
        ("GSK", renderer.to_owned()),
        ("Desktop", desktop),
        ("CPU", std::env::consts::ARCH.to_owned()),
    ]
    .map(|(name, value)| format!("{name}: {value}"))
    .join("\n")
}

fn is_within(widget: Option<&gtk::Widget>, kind: glib::Type) -> bool {
    widget.is_some_and(|widget| widget.ancestor(kind).is_some())
}
