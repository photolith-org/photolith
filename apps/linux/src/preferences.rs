// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Preferences dialog generated from core `PreferencesState`.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use photolith::{
    ColorEntry, ColorLook, Command, PreferenceEntry, PreferenceRange, PreferenceValue,
    PreferencesState,
};

use crate::bridge;
use crate::colors;
use crate::icon;
use crate::metrics::{PADDING, PREFERENCES};
use crate::style::class;

enum Row {
    Colors(adw::PreferencesRow, Vec<Choice>),
    Number(adw::SpinRow),
    Switch(adw::SwitchRow),
}

struct Choice {
    button: gtk::ToggleButton,
    face: gtk::Overlay,
    look: RefCell<Option<ColorLook>>,
}

struct Shown {
    dialog: adw::Dialog,
    sidebar: adw::NavigationPage,
    pages: adw::ViewStack,
    categories: Vec<adw::PreferencesPage>,
    rows: Vec<Row>,
}

#[derive(Default)]
pub(crate) struct Preferences {
    /// Cached state so widget sync does not echo unchanged values back as commands.
    state: Rc<RefCell<PreferencesState>>,
    shown: Rc<RefCell<Option<Shown>>>,
}

impl Preferences {
    pub(crate) fn present(&self, parent: &impl IsA<gtk::Widget>) {
        if let Some(shown) = self.shown.borrow().as_ref() {
            shown.dialog.present(Some(parent));
            return;
        }
        let mut shown = Shown::new();
        self.fill(&mut shown);
        let closed = Rc::downgrade(&self.shown);
        shown.dialog.connect_closed(move |_| {
            if let Some(closed) = closed.upgrade() {
                closed.replace(None);
            }
        });
        shown.dialog.present(Some(parent));
        self.shown.replace(Some(shown));
    }

    pub(crate) fn show(&self, state: &PreferencesState) {
        let words_changed = words(&self.state.borrow()) != words(state);
        self.state.replace(state.clone());
        let mut shown = self.shown.borrow_mut();
        let Some(shown) = shown.as_mut() else {
            return;
        };
        if words_changed {
            self.fill(shown);
            return;
        }
        for (row, entry) in shown.rows.iter().zip(state.entries()) {
            row.show(entry);
        }
    }

    fn fill(&self, shown: &mut Shown) {
        let state = self.state.borrow();
        shown.dialog.set_title(state.title.as_str());
        shown.sidebar.set_title(state.title.as_str());
        let open = shown.pages.visible_child_name();
        shown.rows.clear();
        for page in shown.categories.drain(..) {
            shown.pages.remove(&page);
        }
        for category in &state.categories {
            let page = adw::PreferencesPage::new();
            for entries in &category.groups {
                let group = adw::PreferencesGroup::new();
                for entry in entries {
                    let row = self.row(entry);
                    group.add(row.widget());
                    shown.rows.push(row);
                }
                page.add(&group);
            }
            shown.pages.add_titled_with_icon(
                &page,
                Some(&category.id),
                category.name.as_str(),
                &icon::named(&category.icon),
            );
            shown.categories.push(page);
        }
        if let Some(open) = open {
            shown.pages.set_visible_child_name(&open);
        }
    }

    fn row(&self, entry: &PreferenceEntry) -> Row {
        let (key, published) = (entry.key.clone(), Rc::clone(&self.state));
        let row = match &entry.range {
            PreferenceRange::Color { colors } => self.color_row(entry, colors),
            PreferenceRange::Number { min, max } => {
                let spin = adw::SpinRow::with_range(real(*min), real(*max), 1.0);
                name(spin.upcast_ref(), entry);
                spin.connect_value_notify(move |spin| {
                    let number = PreferenceValue::Number(whole(spin.value()));
                    set(&published, &key, number);
                });
                Row::Number(spin)
            }
            PreferenceRange::Switch => {
                let switch = adw::SwitchRow::new();
                name(switch.upcast_ref(), entry);
                switch.connect_active_notify(move |switch| {
                    let on = PreferenceValue::Switch(switch.is_active());
                    set(&published, &key, on);
                });
                Row::Switch(switch)
            }
        };
        row.show(entry);
        row
    }

    fn color_row(&self, entry: &PreferenceEntry, colors: &[ColorEntry]) -> Row {
        let label = entry.label.as_str();
        let offered = adw::WrapBox::builder()
            .child_spacing(PADDING)
            .line_spacing(PADDING)
            .accessible_role(gtk::AccessibleRole::RadioGroup)
            .build();
        // adw::WrapBox lacks direct AccessibleExt impl in bindings.
        offered
            .upcast_ref::<gtk::Widget>()
            .update_property(&[gtk::accessible::Property::Label(label)]);
        let mut choices: Vec<Choice> = Vec::new();
        for color in colors {
            let choice = Choice::new(color);
            choice
                .button
                .set_group(choices.first().map(|first| &first.button));
            let (id, key, published) =
                (color.id.clone(), entry.key.clone(), Rc::clone(&self.state));
            choice.button.connect_active_notify(move |button| {
                if button.is_active() {
                    set(&published, &key, PreferenceValue::Choice(id.clone()));
                }
            });
            offered.append(&choice.button);
            choices.push(choice);
        }

        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes([class::COLORS])
            .build();
        content.append(&line(label));
        if let Some(description) = &entry.description {
            let description = line(description.as_str());
            description.add_css_class("caption");
            description.add_css_class("dimmed");
            content.append(&description);
        }
        content.append(&offered);
        // Individual swatch buttons receive focus rather than the outer row.
        let row = adw::PreferencesRow::builder()
            .title(label)
            .activatable(false)
            .focusable(false)
            .child(&content)
            .build();
        Row::Colors(row, choices)
    }
}

