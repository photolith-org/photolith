// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The main window in two layers: the canvas across the whole window, and
//! over it the chrome. Across the window run libadwaita's bars: the header
//! with the menu bar and the options bar at the top, the status bar along
//! the foot; between them, at the sides, stand the dock's columns, panels
//! on the window's ground; between those, the document tabs head the
//! canvas's clear part as a panel's head does.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use photolith::{
    Board, Change, Command, DocumentId, DocumentsState, KeyLayout, KeyPress, LayoutState,
    Modifiers, NoticeId, NoticesState, Region, Side, TokenEntry, Topic, ViewState,
};

use crate::bridge;
use crate::canvas::Canvas;
use crate::dock::{self, Dock};
use crate::header::Header;
use crate::icon;
use crate::menu::Menu;
use crate::options::OptionsBar;
use crate::preferences::{self, Preferences};
use crate::stage::{Bars, Covers, Pieces, Stage};
use crate::status::StatusBar;
use crate::style::{self, class, length};
use crate::toolstrip::{Spacing, ToolStrip};

pub(crate) struct Window {
    shell: adw::ApplicationWindow,
    /// The bars across the window, over the stage.
    bars: adw::ToolbarView,
    header: Header,
    /// The canvas under the chrome, and the chrome.
    stage: Rc<Stage>,
    tab_bar: adw::TabBar,
    /// Under the chrome: the empty page or the documents.
    center: gtk::Stack,
    strip: Rc<ToolStrip>,
    options: OptionsBar,
    /// Where the options bar and the status bar were put.
    sides: Cell<Option<(Side, Side)>>,
    dock: Dock,
    tabs: adw::TabView,
    empty: adw::StatusPage,
    open: gtk::Button,
    menu: Menu,
    preferences: Preferences,
    status: StatusBar,
    toasts: adw::ToastOverlay,
    /// The newest notice shown; each is shown once.
    notice: Cell<Option<NoticeId>>,
    style: gtk::CssProvider,
    /// The tab of each open document.
    pages: RefCell<Vec<(DocumentId, adw::TabPage)>>,
    /// The documents as last published.
    documents: RefCell<DocumentsState>,
}

