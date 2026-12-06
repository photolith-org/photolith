// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Main application window assembling the header, stage, docks, document tabs,
//! bars, preferences dialog, and input controllers.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use photolith::{
    Board, Change, Command, DocumentId, DocumentsState, KeyLayout, KeyPress, LayoutState,
    Modifiers, NoticeId, NoticesState, Region, Side, Topic, ViewState,
};

use crate::bridge;
use crate::canvas::Canvas;
use crate::dock::{self, Dock};
use crate::header::Header;
use crate::icon;
use crate::menu::Menu;
use crate::options::OptionsBar;
use crate::preferences::Preferences;
use crate::stage::{Bars, Covers, Pieces, Stage};
use crate::status::StatusBar;
use crate::style::{self, class};
use crate::toolstrip::ToolStrip;

pub(crate) struct Window {
    shell: adw::ApplicationWindow,
    bars: adw::ToolbarView,
    header: Header,
    stage: Rc<Stage>,
    tab_bar: adw::TabBar,
    center: gtk::Stack,
    strip: Rc<ToolStrip>,
    options: OptionsBar,
    sides: Cell<Option<(Side, Side)>>,
    dock: Dock,
    tabs: adw::TabView,
    empty: adw::StatusPage,
    open: gtk::Button,
    menu: Menu,
    preferences: Preferences,
    status: StatusBar,
    toasts: adw::ToastOverlay,
    notice: Cell<Option<NoticeId>>,
    style: gtk::CssProvider,
    pages: RefCell<Vec<(DocumentId, adw::TabPage)>>,
    documents: RefCell<DocumentsState>,
}

impl Window {
    pub(crate) fn new(app: &adw::Application, board: &Board) -> Rc<Self> {
        let tabs = adw::TabView::new();
        let tab_bar = adw::TabBar::builder()
            .view(&tabs)
            // shown even for one document, as editors do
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
        // Extend stage under the header bar so glass transparency can composite behind it.
        let bars = adw::ToolbarView::builder()
            .top_bar_style(adw::ToolbarStyle::Raised)
            .extend_content_to_top_edge(true)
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
        bars.add_top_bar(header.widget());
        window.maximize();

        // Priority above user CSS so app palette tokens apply while unset roles still follow the system.
        let style = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &style,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
        // Sync contrast preference manually; CssProvider evaluates @media from its own setting.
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
        // Apply any layout changes deferred while a dock drag was active.
        let this = Rc::downgrade(self);
        self.dock.connect_settled(move || {
            if let Some(this) = this.upgrade() {
                bridge::read(|board| this.arrange(&board.layout().state));
            }
        });
        // Defer stage header update until after ToolbarView's layout pass.
        let stage = Rc::downgrade(&self.stage);
        self.bars.connect_top_bar_height_notify(move |bars| {
            let (Some(stage), height) = (stage.upgrade(), bars.top_bar_height()) else {
                return;
            };
            glib::idle_add_local_once(move || stage.set_header(height));
        });
        let this = Rc::downgrade(self);
        self.stage.connect_covers(move |covers| {
            if let Some(this) = this.upgrade() {
                this.cover_canvases(covers);
            }
        });
        // Invoked as `win.preferences` by `menu.rs` and `devtools.rs`.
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
            let Some(this) = this.upgrade() else {
                return;
            };
            let Some(page) = tabs.selected_page() else {
                this.stage.set_canvas(None);
                return;
            };
            let active = this.documents.borrow().active;
            if let Some(document) = this.document_of(&page).filter(|id| Some(*id) != active) {
                bridge::send(Command::DocumentActivate { document });
            }
            this.stage
                .set_canvas(Canvas::inside(&page.child()).as_ref());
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
                // Reject GTK's immediate close; the tab is removed once core closes the document.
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

    fn page_of(&self, document: DocumentId) -> Option<adw::TabPage> {
        self.pages
            .borrow()
            .iter()
            .find(|(id, _)| *id == document)
            .map(|(_, page)| page.clone())
    }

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
        if touched(Topic::Preferences) {
            self.preferences.show(&board.preferences().state);
        }
        if touched(Topic::View) || touched(Topic::Documents) {
            self.show_views(&board.view().state);
        }
        if touched(Topic::Tools) {
            let tools = board.tools().state;
            self.strip.show(&tools);
            self.options.show_tool(&tools);
        }
        if touched(Topic::Notices) {
            self.show_notices(&board.notices().state);
        }
        for change in changes {
            if let Change::Frame(document) = change
                && let Some(page) = self.page_of(*document)
                && let Some(canvas) = Canvas::inside(&page.child())
            {
                canvas.queue_draw();
            }
        }
        if touched(Topic::Appearance) {
            let appearance = board.appearance().state;
            style::apply(&self.style, &appearance);
            self.stage.set_glass(style::glass(&appearance.tokens));
        }
        if touched(Topic::Layout) {
            self.arrange(&board.layout().state);
        }
    }

