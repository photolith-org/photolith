// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The documents: a canvas for each, or a page when there are none, what lies over them, and their
//! tabs in one of the window's bars.

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use photolith::{Command, DocumentId, DocumentsState, MenuItem, Text, ViewState};

use crate::application::{read, send};
use crate::canvas::Canvas;
use crate::{icon, menu};

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use adw::subclass::prelude::*;
    use gtk::glib;
    use photolith::MenuItem;

    use crate::menu::KeptMenu;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/org/photolith/editor/ui/documents.ui")]
    pub(crate) struct Documents {
        #[template_child]
        pub(super) stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub(super) empty: TemplateChild<adw::StatusPage>,
        #[template_child]
        pub(super) actions: TemplateChild<gtk::Box>,
        /// The window's, once it has it.
        pub(super) bar: OnceCell<adw::TabBar>,
        #[template_child]
        pub(super) view: TemplateChild<adw::TabView>,
        /// Over the documents while files are held over the window.
        #[template_child]
        pub(super) dropping: TemplateChild<gtk::Revealer>,
        #[template_child]
        pub(super) drop: TemplateChild<adw::StatusPage>,
        /// While the tabs follow the core, what they do is no wish of the user's.
        pub(super) following: Cell<bool>,
        /// What the empty page's buttons were made from.
        pub(super) offered: RefCell<Vec<MenuItem>>,
        /// The tabs' menu, which is about the tab it was last opened on.
        pub(super) tab_menu: KeptMenu,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Documents {
        const NAME: &'static str = "PhotolithDocuments";
        type Type = super::Documents;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("documents");
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for Documents {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().connect();
        }

        fn dispose(&self) {
            self.dispose_template();
        }
    }

    impl WidgetImpl for Documents {}
    impl BinImpl for Documents {}
}

