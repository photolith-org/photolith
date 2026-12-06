// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The status bar across the window's foot, a toolbar: at its start the
//! zoom of the document shown, a field a percentage can be typed into
//! joined with its menu, and the document's size; at its end a row per job
//! in progress with its stage, how far it is and a cancel button. Always a
//! control high, empty or not, so nothing above it moves as these come and
//! go.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use photolith::{Command, DocumentId, JobId, StatusState, WorkEntry, ZoomChange, ZoomEntry};

use crate::bridge;
use crate::metrics::GAP;
use crate::style::class;

pub(crate) struct StatusBar {
    bar: gtk::Box,
    /// The zoom's field and menu, joined.
    zoom_control: gtk::Box,
    /// Says the zoom; a percentage typed there sets it.
    field: gtk::Entry,
    /// Offers the zoom items through the app's actions, which the main
    /// menu made.
    menu: gtk::MenuButton,
    zoom_model: gio::Menu,
    /// The ids and names the zoom menu was built from.
    zoom_items: RefCell<Vec<(String, String)>>,
    /// The zoom as last published, with the document it is of.
    zoom: Rc<RefCell<Option<(DocumentId, String)>>>,
    /// Set while the field is typed in, so a newer zoom waits.
    typing: Rc<Cell<bool>>,
    size: gtk::Label,
    work: gtk::Box,
    rows: RefCell<Vec<WorkRow>>,
}

/// One job's widgets, kept while the job runs so that focus stays put as
/// its progress changes.
struct WorkRow {
    job: JobId,
    label: gtk::Label,
    stage: gtk::Label,
    /// Shown while the job can say how far it is.
    bar: gtk::ProgressBar,
    /// Shown while it cannot.
    spinner: adw::Spinner,
    cancel: gtk::Button,
}

impl StatusBar {
    pub(crate) fn new() -> Self {
        let field = gtk::Entry::builder()
            .css_classes(["numeric"])
            .width_chars(5)
            .max_width_chars(5)
            .input_purpose(gtk::InputPurpose::Number)
            .build();
        let zoom_model = gio::Menu::new();
        let menu = gtk::MenuButton::builder()
            .menu_model(&zoom_model)
            .direction(gtk::ArrowType::Up)
            .build();
        // one control, as libadwaita joins a field and its button
        let zoom_control = gtk::Box::builder().css_classes(["linked"]).build();
        zoom_control.append(&field);
        zoom_control.append(&menu);
        let size = gtk::Label::builder()
            .css_classes(["numeric", "dimmed"])
            .build();
        // a job's parts as far apart as the bar's own
        let work = gtk::Box::builder()
            .spacing(GAP)
            .halign(gtk::Align::End)
            .hexpand(true)
            .build();
        let bar = gtk::Box::builder()
            .css_classes(["toolbar", class::STATUS])
            .build();
        bar.append(&zoom_control);
        bar.append(&size);
        bar.append(&work);
        let this = Self {
            bar,
            zoom_control,
            field,
            menu,
            zoom_model,
            zoom_items: RefCell::default(),
            zoom: Rc::default(),
            typing: Rc::default(),
            size,
            work,
            rows: RefCell::default(),
        };
        this.listen();
        this
    }