    fn show_documents(&self, state: &DocumentsState) {
        self.documents.replace(state.clone());
        // Window title carries document name for the compositor; header bar shows app name.
        self.shell.set_title(Some(state.title.as_str()));
        self.header.set_title(state.app.as_str());
        self.empty
            .set_icon_name(Some(&icon::named(&state.empty.icon)));
        self.empty.set_title(state.empty.title.as_str());
        self.empty.set_description(Some(state.empty.hint.as_str()));

        for entry in &state.documents {
            let page = self.page_of(entry.id).unwrap_or_else(|| {
                let canvas = Canvas::new(entry.id);
                let page = self.tabs.append(&canvas.scrolled());
                self.pages.borrow_mut().push((entry.id, page.clone()));
                cover(&page, self.stage.covers());
                page
            });
            page.set_title(&entry.name);
            // Label the ScrolledWindow too because it takes keyboard focus instead of Canvas.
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
        if let Some(page) = state.active.and_then(|id| self.page_of(id)) {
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

    fn show_views(&self, state: &ViewState) {
        for (document, page) in self.pages.borrow().iter() {
            let entry = state.views.iter().find(|view| view.document == *document);
            if let (Some(entry), Some(canvas)) = (entry, Canvas::inside(&page.child())) {
                canvas.show_spans(entry.across, entry.down);
            }
        }
    }

    fn show_notices(&self, state: &NoticesState) {
        for notice in &state.notices {
            if Some(notice.id) <= self.notice.get() {
                continue;
            }
            self.notice.set(Some(notice.id));
            let toast = adw::Toast::builder()
                .title(notice.text.as_str())
                // Filenames can contain Pango markup characters.
                .use_markup(false)
                // Persist notices until explicitly dismissed.
                .timeout(0)
                .build();
            self.toasts.add_toast(toast);
        }
    }

    fn cover_canvases(&self, covers: Covers) {
        // Margins keep the empty status page centered in the uncovered stage area.
        self.empty.set_margin_top(covers.top);
        self.empty.set_margin_bottom(covers.bottom);
        self.empty.set_margin_start(covers.left);
        self.empty.set_margin_end(covers.right);
        for (_, page) in self.pages.borrow().iter() {
            cover(page, covers);
        }
    }

    fn arrange(&self, layout: &Arc<LayoutState>) {
        self.dock.show(layout);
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

    fn place_bars(&self, options: Side, status: Side) {
        if self.sides.replace(Some((options, status))) == Some((options, status)) {
            return;
        }
        let mut bars = Bars::default();
        let placed: [(gtk::Widget, Side); 2] = [
            (self.options.widget().clone().upcast(), options),
            (self.status.widget().clone().upcast(), status),
        ];
        for (bar, side) in placed {
            match side {
                Side::Top => bars.top.push(bar),
                Side::Bottom => bars.bottom.push(bar),
            }
        }
        self.stage.set_bars(bars);
    }
}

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

/// US QWERTY letter rows: first XKB keycode (Linux `input-event-codes.h` + 8) and letters.
const LETTER_KEYS: [(u32, &str); 3] = [(24, "QWERTYUIOP"), (38, "ASDFGHJKL"), (52, "ZXCVBNM")];

fn place(code: u32) -> Option<String> {
    LETTER_KEYS.iter().find_map(|(first, letters)| {
        let index = usize::try_from(code.checked_sub(*first)?).ok()?;
        let letter = letters.chars().nth(index)?;
        Some(format!("Key{letter}"))
    })
}

/// Classifies the active XKB group by whether it maps `a` (Latin) or falls back to a Latin sibling.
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

/// Forwards unhandled key presses to the core unless focus is in an editable, popover, or dialog.
fn keys(window: &adw::ApplicationWindow) -> gtk::EventControllerKey {
    let keys = gtk::EventControllerKey::new();
    // GTK does not expose key-repeat directly; track currently held keycodes.
    let down: Rc<RefCell<HashSet<u32>>> = Rc::default();
    let released = Rc::clone(&down);
    keys.connect_key_released(move |_, _, code, _| {
        released.borrow_mut().remove(&code);
    });
    // Clear on focus loss because releases over other windows are not delivered here.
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
        let system = gdk::ModifierType::SUPER_MASK
            | gdk::ModifierType::HYPER_MASK
            | gdk::ModifierType::META_MASK;
        if !taken && !held.intersects(system) {
            let (typed, place) = (key.to_unicode(), place(code));
            let repeated = !down.borrow_mut().insert(code);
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
        for code in [0, 23, 34, 37, 47, 51, 59, u32::MAX] {
            assert_eq!(place(code), None, "{code}");
        }
    }
}