impl Shown {
    fn new() -> Self {
        let pages = adw::ViewStack::new();
        let sidebar = pane(&adw::ViewSwitcherSidebar::builder().stack(&pages).build());
        let settings = pane(&pages);
        let header = settings.downgrade();
        pages.connect_visible_child_notify(move |pages| {
            let title = pages
                .visible_child()
                .and_then(|page| pages.page(&page).title());
            if let (Some(header), Some(title)) = (header.upgrade(), title) {
                header.set_title(&title);
            }
        });
        let split = adw::NavigationSplitView::builder()
            .sidebar(&sidebar)
            .content(&settings)
            .build();
        let (width, height) = PREFERENCES;
        let dialog = adw::Dialog::builder()
            .content_width(width)
            .content_height(height)
            .child(&split)
            .build();
        Self {
            dialog,
            sidebar,
            pages,
            categories: Vec::new(),
            rows: Vec::new(),
        }
    }
}

impl Row {
    fn widget(&self) -> &adw::PreferencesRow {
        match self {
            Self::Colors(row, _) => row,
            Self::Number(spin) => spin.upcast_ref(),
            Self::Switch(switch) => switch.upcast_ref(),
        }
    }

    fn show(&self, entry: &PreferenceEntry) {
        match (self, &entry.range, &entry.value) {
            (
                Self::Colors(_, choices),
                PreferenceRange::Color { colors },
                PreferenceValue::Choice(chosen),
            ) => {
                for (choice, color) in choices.iter().zip(colors) {
                    choice.show(&color.look);
                    if color.id == *chosen {
                        choice.button.set_active(true);
                    }
                }
            }
            (Self::Number(spin), _, PreferenceValue::Number(number)) => {
                spin.set_value(real(*number));
            }
            (Self::Switch(switch), _, PreferenceValue::Switch(on)) => switch.set_active(*on),
            _ => {}
        }
    }
}

impl Choice {
    fn new(color: &ColorEntry) -> Self {
        let check = gtk::Image::builder()
            .icon_name(icon::named("check"))
            .css_classes([class::CHECK])
            .halign(gtk::Align::End)
            .valign(gtk::Align::End)
            .can_target(false)
            .visible(false)
            .build();
        let face = gtk::Overlay::new();
        face.add_overlay(&check);
        let name = color.name.as_str();
        let button = gtk::ToggleButton::builder()
            .child(&face)
            .tooltip_text(name)
            .accessible_role(gtk::AccessibleRole::Radio)
            .build();
        for style in ["flat", "circular", class::COLOR] {
            button.add_css_class(style);
        }
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        let mark = move |button: &gtk::ToggleButton| {
            let chosen = button.is_active();
            check.set_visible(chosen);
            let state = if chosen {
                gtk::AccessibleTristate::True
            } else {
                gtk::AccessibleTristate::False
            };
            button.update_state(&[gtk::accessible::State::Checked(state)]);
        };
        mark(&button);
        button.connect_active_notify(mark);
        Self {
            button,
            face,
            look: RefCell::default(),
        }
    }

    fn show(&self, look: &ColorLook) {
        if self.look.borrow().as_ref() == Some(look) {
            return;
        }
        let shown: gtk::Widget = match look {
            ColorLook::Swatch(srgb) => colors::block(*srgb, class::DISC).upcast(),
            ColorLook::Icon(name) => gtk::Image::builder()
                .icon_name(icon::named(name))
                .css_classes(["frame", class::DISC])
                .build()
                .upcast(),
        };
        self.face.set_child(Some(&shown));
        self.look.replace(Some(look.clone()));
    }
}

fn pane(content: &impl IsA<gtk::Widget>) -> adw::NavigationPage {
    let view = adw::ToolbarView::builder().content(content).build();
    view.add_top_bar(&adw::HeaderBar::new());
    adw::NavigationPage::builder().child(&view).build()
}

fn name(row: &adw::ActionRow, entry: &PreferenceEntry) {
    row.set_title(entry.label.as_str());
    if let Some(description) = &entry.description {
        row.set_subtitle(description.as_str());
    }
}

fn line(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .build()
}

fn set(published: &RefCell<PreferencesState>, key: &str, value: PreferenceValue) {
    let unchanged = published
        .borrow()
        .entries()
        .any(|entry| entry.key == key && entry.value == value);
    if !unchanged {
        bridge::send(Command::PreferenceSet {
            key: key.to_owned(),
            value,
        });
    }
}

/// Strips values and swatch appearances to detect structural or label changes requiring rebuild.
fn words(state: &PreferencesState) -> PreferencesState {
    let mut words = state.clone();
    let entries = words
        .categories
        .iter_mut()
        .flat_map(|category| &mut category.groups)
        .flatten();
    for entry in entries {
        entry.value = PreferenceValue::Number(0);
        if let PreferenceRange::Color { colors } = &mut entry.range {
            for color in colors {
                color.look = ColorLook::Swatch([0; 3]);
            }
        }
    }
    words
}

#[expect(
    clippy::cast_precision_loss,
    reason = "preference ranges are small whole numbers"
)]
fn real(number: i64) -> f64 {
    number as f64
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a spin row holds a preference's small range"
)]
fn whole(value: f64) -> i64 {
    value.round() as i64
}
