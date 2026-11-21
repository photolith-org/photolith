// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How an open dock column shares its length among its children, from its
//! start: each takes the size it was given or its natural one, the one that
//! fills takes the rest, and in a column too short for that the others give
//! up size in proportion, down to their least. A given size is a wish,
//! never a minimum, so a short window still fits and the sizes come back
//! when it grows. A column runs down, or across when it lies above or
//! below the documents.

use std::cell::{Cell, RefCell};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

mod imp {
    use super::{Cell, RefCell};
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    pub(crate) struct GroupsLayout {
        /// The way the column runs.
        pub(super) along: Cell<gtk::Orientation>,
        /// Per child, in order: the size it was given, if any.
        pub(super) sizes: RefCell<Vec<Option<i32>>>,
        /// The child that takes what the others leave.
        pub(super) filler: Cell<Option<usize>>,
    }

    impl Default for GroupsLayout {
        fn default() -> Self {
            Self {
                along: Cell::new(gtk::Orientation::Vertical),
                sizes: RefCell::default(),
                filler: Cell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for GroupsLayout {
        const NAME: &'static str = "PhotolithGroupsLayout";
        type Type = super::GroupsLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for GroupsLayout {}

    impl LayoutManagerImpl for GroupsLayout {
        fn request_mode(&self, _widget: &gtk::Widget) -> gtk::SizeRequestMode {
            match self.along.get() {
                gtk::Orientation::Vertical => gtk::SizeRequestMode::HeightForWidth,
                _ => gtk::SizeRequestMode::WidthForHeight,
            }
        }

        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let (mut least, mut natural) = (0, 0);
            for (index, child) in super::children(widget) {
                let (min, nat, _, _) = child.measure(orientation, for_size);
                if orientation == self.along.get() {
                    least += min;
                    natural += self.wish(index, min, nat);
                } else {
                    least = least.max(min);
                    natural = natural.max(nat);
                }
            }
            (least, natural, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let along = self.along.get();
            let (length, across) = match along {
                gtk::Orientation::Vertical => (height, width),
                _ => (width, height),
            };
            let children: Vec<(usize, gtk::Widget)> = super::children(widget).collect();
            let sizes: Vec<(i32, i32)> = children
                .iter()
                .map(|(index, child)| {
                    let (min, nat, _, _) = child.measure(along, across);
                    (min, self.wish(*index, min, nat))
                })
                .collect();
            let filler = self
                .filler
                .get()
                .and_then(|filler| children.iter().position(|(index, _)| *index == filler));
            let mut start = 0;
            for ((_, child), size) in children.iter().zip(super::share(&sizes, filler, length)) {
                let allocation = match along {
                    gtk::Orientation::Vertical => gtk::Allocation::new(0, start, across, size),
                    _ => gtk::Allocation::new(start, 0, size, across),
                };
                child.size_allocate(&allocation, -1);
                start += size;
            }
        }
    }

    impl GroupsLayout {
        /// The size child `index` would take with room: the one it was
        /// given, never under its least, or its natural one.
        fn wish(&self, index: usize, min: i32, natural: i32) -> i32 {
            self.sizes
                .borrow()
                .get(index)
                .copied()
                .flatten()
                .map_or(natural, |given| given.max(min))
        }
    }
}

glib::wrapper! {
    /// Lays out an open dock column's groups and the separators between
    /// them.
    pub(crate) struct GroupsLayout(ObjectSubclass<imp::GroupsLayout>)
        @extends gtk::LayoutManager;
}

impl GroupsLayout {
    /// A layout for a column running `along`.
    pub(crate) fn new(along: gtk::Orientation) -> Self {
        let layout: Self = glib::Object::new();
        layout.imp().along.set(along);
        layout
    }

    /// The way the column runs.
    pub(crate) fn along(&self) -> gtk::Orientation {
        self.imp().along.get()
    }

    /// Gives child `index` a size, or its natural one with none.
    pub(crate) fn set_size(&self, index: usize, size: Option<i32>) {
        let mut sizes = self.imp().sizes.borrow_mut();
        if sizes.len() <= index {
            sizes.resize(index + 1, None);
        }
        sizes[index] = size;
        drop(sizes);
        self.layout_changed();
    }

    /// Lets child `index` take what the others leave; none with `None`.
    pub(crate) fn set_filler(&self, index: Option<usize>) {
        self.imp().filler.set(index);
        self.layout_changed();
    }

    /// How much child `index` of `widget` can grow before the others
    /// would have to give up size: the space left at the column's end and
    /// what the filler has above its least.
    pub(crate) fn room_for(&self, widget: &gtk::Widget, index: usize) -> i32 {
        let along = self.imp().along.get();
        let length = |child: &gtk::Widget| match along {
            gtk::Orientation::Vertical => child.height(),
            _ => child.width(),
        };
        let filler = self.imp().filler.get().filter(|filler| *filler > index);
        let mut used = 0;
        let mut spare = 0;
        for (at, child) in children(widget) {
            used += length(&child);
            if Some(at) == filler {
                let across = match along {
                    gtk::Orientation::Vertical => child.width(),
                    _ => child.height(),
                };
                let (min, _, _, _) = child.measure(along, across);
                spare += (length(&child) - min).max(0);
            }
        }
        spare + (length(widget) - used).max(0)
    }
}

/// The children of `widget` that take part in its layout, with their
/// places among all its children.
fn children(widget: &gtk::Widget) -> impl Iterator<Item = (usize, gtk::Widget)> {
    std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
        .enumerate()
        .filter(|(_, child)| child.should_layout())
}

/// Shares `length` among children of `(least, wish)` sizes: each takes
/// its wish, the filler the rest. Short of room, everyone but the filler
/// gives up size in proportion to what they have above their least.
fn share(sizes: &[(i32, i32)], filler: Option<usize>, length: i32) -> Vec<i32> {
    let mut shares: Vec<i32> = sizes.iter().map(|(_, wish)| *wish).collect();
    let others: i32 = shares
        .iter()
        .enumerate()
        .filter(|(index, _)| Some(*index) != filler)
        .map(|(_, wish)| wish)
        .sum();
    let least_filler = filler.map_or(0, |filler| sizes[filler].0);
    let room = length - others;
    if room >= least_filler {
        if let Some(filler) = filler {
            shares[filler] = room;
        }
        return shares;
    }
    if let Some(filler) = filler {
        shares[filler] = least_filler;
    }
    let mut short = least_filler - room;
    let slack: i32 = sizes
        .iter()
        .enumerate()
        .filter(|(index, _)| Some(*index) != filler)
        .map(|(_, (least, wish))| wish - least)
        .sum();
    if slack <= 0 {
        return shares;
    }
    let wanted = short.min(slack);
    for (index, (least, wish)) in sizes.iter().enumerate() {
        if Some(index) == filler {
            continue;
        }
        let give = i64::from(wish - least) * i64::from(wanted) / i64::from(slack);
        let give = i32::try_from(give).unwrap_or(0);
        shares[index] -= give;
        short -= give;
    }
    // what rounding left, from the last back
    for (index, (least, _)) in sizes.iter().enumerate().rev() {
        if short <= 0 {
            break;
        }
        if Some(index) == filler {
            continue;
        }
        let give = (shares[index] - least).min(short);
        shares[index] -= give;
        short -= give;
    }
    shares
}

#[cfg(test)]
mod tests {
    use super::share;

    #[test]
    fn with_room_each_takes_its_wish_and_the_filler_the_rest() {
        assert_eq!(
            share(&[(50, 240), (6, 6), (80, 100)], Some(2), 600),
            [240, 6, 354]
        );
        // nothing fills: the room stays at the foot
        assert_eq!(share(&[(50, 240), (6, 6)], None, 600), [240, 6]);
    }

    #[test]
    fn short_of_room_the_others_give_in_proportion_down_to_their_least() {
        // the filler keeps its least; 140 more is needed, from 190 and 90
        // of slack, about two thirds and one third
        let shares = share(&[(50, 240), (6, 6), (60, 150), (80, 100)], Some(3), 396);
        assert_eq!(shares.iter().sum::<i32>(), 396);
        assert_eq!(shares[3], 80);
        assert!(shares[0] < 240 && shares[0] >= 50);
        assert!(shares[2] < 150 && shares[2] >= 60);
    }

    #[test]
    fn too_short_for_everyone_least_they_all_keep_it() {
        assert_eq!(
            share(&[(50, 240), (6, 6), (80, 100)], Some(2), 10),
            [50, 6, 80]
        );
    }
}
