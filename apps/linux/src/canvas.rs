// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Document canvas widget: renders core frames at device pixels and exposes
//! core scroll spans via `gtk::Scrollable`.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use photolith::{
    CheckerPattern, Command, Covered, DocumentId, Filter, Frame, GridId, InputEvent, Layer,
    Modifiers, Phase, Pinch, Position, ScreenTile, Scroll, ScrollSpan, ScrollUnit, TileKey,
};

use crate::bridge;
use crate::stage::Covers;
use crate::style::class;

/// Bytes of new textures a draw makes while the view moves; the rest wait for a later draw, so no
/// refresh carries the whole viewport. Chosen: 24 tiles of 256 by 256 pixels.
const MOVING_BYTES: usize = 6 << 20;

/// Bytes of new textures a draw makes while it holds back a still view's exact grid: nothing on
/// screen changes meanwhile, so fewer and longer draws show the grid sooner. Chosen.
const STILL_BYTES: usize = 16 << 20;

mod imp {
    use std::sync::OnceLock;

    use super::{Cell, CheckerPattern, Covered, Covers, HashMap, RefCell, ScrollSpan, TileKey};
    use super::{DocumentId, GridId, gdk, glib, gsk};
    use adw::prelude::*;
    use adw::subclass::prelude::*;

    #[derive(Default)]
    pub(crate) struct Canvas {
        pub(super) document: Cell<Option<DocumentId>>,
        pub(super) textures: RefCell<HashMap<TileKey, gdk::Texture>>,
        /// The last exact grid shown: shown once every texture of it was made, then as it comes.
        pub(super) revealed: Cell<Option<GridId>>,
        /// The checkerboard's squares, and the pattern they were made for.
        pub(super) checker: RefCell<Option<(CheckerPattern, gdk::Texture)>>,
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