impl Window {
    pub(crate) fn new(app: &adw::Application, board: &Board) -> Rc<Self> {
        let tabs = adw::TabView::new();
        // tabs show even for one document, as editors usually do: the
        // head of the canvas's clear part, a panel kept to its corners
        let tab_bar = adw::TabBar::builder()
            .view(&tabs)
            .autohide(false)
            .overflow(gtk::Overflow::Hidden)
            .build();
        for style in ["inline", class::PANEL, class::DOCUMENT_TABS] {
            tab_bar.add_css_class(style);
        }

        let open = gtk::Button::builder()
            .css_classes(["pill", "suggested-action"])
            .halign(gtk::Align::Center)
            .action_name("app.open")
            .build();
        let empty = adw::StatusPage::builder()
            .child(&open)
            .vexpand(true)
            .build();
        // the canvas's surface, with or without a document, kept to its
        // rounded corners
        let center = gtk::Stack::builder()
            .hexpand(true)
            .vexpand(true)
            .css_classes([class::DOCUMENTS])
            .overflow(gtk::Overflow::Hidden)
            .build();
        center.add_named(&empty, Some("empty"));
        center.add_named(&tabs, Some("documents"));
        let status = StatusBar::new();
        let options = OptionsBar::new();
        let mark = dock::Mark::new();
        let stage = Rc::new(Stage::new(Pieces {
            documents: center.clone().upcast(),
            tabs: tab_bar.clone().upcast(),
            mark: mark.clone().upcast(),
        }));
        let strip = Rc::new(ToolStrip::new());
        let dock = Dock::new(Rc::clone(&stage), Rc::clone(&strip), mark);
        // raised, as libadwaita's bars are over content of another color;
        // the stage runs under them, so the image can show through
        let bars = adw::ToolbarView::builder()
            .top_bar_style(adw::ToolbarStyle::Raised)
            .bottom_bar_style(adw::ToolbarStyle::Raised)
            .extend_content_to_top_edge(true)
            .extend_content_to_bottom_edge(true)
            .content(stage.widget())
            .css_classes([class::CHROME])
            .build();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&bars));
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .content(&toasts)
            .build();
        let menu = Menu::new(app, &window);
        let header = Header::new(&menu);
        window.maximize();

        // above a user stylesheet: the palette is the app's choice; what we
        // leave unset (a system accent, the System theme) still follows it
        let style = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &style,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
        // a provider answers media queries with its own settings, not the
        // desktop's; libadwaita's are its style manager's
        let follow = |manager: &adw::StyleManager, style: &gtk::CssProvider| {
            style.set_prefers_contrast(if manager.is_high_contrast() {
                gtk::InterfaceContrast::More
            } else {
                gtk::InterfaceContrast::NoPreference
            });
        };
        let manager = adw::StyleManager::default();
        follow(&manager, &style);
        let followed = style.clone();
        manager.connect_high_contrast_notify(move |manager| follow(manager, &followed));

        let this = Rc::new(Self {
            shell: window,
            bars,
            header,
            stage,
            tab_bar,
            center,
            strip,
            options,
            sides: Cell::new(None),
            dock,
            tabs,
            empty,
            open,
            menu,
            preferences: Preferences::default(),
            status,
            toasts,
            notice: Cell::new(None),
            style,
            pages: RefCell::default(),
            documents: RefCell::default(),
        });
        this.connect();
        this.update(board, &Topic::ALL.map(Change::Topic));
        this
    }

    pub(crate) fn present(&self) {
        self.shell.present();
    }

    fn connect(self: &Rc<Self>) {
        // what changed in the dock during a drag shows once it ends
        let this = Rc::downgrade(self);
        self.dock.connect_settled(move || {
            if let Some(this) = this.upgrade() {
                bridge::read(|board| {
                    this.arrange(&board.layout().state, &board.appearance().state.tokens);
                });
            }
        });
        // the bars know their heights only as they are laid out; the stage
        // follows after that
        let stage = Rc::downgrade(&self.stage);
        let keep_clear = move |bars: &adw::ToolbarView| {
            let (Some(stage), height) = (
                stage.upgrade(),
                Bars {
                    top: bars.top_bar_height(),
                    bottom: bars.bottom_bar_height(),
                },
            ) else {
                return;
            };
            glib::idle_add_local_once(move || stage.set_bars(height));
        };
        self.bars.connect_top_bar_height_notify(keep_clear.clone());
        self.bars.connect_bottom_bar_height_notify(keep_clear);
        let this = Rc::downgrade(self);
        self.stage.connect_covers(move |covers| {
            if let Some(this) = this.upgrade() {
                this.cover_canvases(covers);
            }
        });
        // the menus ask for it by this name
        let show = gio::SimpleAction::new("preferences", None);
        let this = Rc::downgrade(self);
        show.connect_activate(move |_, _| {
            if let Some(this) = this.upgrade() {
                this.preferences.present(&this.shell);
            }
        });
        self.shell.add_action(&show);
        self.shell.add_controller(dropped_files());
        self.shell.add_controller(keys(&self.shell));
        let this = Rc::downgrade(self);
        self.tabs.connect_selected_page_notify(move |tabs| {
            let (Some(this), Some(page)) = (this.upgrade(), tabs.selected_page()) else {
                return;
            };
            let active = this.documents.borrow().active;
            if let Some(document) = this.document_of(&page).filter(|id| Some(*id) != active) {
                bridge::send(Command::DocumentActivate { document });
            }
        });

        let this: Weak<Self> = Rc::downgrade(self);
        self.tabs.connect_close_page(move |tabs, page| {
            let Some(this) = this.upgrade() else {
                return gtk::glib::Propagation::Proceed;
            };
            let document = this.document_of(page);
            let open = document.is_some_and(|id| {
                this.documents
                    .borrow()
                    .documents
                    .iter()
                    .any(|entry| entry.id == id)
            });
            if open {
                // the core decides; the tab goes when the document does
                if let Some(document) = document {
                    bridge::send(Command::DocumentClose { document });
                }
                tabs.close_page_finish(page, false);
            } else {
                this.pages.borrow_mut().retain(|(_, known)| known != page);
                tabs.close_page_finish(page, true);
            }
            gtk::glib::Propagation::Stop
        });
    }

    fn document_of(&self, page: &adw::TabPage) -> Option<DocumentId> {
        self.pages
            .borrow()
            .iter()
            .find(|(_, known)| known == page)
            .map(|(id, _)| *id)
    }

    /// Shows what changed.
    pub(crate) fn update(&self, board: &Board, changes: &[Change]) {
        let touched = |topic| changes.contains(&Change::Topic(topic));
        if touched(Topic::Documents) {
            self.show_documents(&board.documents().state);
        }
        if touched(Topic::Menu) {
            let menu = board.menu().state;
            self.menu.show(&menu);
            if let Some(open) = crate::menu::item(&menu, "open") {
                self.open.set_label(open.name.as_str());
            }
        }
        if touched(Topic::Status) {
            self.status.show(&board.status().state);
        }
        if touched(Topic::Preferences) || touched(Topic::Appearance) {
            let tokens = &board.appearance().state.tokens;
            let sizes = preferences::Sizes {
                width: length(tokens, "layout.preferences-width").unwrap_or_default(),
                height: length(tokens, "layout.preferences-height").unwrap_or_default(),
                spacing: length(tokens, "layout.padding").unwrap_or_default(),
            };
            self.preferences.show(&board.preferences().state, sizes);
        }
        if touched(Topic::View) || touched(Topic::Documents) {
            self.show_views(&board.view().state);
        }
        if touched(Topic::Tools) || touched(Topic::Appearance) {
            let tokens = &board.appearance().state.tokens;
            let spacing = Spacing {
                buttons: length(tokens, "layout.padding").unwrap_or_default(),
                names: length(tokens, "layout.gap").unwrap_or_default(),
            };
            self.strip.show(&board.tools().state, spacing);
            self.options.show_tool(&board.tools().state);
        }
        if touched(Topic::Notices) {
            self.show_notices(&board.notices().state);
        }
        for change in changes {
            if let Change::Frame(document) = change
                && let Some(page) = self
                    .pages
                    .borrow()
                    .iter()
                    .find(|(id, _)| id == document)
                    .map(|(_, page)| page.clone())
            {
                // the canvas pulls the frame when it next paints
                if let Some(canvas) = Canvas::inside(&page.child()) {
                    canvas.queue_draw();
                }
            }
        }
        if touched(Topic::Appearance) {
            style::apply(&self.style, &board.appearance().state);
        }
        if touched(Topic::Layout) || touched(Topic::Appearance) {
            self.arrange(&board.layout().state, &board.appearance().state.tokens);
        }
    }

    fn show_documents(&self, state: &DocumentsState) {
        self.documents.replace(state.clone());
        // the window's own header names the app; the system's window lists,
        // the document
        self.shell.set_title(Some(state.title.as_str()));
        self.header.set_title(state.app.as_str());
        self.empty
            .set_icon_name(Some(&icon::named(&state.empty.icon)));
        self.empty.set_title(state.empty.title.as_str());
        self.empty.set_description(Some(state.empty.hint.as_str()));

        for entry in &state.documents {
            let known = self
                .pages
                .borrow()
                .iter()
                .find(|(id, _)| *id == entry.id)
                .map(|(_, page)| page.clone());
            let page = known.unwrap_or_else(|| {
                let canvas = Canvas::new(entry.id);
                let page = self.tabs.append(&canvas.scrolled());
                self.pages.borrow_mut().push((entry.id, page.clone()));
                cover(&page, self.stage.covers());
                page
            });
            page.set_title(&entry.name);
            // what scrolls the canvas takes the focus, not the canvas
            page.child()
                .update_property(&[gtk::accessible::Property::Label(&entry.name)]);
            if let Some(canvas) = Canvas::inside(&page.child()) {
                canvas.update_property(&[gtk::accessible::Property::Label(&entry.name)]);
            }
        }
        let gone: Vec<adw::TabPage> = self
            .pages
            .borrow()
            .iter()
            .filter(|(id, _)| !state.documents.iter().any(|entry| entry.id == *id))
            .map(|(_, page)| page.clone())
            .collect();
        for page in gone {
            self.tabs.close_page(&page);
        }
        let active = state.active.and_then(|id| {
            self.pages
                .borrow()
                .iter()
                .find(|(known, _)| *known == id)
                .map(|(_, page)| page.clone())
        });
        if let Some(page) = active {
            self.tabs.set_selected_page(&page);
        }
        self.tab_bar.set_visible(!state.documents.is_empty());
        self.center
            .set_visible_child_name(if state.documents.is_empty() {
                "empty"
            } else {
                "documents"
            });
    }

    /// Shows each view's place over its canvas on its scroll bars.
    fn show_views(&self, state: &ViewState) {
        for (document, page) in self.pages.borrow().iter() {
            let entry = state.views.iter().find(|view| view.document == *document);
            if let (Some(entry), Some(canvas)) = (entry, Canvas::inside(&page.child())) {
                canvas.show_spans(entry.across, entry.down);
            }
        }
    }

    /// Errors stay until dismissed, so none goes unread.
    fn show_notices(&self, state: &NoticesState) {
        for notice in &state.notices {
            if Some(notice.id) <= self.notice.get() {
                continue;
            }
            self.notice.set(Some(notice.id));
            let toast = adw::Toast::builder()
                .title(notice.text.as_str())
                // file names may hold markup characters
                .use_markup(false)
                .timeout(0)
                .build();
            self.toasts.add_toast(toast);
        }
    }

    /// Tells each canvas, its scroll bars and the empty page what the
    /// chrome covers.
    fn cover_canvases(&self, covers: Covers) {
        // the empty page centers in the clear part
        self.empty.set_margin_top(covers.top);
        self.empty.set_margin_bottom(covers.bottom);
        self.empty.set_margin_start(covers.left);
        self.empty.set_margin_end(covers.right);
        for (_, page) in self.pages.borrow().iter() {
            cover(page, covers);
        }
    }

    /// Places the bars and fills the dock as the core's layout has them,
    /// spaced by the tokens.
    fn arrange(&self, layout: &LayoutState, tokens: &[TokenEntry]) {
        let (
            Some(column),
            Some(group),
            Some(gap),
            Some(padding),
            Some(zone),
            Some(line),
            Some(tab),
        ) = (
            length(tokens, "layout.panels-width"),
            length(tokens, "layout.group-height"),
            length(tokens, "layout.gap"),
            length(tokens, "layout.padding"),
            length(tokens, "layout.drop-zone"),
            length(tokens, "layout.drop-line"),
            length(tokens, "layout.tab-least"),
        )
        else {
            return;
        };
        self.stage.set_gap(gap);
        self.stage
            .set_corner(length(tokens, "layout.content-radius").unwrap_or_default());
        // a blur only with transparency effects on
        let blur = length(tokens, "transparency.blur").and_then(|blur| u32::try_from(blur).ok());
        self.stage.set_blur(blur);
        self.status.set_spacing(gap);
        let sizes = dock::Sizes {
            column,
            group,
            gap,
            padding,
            zone,
            line,
            tab,
        };
        self.dock.show(layout, sizes);
        let side = |region| {
            layout
                .regions
                .iter()
                .find(|entry| entry.region == region)
                .map_or(Side::Top, |entry| entry.side)
        };
        self.place_bars(side(Region::Options), side(Region::Status));
        for entry in &layout.regions {
            let bar = match entry.region {
                Region::Options => self.options.widget().upcast_ref::<gtk::Widget>(),
                Region::Status => self.status.widget().upcast_ref(),
            };
            bar.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
        }
    }

    /// Stands the header, the options bar and the status bar across the
    /// window, each at its side, in that order from the top down.
    fn place_bars(&self, options: Side, status: Side) {
        if self.sides.replace(Some((options, status))) == Some((options, status)) {
            return;
        }
        let header: gtk::Widget = self.header.widget().clone().upcast();
        let placed: [(gtk::Widget, Side); 3] = [
            (header, Side::Top),
            (self.options.widget().clone().upcast(), options),
            (self.status.widget().clone().upcast(), status),
        ];
        for (bar, side) in placed {
            if bar.parent().is_some() {
                self.bars.remove(&bar);
            }
            match side {
                Side::Top => self.bars.add_top_bar(&bar),
                Side::Bottom => self.bars.add_bottom_bar(&bar),
            }
        }
    }
}

