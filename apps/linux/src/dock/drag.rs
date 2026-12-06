// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Moving the dock's parts by dragging them: a panel by its tab or icon, a
//! group by its head, a column by its bar. Each column is one drop target,
//! and the documents' backdrop and tabs share one rule: each measures what
//! the pointer is over and asks the core's layout where the part would
//! land. One mark shows that place, and letting go sends the move; the chip
//! under the pointer is the one the layout names. Targets never nest: GTK
//! hands each move to every target from the widget under the pointer up,
//! and an outer one would hide the inner one's mark and refuse its drop.
//! The dock is not rebuilt while a drag is on, so what started it stays
//! until GTK has finished with it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use photolith::{Bounds, Chip, Command, DockItem, Landing, LayoutState, Mark as Shown, Pointer};

use crate::bridge;
use crate::canvas::{narrow, rect};
use crate::icon;
use crate::metrics::GAP;
use crate::style::class;

/// The drag in progress, the mark it shows, and what waits for its end.
pub(super) struct Drag {
    carried: Cell<Option<DockItem>>,
    mark: Mark,
    /// The layout the dock was built from, which names what a drag shows
    /// and where it lands.
    layout: RefCell<Option<Arc<LayoutState>>>,
    /// Called once a drag has ended.
    settled: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Drag {
    /// A drag that shows its places with `mark`.
    pub(super) fn new(mark: Mark) -> Self {
        Self {
            carried: Cell::new(None),
            mark,
            layout: RefCell::default(),
            settled: RefCell::default(),
        }
    }

    /// Whether a drag is on.
    pub(super) fn active(&self) -> bool {
        self.carried.get().is_some()
    }

    /// Calls `settled` after every drag, once GTK is done with it.
    pub(super) fn connect_settled(&self, settled: impl Fn() + 'static) {
        self.settled.replace(Some(Rc::new(settled)));
    }

    /// Asks `layout`, which the dock was built from, what drags show and
    /// where they land.
    pub(super) fn set_layout(&self, layout: Arc<LayoutState>) {
        self.layout.replace(Some(layout));
    }

    fn end(&self) {
        self.carried.set(None);
        self.mark.show(None);
        if let Some(settled) = self.settled.borrow().clone() {
            glib::idle_add_local_once(move || settled());
        }
    }

    /// Where what is carried lands with the pointer at `x`, `y`, as `find`
    /// asks the layout.
    fn landing(
        &self,
        find: &impl Fn(&LayoutState, DockItem, f64, f64) -> Option<Landing>,
        x: f64,
        y: f64,
    ) -> Option<(DockItem, Landing)> {
        let item = self.carried.get()?;
        let layout = self.layout.borrow().clone()?;
        Some((item, find(&layout, item, x, y)?))
    }

    /// Lets a part land on `area` at the place `find` names for the pointer
    /// there, measured in the pixels of `space`, which holds `area`.
    pub(super) fn target(
        self: &Rc<Self>,
        area: &impl IsA<gtk::Widget>,
        space: &impl IsA<gtk::Widget>,
        find: impl Fn(&LayoutState, DockItem, Pointer) -> Option<Landing> + 'static,
    ) {
        let target =
            gtk::DropTarget::new(glib::BoxedAnyObject::static_type(), gdk::DragAction::MOVE);
        // weakly: the target is `area`'s, which `space` holds
        let space = space.upcast_ref::<gtk::Widget>().downgrade();
        let find = {
            let (area, space) = (area.upcast_ref::<gtk::Widget>().downgrade(), space.clone());
            Rc::new(move |layout: &LayoutState, item, x: f64, y: f64| {
                let at = graphene::Point::new(narrow(x), narrow(y));
                let at = area.upgrade()?.compute_point(&space.upgrade()?, &at)?;
                let pointer = Pointer {
                    x: f64::from(at.x()),
                    y: f64::from(at.y()),
                };
                find(layout, item, pointer)
            })
        };
        let drag = Rc::clone(self);
        target.connect_accept(move |_, _| drag.active());
        let (drag, finds) = (Rc::clone(self), Rc::clone(&find));
        target.connect_motion(move |_, x, y| {
            let found = drag.landing(&*finds, x, y);
            let shown = found.zip(space.upgrade());
            drag.mark
                .show(shown.map(|((_, landing), space)| (landing.mark, space)));
            if found.is_some() {
                gdk::DragAction::MOVE
            } else {
                gdk::DragAction::empty()
            }
        });
        let drag = Rc::clone(self);
        target.connect_leave(move |_| drag.mark.show(None));
        let drag = Rc::clone(self);
        target.connect_drop(move |_, _, x, y| {
            let Some((item, landing)) = drag.landing(&*find, x, y) else {
                return false;
            };
            drag.mark.show(None);
            bridge::send(Command::DockMove {
                item,
                to: landing.to,
            });
            true
        });
        area.add_controller(target);
    }

    /// Lets `handle` be dragged, carrying what `picked` finds under the
    /// press.
    pub(super) fn carry(
        self: &Rc<Self>,
        handle: &impl IsA<gtk::Widget>,
        picked: impl Fn(f64, f64) -> Option<DockItem> + 'static,
    ) {
        let source = gtk::DragSource::builder()
            .actions(gdk::DragAction::MOVE)
            .build();
        let drag = Rc::clone(self);
        source.connect_prepare(move |_, x, y| {
            let item = picked(x, y)?;
            drag.carried.set(Some(item));
            Some(gdk::ContentProvider::for_value(
                &glib::BoxedAnyObject::new(item).to_value(),
            ))
        });
        let drag = Rc::clone(self);
        // the default icon is a picture of the handle; the chip replaces it
        source.connect_drag_begin(move |source, started| {
            source.set_icon(None::<&gdk::Paintable>, 0, 0);
            let layout = drag.layout.borrow().clone();
            let shown = drag.carried.get().zip(layout);
            if let Some(Chip { icons, name }) = shown.and_then(|(item, layout)| layout.chip(item)) {
                let chip = chip(&icons, name.as_str());
                gtk::DragIcon::for_drag(started).set_child(Some(&chip));
                // the pointer on the first icon, whatever the chip's length;
                // measured in the drag icon, whose style gives the chip a
                // margin for its shadow
                let middle = chip.measure(gtk::Orientation::Vertical, -1).1 / 2;
                started.set_hotspot(middle, middle);
            }
        });
        let drag = Rc::clone(self);
        source.connect_drag_end(move |_, _, _| drag.end());
        handle.add_controller(source);
    }
}

/// The chip a drag shows: icons in the project's set and a name, in
/// libadwaita's dragged tab, as a panel is dragged by its tab. Inside the
/// drag icon a `tab` takes that look, its soft shadow and the room the
/// shadow needs, from the platform's stylesheet.
fn chip(icons: &[String], name: &str) -> gtk::Box {
    let chip = gtk::Box::builder().css_name("tab").spacing(GAP).build();
    for name in icons {
        chip.append(&gtk::Image::from_icon_name(&icon::named(name)));
    }
    chip.append(&gtk::Label::new(Some(name)));
    chip
}

mod imp {
    use std::cell::Cell;