    /// Sends a percentage typed into the field; shows the zoom again when
    /// the field is left.
    fn listen(&self) {
        let (zoom, typing) = (Rc::clone(&self.zoom), Rc::clone(&self.typing));
        self.field.connect_activate(move |field| {
            let Some((document, shown)) = zoom.borrow().clone() else {
                return;
            };
            if let Some(change) = ZoomChange::typed(&field.text()) {
                // the core's answer replaces what was typed
                typing.set(false);
                bridge::send(Command::ViewZoom {
                    document,
                    change,
                    anchor: None,
                });
            } else {
                field.error_bell();
                field.set_text(&shown);
                field.select_region(0, -1);
            }
        });
        // the field weakly, as these are its handlers
        let focus = gtk::EventControllerFocus::new();
        let (field, typing) = (self.field.downgrade(), Rc::clone(&self.typing));
        focus.connect_enter(move |_| {
            typing.set(true);
            if let Some(field) = field.upgrade() {
                field.select_region(0, -1);
            }
        });
        let (field, zoom, typing) = (
            self.field.downgrade(),
            Rc::clone(&self.zoom),
            Rc::clone(&self.typing),
        );
        focus.connect_leave(move |_| {
            typing.set(false);
            if let (Some(field), Some((_, shown))) = (field.upgrade(), zoom.borrow().as_ref()) {
                field.set_text(shown);
            }
        });
        self.field.add_controller(focus);
    }

    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.bar
    }

    pub(crate) fn show(&self, state: &StatusState) {
        self.zoom_control.set_visible(state.zoom.is_some());
        if let Some(zoom) = &state.zoom {
            self.show_zoom(zoom);
        }
        self.size
            .set_label(state.size.as_ref().map_or("", |size| size.as_str()));
        self.size.set_visible(state.size.is_some());
        let mut rows = self.rows.borrow_mut();
        rows.retain(|row| {
            let running = state.work.iter().any(|entry| entry.job == row.job);
            if !running {
                row.remove_from(&self.work);
            }
            running
        });
        for entry in &state.work {
            if let Some(row) = rows.iter().find(|row| row.job == entry.job) {
                row.show(entry);
            } else {
                let row = WorkRow::new(entry.job, &self.work);
                row.show(entry);
                rows.push(row);
            }
        }
    }

    fn show_zoom(&self, zoom: &ZoomEntry) {
        let percent = zoom.percent.as_str();
        self.zoom.replace(Some((zoom.document, percent.to_owned())));
        if !self.typing.get() {
            self.field.set_text(percent);
        }
        let name = zoom.name.as_str();
        for control in [
            self.field.upcast_ref::<gtk::Widget>(),
            self.menu.upcast_ref(),
        ] {
            control.set_tooltip_text(Some(name));
            control.update_property(&[gtk::accessible::Property::Label(name)]);
        }
        let items: Vec<(String, String)> = zoom
            .items
            .iter()
            .map(|item| (item.id.clone(), item.name.as_str().to_owned()))
            .collect();
        // rebuilt only when it changed, so an open menu stays open
        if *self.zoom_items.borrow() == items {
            return;
        }
        self.zoom_model.remove_all();
        for (id, name) in &items {
            self.zoom_model
                .append(Some(name.as_str()), Some(&format!("app.{id}")));
        }
        self.zoom_items.replace(items);
    }
}

impl WorkRow {
    fn new(job: JobId, work: &gtk::Box) -> Self {
        let row = Self {
            job,
            label: gtk::Label::new(None),
            stage: gtk::Label::builder().css_classes(["dim-label"]).build(),
            bar: gtk::ProgressBar::builder()
                .valign(gtk::Align::Center)
                .build(),
            spinner: adw::Spinner::new(),
            cancel: gtk::Button::builder()
                .css_classes(["flat"])
                .valign(gtk::Align::Center)
                .build(),
        };
        row.cancel
            .connect_clicked(move |_| bridge::send(Command::JobCancel { job }));
        for widget in row.widgets() {
            work.append(widget);
        }
        row
    }

    fn widgets(&self) -> [&gtk::Widget; 5] {
        [
            self.label.upcast_ref(),
            self.stage.upcast_ref(),
            self.spinner.upcast_ref(),
            self.bar.upcast_ref(),
            self.cancel.upcast_ref(),
        ]
    }

    fn show(&self, entry: &WorkEntry) {
        let label = entry.label.as_str();
        self.label.set_label(label);
        self.stage.set_label(entry.stage.as_str());
        self.bar.set_visible(entry.progress.is_some());
        self.bar.set_fraction(entry.progress.unwrap_or(0.0));
        self.spinner.set_visible(entry.progress.is_none());
        for widget in [
            self.bar.upcast_ref::<gtk::Widget>(),
            self.spinner.upcast_ref(),
        ] {
            widget.update_property(&[gtk::accessible::Property::Label(label)]);
        }
        self.cancel.set_visible(entry.cancel.is_some());
        if let Some(cancel) = &entry.cancel {
            self.cancel.set_label(cancel.as_str());
            // several jobs may each have a cancel button
            self.cancel
                .update_property(&[gtk::accessible::Property::Description(label)]);
        }
    }

    fn remove_from(&self, work: &gtk::Box) {
        for widget in self.widgets() {
            work.remove(widget);
        }
    }
}