/// Tells the canvas of `page` and its scroll bars what the chrome covers:
/// the scroll bars run along the clear part's right side and foot.
fn cover(page: &adw::TabPage, covers: Covers) {
    let scrolled = page.child();
    if let Some(canvas) = Canvas::inside(&scrolled) {
        canvas.set_covered(covers);
    }
    if let Some(scrolled) = scrolled.downcast_ref::<gtk::ScrolledWindow>() {
        let vertical = scrolled.vscrollbar();
        vertical.set_margin_top(covers.top);
        vertical.set_margin_end(covers.right);
        vertical.set_margin_bottom(covers.bottom);
        let horizontal = scrolled.hscrollbar();
        horizontal.set_margin_start(covers.left);
        horizontal.set_margin_end(covers.right);
        horizontal.set_margin_bottom(covers.bottom);
    }
}

/// The rows of letter keys: the code of each row's first key, and the
/// letters on a US keyboard. [Linux, `input-event-codes.h`, and the 8 that
/// XKB adds]
const LETTER_KEYS: [(u32, &str); 3] = [(24, "QWERTYUIOP"), (38, "ASDFGHJKL"), (52, "ZXCVBNM")];

/// The name of the place of the key with `code`, when it is a letter key.
fn place(code: u32) -> Option<String> {
    LETTER_KEYS.iter().find_map(|(first, letters)| {
        let index = usize::try_from(code.checked_sub(*first)?).ok()?;
        let letter = letters.chars().nth(index)?;
        Some(format!("Key{letter}"))
    })
}

