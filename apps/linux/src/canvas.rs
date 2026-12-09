// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Document canvas widget: renders core frames at device pixels and exposes
//! core scroll spans via `gtk::Scrollable`.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use photolith::{
    Command, Covered, DocumentId, GridId, InputEvent, Modifiers, Phase, Pinch, Position,
    ScreenTile, ScreenTileCoord, Scroll, ScrollSpan, ScrollUnit, StaleTile,
};

use crate::bridge;
use crate::stage::Covers;
use crate::style::class;

/// New textures per draw; the rest wait for the next draw. Chosen.
const TEXTURES_PER_REFRESH: usize = 24;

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
        pub(super) reported: Cell<Option<(u32, u32)>>,
        /// Chrome insets in logical pixels.
        pub(super) covered: Cell<Covers>,
        pub(super) reported_covered: Cell<Option<Covered>>,
        pub(super) adjustments: [RefCell<Option<(gtk::Adjustment, glib::SignalHandlerId)>>; 2],
        pub(super) spans: Cell<Option<[ScrollSpan; 2]>>,
        /// Keeps core-driven adjustment updates from echoing back as `ViewScroll`.
        pub(super) following: Cell<bool>,
        /// Pre-blurred canvas node for translucent chrome.
        pub(super) glass: RefCell<Option<gsk::RenderNode>>,
        /// The widget the focus ring is drawn on, as the chrome covers the canvas's own edges.
        pub(super) ring: RefCell<Option<gtk::Widget>>,
        /// Whether a key was down when the focus came, with no press on the canvas since and no
        /// fading of the visible focus.
        pub(super) keyed: Cell<bool>,
        /// Since when every draw has shown a complete frame with every tile it lists.
        #[cfg(feature = "devtools")]
        pub(super) sharp_since: Cell<Option<std::time::Instant>>,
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
                // Scroll policies are unused; the canvas has no intrinsic size.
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

        fn state_flags_changed(&self, previous: &gtk::StateFlags) {
            self.parent_state_flags_changed(previous);
            let now = self.obj().state_flags();
            let faded = previous.contains(gtk::StateFlags::FOCUS_VISIBLE)
                && !now.contains(gtk::StateFlags::FOCUS_VISIBLE)
                && now.contains(gtk::StateFlags::FOCUSED);
            if faded {
                // GTK's timer hid the focus; a bare Alt or a shortcut would show it again.
                self.keyed.set(false);
            }
            self.obj().show_ring();
        }

        /// Keeps the arrow keys for the document: only Tab and Shift+Tab move the focus out.
        fn focus(&self, direction: gtk::DirectionType) -> bool {
            let leaving = matches!(
                direction,
                gtk::DirectionType::TabForward | gtk::DirectionType::TabBackward
            );
            if self.obj().is_focus() && !leaving {
                return true;
            }
            self.parent_focus(direction)
        }
    }

    impl ScrollableImpl for Canvas {}
}

glib::wrapper! {
    pub(crate) struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rounded, positive, and a widget is far smaller than u32's range"
)]
pub(crate) fn device(logical: i32, scale: f64) -> u32 {
    let device = (f64::from(logical) * scale).round();
    if device > 0.0 { device as u32 } else { 0 }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "screen coordinates are far inside f32's range"
)]
pub(crate) fn rect(x: f64, y: f64, width: f64, height: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, width as f32, height as f32)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "positions in a window and display scales are far inside f32's range"
)]
pub(crate) fn narrow(value: f64) -> f32 {
    value as f32
}

