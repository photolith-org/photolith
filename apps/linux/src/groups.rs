// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! GTK layout manager for open dock column groups using `photolith::share_length`.

use std::cell::{Cell, RefCell};

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

mod imp {
    use super::{Cell, RefCell};
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;
    use photolith::{Want, share_length};

    pub(crate) struct GroupsLayout {
        pub(super) along: Cell<gtk::Orientation>,
        pub(super) sizes: RefCell<Vec<Option<i32>>>,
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
                    natural += self.want(index, min, nat).wish();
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
            let wants: Vec<Want> = children
                .iter()
                .map(|(index, child)| {
                    let (min, nat, _, _) = child.measure(along, across);
                    self.want(*index, min, nat)
                })
                .collect();
            let filler = self
                .filler
                .get()
                .and_then(|filler| children.iter().position(|(index, _)| *index == filler));
            let leftward = self.obj().leftward(widget);
            let mut start = 0;
            for ((_, child), size) in children.iter().zip(share_length(&wants, filler, length)) {
                let allocation = match along {
                    gtk::Orientation::Vertical => gtk::Allocation::new(0, start, across, size),
                    _ if leftward => gtk::Allocation::new(length - start - size, 0, size, across),
                    _ => gtk::Allocation::new(start, 0, size, across),
                };
                child.size_allocate(&allocation, -1);
                start += size;
            }
        }
    }

    impl GroupsLayout {
        fn want(&self, index: usize, min: i32, natural: i32) -> Want {
            Want {
                least: min,
                natural,
                given: self.sizes.borrow().get(index).copied().flatten(),
            }
        }
    }
}

glib::wrapper! {
    pub(crate) struct GroupsLayout(ObjectSubclass<imp::GroupsLayout>)
        @extends gtk::LayoutManager;
}

impl GroupsLayout {
    pub(crate) fn new(along: gtk::Orientation) -> Self {
        let layout: Self = glib::Object::new();
        layout.imp().along.set(along);
        layout
    }

    pub(crate) fn along(&self) -> gtk::Orientation {
        self.imp().along.get()
    }

    /// Whether `widget`'s groups follow one another leftward: along a row that runs right to left.
    pub(crate) fn leftward(&self, widget: &gtk::Widget) -> bool {
        self.along() == gtk::Orientation::Horizontal
            && widget.direction() == gtk::TextDirection::Rtl
    }

    pub(crate) fn set_size(&self, index: usize, size: Option<i32>) {
        let mut sizes = self.imp().sizes.borrow_mut();
        if sizes.len() <= index {
            sizes.resize(index + 1, None);
        }
        sizes[index] = size;
        drop(sizes);
        self.layout_changed();
    }

    pub(crate) fn set_filler(&self, index: Option<usize>) {
        self.imp().filler.set(index);
        self.layout_changed();
    }

    /// Available growth for child `index`: leftover column space plus trailing filler slack.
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

fn children(widget: &gtk::Widget) -> impl Iterator<Item = (usize, gtk::Widget)> {
    std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
        .enumerate()
        .filter(|(_, child)| child.should_layout())
}