/// Whether the layout in use, `current` of those `display` was given, has
/// Latin letters, for the key with `code`. One with an `a` has them.
fn layout(display: &gdk::Display, current: u32, code: u32) -> KeyLayout {
    let latin = display.map_keyval(gdk::Key::a).unwrap_or_default();
    let latin: Vec<i32> = latin.iter().map(gdk::KeymapKey::group).collect();
    if latin
        .iter()
        .any(|group| u32::try_from(*group) == Ok(current))
    {
        return KeyLayout::Latin;
    }
    let Some(&first) = latin.iter().min() else {
        return KeyLayout::Without;
    };
    let keys = display.map_keycode(code).unwrap_or_default();
    let key = keys
        .iter()
        .find(|(key, _)| key.group() == first && key.level() == 0);
    KeyLayout::Beside {
        typed: key.and_then(|(_, key)| key.to_unicode()),
    }
}

/// Hands the core the keys that nothing in `window` takes, unless the
/// focus is where they are typed or chosen from: a text field, a popover or
/// a dialog.
fn keys(window: &adw::ApplicationWindow) -> gtk::EventControllerKey {
    let keys = gtk::EventControllerKey::new();
    // GTK does not tell a key held down from one pressed again
    let down: Rc<RefCell<HashSet<u32>>> = Rc::default();
    let released = Rc::clone(&down);
    keys.connect_key_released(move |_, _, code, _| {
        released.borrow_mut().remove(&code);
    });
    // what is let go over another window is never released here
    let left = Rc::clone(&down);
    window.connect_is_active_notify(move |_| left.borrow_mut().clear());
    let window = window.downgrade();
    keys.connect_key_pressed(move |keys, key, code, held| {
        let Some(window) = window.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let taken = RootExt::focus(&window).is_some_and(|focus| {
            focus.is::<gtk::Editable>()
                || focus.native().as_ref() != Some(window.upcast_ref())
                || focus.ancestor(adw::Dialog::static_type()).is_some()
        });
        // the desktop's own shortcuts
        let system = gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::HYPER_MASK
            | gdk::ModifierType::META_MASK;
        if !taken && !held.intersects(system) {
            let (typed, place) = (key.to_unicode(), place(code));
            let repeated = !down.borrow_mut().insert(code);
            // a modifier alone is neither
            if typed.is_some() || place.is_some() {
                bridge::key(KeyPress {
                    typed,
                    layout: layout(&WidgetExt::display(&window), keys.group(), code),
                    place,
                    modifiers: Modifiers {
                        primary: held.contains(gdk::ModifierType::CONTROL_MASK),
                        shift: held.contains(gdk::ModifierType::SHIFT_MASK),
                        alt: held.contains(gdk::ModifierType::ALT_MASK),
                    },
                    repeated,
                });
            }
        }
        glib::Propagation::Proceed
    });
    keys
}

