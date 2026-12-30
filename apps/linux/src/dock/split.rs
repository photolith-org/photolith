// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A row or column of parts, each with a line to drag, as `GtkPaned` has one between two.
//!
//! `GtkPaned` measures from one end only, and forgets a size once a small window has squeezed it.

use std::cell::{Cell, RefCell};
use std::ops::Range;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use photolith::{Command, Text};

use super::pixels;
use crate::application::send;

/// How far an arrow key or a menu's Larger and Smaller move a line. Chosen: visible, yet fine
/// enough.
const STEP: i32 = 16;

/// How near a line the pointer takes hold of it, as `GtkPaned`'s `HANDLE_EXTRA_SIZE`. Not over the
/// documents: the canvas keeps its pixels, and its scroll bar.
const REACH: f64 = 6.0;

/// What a part takes of the whole until the user sizes it, and the most of that in `sp`, whatever
/// it holds: libadwaita's rule for a sidebar (`AdwOverlaySplitView`'s defaults). A side is as wide
/// as its columns, so there each takes the most.
const SHARE: i32 = 4;
const MOST: f64 = 280.0;

/// What the parts of a split are, and so where their lines lie.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Role {
    /// Parts of one surface, with the lines between them.
    #[default]
    Groups,
    /// The documents, and panes above and below them, each with its line on its own edge.
    Middle,
    /// The panes at the documents' start side.
    Start,
    /// The panes at their end side.
    End,
}

/// How the user sizes a part by the line at its side.
pub(super) struct Sizing {
    /// What a new size sends, for a part that has a size.
    pub(super) resize: Option<Box<dyn Fn(u16) -> Command>>,
    /// The size the user gave it.
    pub(super) size: Option<u16>,
    /// Whether the form it has now is of one length: icons, tabs alone, the tools.
    pub(super) fixed: bool,
    pub(super) turn: Option<Turn>,
    /// The line's name.
    pub(super) name: Text,
    /// What the line belongs to.
    pub(super) of: Text,
    pub(super) larger: Text,
    pub(super) smaller: Text,
}

/// The other form of a part, which its line brings it to when dragged far enough.
pub(super) struct Turn {
    /// The least length it has in that form.
    pub(super) length: Box<dyn Fn() -> i32>,
    pub(super) command: Command,
}

struct Part {
    widget: gtk::Widget,
    /// Whether it takes what the others leave.
    fills: bool,
    /// Whether it is as long as what it holds needs.
    fixed: bool,
    /// What brings it to its other form, which tells the one it has.
    turn: Option<Command>,
    /// The length the user gave it, ahead of the core while a drag goes on.
    given: Cell<Option<i32>>,
    /// The length it has, once it has been laid out.
    length: Cell<Option<i32>>,
    /// The line that sizes it, toward the documents or what else fills the split.
    handle: Option<Handle>,
}

impl Part {
    /// The least length it can have and the one it wishes for, `default` until the user sizes it, in
    /// the room `across`, -1 if that is not known.
    fn wish(&self, along: gtk::Orientation, across: i32, default: i32) -> (i32, i32) {
        let (least, natural, ..) = self.widget.measure(along, across);
        let ungiven = if self.fixed || self.fills {
            natural
        } else {
            default
        };
        (least, self.given.get().unwrap_or(ungiven).max(least))
    }

    /// Takes its line away. A drag of that ends as it goes, and must size nothing.
    fn drop_handle(&self) {
        if let Some(handle) = &self.handle {
            handle.imp().sizing.take();
            handle.unparent();
        }
    }
}

mod imp {
    use super::{Cell, MOST, Part, RefCell, Role, SHARE, pixels, share};
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    pub(crate) struct Split {
        pub(super) along: Cell<gtk::Orientation>,
        pub(super) role: Cell<Role>,
        pub(super) parts: RefCell<Vec<Part>>,
        /// For a side, the sidebar it is in, and what holds the documents, whose room it takes.
        pub(super) sidebar: glib::WeakRef<adw::OverlaySplitView>,
        pub(super) middle: glib::WeakRef<super::Split>,
    }

