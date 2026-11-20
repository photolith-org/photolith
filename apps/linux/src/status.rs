// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The status bar: the zoom and size of the document shown, and a row per
//! job in progress with its stage, how far it is and a cancel button.

use std::cell::RefCell;

use adw::prelude::*;
use photolith::{Command, JobId, StatusState, WorkEntry};

use crate::bridge;

pub(crate) struct StatusBar {
    bar: gtk::Box,
    zoom: gtk::Label,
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
        let zoom = gtk::Label::new(None);
        let size = gtk::Label::new(None);
        let work = gtk::Box::builder()
            .hexpand(true)
            .halign(gtk::Align::End)
            .build();
        let bar = gtk::Box::builder().visible(false).build();
        bar.append(&zoom);
        bar.append(&size);
        bar.append(&work);
        Self {
            bar,
            zoom,
            size,
            work,
            rows: RefCell::default(),
        }
    }

    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.bar
    }

    pub(crate) fn set_spacing(&self, spacing: i32) {
        self.bar.set_spacing(spacing);
        self.bar.set_margin_start(spacing);
        self.bar.set_margin_end(spacing);
        self.work.set_spacing(spacing);
    }

    pub(crate) fn show(&self, state: &StatusState) {
        for (label, text) in [(&self.zoom, &state.zoom), (&self.size, &state.size)] {
            label.set_label(text.as_ref().map_or("", |text| text.as_str()));
            label.set_visible(text.is_some());
        }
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
        self.bar.set_visible(!state.is_empty());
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
