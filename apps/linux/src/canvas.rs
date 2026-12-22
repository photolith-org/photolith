// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Document canvas widget: renders core frames at device pixels and exposes
//! core scroll spans via `gtk::Scrollable`.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;
use std::ops::Range;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use photolith::{
    CheckerPattern, Command, Covered, DocumentId, Filter, Frame, FrameState, GridId, InputEvent,
    Layer, Modifiers, Phase, Pinch, Position, ScreenTile, Scroll, ScrollSpan, ScrollUnit, TileKey,
};

use crate::bridge;
use crate::stage::Covers;
use crate::style::class;

/// New texture bytes a draw makes while a frame is incomplete, pacing first-draw GPU uploads.
/// Chosen: 24 tiles of 256 px.
const DRAW_BYTES: usize = 6 << 20;

/// Least checkerboard texture edge in device pixels, rounded up to square pairs. Chosen: a few
/// copies per tile.
const SQUARES_EDGE: u32 = 512;

mod imp {
    use std::sync::OnceLock;

    use super::{Cell, Covered, Covers, HashMap, RefCell, ScrollSpan, Squares, TileKey};
    use super::{DocumentId, GridId, gdk, glib, gsk};
    use adw::prelude::*;
    use adw::subclass::prelude::*;

    #[derive(Default)]
    pub(crate) struct Canvas {
        pub(super) document: Cell<Option<DocumentId>>,
        pub(super) textures: RefCell<HashMap<TileKey, gdk::Texture>>,
        /// Grids the last draw drew tiles of: never held back.
        pub(super) drawn: RefCell<Vec<GridId>>,
        /// The checkerboard texture, remade when its colors or size change.
        pub(super) checker: RefCell<Option<Squares>>,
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
        /// Since when every draw has shown the grid the view wants whole.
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