    use adw::subclass::prelude::*;
    use gtk::glib;
    use photolith::Mark as Shown;

    #[derive(Default)]
    pub(crate) struct Mark {
        /// What it shows, in its own pixels.
        pub(super) shown: Cell<Option<Shown>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Mark {
        const NAME: &'static str = "PhotolithDropMark";
        type Type = super::Mark;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Mark {}

    impl WidgetImpl for Mark {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.obj().draw(snapshot);
        }
    }
}

glib::wrapper! {
    /// The one mark that shows where a dragged part would land, over
    /// everything the dock and the documents hold.
    pub(crate) struct Mark(ObjectSubclass<imp::Mark>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Mark {
    /// A mark in the accent as the stylesheet's `color`, letting the
    /// pointer through.
    pub(crate) fn new() -> Self {
        let mark: Self = glib::Object::builder()
            .property("can-target", false)
            .build();
        mark.add_css_class(class::DROP_MARK);
        mark
    }

    /// Shows the place `shown` in the pixels of `from`, or nothing.
    fn show(&self, shown: Option<(Shown, gtk::Widget)>) {
        let here = shown.and_then(|(shown, from)| {
            let moved = |bounds: Bounds| {
                let corner = graphene::Point::new(narrow(bounds.x), narrow(bounds.y));
                let corner = from.compute_point(self, &corner)?;
                Some(Bounds {
                    x: f64::from(corner.x()),
                    y: f64::from(corner.y()),
                    ..bounds
                })
            };
            match shown {
                Shown::Line { bounds } => moved(bounds).map(|bounds| Shown::Line { bounds }),
                Shown::Ring { bounds, width } => {
                    moved(bounds).map(|bounds| Shown::Ring { bounds, width })
                }
            }
        });
        if self.imp().shown.replace(here) != here {
            self.queue_draw();
        }
    }

    fn draw(&self, snapshot: &gtk::Snapshot) {
        let color = self.color();
        let rounded = |area: Bounds, radius: f64| {
            let corner = graphene::Size::new(narrow(radius), narrow(radius));
            let bounds = rect(area.x, area.y, area.width, area.height);
            gsk::RoundedRect::new(bounds, corner, corner, corner, corner)
        };
        match self.imp().shown.get() {
            Some(Shown::Line { bounds }) => {
                let radius = bounds.width.min(bounds.height) / 2.0;
                snapshot.push_rounded_clip(&rounded(bounds, radius));
                snapshot.append_color(
                    &color,
                    &rect(bounds.x, bounds.y, bounds.width, bounds.height),
                );
                snapshot.pop();
            }
            Some(Shown::Ring { bounds, width }) => {
                snapshot.append_border(&rounded(bounds, width), &[narrow(width); 4], &[color; 4]);
            }
            None => {}
        }
    }
}

impl Default for Mark {
    fn default() -> Self {
        Self::new()
    }
}
