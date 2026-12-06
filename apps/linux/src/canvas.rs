// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The canvas presenter: draws the frame the core published for one
//! document, tile by tile, at the device pixels the frame names. It does no
//! arithmetic about zoom or pan; it reports its size and draws. As a GTK
//! scrollable it lends its scroll bars the spans the core publishes and
//! sends a scroll bar's move back as a command.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use photolith::{
    Command, Covered, DocumentId, GridId, InputEvent, Modifiers, Phase, Position, ScreenTile,
    ScreenTileCoord, Scroll, ScrollSpan, ScrollUnit, StaleTile,
};

use crate::bridge;
use crate::stage::Covers;
use crate::style::class;

/// How many new textures one refresh may make; the rest wait a refresh.
/// Chosen.
const TEXTURES_PER_REFRESH: usize = 24;

/// One tile's pixels: its grid, place and version.
type TileKey = (GridId, ScreenTileCoord, u64);

mod imp {
    use std::sync::OnceLock;

    use super::{Cell, Covered, Covers, HashMap, RefCell, ScrollSpan, TileKey};
    use super::{DocumentId, gdk, glib, gsk};
    use adw::prelude::*;
    use adw::subclass::prelude::*;

    #[derive(Default)]
    pub(crate) struct Canvas {
        pub(super) document: Cell<Option<DocumentId>>,
        pub(super) textures: RefCell<HashMap<TileKey, gdk::Texture>>,
        /// The device size last sent to the core.
        pub(super) reported: Cell<Option<(u32, u32)>>,
        /// What the window's chrome covers, in logical pixels.
        pub(super) covered: Cell<Covers>,
        /// The device strips last sent to the core.
        pub(super) reported_covered: Cell<Option<Covered>>,
        /// The scroll bars' adjustments, across and down, with what each
        /// sends when moved.
        pub(super) adjustments: [RefCell<Option<(gtk::Adjustment, glib::SignalHandlerId)>>; 2],
        /// Where the view stands, across and down, as last published.
        pub(super) spans: Cell<Option<[ScrollSpan; 2]>>,
        /// Set while the adjustments follow the core, so that is not sent
        /// back as a scroll.
        pub(super) following: Cell<bool>,
        /// The glass as last drawn: the image very small and blurred,
        /// stretched over it, in the canvas's pixels.
        pub(super) glass: RefCell<Option<gsk::RenderNode>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "PhotolithCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;
        type Interfaces = (gtk::Scrollable,);

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Canvas {
        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: OnceLock<Vec<glib::ParamSpec>> = OnceLock::new();
            PROPERTIES.get_or_init(|| {
                [
                    "hadjustment",
                    "vadjustment",
                    "hscroll-policy",
                    "vscroll-policy",
                ]
                .map(glib::ParamSpecOverride::for_interface::<gtk::Scrollable>)
                .to_vec()
            })
        }

        fn set_property(&self, _id: usize, value: &glib::Value, spec: &glib::ParamSpec) {
            let adjustment = value.get::<Option<gtk::Adjustment>>().ok().flatten();
            match spec.name() {
                "hadjustment" => self.obj().take_adjustment(0, adjustment),
                "vadjustment" => self.obj().take_adjustment(1, adjustment),
                // the canvas has no size of its own to scroll by
                _ => {}
            }
        }

        fn property(&self, _id: usize, spec: &glib::ParamSpec) -> glib::Value {
            let adjustment = |axis: usize| {
                self.adjustments[axis]
                    .borrow()
                    .as_ref()
                    .map(|(adjustment, _)| adjustment.clone())
                    .to_value()
            };
            match spec.name() {
                "hadjustment" => adjustment(0),
                "vadjustment" => adjustment(1),
                _ => gtk::ScrollablePolicy::Minimum.to_value(),
            }
        }
    }

    impl WidgetImpl for Canvas {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            self.obj().report_size();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.obj().draw(snapshot);
        }
    }

    impl ScrollableImpl for Canvas {}
}

glib::wrapper! {
    /// The canvas of one document.
    pub(crate) struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

/// Device pixels for `logical` widget pixels at `scale`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rounded, positive, and a widget is far smaller than u32's range"
)]
pub(crate) fn device(logical: i32, scale: f64) -> u32 {
    let device = (f64::from(logical) * scale).round();
    if device > 0.0 { device as u32 } else { 0 }
}

