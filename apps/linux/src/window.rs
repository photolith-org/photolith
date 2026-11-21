// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The main window: the header bar and the options bar as one chrome, a
//! subtle line between them, then the documents under everything else: the
//! dock at both sides, the tabs and the status, each an island floating
//! over the canvas.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::gio;
use photolith::{
    Board, Change, Command, DocumentId, DocumentsState, FileToken, LayoutState, NoticeId,
    NoticesState, Region, Side, TokenEntry, Topic, ViewState,
};

use crate::bridge;
use crate::canvas::Canvas;
use crate::dock::{self, Dock};
use crate::header::Header;
use crate::menu::Menu;
use crate::options::OptionsBar;
use crate::preferences::Preferences;
use crate::stage::{Islands, Stage};
use crate::status::StatusBar;
use crate::style::{self, class, length};
use crate::toolstrip::ToolStrip;

pub(crate) struct Window {
    shell: adw::ApplicationWindow,
    header: Header,
    /// The documents under the window's islands.
    stage: Rc<Stage>,
    /// The tabs' island.
    tab_island: gtk::Box,
    center: gtk::Stack,
    strip: Rc<ToolStrip>,
    options: OptionsBar,
    /// The window's bars around the documents.
    view: adw::ToolbarView,
    /// The line between the header and the options bar.
    line: gtk::Separator,
    /// Where the options bar was put.
    options_side: Cell<Option<Side>>,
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
        // tabs show even for one document, as editors usually do
        let tab_bar = adw::TabBar::builder().view(&tabs).autohide(false).build();