    impl Default for Split {
        fn default() -> Self {
            Self {
                along: Cell::new(gtk::Orientation::Horizontal),
                role: Cell::default(),
                parts: RefCell::default(),
                sidebar: glib::WeakRef::default(),
                middle: glib::WeakRef::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Split {
        const NAME: &'static str = "PhotolithSplit";
        type Type = super::Split;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("docksplit");
        }
    }

    impl ObjectImpl for Split {
        fn dispose(&self) {
            self.parts.take();
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl Split {
        /// The room that all the lines take.
        fn lines(&self) -> i32 {
            self.parts.borrow().iter().map(|part| self.room(part)).sum()
        }

        /// The room that the line of `part` takes. That of a pane lies on the pane, as libadwaita
        /// draws a sidebar's border.
        fn room(&self, part: &Part) -> i32 {
            match (self.role.get(), &part.handle) {
                (Role::Groups, Some(handle)) => handle.thickness(),
                _ => 0,
            }
        }

        /// The most that a part takes until the user sizes it.
        fn most(&self) -> i32 {
            let settings = self.obj().settings();
            pixels(adw::LengthUnit::Sp.to_px(MOST, Some(&settings)))
        }

        /// The length each part gets when the split is `length` long, and `across`, -1 if that is
        /// not known.
        fn lengths(&self, length: i32, across: i32) -> Vec<i32> {
            let parts = self.parts.borrow();
            let filler = self.obj().filler();
            let whole = filler.map_or(i32::MAX, |_| length / SHARE);
            let default = self.most().min(whole);
            let wishes = parts
                .iter()
                .map(|part| part.wish(self.along.get(), across, default));
            let wishes: Vec<(i32, i32)> = wishes.collect();
            share(&wishes, filler, length - self.lines())
        }
    }

    impl WidgetImpl for Split {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let parts = self.parts.borrow();
            let (least, natural) = if orientation == self.along.get() {
                let (lines, most) = (self.lines(), self.most());
                let wishes = parts
                    .iter()
                    .map(|part| part.wish(orientation, for_size, most));
                wishes.fold((lines, lines), |all, one| (all.0 + one.0, all.1 + one.1))
            } else {
                // a column's height depends on the width it gets
                let lengths = match for_size {
                    0.. => self.lengths(for_size, -1),
                    _ => vec![-1; parts.len()],
                };
                let sizes = parts.iter().zip(lengths);
                sizes.fold((0, 0), |most, (part, length)| {
                    let (least, natural, ..) = part.widget.measure(orientation, length);
                    (most.0.max(least), most.1.max(natural))
                })
            };
            (least, natural, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let split = self.obj();
            let (length, across) = split.lie(width, height);
            let lengths = self.lengths(length, across);
            let parts = self.parts.borrow();
            // All of them first: a line tells its part's as it is placed.
            for (part, length) in parts.iter().zip(&lengths) {
                part.length.set(Some(*length));
            }
            let mut at = 0;
            for (index, (part, length)) in parts.iter().zip(lengths).enumerate() {
                let room = self.room(part);
                let before = split.is_before(index);
                let from = if before { at } else { at + room };
                split.place(&part.widget, from..from + length);
                at += room + length;
                if let Some(handle) = &part.handle {
                    let thick = handle.thickness();
                    let line = if before { at - thick } else { from - room };
                    split.place(handle.upcast_ref(), line..line + thick);
                }
            }
        }

        /// The width of a part until the user sizes it follows the size of text.
        fn system_setting_changed(&self, setting: &gtk::SystemSetting) {
            self.parent_system_setting_changed(setting);
            self.obj().fit();
        }
    }
}

glib::wrapper! {
    pub(crate) struct Split(ObjectSubclass<imp::Split>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Split {
    pub(super) fn new(along: gtk::Orientation) -> Self {
        let split: Self = glib::Object::builder()
            .property("hexpand", true)
            .property("vexpand", true)
            .build();
        split.imp().along.set(along);
        split
    }

    fn of_panes(along: gtk::Orientation, role: Role) -> Self {
        let split = Self::new(along);
        split.imp().role.set(role);
        split.add_css_class("panes");
        // As `GtkPaned` and libadwaita's split views do.
        split.set_overflow(gtk::Overflow::Hidden);
        split
    }

    /// One of the documents and the panes above and below them.
    pub(super) fn middle() -> Self {
        Self::of_panes(gtk::Orientation::Vertical, Role::Middle)
    }

    /// One of the panes in `sidebar`, at the start or the end of the documents in `middle`.
    pub(super) fn side(role: Role, sidebar: &adw::OverlaySplitView, middle: &Self) -> Self {
        let split = Self::of_panes(gtk::Orientation::Horizontal, role);
        split.imp().sidebar.set(Some(sidebar));
        split.imp().middle.set(Some(middle));
        sidebar.set_sidebar(Some(&split));
        split
    }

    /// Holds `parts` from now on, in reading order; one that the user does not size takes what the
    /// others leave. A widget it holds already keeps its place in the window, and so the focus.
    pub(super) fn set_parts(&self, parts: Vec<(gtk::Widget, Option<Box<Sizing>>)>) {
        let imp = self.imp();
        let here = |widget: &gtk::Widget| widget.parent().as_ref() == Some(self.upcast_ref());
        let mut before = imp.parts.take();
        before.retain(|old| {
            let stays = parts.iter().any(|(widget, _)| *widget == old.widget);
            if !stays {
                old.drop_handle();
                if here(&old.widget) {
                    old.widget.unparent();
                }
            }
            stays
        });
        let filled = parts.iter().any(|(_, sizing)| sizing.is_none());
        let last = parts.len().saturating_sub(1);
        let mut held = Vec::new();
        for (index, (widget, sizing)) in parts.into_iter().enumerate() {
            if !here(&widget) {
                // from the split it moves out of, which may not have been told yet
                if widget.parent().is_some() {
                    widget.unparent();
                }
                widget.set_parent(self);
            }
            let given = sizing.as_ref().and_then(|sizing| sizing.size);
            let fixed = sizing.as_ref().is_some_and(|sizing| sizing.fixed);
            let old = before.iter().position(|old| old.widget == widget);
            let mut old = old.map(|old| before.swap_remove(old));
            // Until the next layout a part that was here in the same form ends where it did.
            let turn = sizing.as_ref().and_then(|sizing| sizing.turn.as_ref());
            let turn = turn.map(|turn| turn.command.clone());
            let same = |old: &&Part| old.fixed == fixed && old.turn == turn;
            let length = old.as_ref().filter(same);
            let length = Cell::new(length.and_then(|old| old.length.get()));
            let fills = sizing.is_none();
            // Nothing follows the last of groups that nothing fills.
            let ends = imp.role.get() == Role::Groups && !filled && index == last;
            let handle = sizing.filter(|_| !ends).map(|sizing| {
                let kept = old.as_mut().and_then(|old| old.handle.take());
                let handle = kept.unwrap_or_else(|| Handle::new(self));
                handle.size(index, sizing);
                handle
            });
            if let Some(old) = old {
                old.drop_handle();
            }
            held.push(Part {
                widget,
                fills,
                fixed,
                turn,
                given: Cell::new(given.map(i32::from)),
                length,
                handle,
            });
        }
        imp.parts.replace(held);
        for (index, part) in imp.parts.borrow().iter().enumerate() {
            let Some(handle) = &part.handle else {
                continue;
            };
            // Over the parts, whichever came first, so that it takes the pointer.
            handle.insert_before(self, None::<&gtk::Widget>);
            // There a border stands already, the sidebar's or the documents'.
            if self.is_beside_documents(index) {
                handle.add_css_class("edge");
            } else {
                handle.remove_css_class("edge");
            }
        }
        // An empty side has no padding or margin either.
        self.set_visible(!imp.parts.borrow().is_empty());
        self.fit();
    }

    /// Lays the parts out anew, in a sidebar as wide as its columns wish for: libadwaita gives it a
    /// width within bounds, whatever it holds.
    fn fit(&self) {
        // First, as GTK answers from what it measured before until then.
        self.queue_resize();
        if let Some(sidebar) = self.imp().sidebar.upgrade() {
            let (_, wished, ..) = self.measure(gtk::Orientation::Horizontal, -1);
            sidebar.set_max_sidebar_width(wished.into());
        }
    }

    /// Whether the part at `index` has its line after it, as what takes the rest comes later.
    fn is_before(&self, index: usize) -> bool {
        let filler = self.filler();
        filler.map_or(self.imp().role.get() != Role::End, |filler| index < filler)
    }

    fn is_beside_documents(&self, index: usize) -> bool {
        match self.imp().role.get() {
            Role::Groups => false,
            Role::Middle => {
                let filler = self.filler();
                filler.is_some_and(|filler| filler.abs_diff(index) == 1)
            }
            Role::Start => index + 1 == self.imp().parts.borrow().len(),
            Role::End => index == 0,
        }
    }

    fn filler(&self) -> Option<usize> {
        let parts = self.imp().parts.borrow();
        parts.iter().position(|part| part.fills)
    }

    /// The length of a split of this size, and the room across that its parts' lengths depend on.
    fn lie(&self, width: i32, height: i32) -> (i32, i32) {
        match self.imp().along.get() {
            gtk::Orientation::Horizontal => (width, -1),
            _ => (height, width),
        }
    }

    /// Gives a child the span `along` the split, counted from where reading starts.
    fn place(&self, child: &gtk::Widget, along: Range<i32>) {
        let (width, height) = (self.width(), self.height());
        let long = along.end - along.start;
        let area = match self.imp().along.get() {
            gtk::Orientation::Horizontal if self.direction() == gtk::TextDirection::Rtl => {
                gtk::Allocation::new(width - along.end, 0, long, height)
            }
            gtk::Orientation::Horizontal => gtk::Allocation::new(along.start, 0, long, height),
            _ => gtk::Allocation::new(0, along.start, width, long),
        };
        child.size_allocate(&area, -1);
    }

    /// The length of the part at `index`, the least it can have, and the most: what it has and what
    /// the part that fills the split, or the documents, can spare. Nothing for a new part before its
    /// first layout, when its line does not stand where it ends.
    fn lengths_of(&self, index: usize) -> Option<(i32, i32, i32)> {
        let parts = self.imp().parts.borrow();
        let (_, across) = self.lie(self.width(), self.height());
        let least = |part: &Part| part.wish(self.imp().along.get(), across, 0).0;
        let filler = parts.iter().find(|part| part.fills);
        let spare = if let Some(filler) = filler {
            filler.length.get()? - least(filler)
        } else {
            let middle = self.imp().middle.upgrade();
            middle.map_or(0, |middle| {
                middle.width() - middle.measure(gtk::Orientation::Horizontal, -1).0
            })
        };
        let length = parts.get(index)?.length.get()?;
        let least = least(&parts[index]);
        Some((length, least, (length + spare.max(0)).max(least)))
    }

    fn give(&self, index: usize, size: i32) {
        self.imp().parts.borrow()[index].given.set(Some(size));
        self.fit();
    }

    /// The way along the screen in which a line makes its part longer: 1 or -1.
    fn outward(&self, index: usize) -> f64 {
        let before = self.is_before(index);
        let mirrored = self.imp().along.get() == gtk::Orientation::Horizontal
            && self.direction() == gtk::TextDirection::Rtl;
        if before == mirrored { -1.0 } else { 1.0 }
    }
}

/// Lengths for parts that want `(least, wished)` of `length`: the filler takes what is left, and
/// when that is less than its least, the others give, the last first, down to their least.
fn share(wants: &[(i32, i32)], filler: Option<usize>, length: i32) -> Vec<i32> {
    let mut lengths: Vec<i32> = wants.iter().map(|(_, wished)| *wished).collect();
    if let Some(filler) = filler {
        let others = lengths.iter().sum::<i32>() - lengths[filler];
        lengths[filler] = (length - others).max(wants[filler].0);
    }
    let mut over = lengths.iter().sum::<i32>() - length;
    for (index, (least, _)) in wants.iter().enumerate().rev() {
        let gives = (lengths[index] - least).min(over).max(0);
        lengths[index] -= gives;
        over -= gives;
    }
    lengths
}

mod handle {
    use std::cell::{Cell, OnceCell, RefCell};

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::{gdk, glib};

    use super::{STEP, Sizing};

    #[derive(Default)]
    pub(crate) struct Handle {
        /// The place of the part it sizes among the split's, and how.
        pub(super) sizing: RefCell<Option<(usize, Box<Sizing>)>>,
        /// Whether its part is on the way to its other form, which it tells no size of.
        pub(super) turning: Cell<bool>,
        /// Made when it first opens. A `GtkPopoverBin` could not reach past the line.
        pub(super) menu: OnceCell<gtk::PopoverMenu>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Handle {
        const NAME: &'static str = "PhotolithSplitHandle";
        type Type = super::Handle;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("separator");
            class.set_accessible_role(gtk::AccessibleRole::Separator);
            class.install_action("handle.larger", None, |handle, _, _| handle.step(STEP));
            class.install_action("handle.smaller", None, |handle, _, _| handle.step(-STEP));
            let none = gdk::ModifierType::empty();
            for (key, along, by) in [
                (gdk::Key::Left, gtk::Orientation::Horizontal, -1.0),
                (gdk::Key::Right, gtk::Orientation::Horizontal, 1.0),
                (gdk::Key::Up, gtk::Orientation::Vertical, -1.0),
                (gdk::Key::Down, gtk::Orientation::Vertical, 1.0),
            ] {
                class.add_binding(key, none, move |handle| handle.arrow(along, by));
            }
            for (key, held) in [
                (gdk::Key::Menu, none),
                (gdk::Key::F10, gdk::ModifierType::SHIFT_MASK),
            ] {
                class.add_binding(key, held, |handle| handle.open_menu(None));
            }
        }
    }

    impl ObjectImpl for Handle {
        fn dispose(&self) {
            if let Some(menu) = self.menu.get() {
                menu.unparent();
            }
        }
    }

    impl WidgetImpl for Handle {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            // GTK leaves a popover's place to the widget it is on.
            if let Some(menu) = self.menu.get() {
                menu.present();
            }
            if self.obj().has_focus() {
                self.obj().tell_length();
            }
        }

        /// A line is thinner than a pointer can hit.
        fn contains(&self, x: f64, y: f64) -> bool {
            let handle = self.obj();
            let (width, height) = (f64::from(handle.width()), f64::from(handle.height()));
            let (at, thick, beside, long) = match handle.along() {
                gtk::Orientation::Horizontal => (x, width, y, height),
                _ => (y, height, x, width),
            };
            let (before, after) = handle.reach();
            (-before..=thick + after).contains(&at) && (0.0..=long).contains(&beside)
        }
    }
}

glib::wrapper! {
    pub(crate) struct Handle(ObjectSubclass<handle::Handle>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Handle {
    fn new(split: &Split) -> Self {
        let handle: Self = glib::Object::builder().property("focusable", true).build();
        handle.set_parent(split);
        let (class, runs, cursor) = match handle.along() {
            gtk::Orientation::Horizontal => ("vertical", gtk::Orientation::Vertical, "col-resize"),
            _ => ("horizontal", gtk::Orientation::Horizontal, "row-resize"),
        };
        handle.add_css_class(class);
        handle.set_cursor_from_name(Some(cursor));
        handle.update_property(&[gtk::accessible::Property::Orientation(runs)]);

        let drag = gtk::GestureDrag::new();
        let of = |drag: &gtk::GestureDrag| drag.widget().and_downcast::<Self>();
        // The column has a drag source, which would take the press for one on what moves under it.
        drag.connect_drag_begin(|drag, _, _| {
            drag.set_state(gtk::EventSequenceState::Claimed);
        });
        drag.connect_drag_update(move |drag, dx, dy| {
            if let Some(handle) = of(drag) {
                handle.follow(match handle.along() {
                    gtk::Orientation::Horizontal => dx,
                    _ => dy,
                });
            }
        });
        drag.connect_drag_end(move |drag, _, _| {
            if let Some(handle) = of(drag) {
                handle.report();
            }
        });
        handle.add_controller(drag);

        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        click.connect_pressed(|click, _, x, y| {
            if let Some(handle) = click.widget().and_downcast::<Self>() {
                click.set_state(gtk::EventSequenceState::Claimed);
                handle.open_menu(Some(gdk::Rectangle::new(pixels(x), pixels(y), 1, 1)));
            }
        });
        handle.add_controller(click);
        handle.connect_has_focus_notify(Self::tell_length);
        handle
    }

    /// Tells assistive technology the length of the part, and what it can be.
    fn tell_length(&self) {
        let lengths = self
            .sized()
            .and_then(|(split, index)| split.lengths_of(index));
        if let Some((length, least, most)) = lengths {
            self.update_property(&[
                gtk::accessible::Property::ValueNow(length.into()),
                gtk::accessible::Property::ValueMin(least.into()),
                gtk::accessible::Property::ValueMax(most.into()),
            ]);
        }
    }

    /// Sizes the part at `index` from now on.
    fn size(&self, index: usize, sizing: Box<Sizing>) {
        self.update_property(&[
            gtk::accessible::Property::Label(sizing.name.as_str()),
            gtk::accessible::Property::Description(sizing.of.as_str()),
        ]);
        self.imp().sizing.replace(Some((index, sizing)));
        self.imp().turning.set(false);
    }

    fn split(&self) -> Option<Split> {
        self.parent().and_downcast()
    }

    fn along(&self) -> gtk::Orientation {
        let split = self.split();
        split.map_or(gtk::Orientation::Horizontal, |split| {
            split.imp().along.get()
        })
    }

    fn thickness(&self) -> i32 {
        self.measure(self.along(), -1).1.max(1)
    }

    /// How far from the line the pointer still takes it, before it and after it on the screen.
    fn reach(&self) -> (f64, f64) {
        let Some((split, index)) = self.sized() else {
            return (REACH, REACH);
        };
        let beyond = if split.is_beside_documents(index) {
            0.0
        } else {
            REACH
        };
        if split.outward(index) > 0.0 {
            (REACH, beyond)
        } else {
            (beyond, REACH)
        }
    }

    /// The split and the part this line sizes.
    fn sized(&self) -> Option<(Split, usize)> {
        let sizing = self.imp().sizing.borrow();
        let (index, _) = sizing.as_ref()?;
        Some((self.split()?, *index))
    }

    /// Brings the line to the pointer, `ahead` of it on the screen. The line moves with its part, so
    /// that is always how far it still has to go.
    fn follow(&self, ahead: f64) {
        let Some((split, index)) = self.sized().filter(|_| !self.imp().turning.get()) else {
            return;
        };
        let Some((length, least, most)) = split.lengths_of(index) else {
            return;
        };
        // Whole pixels only: rounded, a pointer between two would move the line back and forth.
        let wished = length + pixels((ahead * split.outward(index)).trunc());
        let sizing = self.imp().sizing.borrow();
        let Some((_, sizing)) = sizing.as_ref() else {
            return;
        };
        let turn = sizing.turn.as_ref().map(|turn| (turn, (turn.length)()));
        if let Some((turn, other)) = turn
            && photolith::turns(wished.into(), least.into(), other.into())
        {
            self.imp().turning.set(true);
            // A part that opens has its line under the pointer, or as near as it can be.
            if let (true, Some(resize), Ok(size)) = (
                sizing.fixed,
                &sizing.resize,
                u16::try_from(wished.clamp(other, most.max(other))),
            ) {
                send(resize(size));
            }
            send(turn.command.clone());
        } else if !sizing.fixed {
            split.give(index, wished.clamp(least, most));
        }
    }

    /// Makes the part longer by `by`, or brings it to its other form where it can go no further.
    fn step(&self, by: i32) {
        let Some((split, index)) = self.sized() else {
            return;
        };
        let Some((length, least, most)) = split.lengths_of(index) else {
            return;
        };
        // Quick presses add up before the next layout.
        let given = split.imp().parts.borrow()[index].given.get();
        let now = given.unwrap_or(length).clamp(least, most);
        if let Some(command) = self.turn(by).filter(|_| self.fixed() || now == least) {
            send(command);
        } else if !self.fixed() {
            split.give(index, (now + by).clamp(least, most));
            self.report();
        }
    }

    fn fixed(&self) -> bool {
        let sizing = self.imp().sizing.borrow();
        sizing.as_ref().is_some_and(|(_, sizing)| sizing.fixed)
    }

    /// What brings the part to its other form, if it is longer then for a positive `by`, or shorter
    /// for a negative one.
    fn turn(&self, by: i32) -> Option<Command> {
        let (split, index) = self.sized()?;
        let (_, least, _) = split.lengths_of(index)?;
        let sizing = self.imp().sizing.borrow();
        let turn = sizing.as_ref()?.1.turn.as_ref()?;
        let longer = (turn.length)() - least;
        (longer.signum() == by.signum()).then(|| turn.command.clone())
    }

    /// Moves the line `by` steps on the screen, if it moves that way.
    fn arrow(&self, along: gtk::Orientation, by: f64) -> glib::Propagation {
        match self.sized() {
            Some((split, index)) if self.along() == along => {
                self.step(pixels(f64::from(STEP) * by * split.outward(index)));
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    }

    /// Tells the core the length the user gave the part.
    fn report(&self) {
        let sized = self.sized().filter(|_| !self.imp().turning.get());
        let command = sized.and_then(|(split, index)| {
            let given = split.imp().parts.borrow()[index].given.get()?;
            let size = u16::try_from(given).ok()?;
            let sizing = self.imp().sizing.borrow();
            Some(sizing.as_ref()?.1.resize.as_ref()?(size))
        });
        if let Some(command) = command {
            send(command);
        }
    }

    /// Opens the menu at `place`, or at the line.
    fn open_menu(&self, place: Option<gdk::Rectangle>) -> glib::Propagation {
        let model = gio::Menu::new();
        if let Some((_, sizing)) = self.imp().sizing.borrow().as_ref() {
            model.append(Some(sizing.larger.as_str()), Some("handle.larger"));
            model.append(Some(sizing.smaller.as_str()), Some("handle.smaller"));
        }
        for (action, by) in [("handle.larger", 1), ("handle.smaller", -1)] {
            self.action_set_enabled(action, !self.fixed() || self.turn(by).is_some());
        }
        let menu = self.imp().menu.get_or_init(|| {
            let menu = gtk::PopoverMenu::from_model(gio::MenuModel::NONE);
            menu.set_parent(self);
            menu
        });
        menu.set_menu_model(Some(&model));
        menu.set_pointing_to(place.as_ref());
        // As long as the window, an upright line leaves no room above or below. Away from the part,
        // where the window goes on.
        let outward = self
            .sized()
            .map(|(split, index)| split.outward(index) > 0.0);
        menu.set_position(match (self.along(), outward) {
            (gtk::Orientation::Horizontal, Some(false)) => gtk::PositionType::Left,
            (gtk::Orientation::Horizontal, _) => gtk::PositionType::Right,
            (_, Some(false)) => gtk::PositionType::Top,
            _ => gtk::PositionType::Bottom,
        });
        menu.popup();
        glib::Propagation::Stop
    }
}

#[cfg(test)]
mod tests {
    use super::share;

    #[test]
    fn with_room_each_part_takes_its_wish_and_the_filler_the_rest() {
        assert_eq!(share(&[(50, 240), (80, 100)], Some(1), 600), [240, 360]);
        // nothing fills: the room stays at the end
        assert_eq!(share(&[(50, 240), (50, 100)], None, 600), [240, 100]);
    }

    #[test]
    fn short_of_room_the_last_parts_give_first_down_to_their_least() {
        let wants = [(50, 240), (60, 150), (80, 100)];
        assert_eq!(share(&wants, Some(2), 400), [240, 80, 80]);
        assert_eq!(share(&wants, Some(2), 300), [160, 60, 80]);
        // too short for every least, they keep it
        assert_eq!(share(&wants, Some(2), 10), [50, 60, 80]);
    }
}