/// A rectangle for GSK, which takes `f32`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "screen coordinates are far inside f32's range"
)]
pub(crate) fn rect(x: f64, y: f64, width: f64, height: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, width as f32, height as f32)
}

/// A position or scale for GSK, which takes `f32`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "positions in a window and display scales are far inside f32's range"
)]
pub(crate) fn narrow(value: f64) -> f32 {
    value as f32
}

/// A texture over the tile's own pixels, without copying them.
fn texture(tile: &ScreenTile) -> gdk::Texture {
    let stride = tile.width as usize * 4;
    gdk::MemoryTexture::new(
        i32::try_from(tile.width).unwrap_or(i32::MAX),
        i32::try_from(tile.height).unwrap_or(i32::MAX),
        gdk::MemoryFormat::R8g8b8a8Premultiplied,
        &glib::Bytes::from_owned(Arc::clone(&tile.pixels)),
        stride,
    )
    .upcast()
}

impl Canvas {
    pub(crate) fn new(document: DocumentId) -> Self {
        let canvas: Self = glib::Object::builder()
            .property("hexpand", true)
            .property("vexpand", true)
            .build();
        // around the image, the theme's surround
        canvas.add_css_class(class::CANVAS);
        // tiles reach past the view while panning; they must not draw over
        // the bars around it
        canvas.set_overflow(gtk::Overflow::Hidden);
        canvas.imp().document.set(Some(document));
        canvas.listen();
        canvas
    }

    /// Forwards drags, scrolls and pinches to the core as data, in device
    /// pixels; the core decides what they mean.
    fn listen(&self) {
        let pointer = Rc::new(Cell::new(Position { x: 0.0, y: 0.0 }));

        let motion = gtk::EventControllerMotion::new();
        let (canvas, last) = (self.downgrade(), Rc::clone(&pointer));
        motion.connect_motion(move |_, x, y| {
            if let Some(canvas) = canvas.upgrade() {
                last.set(canvas.device_position(x, y));
            }
        });
        self.add_controller(motion);

        let drag = gtk::GestureDrag::new();
        // any button; tools claim the primary one later
        drag.set_button(0);
        let start = Rc::new(Cell::new((0.0, 0.0)));
        let (canvas, from) = (self.downgrade(), Rc::clone(&start));
        drag.connect_drag_begin(move |_, x, y| {
            from.set((x, y));
            if let Some(canvas) = canvas.upgrade() {
                canvas.forward(InputEvent::Drag {
                    phase: Phase::Begin,
                    at: canvas.device_position(x, y),
                });
            }
        });
        for phase in [Phase::Update, Phase::End] {
            let (canvas, from) = (self.downgrade(), Rc::clone(&start));
            let moved = move |_: &gtk::GestureDrag, dx: f64, dy: f64| {
                let (x, y) = from.get();
                if let Some(canvas) = canvas.upgrade() {
                    canvas.forward(InputEvent::Drag {
                        phase,
                        at: canvas.device_position(x + dx, y + dy),
                    });
                }
            };
            match phase {
                Phase::Update => drag.connect_drag_update(moved),
                _ => drag.connect_drag_end(moved),
            };
        }
        self.add_controller(drag);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let canvas = self.downgrade();
        scroll.connect_scroll(move |controller, dx, dy| {
            let Some(canvas) = canvas.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let (unit, factor) = match controller.unit() {
                gdk::ScrollUnit::Wheel => (ScrollUnit::Wheel, 1.0),
                _ => (ScrollUnit::Surface, canvas.scale()),
            };
            let state = controller.current_event_state();
            canvas.forward(InputEvent::Scroll(Scroll {
                unit,
                dx: dx * factor,
                dy: dy * factor,
                at: pointer.get(),
                modifiers: Modifiers {
                    primary: state.contains(gdk::ModifierType::CONTROL_MASK),
                    shift: state.contains(gdk::ModifierType::SHIFT_MASK),
                    alt: state.contains(gdk::ModifierType::ALT_MASK),
                },
            }));
            glib::Propagation::Stop
        });
        self.add_controller(scroll);

        let pinch = gtk::GestureZoom::new();
        let pinched = |phase: Phase| {
            let canvas = self.downgrade();
            move |gesture: &gtk::GestureZoom, scale: f64| {
                let Some(canvas) = canvas.upgrade() else {
                    return;
                };
                let (x, y) = gesture.bounding_box_center().unwrap_or((0.0, 0.0));
                canvas.forward(InputEvent::Pinch {
                    phase,
                    scale,
                    center: canvas.device_position(x, y),
                });
            }
        };
        let begin = pinched(Phase::Begin);
        pinch.connect_begin(move |gesture, _| begin(gesture, 1.0));
        pinch.connect_scale_changed(pinched(Phase::Update));
        let end = pinched(Phase::End);
        pinch.connect_end(move |gesture, _| end(gesture, gesture.scale_delta()));
        self.add_controller(pinch);
    }