        let open = gtk::Button::builder()
            .css_classes(["pill", "suggested-action"])
            .halign(gtk::Align::Center)
            .action_name("app.open")
            .build();
        let empty = adw::StatusPage::builder()
            .child(&open)
            .vexpand(true)
            .build();
        // the canvas's surface, with or without a document
        let center = gtk::Stack::builder()
            .hexpand(true)
            .vexpand(true)
            .css_classes([class::DOCUMENTS])
            .build();
        center.add_named(&empty, Some("empty"));
        center.add_named(&tabs, Some("documents"));
        // the canvas runs under every bar, each floating over it as an
        // island: the tabs and the status between the dock's columns
        tab_bar.add_css_class("inline");
        let tab_island = gtk::Box::builder()
            .css_classes(["card", class::FLOATING])
            .overflow(gtk::Overflow::Hidden)
            .build();
        tab_island.append(&tab_bar);
        let status = StatusBar::new();
        let options = OptionsBar::new();
        let stage = Rc::new(Stage::new(Islands {
            documents: center.clone().upcast(),
            tabs: tab_island.clone().upcast(),
            status: status.widget().clone().upcast(),
        }));
        let strip = Rc::new(ToolStrip::new());
        let dock = Dock::new(Rc::clone(&stage), Rc::clone(&strip));
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(stage.widget()));
        let window = adw::ApplicationWindow::builder().application(app).build();
        let menu = Menu::new(app, &window);
        let header = Header::new(&menu);
        let view = adw::ToolbarView::new();
        view.add_top_bar(header.widget());
        let line = gtk::Separator::new(gtk::Orientation::Horizontal);
        view.set_content(Some(&toasts));
        window.set_content(Some(&view));
        // window size is machine state, kept from the next task on
        window.maximize();

        // above a user stylesheet: the palette is the app's choice; what we
        // leave unset (a system accent, the System theme) still follows it
        let style = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &style,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );

        let this = Rc::new(Self {
            shell: window,
            header,
            stage,
            tab_island,
            center,
            strip,
            options,
            view,
            line,
            options_side: Cell::new(None),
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
        // the header folds where its text stops fitting, which the system's
        // font and text scale change
        if let Some(settings) = gtk::Settings::default() {
            let this = Rc::downgrade(self);
            settings.connect_gtk_font_name_notify(move |_| {
                if let Some(this) = this.upgrade() {
                    this.header.fit();
                }
            });
            let this = Rc::downgrade(self);
            settings.connect_gtk_xft_dpi_notify(move |_| {
                if let Some(this) = this.upgrade() {
                    this.header.fit();
                }
            });
        }
        // the menus ask for it by this name
        let show = gio::SimpleAction::new("preferences", None);
        let this = Rc::downgrade(self);
        show.connect_activate(move |_, _| {
            if let Some(this) = this.upgrade() {
                this.preferences.present(&this.shell);
            }
        });
        self.shell.add_action(&show);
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
            if self.menu.show(&menu) {
                self.header.fit();
            }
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
        if touched(Topic::Tools) || touched(Topic::Appearance) {
            let gap = length(&board.appearance().state.tokens, "layout.gap").unwrap_or_default();
            self.strip.show(&board.tools().state, gap);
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
        if [
            Topic::Documents,
            Topic::Status,
            Topic::Layout,
            Topic::Appearance,
        ]
        .into_iter()
        .any(touched)
        {
            self.cover_canvases();
        }
    }

    fn show_documents(&self, state: &DocumentsState) {
        self.documents.replace(state.clone());
        // the window's own header names the app; the system's window lists,
        // the document
        self.shell.set_title(Some(state.title.as_str()));
        self.header.set_title(state.app.as_str());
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
                page
            });
            page.set_title(&entry.name);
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
        self.tab_island.set_visible(!state.documents.is_empty());
        self.center
            .set_visible_child_name(if state.documents.is_empty() {
                "empty"
            } else {
                "documents"
            });
    }

    /// Tells each canvas, its scroll bars and the empty page what the
    /// islands cover, with a gap between them and the image.
    fn cover_canvases(&self) {
        let covers = self.stage.covers();
        // the empty page centers in the clear part too
        self.empty.set_margin_top(covers.top);
        self.empty.set_margin_bottom(covers.bottom);
        self.empty.set_margin_start(covers.left);
        self.empty.set_margin_end(covers.right);
        for (_, page) in self.pages.borrow().iter() {
            let scrolled = page.child();
            if let Some(canvas) = Canvas::inside(&scrolled) {
                canvas.set_covered(covers);
            }
            // the scroll bars run along the clear part, never under a dock:
            // the vertical one down its right side, the horizontal one on
            // the status's line right of it, as an editor's document
            // window has them
            if let Some(scrolled) = scrolled.downcast_ref::<gtk::ScrolledWindow>() {
                let vertical = scrolled.vscrollbar();
                vertical.set_margin_top(covers.top);
                vertical.set_margin_end(covers.right);
                vertical.set_margin_bottom(covers.bottom);
                let horizontal = scrolled.hscrollbar();
                horizontal.set_margin_start(covers.status_end);
                horizontal.set_margin_end(covers.right);
                horizontal.set_margin_bottom(covers.status_line);
            }
        }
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

    /// Places the bars and fills the dock as the core's layout has them,
    /// spaced by the tokens.
    fn arrange(&self, layout: &LayoutState, tokens: &[TokenEntry]) {
        let (Some(column), Some(group), Some(gap), Some(zone)) = (
            length(tokens, "layout.panels-width"),
            length(tokens, "layout.group-height"),
            length(tokens, "layout.gap"),
            length(tokens, "layout.drop-zone"),
        ) else {
            return;
        };
        self.stage.set_gap(gap);
        self.status.set_spacing(gap);
        let sizes = dock::Sizes {
            column,
            group,
            gap,
            zone,
        };
        self.dock.show(layout, sizes);
        for entry in &layout.regions {
            let bar = match entry.region {
                Region::Options => {
                    self.place_options(entry.side);
                    self.options.widget().upcast_ref::<gtk::Widget>()
                }
                Region::Status => {
                    self.stage.set_status_side(entry.side);
                    self.status.widget().upcast_ref()
                }
            };
            bar.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
        }
    }

    /// Puts the options bar under the header, a subtle line between them,
    /// or along the window's foot.
    fn place_options(&self, side: Side) {
        if self.options_side.replace(Some(side)) == Some(side) {
            return;
        }
        let options = self.options.widget();
        for bar in [self.line.upcast_ref::<gtk::Widget>(), options.upcast_ref()] {
            if bar.parent().is_some() {
                self.view.remove(bar);
            }
        }
        match side {
            Side::Top => {
                self.view.add_top_bar(&self.line);
                self.view.add_top_bar(options);
            }
            Side::Bottom => self.view.add_bottom_bar(options),
        }
    }
}

/// Asks for a file and opens it.
pub(crate) fn choose_file(window: &adw::ApplicationWindow) {
    let dialog = gtk::FileDialog::new();
    dialog.open(
        Some(window),
        gio::Cancellable::NONE,
        |chosen| match chosen {
            Ok(file) => bridge::send(Command::DocumentOpen {
                file: FileToken(file.uri().to_string()),
            }),
            Err(error) if error.matches(gtk::DialogError::Dismissed) => {}
            Err(error) => log::warn!("the file dialog failed: {error}"),
        },
    );
}