/// Wraps tile pixels without copying via Arc ownership.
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
            .property("focusable", true)
            .build();
        canvas.add_css_class(class::CANVAS);
        // Clip tiles that extend past the viewport while panning.
        canvas.set_overflow(gtk::Overflow::Hidden);
        canvas.imp().document.set(Some(document));
        canvas.listen();
        canvas
    }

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
        // Accept all buttons; tools claim primary input later.
        drag.set_button(0);
        let start = Rc::new(Cell::new((0.0, 0.0)));
        let (canvas, from) = (self.downgrade(), Rc::clone(&start));
        drag.connect_drag_begin(move |_, x, y| {
            from.set((x, y));
            if let Some(canvas) = canvas.upgrade() {
                canvas.grab_focus();
                canvas.set_keyed(false);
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
        let canvas = self.downgrade();
        pinch.connect_scale_changed(move |gesture, scale| {
            let Some(canvas) = canvas.upgrade() else {
                return;
            };
            let (x, y) = gesture.bounding_box_center().unwrap_or((0.0, 0.0));
            canvas.forward(InputEvent::Pinch(Pinch::Update {
                scale,
                center: canvas.device_position(x, y),
            }));
        });
        let sends = |step: Pinch| {
            let canvas = self.downgrade();
            move |_: &gtk::GestureZoom, _: Option<&gdk::EventSequence>| {
                if let Some(canvas) = canvas.upgrade() {
                    canvas.forward(InputEvent::Pinch(step));
                }
            }
        };
        pinch.connect_begin(sends(Pinch::Begin));
        pinch.connect_end(sends(Pinch::End));
        self.add_controller(pinch);
    }

    /// Draws the focus ring on `around` from now on, or nowhere.
    pub(crate) fn ring_on(&self, around: Option<&gtk::Widget>) {
        if let Some(old) = self.imp().ring.replace(around.cloned()) {
            old.remove_css_class(class::FOCUSED);
        }
        self.show_ring();
    }

    /// Records whether a key brought the focus here: the ring is for moves from the keyboard.
    pub(crate) fn set_keyed(&self, keyed: bool) {
        self.imp().keyed.set(keyed);
        self.show_ring();
    }

    /// Rings the canvas while it has visible focus that a key brought. GTK also shows the focus
    /// for a bare Alt and when keys pressed together are let go, which here is work on the document.
    fn show_ring(&self) {
        let Some(around) = self.imp().ring.borrow().clone() else {
            return;
        };
        let visible = gtk::StateFlags::FOCUSED | gtk::StateFlags::FOCUS_VISIBLE;
        if self.imp().keyed.get() && self.state_flags().contains(visible) {
            around.add_css_class(class::FOCUSED);
        } else {
            around.remove_css_class(class::FOCUSED);
        }
    }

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

    fn scale(&self) -> f64 {
        self.native()
            .and_then(|native| native.surface())
            .map_or(1.0, |surface| surface.scale())
    }

    pub(crate) fn scrolled(&self) -> gtk::ScrolledWindow {
        // Never focused itself: a document tab's click would focus it instead of the canvas.
        let scrolled = gtk::ScrolledWindow::builder()
            .child(self)
            .focusable(false)
            .kinetic_scrolling(false)
            .build();
        // Its key bindings would scroll the canvas by GTK's rules; the core decides what a key
        // does, so the key goes on to the window unhandled.
        scrolled.connect_scroll_child(|scrolled, _, _| {
            scrolled.stop_signal_emission_by_name("scroll-child");
            false
        });
        // Keep the canvas and its scrollbars LTR regardless of UI text direction.
        for part in [
            scrolled.upcast_ref::<gtk::Widget>(),
            scrolled.hscrollbar().upcast_ref(),
            scrolled.vscrollbar().upcast_ref(),
        ] {
            part.set_direction(gtk::TextDirection::Ltr);
        }
        scrolled
    }

    pub(crate) fn inside(scrolled: &gtk::Widget) -> Option<Self> {
        scrolled
            .downcast_ref::<gtk::ScrolledWindow>()?
            .child()?
            .downcast()
            .ok()
    }

    pub(crate) fn glass(&self) -> Option<gsk::RenderNode> {
        self.imp().glass.borrow().clone()
    }

    #[cfg(feature = "devtools")]
    pub(crate) fn document(&self) -> Option<DocumentId> {
        self.imp().document.get()
    }

    /// Since when every draw has shown a complete frame with every tile it lists, if the last did.
    #[cfg(feature = "devtools")]
    pub(crate) fn sharp_since(&self) -> Option<std::time::Instant> {
        self.imp().sharp_since.get()
    }

    pub(crate) fn show_spans(&self, across: ScrollSpan, down: ScrollSpan) {
        self.imp().spans.set(Some([across, down]));
        self.follow();
    }

    /// `axis`: 0 = horizontal, 1 = vertical.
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

    fn follow(&self) {
        let Some(spans) = self.imp().spans.get() else {
            return;
        };
        self.imp().following.set(true);
        for (slot, span) in self.imp().adjustments.iter().zip(spans) {
            if let Some((adjustment, _)) = slot.borrow().as_ref() {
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

    pub(crate) fn set_covered(&self, covers: Covers) {
        self.imp().covered.set(covers);
        self.report_size();
    }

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
        // Scale factor changes can arrive without a size_allocate.
        self.report_size();
        let Some(document) = self.imp().document.get() else {
            return;
        };
        let Some(Some(frame)) = bridge::read(|board| board.frame(document)) else {
            return;
        };

        // Undo GTK's logical scale so tiles land on exact device pixels.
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
        // Prioritize current-grid tiles against the per-refresh upload budget.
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
        // Built for the backdrop's glass effect; not drawn on the canvas itself.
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
        // Clip base/stale stand-ins to the canvas bounds, then draw sharp tiles on top.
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
        #[cfg(feature = "devtools")]
        {
            let whole = frame.complete && sharp.len() == frame.tiles.len();
            let since = self.imp().sharp_since.get();
            let since = whole.then(|| since.unwrap_or_else(std::time::Instant::now));
            self.imp().sharp_since.set(since);
        }
        self.imp().glass.replace(glass);
        textures.retain(|key, _| listed.contains(key));
        if waiting {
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