        /// A canvas out of sight, in a tab not shown, keeps no textures.
        fn unmap(&self) {
            self.parent_unmap();
            self.textures.borrow_mut().clear();
            self.drawn.borrow_mut().clear();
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

/// Wraps tile pixels without copying; an opaque format lets GSK skip blending and what it hides.
fn texture(tile: &ScreenTile) -> gdk::Texture {
    let stride = tile.width as usize * 4;
    let format = if tile.opaque {
        gdk::MemoryFormat::R8g8b8x8
    } else {
        gdk::MemoryFormat::R8g8b8a8Premultiplied
    };
    gdk::MemoryTexture::new(
        i32::try_from(tile.width).unwrap_or(i32::MAX),
        i32::try_from(tile.height).unwrap_or(i32::MAX),
        format,
        &glib::Bytes::from_owned(tile.pixels.clone()),
        stride,
    )
    .upcast()
}

/// The checkerboard in one texture, `edge` pixels a side: whole square pairs, so copies tile.
struct Squares {
    light: [u8; 3],
    dark: [u8; 3],
    square: NonZeroU32,
    edge: i32,
    texture: gdk::Texture,
}

impl Squares {
    /// `pattern`'s squares, a light one at the corner.
    fn new(pattern: &CheckerPattern) -> Self {
        let CheckerPattern {
            light,
            dark,
            square,
            ..
        } = *pattern;
        let pair = square.get().saturating_mul(2);
        let edge = SQUARES_EDGE.div_ceil(pair).saturating_mul(pair);
        let side = |at: u32| at / square.get() % 2;
        let pixels: Vec<u8> = (0..edge)
            .flat_map(|y| (0..edge).map(move |x| side(x) == side(y)))
            .flat_map(|is_light| if is_light { light } else { dark })
            .collect();
        let edge = i32::try_from(edge).unwrap_or(i32::MAX);
        let texture = gdk::MemoryTexture::new(
            edge,
            edge,
            gdk::MemoryFormat::R8g8b8,
            &glib::Bytes::from_owned(pixels),
            usize::try_from(edge).unwrap_or(0) * 3,
        )
        .upcast();
        Self {
            light,
            dark,
            square,
            edge,
            texture,
        }
    }

    /// Whether these are `pattern`'s colors and size.
    fn matches(&self, pattern: &CheckerPattern) -> bool {
        (self.light, self.dark, self.square) == (pattern.light, pattern.dark, pattern.square)
    }

    /// Lays the checkerboard over `across` by `down`, whole copies from `origin` on whole pixels,
    /// sharp at every scale.
    fn lay(
        &self,
        snapshot: &gtk::Snapshot,
        origin: (i32, i32),
        across: Range<i32>,
        down: Range<i32>,
    ) {
        if across.is_empty() || down.is_empty() {
            return;
        }
        let edge = f64::from(self.edge);
        let starts = |span: Range<i32>, origin: i32| {
            let first = origin + (span.start - origin).div_euclid(self.edge) * self.edge;
            (first..span.end).step_by(usize::try_from(self.edge).unwrap_or(1))
        };
        for y in starts(down, origin.1) {
            for x in starts(across.clone(), origin.0) {
                let copy = rect(f64::from(x), f64::from(y), edge, edge);
                snapshot.append_texture(&self.texture, &copy);
            }
        }
    }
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
        // a touchpad lift; GTK sends no scroll without motion
        let canvas = self.downgrade();
        scroll.connect_scroll_end(move |_| {
            if let Some(canvas) = canvas.upgrade() {
                canvas.forward(InputEvent::ScrollEnd);
            }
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

    /// The document the canvas shows.
    #[cfg(feature = "devtools")]
    pub(crate) fn document(&self) -> Option<DocumentId> {
        self.imp().document.get()
    }

    /// Since when every draw has shown the grid the view wants whole, if the last did.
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
        let imp = self.imp();
        let Some(document) = imp.document.get() else {
            return;
        };
        let Some(Some(frame)) = bridge::read(|board| board.frame(document)) else {
            return;
        };
        // a complete grid shows whole in one swap, which uploads it all anyway
        let budget = (frame.state != FrameState::Complete).then_some(DRAW_BYTES);
        let last = imp.drawn.take();
        let mut textures = imp.textures.borrow_mut();
        // small, and behind the chrome in every refresh: outside the budget, so the base never
        // waits for it
        if let Some(glass) = &frame.glass {
            textures
                .entry(glass.key)
                .or_insert_with(|| texture(&glass.tile));
        }
        let order = frame.order(&last, |key| textures.contains_key(key));
        let waiting = make_textures(&mut textures, &order, budget);
        let shown = frame.shown(&last, |key| textures.contains_key(key));

        // Undo GTK's logical scale so tiles land on exact device pixels.
        let scale = narrow(self.scale());
        snapshot.save();
        snapshot.scale(1.0 / scale, 1.0 / scale);
        let drawn = self.lay(snapshot, &frame, shown, &textures);
        snapshot.restore();
        imp.drawn.replace(drawn);

        // Built for the backdrop's glass effect; not drawn on the canvas itself.
        let glass = frame.glass.as_ref().and_then(|glass| {
            let texture = textures.get(&glass.key)?;
            let backdrop = gtk::Snapshot::new();
            backdrop.scale(1.0 / scale, 1.0 / scale);
            let area = &glass.area;
            backdrop.append_texture(texture, &rect(area.x, area.y, area.width, area.height));
            backdrop.to_node()
        });
        imp.glass.replace(glass);
        #[cfg(feature = "devtools")]
        {
            let sharp = frame.whole(|key| textures.contains_key(key));
            let since = imp.sharp_since.get();
            let since = sharp.then(|| since.unwrap_or_else(std::time::Instant::now));
            imp.sharp_since.set(since);
        }
        let listed: HashSet<TileKey> = frame
            .layers
            .iter()
            .flat_map(|layer| layer.tiles.iter().map(|tile| tile.key))
            .chain(frame.keep.iter().copied())
            .chain(frame.glass.as_ref().map(|glass| glass.key))
            .collect();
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

    /// Draws `layers` back to front, each tile in its clip, transparent ones over the checkerboard.
    /// Returns the grids it drew tiles of.
    fn lay(
        &self,
        snapshot: &gtk::Snapshot,
        frame: &Frame,
        layers: &[Layer],
        textures: &HashMap<TileKey, gdk::Texture>,
    ) -> Vec<GridId> {
        let scale = self.scale();
        let size = |logical: i32| i32::try_from(device(logical, scale)).unwrap_or(i32::MAX);
        let (width, height) = (size(self.width()), size(self.height()));
        let origin = (frame.checker.origin.x, frame.checker.origin.y);
        let mut checker = self.imp().checker.borrow_mut();
        let mut drawn = Vec::new();
        for layer in layers {
            for tile in &layer.tiles {
                let Some(texture) = textures.get(&tile.key) else {
                    continue;
                };
                if drawn.last() != Some(&layer.grid) {
                    drawn.push(layer.grid);
                }
                let clip = &tile.clip;
                snapshot.push_clip(&rect(
                    f64::from(clip.left()),
                    f64::from(clip.top()),
                    f64::from(clip.width()),
                    f64::from(clip.height()),
                ));
                if !tile.tile.opaque {
                    checker.take_if(|squares| !squares.matches(&frame.checker));
                    let squares = checker.get_or_insert_with(|| Squares::new(&frame.checker));
                    // in view only: a stretched tile can be far larger
                    let across = clip.left().max(0)..clip.right().min(width);
                    let down = clip.top().max(0)..clip.bottom().min(height);
                    squares.lay(snapshot, origin, across, down);
                }
                let dest = &tile.dest;
                let dest = rect(dest.x, dest.y, dest.width, dest.height);
                let filter = match layer.filter {
                    Filter::Exact => None,
                    Filter::Nearest => Some(gsk::ScalingFilter::Nearest),
                    Filter::Linear => Some(gsk::ScalingFilter::Linear),
                    Filter::Trilinear => Some(gsk::ScalingFilter::Trilinear),
                };
                match filter {
                    Some(filter) => snapshot.append_scaled_texture(texture, filter, &dest),
                    None => snapshot.append_texture(texture, &dest),
                }
                snapshot.pop();
            }
        }
        drawn
    }
}

/// Makes missing textures of `order` until `budget` bytes, at least one, or all without a budget;
/// `true` if some wait.
fn make_textures(
    textures: &mut HashMap<TileKey, gdk::Texture>,
    order: &[(TileKey, &ScreenTile)],
    budget: Option<usize>,
) -> bool {
    let mut spent = 0;
    for &(key, tile) in order {
        if textures.contains_key(&key) {
            continue;
        }
        let bytes = tile.pixels.len();
        if spent > 0 && budget.is_some_and(|budget| spent + bytes > budget) {
            return true;
        }
        spent += bytes;
        textures.insert(key, texture(tile));
    }
    false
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
