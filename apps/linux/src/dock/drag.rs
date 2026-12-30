// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dragging the dock's parts. GTK carries them; the core says where they land.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib, graphene};
use photolith::{
    Bounds, ColumnEntry, ColumnShape, Command, DockItem, DockShape, GroupShape, Landing, Mark,
    Pointer, TabGap, TabRow,
};

use super::column::Column;
use super::{Dock, groups_of, pixels};
use crate::application::{read, send};
use crate::canvas::narrow;

#[derive(Default)]
pub(super) struct Drag {
    carried: Cell<Option<DockItem>>,
    mark: gtk::Box,
    /// Where the mark is, in the pixels of the window's content.
    at: Rc<Cell<Option<gdk::Rectangle>>>,
}

/// What the pointer carries: a part of the dock, its picture, and where the pointer holds that.
struct Carried {
    item: DockItem,
    picture: (gdk::Paintable, graphene::Point),
}

impl Drag {
    pub(super) fn active(&self) -> bool {
        self.carried.get().is_some()
    }
}

/// Lets a drag that starts in `column` carry the part it began on, shown by its picture. One source
/// for the whole column: of two inside each other the outer one would win.
pub(super) fn source(dock: &Rc<Dock>, column: &Column) {
    let source = gtk::DragSource::builder()
        .actions(gdk::DragAction::MOVE)
        .build();
    source.connect_prepare(|source, x, y| {
        let column = source.widget().and_downcast::<Column>()?;
        // A press in a popover comes here too.
        let pressed = source.current_event()?.surface();
        if pressed != column.native()?.surface() {
            return None;
        }
        let (item, shown) = column.part(&column.pick(x, y, gtk::PickFlags::DEFAULT)?)?;
        let point = graphene::Point::new(narrow(x), narrow(y));
        let at = column.compute_point(&shown, &point)?;
        let carried = glib::BoxedAnyObject::new(Carried {
            item,
            picture: picture(&shown, at)?,
        });
        Some(gdk::ContentProvider::for_value(&carried.to_value()))
    });
    // Not as it is prepared: GTK can still turn the drag down, and says no more of it then.
    source.connect_drag_begin(glib::clone!(
        #[weak]
        dock,
        move |_, drag| {
            let content = drag.content().value(glib::BoxedAnyObject::static_type());
            let carried = content.ok().and_then(|value| value.get().ok());
            let Some(carried): Option<glib::BoxedAnyObject> = carried else {
                return;
            };
            let carried = carried.borrow::<Carried>();
            dock.drag.carried.set(Some(carried.item));
            // An icon set on the source would have no surface of its own, only the part's letters.
            let (picture, held) = &carried.picture;
            let icon = gtk::Picture::for_paintable(picture);
            icon.add_css_class("card");
            icon.add_css_class("carried");
            icon.set_overflow(gtk::Overflow::Hidden);
            if let Ok(place) = gtk::DragIcon::for_drag(drag).downcast::<gtk::DragIcon>() {
                place.set_child(Some(&icon));
            }
            let whole = icon.measure(gtk::Orientation::Horizontal, -1).1;
            let around = (whole - picture.intrinsic_width()) / 2;
            drag.set_hotspot(
                around + pixels(held.x().into()),
                around + pixels(held.y().into()),
            );
        }
    ));
    source.connect_drag_end(glib::clone!(
        #[weak]
        dock,
        move |_, _, _| {
            dock.drag.carried.set(None);
            dock.mark(None);
            // What changed meanwhile, once GTK is done with the source.
            glib::idle_add_local_once(glib::clone!(
                #[weak]
                dock,
                move || {
                    if let Some(layout) = read(|board| board.layout().state) {
                        dock.show(&layout);
                    }
                }
            ));
        }
    ));
    column.add_controller(source);
}

