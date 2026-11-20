// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The main window: header bar with document tabs, the regions the core's
//! layout names, and either the documents or the empty state.

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::gio;
use photolith::{
    AppearanceState, Board, Change, Command, DocumentId, DocumentsState, FileToken, LayoutState,
    Mode, NoticeId, NoticesState, RegionEntry, Side, TokenEntry, TokenValue, Topic,
};

use crate::bridge;
use crate::canvas::Canvas;
use crate::menu::Menu;
use crate::status::StatusBar;

/// Which libadwaita variables each surface role sets.
const SURFACES: [(&str, &[&str]); 10] = [
    (
        "window",
        &["--window-bg-color", "--headerbar-backdrop-color"],
    ),
    ("view", &["--view-bg-color"]),
    ("header", &["--headerbar-bg-color"]),
    (
        "sidebar",
        &[
            "--sidebar-bg-color",
            "--sidebar-backdrop-color",
            "--secondary-sidebar-bg-color",
            "--secondary-sidebar-backdrop-color",
            "--overview-bg-color",
        ],
    ),
    ("card", &["--card-bg-color"]),
    ("dialog", &["--dialog-bg-color"]),
    ("popover", &["--popover-bg-color", "--thumbnail-bg-color"]),
    (
        "text",
        &[
            "--window-fg-color",
            "--view-fg-color",
            "--headerbar-fg-color",
            "--headerbar-border-color",
            "--sidebar-fg-color",
            "--secondary-sidebar-fg-color",
            "--card-fg-color",
            "--overview-fg-color",
            "--thumbnail-fg-color",
            "--active-toggle-fg-color",
            "--dialog-fg-color",
            "--popover-fg-color",
        ],
    ),
    (
        "border",
        &[
            "--sidebar-border-color",
            "--secondary-sidebar-border-color",
            "--scrollbar-outline-color",
        ],
    ),
    (
        "shade",
        &[
            "--shade-color",
            "--headerbar-shade-color",
            "--headerbar-darker-shade-color",
            "--sidebar-shade-color",
            "--secondary-sidebar-shade-color",
            "--card-shade-color",
            "--popover-shade-color",
        ],
    ),
];

/// Which libadwaita variables each accent role sets.
const ACCENT: [(&str, &str); 3] = [
    ("background", "--accent-bg-color"),
    ("foreground", "--accent-fg-color"),
    ("text", "--accent-color"),
];

pub(crate) struct Window {
    shell: adw::ApplicationWindow,
    title: adw::WindowTitle,
    tab_bar: adw::TabBar,
    frame: adw::Bin,
    center: gtk::Stack,
    tabs: adw::TabView,
    empty: adw::StatusPage,
    open: gtk::Button,
    header_open: gtk::Button,
    menu: Menu,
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
        let title = adw::WindowTitle::new("", "");
        let header = adw::HeaderBar::builder().title_widget(&title).build();

        let open = gtk::Button::builder()
            .css_classes(["pill", "suggested-action"])
            .halign(gtk::Align::Center)
            .action_name("app.open")
            .build();
        let header_open = gtk::Button::builder().action_name("app.open").build();
        header.pack_start(&header_open);
        let empty = adw::StatusPage::builder()
            .child(&open)
            .vexpand(true)
            .build();
        let center = gtk::Stack::builder().hexpand(true).vexpand(true).build();
        center.add_named(&empty, Some("empty"));
        center.add_named(&tabs, Some("documents"));

        let frame = adw::Bin::new();
        let status = StatusBar::new();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&frame));
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.add_top_bar(&tab_bar);
        view.add_bottom_bar(status.widget());
        view.set_content(Some(&toasts));

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .content(&view)
            .build();
        let menu = Menu::new(app, &window);
        header.pack_end(menu.button());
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
            title,
            tab_bar,
            frame,
            center,
            tabs,
            empty,
            open,
            header_open,
            menu,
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
        let this = Rc::downgrade(self);
        self.tabs.connect_selected_page_notify(move |tabs| {
            let (Some(this), Some(page)) = (this.upgrade(), tabs.selected_page()) else {
                return;
            };
            let document = this.document_of(&page);
            if document.is_some() && document != this.documents.borrow().active {
                bridge::send(Command::DocumentActivate {
                    document: document.unwrap_or(DocumentId(0)),
                });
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
            if let Some(open) = menu
                .sections
                .iter()
                .flatten()
                .find(|item| item.id == "open")
            {
                self.open.set_label(open.name.as_str());
                self.header_open.set_label(open.name.as_str());
            }
        }
        if touched(Topic::Status) {
            self.status.show(&board.status().state);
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
                page.child().queue_draw();
            }
        }
        if touched(Topic::Appearance) {
            apply_appearance(&self.style, &board.appearance().state);
        }
        if touched(Topic::Layout) || touched(Topic::Appearance) {
            self.arrange(&board.layout().state, &board.appearance().state.tokens);
        }
    }

    fn show_documents(&self, state: &DocumentsState) {
        self.documents.replace(state.clone());
        self.title.set_title(state.title.as_str());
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
                let page = self.tabs.append(&canvas);
                self.pages.borrow_mut().push((entry.id, page.clone()));
                page
            });
            page.set_title(&entry.name);
            page.child()
                .update_property(&[gtk::accessible::Property::Label(&entry.name)]);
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

    /// Wraps the center in the side regions, outermost first, each in
    /// libadwaita's own sidebar container; only the widths are ours.
    fn arrange(&self, layout: &LayoutState, tokens: &[TokenEntry]) {
        if let Some(spacing) = length(tokens, "layout.spacing") {
            self.status.set_spacing(spacing);
        }
        // free the center from the previous arrangement; a split view keeps
        // its content inside a widget of its own
        let holder = self.center.ancestor(adw::OverlaySplitView::static_type());
        if let Some(split) = holder.and_downcast::<adw::OverlaySplitView>() {
            split.set_content(gtk::Widget::NONE);
        } else if self.frame.child().as_ref() == Some(self.center.upcast_ref()) {
            self.frame.set_child(gtk::Widget::NONE);
        }
        let mut inner: gtk::Widget = self.center.clone().upcast();
        for entry in layout.regions.iter().rev() {
            let position = match entry.side {
                Side::Left => gtk::PackType::Start,
                Side::Right => gtk::PackType::End,
                // the options and status bars become toolbar-view bars once
                // they have content
                Side::Top | Side::Bottom => continue,
            };
            let Some((sidebar, width)) = column(entry, tokens) else {
                continue;
            };
            let split = adw::OverlaySplitView::builder()
                .sidebar(&sidebar)
                .content(&inner)
                .sidebar_position(position)
                .min_sidebar_width(width)
                .max_sidebar_width(width)
                .build();
            // the core already mirrored the sides for right-to-left text
            split.set_direction(gtk::TextDirection::Ltr);
            inner = split.upcast();
        }
        self.frame.set_child(Some(&inner));
    }
}