        /// A canvas out of sight, in a tab not shown, keeps no textures.
        fn unmap(&self) {
            self.parent_unmap();
            self.textures.borrow_mut().clear();
            self.revealed.set(None);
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

/// Wraps tile pixels without copying. An opaque tile's format says so, so GSK can skip what it
/// covers and need not blend it.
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

/// `pattern`'s two light and two dark squares, the light ones top-left and bottom-right: what the
/// checkerboard repeats.
fn checker_texture(pattern: &CheckerPattern) -> gdk::Texture {
    let CheckerPattern {
        light,
        dark,
        square,
        ..
    } = *pattern;
    let square = square.get();
    let side = square.saturating_mul(2);
    let pixels: Vec<u8> = (0..side)
        .flat_map(|y| (0..side).map(move |x| (x / square + y / square) % 2 == 0))
        .flat_map(|is_light| if is_light { light } else { dark })
        .collect();
    let side = i32::try_from(side).unwrap_or(i32::MAX);
    let stride = usize::try_from(side).unwrap_or(0) * 3;
    gdk::MemoryTexture::new(
        side,
        side,
        gdk::MemoryFormat::R8g8b8,
        &glib::Bytes::from_owned(pixels),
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
        // a touchpad's lift; GTK sends no scroll without motion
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
        let imp = self.imp();
        let Some(document) = imp.document.get() else {
            return;
        };
        let Some(Some(frame)) = bridge::read(|board| board.frame(document)) else {
            return;
        };
        let exact = frame
            .layers
            .last()
            .filter(|layer| layer.filter == Filter::Exact);
        if exact.is_none() {
            imp.revealed.set(None);
        }
        // a still view's exact grid stays hidden until all of it can be shown at once
        let staged = exact.filter(|layer| imp.revealed.get() != Some(layer.grid));
        let budget = if staged.is_some() {
            STILL_BYTES
        } else {
            MOVING_BYTES
        };
        let mut textures = imp.textures.borrow_mut();
        let waiting = make_textures(&mut textures, &frame, budget);
        let has_all = |layer: &Layer| {
            layer
                .tiles
                .iter()
                .all(|tile| textures.contains_key(&tile.key))
        };
        let shown = match staged {
            Some(layer) if frame.complete && has_all(layer) => {
                imp.revealed.set(Some(layer.grid));
                &frame.layers[..]
            }
            Some(_) => &frame.layers[..frame.layers.len() - 1],
            None => &frame.layers[..],
        };

        // Undo GTK's logical scale so tiles land on exact device pixels.
        let scale = narrow(self.scale());
        snapshot.save();
        snapshot.scale(1.0 / scale, 1.0 / scale);
        self.lay(snapshot, &frame, shown, &textures);
        snapshot.restore();

        // Built for the backdrop's glass effect; not drawn on the canvas itself.
        let glass = frame.glass.as_ref().and_then(|glass| {
            let texture = textures.get(&glass.key)?;
            let drawn = gtk::Snapshot::new();
            drawn.scale(1.0 / scale, 1.0 / scale);
            let area = &glass.area;
            drawn.append_texture(texture, &rect(area.x, area.y, area.width, area.height));
            drawn.to_node()
        });
        imp.glass.replace(glass);
        #[cfg(feature = "devtools")]
        {
            let sharp = frame.complete
                && exact
                    .is_some_and(|layer| imp.revealed.get() == Some(layer.grid) && has_all(layer));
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

    /// Draws `layers` of `frame` back to front, each tile within its clip and a transparent one
    /// over the checkerboard; a tile without a texture leaves what lies under it showing.
    fn lay(
        &self,
        snapshot: &gtk::Snapshot,
        frame: &Frame,
        layers: &[Layer],
        textures: &HashMap<TileKey, gdk::Texture>,
    ) {
        let mut checker = None;
        for layer in layers {
            for tile in &layer.tiles {
                let Some(texture) = textures.get(&tile.key) else {
                    continue;
                };
                let clip = &tile.clip;
                let clip = rect(
                    f64::from(clip.left()),
                    f64::from(clip.top()),
                    f64::from(clip.width()),
                    f64::from(clip.height()),
                );
                snapshot.push_clip(&clip);
                if !tile.tile.opaque {
                    let squares = checker.get_or_insert_with(|| self.checker(&frame.checker));
                    lay_checker(snapshot, &frame.checker, squares, &clip);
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
    }

    /// The checkerboard's squares for `pattern`, made again only when its colors or size change.
    fn checker(&self, pattern: &CheckerPattern) -> gdk::Texture {
        let same = |made: &CheckerPattern| {
            (made.light, made.dark, made.square) == (pattern.light, pattern.dark, pattern.square)
        };
        let mut checker = self.imp().checker.borrow_mut();
        if let Some((made, squares)) = checker.as_ref()
            && same(made)
        {
            return squares.clone();
        }
        let squares = checker_texture(pattern);
        checker.replace((*pattern, squares.clone()));
        squares
    }
}

/// Makes the textures `frame` lists and `textures` lacks until `budget` bytes are spent, at least
/// one: the bottom layer's first, as it covers the whole canvas, then the other layers from the
/// top down, each nearest the eye first, and the glass last. Returns whether any is left over.
fn make_textures(
    textures: &mut HashMap<TileKey, gdk::Texture>,
    frame: &Frame,
    budget: usize,
) -> bool {
    let bottom = frame.layers.first().into_iter();
    let layers = bottom.chain(frame.layers.iter().skip(1).rev());
    let tiles = layers.flat_map(|layer| layer.tiles.iter().map(|tile| (tile.key, &tile.tile)));
    let glass = frame.glass.iter().map(|glass| (glass.key, &glass.tile));
    let mut spent = 0;
    for (key, tile) in tiles.chain(glass) {
        if textures.contains_key(&key) {
            continue;
        }
        let bytes = tile.pixels.len();
        if spent > 0 && spent + bytes > budget {
            return true;
        }
        spent += bytes;
        textures.insert(key, texture(tile));
    }
    false
}

/// Lays `pattern`'s checkerboard over `clip`, its `squares` repeated from the pattern's origin.
fn lay_checker(
    snapshot: &gtk::Snapshot,
    pattern: &CheckerPattern,
    squares: &gdk::Texture,
    clip: &graphene::Rect,
) {
    let pair = f64::from(pattern.square.get()) * 2.0;
    let origin = pattern.origin;
    let cell = rect(f64::from(origin.x), f64::from(origin.y), pair, pair);
    snapshot.push_repeat(clip, Some(&cell));
    snapshot.append_texture(squares, &cell);
    snapshot.pop();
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