/// A picture of `shown`, of a long one only what lies around the pointer `at` it, and the pointer's
/// place in that. A whole column would hide the mark of where it lands.
fn picture(shown: &gtk::Widget, at: graphene::Point) -> Option<(gdk::Paintable, graphene::Point)> {
    /// Chosen: the width of an open column, and a few tools high.
    const MOST: (f32, f32) = (360.0, 160.0);

    // from the corner of its padding, where its picture starts
    let whole = shown.compute_bounds(shown)?;
    let at = graphene::Point::new(at.x() - whole.x(), at.y() - whole.y());
    let part = |at: f32, long: f32, most: f32| {
        let length = long.min(most);
        ((at - length / 2.0).clamp(0.0, long - length), length)
    };
    let (x, width) = part(at.x(), whole.width(), MOST.0);
    let (y, height) = part(at.y(), whole.height(), MOST.1);
    let snapshot = gtk::Snapshot::new();
    snapshot.translate(&graphene::Point::new(-x, -y));
    snapshot.push_clip(&graphene::Rect::new(x, y, width, height));
    gtk::WidgetPaintable::new(Some(shown)).snapshot(
        &snapshot,
        whole.width().into(),
        whole.height().into(),
    );
    snapshot.pop();
    let picture = snapshot.to_paintable(Some(&graphene::Size::new(width, height)))?;
    Some((picture, graphene::Point::new(at.x() - x, at.y() - y)))
}

impl Dock {
    pub(super) fn takes_drops(self: &Rc<Self>, window: &gtk::Window) {
        let mark = &self.drag.mark;
        mark.add_css_class("drop-mark");
        mark.set_visible(false);
        mark.set_can_target(false);
        self.over.add_overlay(mark);
        let at = Rc::clone(&self.drag.at);
        self.over.connect_get_child_position(move |_, _| at.get());

        // One target for the whole dock: GTK tells every target under the pointer of a move, so an
        // outer one would hide an inner one's mark. On the window, the one widget that libadwaita
        // draws no ring around while it takes a drop.
        let kind = glib::BoxedAnyObject::static_type();
        let target = gtk::DropTarget::new(kind, gdk::DragAction::MOVE);
        target.connect_accept(glib::clone!(
            #[weak(rename_to = dock)]
            self,
            #[upgrade_or]
            false,
            move |_, _| dock.drag.active()
        ));
        let over = glib::clone!(
            #[weak(rename_to = dock)]
            self,
            #[upgrade_or]
            gdk::DragAction::empty(),
            move |target: &gtk::DropTarget, x, y| {
                let landing = dock.landing(target, x, y);
                dock.mark(landing.map(|(_, landing)| landing.mark));
                if landing.is_some() {
                    gdk::DragAction::MOVE
                } else {
                    gdk::DragAction::empty()
                }
            }
        );
        target.connect_enter(over.clone());
        target.connect_motion(over);
        target.connect_leave(glib::clone!(
            #[weak(rename_to = dock)]
            self,
            move |_| dock.mark(None)
        ));
        target.connect_drop(glib::clone!(
            #[weak(rename_to = dock)]
            self,
            #[upgrade_or]
            false,
            move |target, _, x, y| {
                let landing = dock.landing(target, x, y);
                if let Some((item, Landing { to, .. })) = landing {
                    send(Command::DockMove { item, to });
                }
                landing.is_some()
            }
        ));
        window.add_controller(target);
    }

    /// Where the part that is carried lands from `x` and `y` in the widget of `target`, if that is
    /// over the dock.
    fn landing(&self, target: &gtk::DropTarget, x: f64, y: f64) -> Option<(DockItem, Landing)> {
        let item = self.drag.carried.get()?;
        let at = graphene::Point::new(narrow(x), narrow(y));
        let at = target.widget()?.compute_point(&self.area, &at)?;
        let (x, y) = (f64::from(at.x()), f64::from(at.y()));
        if !self.area.contains(x, y) {
            return None;
        }
        let at = Pointer {
            x: self.turned(x, 0.0),
            y,
        };
        let landing = self.layout.borrow().landing(item, &self.shape()?, at)?;
        Some((item, landing))
    }