/// The content of one side column and its width, or `None` without the
/// tokens for it.
fn column(entry: &RegionEntry, tokens: &[TokenEntry]) -> Option<(gtk::Widget, f64)> {
    let width_key = match entry.region {
        photolith::Region::Tools => "layout.tools-width",
        photolith::Region::Panels => "layout.panels-width",
        photolith::Region::Options | photolith::Region::Status => return None,
    };
    let width = length(tokens, width_key)?;
    let spacing = length(tokens, "layout.spacing")?;
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .accessible_role(gtk::AccessibleRole::Group)
        .build();
    column.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
    for panel in &entry.panels {
        let group = adw::PreferencesGroup::builder()
            .title(panel.name.as_str())
            .margin_start(spacing)
            .margin_end(spacing)
            .margin_top(spacing)
            .build();
        column.append(&group);
    }
    Some((column.upcast(), f64::from(width)))
}

/// A length token in pixels, if published and in range.
fn length(tokens: &[TokenEntry], key: &str) -> Option<i32> {
    tokens
        .iter()
        .find(|token| token.key == key)
        .and_then(|token| match token.value {
            TokenValue::Length(length) => i32::try_from(length).ok(),
            TokenValue::Color(_) => None,
        })
}

/// Sets the toolkit's mode and the stylesheet the published tokens ask for.
fn apply_appearance(style: &gtk::CssProvider, state: &AppearanceState) {
    let scheme = match state.mode {
        Some(Mode::Dark) => adw::ColorScheme::ForceDark,
        Some(Mode::Light) => adw::ColorScheme::ForceLight,
        // the system theme follows the desktop
        None => adw::ColorScheme::PreferLight,
    };
    adw::StyleManager::default().set_color_scheme(scheme);
    style.load_from_string(&stylesheet(&state.tokens));
}

/// libadwaita's color variables, set from the surface and accent tokens.
fn stylesheet(tokens: &[TokenEntry]) -> String {
    let mut css = String::from(":root {\n");
    let mut set = |variable: &str, value: TokenValue| {
        if let TokenValue::Color([red, green, blue, alpha]) = value {
            let alpha = f64::from(alpha) / 255.0;
            // writing to a String cannot fail
            let _ = writeln!(
                css,
                "  {variable}: rgba({red}, {green}, {blue}, {alpha:.3});"
            );
        }
    };
    for token in tokens {
        if let Some(role) = token.key.strip_prefix("surface.") {
            let variables = SURFACES
                .iter()
                .find(|(known, _)| *known == role)
                .map_or(&[][..], |(_, variables)| variables);
            for variable in variables {
                set(variable, token.value);
            }
        } else if let Some(role) = token.key.strip_prefix("accent.")
            && let Some((_, variable)) = ACCENT.iter().find(|(known, _)| *known == role)
        {
            set(variable, token.value);
        }
    }
    css.push('}');
    css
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

#[cfg(test)]
mod tests {
    use photolith::{TokenEntry, TokenValue};

    use super::stylesheet;

    fn token(key: &str, value: [u8; 4]) -> TokenEntry {
        TokenEntry {
            key: key.to_owned(),
            value: TokenValue::Color(value),
        }
    }

    #[test]
    fn surface_and_accent_tokens_become_libadwaita_variables() {
        let css = stylesheet(&[
            token("surface.view", [29, 29, 29, 255]),
            token("accent.background", [0, 0, 0, 255]),
            token("canvas.surround", [128, 128, 128, 255]),
        ]);
        assert!(
            css.contains("--view-bg-color: rgba(29, 29, 29, 1.000);"),
            "{css}"
        );
        assert!(
            css.contains("--accent-bg-color: rgba(0, 0, 0, 1.000);"),
            "{css}"
        );
        assert!(!css.contains("128"), "{css}");
    }

    #[test]
    fn no_tokens_leave_the_platform_colors_alone() {
        assert_eq!(stylesheet(&[]), ":root {\n}");
    }
}