    /// A widget position in device pixels.
    fn device_position(&self, x: f64, y: f64) -> Position {
        let scale = self.scale();
        Position {
            x: x * scale,
            y: y * scale,
        }
    }

    fn forward(&self, event: InputEvent) {
        if let Some(document) = self.imp().document.get() {
            bridge::input(document, vec![event]);
        }
    }

    /// The surface's scale, fractional where the compositor allows it.
    fn scale(&self) -> f64 {
        self.native()
            .and_then(|native| native.surface())
            .map_or(1.0, |surface| surface.scale())
    }

    /// The canvas in a scrolled window, which gives it libadwaita's own
    /// overlay scroll bars. Its gestures stay the canvas's: the scroll
    /// bars only show and move the view.
    pub(crate) fn scrolled(&self) -> gtk::ScrolledWindow {
        let scrolled = gtk::ScrolledWindow::builder()
            .child(self)
            .accessible_role(gtk::AccessibleRole::Group)
            .kinetic_scrolling(false)
            .build();
        // the canvas never mirrors, so neither do its scroll bars: where
        // they stand, which way they run, the sides of their margins
        for part in [
            scrolled.upcast_ref::<gtk::Widget>(),
            scrolled.hscrollbar().upcast_ref(),
            scrolled.vscrollbar().upcast_ref(),
        ] {
            part.set_direction(gtk::TextDirection::Ltr);
        }
        scrolled
    }

    /// The canvas inside `scrolled`, if that holds one.
    pub(crate) fn inside(scrolled: &gtk::Widget) -> Option<Self> {
        scrolled
            .downcast_ref::<gtk::ScrolledWindow>()?
            .child()?
            .downcast()
            .ok()
    }

    /// The glass as last drawn: the image very small and blurred, stretched
    /// over it and the margin it fades into, in the canvas's pixels; none
    /// until the core has made it.
    pub(crate) fn glass(&self) -> Option<gsk::RenderNode> {
        self.imp().glass.borrow().clone()
    }

    /// Shows where the view stands, `across` and `down`, on the scroll
    /// bars.
    pub(crate) fn show_spans(&self, across: ScrollSpan, down: ScrollSpan) {
        self.imp().spans.set(Some([across, down]));
        self.follow();
    }

    /// Takes the scroll bar adjustment for `axis` (0 across, 1 down) from
    /// the scrolled window; moving it scrolls the view.
    fn take_adjustment(&self, axis: usize, adjustment: Option<gtk::Adjustment>) {
        let slot = &self.imp().adjustments[axis];
        if let Some((old, handler)) = slot.take() {
            old.disconnect(handler);
        }
        if let Some(adjustment) = adjustment {
            let canvas = self.downgrade();
            let handler = adjustment.connect_value_changed(move |_| {
                if let Some(canvas) = canvas.upgrade() {
                    canvas.scroll();
                }
            });
            slot.replace(Some((adjustment, handler)));
        }
        self.follow();
    }

    /// Brings the adjustments to the spans the core published.
    fn follow(&self) {
        let Some(spans) = self.imp().spans.get() else {
            return;
        };
        self.imp().following.set(true);
        for (slot, span) in self.imp().adjustments.iter().zip(spans) {
            if let Some((adjustment, _)) = slot.borrow().as_ref() {
                // a step is a tenth of what shows, a page all of it
                adjustment.configure(
                    span.position,
                    span.start,
                    span.end,
                    span.page / 10.0,
                    span.page,
                    span.page,
                );
            }
        }
        self.imp().following.set(false);
    }

    /// Sends where a moved scroll bar says the view should stand.
    fn scroll(&self) {
        let imp = self.imp();
        if imp.following.get() {
            return;
        }
        let value = |axis: usize| {
            imp.adjustments[axis]
                .borrow()
                .as_ref()
                .map(|(adjustment, _)| adjustment.value())
        };
        if let (Some(document), Some(across), Some(down)) = (imp.document.get(), value(0), value(1))
        {
            bridge::send(Command::ViewScroll {
                document,
                across,
                down,
            });
        }
    }