    /// The dock as the core counts it.
    fn shape(&self) -> Option<DockShape> {
        let layout = self.layout.borrow();
        let sides = [&layout.start, &layout.end, &layout.top, &layout.bottom];
        let columns = sides
            .into_iter()
            .flatten()
            .map(|entry| self.column_shape(entry));
        Some(DockShape {
            documents: self.bounds(self.documents().upcast_ref())?,
            columns: columns.collect::<Option<_>>()?,
        })
    }

    fn column_shape(&self, entry: &ColumnEntry) -> Option<ColumnShape> {
        let columns = self.columns.borrow();
        let column = columns.get(&entry.id)?;
        let mut groups = Vec::new();
        for (group, widget) in column.icon_groups() {
            groups.push(GroupShape {
                group,
                bounds: self.bounds(&widget)?,
                tabs: None,
            });
        }
        if groups.is_empty() {
            for entry in groups_of(entry) {
                let group = self.groups.borrow().get(&entry.id)?.clone();
                let (row, gaps) = group.row(self.area.upcast_ref())?;
                let gaps = gaps.into_iter().map(|gap| TabGap {
                    x: self.turned(gap.x, 0.0),
                    ..gap
                });
                groups.push(GroupShape {
                    group: entry.id,
                    bounds: self.bounds(group.upcast_ref())?,
                    tabs: Some(TabRow {
                        bounds: self.counted(&row),
                        gaps: gaps.collect(),
                    }),
                });
            }
        }
        Some(ColumnShape {
            column: entry.id,
            bounds: self.bounds(column.upcast_ref())?,
            groups,
        })
    }

    fn bounds(&self, widget: &gtk::Widget) -> Option<Bounds> {
        Some(self.counted(&widget.compute_bounds(&self.area)?))
    }

    fn counted(&self, bounds: &graphene::Rect) -> Bounds {
        let width = f64::from(bounds.width());
        Bounds {
            x: self.turned(f64::from(bounds.x()), width),
            y: f64::from(bounds.y()),
            width,
            height: f64::from(bounds.height()),
        }
    }

    /// Turns the place of something `width` wide from GTK's count, from the left, to the core's,
    /// from the side where reading starts, and back.
    fn turned(&self, x: f64, width: f64) -> f64 {
        match self.area.direction() {
            gtk::TextDirection::Rtl => f64::from(self.area.width()) - x - width,
            _ => x,
        }
    }

    fn mark(&self, mark: Option<Mark>) {
        let shown = &self.drag.mark;
        let kind = match mark {
            Some(Mark::Group { .. }) => "group",
            _ => "line",
        };
        shown.set_css_classes(&["drop-mark", kind]);
        // before it is measured: what is hidden has no size
        shown.set_visible(mark.is_some());
        let (across, down) = (self.area.width(), self.area.height());
        // whole, at the window's edge too
        let within = |at: f64, long: f64, whole| at.min(f64::from(whole) - long).max(0.0);
        let corner = graphene::Point::zero();
        let corner = self.area.compute_point(&self.over, &corner);
        let corner = corner.unwrap_or(graphene::Point::zero());
        let place = |x: f64, y: f64, width: f64, height: f64| {
            let x = within(self.turned(x, width), width, across) + f64::from(corner.x());
            let y = within(y, height, down) + f64::from(corner.y());
            let [x, y, width, height] = [x, y, width, height].map(pixels);
            gdk::Rectangle::new(x, y, width, height)
        };
        let thick = |runs| f64::from(shown.measure(runs, -1).0);
        let at = mark.map(|mark| match mark {
            Mark::Line { from, to } if from.x.total_cmp(&to.x).is_eq() => {
                let thick = thick(gtk::Orientation::Horizontal);
                place(from.x - thick / 2.0, from.y, thick, to.y - from.y)
            }
            Mark::Line { from, to } => {
                let thick = thick(gtk::Orientation::Vertical);
                place(from.x, from.y - thick / 2.0, to.x - from.x, thick)
            }
            Mark::Group { bounds } => place(bounds.x, bounds.y, bounds.width, bounds.height),
        });
        if self.drag.at.replace(at) != at {
            shown.queue_resize();
        }
    }
}