glib::wrapper! {
    pub(crate) struct Documents(ObjectSubclass<imp::Documents>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Documents {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Documents {
    fn connect(&self) {
        // Where no room is left for it, the border of what is shown stays out of sight.
        self.set_overflow(gtk::Overflow::Hidden);
        let view = &self.imp().view;
        let menu = &self.imp().tab_menu;
        view.set_menu_model(Some(menu.model()));
        // They scroll the document sideways; Ctrl+Tab still switches tabs.
        view.remove_shortcuts(
            adw::TabViewShortcuts::CONTROL_PAGE_UP
                | adw::TabViewShortcuts::CONTROL_PAGE_DOWN
                | adw::TabViewShortcuts::CONTROL_SHIFT_PAGE_UP
                | adw::TabViewShortcuts::CONTROL_SHIFT_PAGE_DOWN,
        );
        view.connect_selected_page_notify(glib::clone!(
            #[weak(rename_to = documents)]
            self,
            move |view| {
                // Another comes to the front while one is dragged, until that is back.
                if view.is_transferring_page() {
                    return;
                }
                let shown = view.selected_page().and_then(|page| shown_in(&page));
                if let Some(document) = shown.filter(|_| !documents.imp().following.get()) {
                    send(Command::DocumentActivate { document });
                }
                // The tab bar keeps the keyboard while its arrow keys move through the tabs.
                let used = gtk::StateFlags::FOCUS_WITHIN | gtk::StateFlags::FOCUS_VISIBLE;
                let bar = documents.imp().bar.get();
                if !bar.is_some_and(|bar| bar.state_flags().contains(used)) {
                    documents.take_keyboard();
                }
            }
        ));
        self.connect_dragged_tabs();
        // A tab whose menu opens comes to the front, as in GNOME's text editor.
        view.connect_setup_menu(glib::clone!(
            #[weak(rename_to = documents)]
            self,
            move |view, page| {
                if let Some(page) = page {
                    documents.set_tab_menu(page);
                    view.set_selected_page(page);
                }
            }
        ));
        // The core closes documents: a tab goes once its document has.
        view.connect_close_page(glib::clone!(
            #[weak(rename_to = documents)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |view, page| {
                let gone = documents.imp().following.get();
                view.close_page_finish(page, gone);
                if let Some(document) = shown_in(page).filter(|_| !gone) {
                    send(Command::DocumentClose { document });
                }
                glib::Propagation::Stop
            }
        ));
    }

    /// Shows the documents' tabs in `bar`, one of the `window`'s.
    pub(crate) fn have_tabs(&self, window: &impl IsA<gtk::Window>, bar: &adw::TabBar) {
        bar.set_view(Some(&*self.imp().view));
        // Not on the bar, whose tabs look for actions past it.
        self.imp().tab_menu.serve(window);
        // A tab that is clicked gives the keyboard on to its document, one reached by keys keeps it.
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = documents)]
            self,
            move |_, _, _, _| {
                glib::idle_add_local_once(glib::clone!(
                    #[weak]
                    documents,
                    move || documents.take_keyboard()
                ));
            }
        ));
        bar.add_controller(click);
        self.imp().bar.get_or_init(|| bar.clone());
    }

    /// Tells the core where the user puts a tab, and catches up with it afterwards.
    fn connect_dragged_tabs(&self) {
        let view = &self.imp().view;
        let moved = |documents: &Self| {
            let documents = documents.downgrade();
            move |_: &adw::TabView, page: &adw::TabPage, place| {
                let following = documents
                    .upgrade()
                    .is_none_or(|documents| documents.imp().following.get());
                if let (Some(document), Ok(index)) = (shown_in(page), usize::try_from(place))
                    && !following
                {
                    send(Command::DocumentMove { document, index });
                }
            }
        };
        view.connect_page_reordered(moved(self));
        // A tab dragged out of the bar leaves the view until it is dropped.
        view.connect_page_attached(moved(self));
        view.connect_is_transferring_page_notify(glib::clone!(
            #[weak(rename_to = documents)]
            self,
            move |view| {
                if !view.is_transferring_page() {
                    documents.imp().following.set(false);
                    // What changed meanwhile, once libadwaita is done with the tab.
                    glib::idle_add_local_once(glib::clone!(
                        #[weak]
                        documents,
                        move || {
                            read(|board| {
                                documents.show(&board.documents().state);
                                documents.show_views(&board.view().state);
                            });
                        }
                    ));
                }
            }
        ));
        // Dropped outside the tab bar it goes back to its place, which `show` gives it: there is
        // one window.
        view.connect_create_window(glib::clone!(
            #[weak(rename_to = documents)]
            self,
            #[upgrade_or]
            None,
            move |view| {
                documents.imp().following.set(true);
                Some(view.clone())
            }
        ));
    }

    fn pages(&self) -> Vec<adw::TabPage> {
        let view = &self.imp().view;
        (0..view.n_pages())
            .map(|index| view.nth_page(index))
            .collect()
    }

    fn page(&self, document: DocumentId) -> Option<adw::TabPage> {
        self.pages()
            .into_iter()
            .find(|page| shown_in(page) == Some(document))
    }

    /// The canvas shown, if a document is open.
    pub(crate) fn canvas(&self) -> Option<Canvas> {
        canvas(&self.imp().view.selected_page()?)
    }

    /// Gives the keyboard to the document shown, or to nothing when none is open, so Space and the
    /// tools' keys press no button.
    pub(crate) fn take_keyboard(&self) {
        if let Some(canvas) = self.canvas() {
            canvas.grab_focus();
            // libadwaita gives a new page the focus as Tab would.
            canvas.hide_focus();
        } else if let Some(window) = self.root().and_downcast::<gtk::Window>() {
            GtkWindowExt::set_focus(&window, None::<&gtk::Widget>);
        }
    }

    pub(crate) fn show(&self, state: &DocumentsState) {
        let imp = self.imp();
        // A document whose tab is dragged seems to have none.
        if imp.view.is_transferring_page() {
            return;
        }
        imp.following.set(true);
        let empty = &state.empty;
        imp.empty.set_icon_name(Some(&icon::named(&empty.icon)));
        imp.drop.set_icon_name(Some(&icon::named(&empty.icon)));
        imp.empty.set_title(empty.title.as_str());
        imp.empty.set_description(Some(empty.hint.as_str()));
        self.show_actions(&empty.actions);

        let mut opened = false;
        for entry in &state.documents {
            let page = self.page(entry.id).unwrap_or_else(|| {
                opened = true;
                imp.view.append(&Canvas::new(entry.id).scrolled())
            });
            page.set_title(&entry.name);
            page.set_loading(entry.work.is_some());
            let said = entry.work.as_ref().map(|work| work.stage.as_str());
            page.set_tooltip(&glib::markup_escape_text(said.unwrap_or_default()));
            if let Some(canvas) = canvas(&page) {
                canvas.update_property(&[gtk::accessible::Property::Label(&entry.name)]);
                // There is no view to move yet.
                canvas.set_can_target(entry.size.is_some());
            }
        }
        for (entry, place) in state.documents.iter().zip(0..) {
            if let Some(page) = self.page(entry.id) {
                imp.view.reorder_page(&page, place);
            }
        }
        // Before any page goes, or the view would select one of its own choosing.
        if let Some(page) = state.active.and_then(|document| self.page(document)) {
            imp.view.set_selected_page(&page);
        }
        for page in self.pages() {
            let document = shown_in(&page);
            let mut open = state.documents.iter();
            if !open.any(|entry| Some(entry.id) == document) {
                imp.view.close_page(&page);
            }
        }
        let none = state.documents.is_empty();
        imp.stack
            .set_visible_child_name(if none { "empty" } else { "documents" });
        imp.following.set(false);
        // The tab bar goes with the last but one.
        let bar = imp.bar.get().filter(|_| state.documents.len() == 1);
        let within = |bar: &adw::TabBar| bar.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN);
        // A new document takes the keyboard, from the tab bar too.
        if opened || none || bar.is_some_and(within) {
            self.take_keyboard();
        }
    }

    /// Says `what` files held over the window will do, as GNOME's image viewer does, or goes away.
    pub(crate) fn show_drop(&self, what: Option<&Text>) {
        let imp = self.imp();
        if let Some(what) = what {
            imp.drop.set_title(what.as_str());
        }
        imp.dropping.set_reveal_child(what.is_some());
    }

    /// Close stands last, as GNOME's guidelines ask.
    fn set_tab_menu(&self, page: &adw::TabPage) {
        let items = read(|board| {
            let state = board.documents().state;
            let mut documents = state.documents.iter();
            let entry = documents.find(|entry| Some(entry.id) == shown_in(page))?;
            Some(entry.menu.iter().rev().cloned().collect())
        });
        if let Some(items) = items.flatten() {
            self.imp().tab_menu.show(items);
        }
    }

    /// The buttons of the empty page, which do what the menu bar's items do.
    fn show_actions(&self, actions: &[MenuItem]) {
        let imp = self.imp();
        if *imp.offered.borrow() == actions {
            return;
        }
        imp.offered.replace(actions.to_vec());
        while let Some(button) = imp.actions.first_child() {
            imp.actions.remove(&button);
        }
        for (index, action) in actions.iter().enumerate() {
            let button = gtk::Button::builder()
                .label(menu::with_access(&action.name, action.access))
                .use_underline(true)
                .action_name(menu::bar_action(action))
                .build();
            button.add_css_class("pill");
            if index == 0 {
                button.add_css_class("suggested-action");
            }
            imp.actions.append(&button);
        }
    }

    pub(crate) fn show_views(&self, state: &ViewState) {
        for canvas in self.pages().iter().filter_map(canvas) {
            let views = &mut state.views.iter();
            if let Some(entry) = views.find(|view| Some(view.document) == canvas.document()) {
                canvas.show_spans(entry.across, entry.down);
            }
        }
    }

    pub(crate) fn redraw(&self, document: DocumentId) {
        if let Some(canvas) = self.page(document).and_then(|page| canvas(&page)) {
            canvas.queue_draw();
        }
    }
}

fn canvas(page: &adw::TabPage) -> Option<Canvas> {
    let scrolled = page.child().downcast::<gtk::ScrolledWindow>().ok()?;
    scrolled.child().and_downcast()
}

fn shown_in(page: &adw::TabPage) -> Option<DocumentId> {
    canvas(page)?.document()
}