    /// Says how much of the view the window's chrome covers.
    pub(crate) fn set_covered(&self, covers: Covers) {
        self.imp().covered.set(covers);
        self.report_size();
    }

    /// Tells the core this view's size, and what the chrome covers of it,
    /// in device pixels, when either changed.
    fn report_size(&self) {
        let Some(document) = self.imp().document.get() else {
            return;
        };
        let scale = self.scale();
        let covers = self.imp().covered.get();
        let covered = Covered {
            top: device(covers.top, scale),
            bottom: device(covers.bottom, scale),
            left: device(covers.left, scale),
            right: device(covers.right, scale),
        };
        if self.imp().reported_covered.replace(Some(covered)) != Some(covered) {
            bridge::send(Command::ViewCover { document, covered });
        }
        let size = (device(self.width(), scale), device(self.height(), scale));
        if self.imp().reported.replace(Some(size)) != Some(size) {
            bridge::send(Command::ViewResize {
                document,
                width: size.0,
                height: size.1,
            });
        }
    }

    fn draw(&self, snapshot: &gtk::Snapshot) {
        // a scale change may come without a new size
        self.report_size();
        let Some(document) = self.imp().document.get() else {
            return;
        };
        let Some(Some(frame)) = bridge::read(|board| board.frame(document)) else {
            return;
        };

        // device space: undo the widget's scale, place tiles at whole device
        // pixels; exact at any scale
        let scale = narrow(self.scale());
        snapshot.save();
        snapshot.scale(1.0 / scale, 1.0 / scale);
        let mut textures = self.imp().textures.borrow_mut();
        let mut left = TEXTURES_PER_REFRESH;
        let mut waiting = false;
        let mut listed = HashSet::new();
        let mut texture_for = |key: TileKey, tile: &ScreenTile| {
            listed.insert(key);
            if let Some(texture) = textures.get(&key) {
                return Some(texture.clone());
            }
            if left == 0 {
                waiting = true;
                return None;
            }
            left -= 1;
            let texture = texture(tile);
            textures.insert(key, texture.clone());
            Some(texture)
        };
        // the current tiles' textures first, as the view waits for them;
        // then what stands in for those not made yet
        let sharp: Vec<_> = frame
            .tiles
            .iter()
            .filter_map(|tile| {
                let texture = texture_for((frame.grid, tile.coord, tile.version), &tile.tile)?;
                let area = rect(
                    f64::from(tile.position.x),
                    f64::from(tile.position.y),
                    f64::from(tile.tile.width),
                    f64::from(tile.tile.height),
                );
                Some((texture, area))
            })
            .collect();
        let mut stretched = |stale: &StaleTile| {
            let texture = texture_for((stale.grid, stale.coord, stale.version), &stale.tile)?;
            let area = &stale.area;
            Some((texture, rect(area.x, area.y, area.width, area.height)))
        };
        let standing_in: Vec<_> = frame
            .base
            .iter()
            .chain(&frame.stale)
            .filter_map(&mut stretched)
            .collect();
        // never drawn here: what shows through the chrome
        let glass = frame
            .glass
            .as_ref()
            .and_then(&mut stretched)
            .and_then(|(texture, area)| {
                let drawn = gtk::Snapshot::new();
                drawn.scale(1.0 / scale, 1.0 / scale);
                drawn.append_texture(&texture, &area);
                drawn.to_node()
            });
        // stretched, and kept to the canvas: the base, earlier grids, then
        // the current tiles over them
        let canvas = &frame.canvas;
        snapshot.push_clip(&rect(canvas.x, canvas.y, canvas.width, canvas.height));
        for (texture, area) in &standing_in {
            snapshot.append_texture(texture, area);
        }
        snapshot.pop();
        for (texture, area) in &sharp {
            snapshot.append_texture(texture, area);
        }
        snapshot.restore();
        self.imp().glass.replace(glass);
        textures.retain(|key, _| listed.contains(key));
        if waiting {
            // the rest next refresh
            let canvas = self.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(canvas) = canvas.upgrade() {
                    canvas.queue_draw();
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::device;

    #[test]
    fn device_size_rounds_to_whole_pixels() {
        assert_eq!(device(800, 1.0), 800);
        assert_eq!(device(801, 1.25), 1001);
        assert_eq!(device(3, 1.5), 5);
        assert_eq!(device(0, 2.0), 0);
        assert_eq!(device(-4, 1.0), 0);
    }
}