/// Opens the files dropped on the window.
fn dropped_files() -> gtk::DropTarget {
    let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    target.connect_drop(|_, value, _, _| {
        let Ok(dropped) = value.get::<gdk::FileList>() else {
            return false;
        };
        for file in dropped.files() {
            bridge::open(&file);
        }
        true
    });
    target
}

/// Asks for a file and opens it.
pub(crate) fn choose_file(window: &adw::ApplicationWindow) {
    let dialog = gtk::FileDialog::new();
    dialog.open(
        Some(window),
        gio::Cancellable::NONE,
        |chosen| match chosen {
            Ok(file) => bridge::open(&file),
            Err(error) if error.matches(gtk::DialogError::Dismissed) => {}
            Err(error) => log::warn!("the file dialog failed: {error}"),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn letter_keys_have_their_places_and_other_keys_none() {
        for (code, name) in [
            (24, "KeyQ"),
            (33, "KeyP"),
            (38, "KeyA"),
            (46, "KeyL"),
            (52, "KeyZ"),
            (55, "KeyV"),
            (58, "KeyM"),
        ] {
            assert_eq!(place(code).as_deref(), Some(name));
        }
        // the keys beside each row, and codes no key has
        for code in [0, 23, 34, 37, 47, 51, 59, u32::MAX] {
            assert_eq!(place(code), None, "{code}");
        }
    }
}
