// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The canvas: draws the core's frames on the display's own pixels, and forwards what the pointer
//! does.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;
use std::ops::Range;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use photolith::{
    CheckerPattern, Command, DocumentId, Filter, Frame, FrameState, GridId, InputEvent, Layer,
    Phase, Pinch, Position, ScreenTile, Scroll, ScrollSpan, ScrollUnit, TileKey,
};

use crate::application::{input, read, send};
use crate::keys::modifiers;

/// While the canvas has the keyboard because Tab brought it there. `:focus-visible` would also come
/// at a bare Alt, which zooms with the wheel, and with every document that a key opens.
const KEYBOARD_FOCUS: &str = "keyboard-focus";

/// New texture bytes a draw makes while a frame is incomplete, pacing first-draw GPU uploads.
/// Chosen: 24 tiles of 256 px.
const DRAW_BYTES: usize = 6 << 20;

/// Least checkerboard texture edge in device pixels, rounded up to square pairs. Chosen: a few
/// copies per tile.
const SQUARES_EDGE: u32 = 512;

mod imp {
    use std::sync::OnceLock;

    use super::{Cell, HashMap, KEYBOARD_FOCUS, RefCell, ScrollSpan, Squares, TileKey};
    use super::{DocumentId, GridId, gdk, glib};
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
        /// Width and height in device pixels and the display's scale, as last reported.
        pub(super) reported: Cell<Option<(u32, u32, f64)>>,
        pub(super) adjustments: [RefCell<Option<(gtk::Adjustment, glib::SignalHandlerId)>>; 2],
        pub(super) spans: Cell<Option<[ScrollSpan; 2]>>,
        /// Keeps core-driven adjustment updates from echoing back as `ViewScroll`.
        pub(super) following: Cell<bool>,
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
            class.set_css_name("canvas");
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

        /// Tab and Shift+Tab bring the keyboard here and take it away; the arrow keys are the
        /// document's.
        fn focus(&self, direction: gtk::DirectionType) -> bool {
            let tab = matches!(
                direction,
                gtk::DirectionType::TabForward | gtk::DirectionType::TabBackward
            );
            if self.obj().is_focus() && !tab {
                return true;
            }
            let taken = self.parent_focus(direction);
            if taken && tab {
                self.obj().add_css_class(KEYBOARD_FOCUS);
            }
            taken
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
pub(crate) fn whole(length: f64) -> u32 {
    if length > 0.0 {
        length.round() as u32
    } else {
        0
    }
}

/// How far one notch of the wheel scrolls a view `length` long: GTK's step for its own views
/// (`get_wheel_detent_scroll_step` in `gtkscrolledwindow.c`).
pub(crate) fn notch(length: i32) -> f64 {
    f64::from(length).powf(2.0 / 3.0)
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
        // Clip tiles that extend past the viewport while panning.
        canvas.set_overflow(gtk::Overflow::Hidden);
        canvas.imp().document.set(Some(document));
        canvas.listen();
        canvas
    }

    fn listen(&self) {
        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(glib::clone!(
            #[weak(rename_to = canvas)]
            self,
            move |_| canvas.hide_focus()
        ));
        self.add_controller(focus);
        self.listen_to_drags();
        self.listen_to_scrolling();
        self.listen_to_pinches();
    }

    pub(crate) fn hide_focus(&self) {
        self.remove_css_class(KEYBOARD_FOCUS);
    }

    fn listen_to_drags(&self) {
        let drag = gtk::GestureDrag::new();
        // Accept all buttons; tools claim primary input later.
        drag.set_button(0);
        let start = Rc::new(Cell::new((0.0, 0.0)));
        let (canvas, from) = (self.downgrade(), Rc::clone(&start));
        drag.connect_drag_begin(move |_, x, y| {
            from.set((x, y));
            if let Some(canvas) = canvas.upgrade() {
                canvas.grab_focus();
                canvas.hide_focus();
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
    }

    fn listen_to_scrolling(&self) {
        let pointer = Rc::new(Cell::new(Position { x: 0.0, y: 0.0 }));
        let motion = gtk::EventControllerMotion::new();
        let (canvas, last) = (self.downgrade(), Rc::clone(&pointer));
        motion.connect_motion(move |_, x, y| {
            if let Some(canvas) = canvas.upgrade() {
                last.set(canvas.device_position(x, y));
            }
        });
        self.add_controller(motion);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let canvas = self.downgrade();
        scroll.connect_scroll(move |controller, dx, dy| {
            let Some(canvas) = canvas.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let scale = canvas.scale();
            let (unit, factor) = match controller.unit() {
                gdk::ScrollUnit::Wheel => {
                    let across = notch(canvas.width()) * scale;
                    let down = notch(canvas.height()) * scale;
                    (ScrollUnit::Wheel { across, down }, 1.0)
                }
                _ => (ScrollUnit::Surface, scale),
            };
            canvas.forward(InputEvent::Scroll(Scroll {
                unit,
                dx: dx * factor,
                dy: dy * factor,
                at: pointer.get(),
                modifiers: modifiers(controller.current_event_state()),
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
    }

    fn listen_to_pinches(&self) {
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

    fn device_position(&self, x: f64, y: f64) -> Position {
        let scale = self.scale();
        let past = self.past_a_pixel();
        Position {
            x: x * scale + past.x,
            y: y * scale + past.y,
        }
    }

    /// How far the canvas's corner lies past the nearest device pixel, in device pixels: at a
    /// fractional scale a widget can start between two.
    fn past_a_pixel(&self) -> Position {
        let corner = self.native().and_then(|native| {
            let corner = self.compute_point(&native, &graphene::Point::zero())?;
            let (x, y) = native.surface_transform();
            Some((x + f64::from(corner.x()), y + f64::from(corner.y())))
        });
        let (x, y) = corner.unwrap_or_default();
        let past = |at: f64| {
            let device = at * self.scale();
            device - device.round()
        };
        Position {
            x: past(x),
            y: past(y),
        }
    }

    fn forward(&self, event: InputEvent) {
        if let Some(document) = self.imp().document.get() {
            input(document, event);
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

    /// The document the canvas shows.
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
            send(Command::ViewScroll {
                document,
                across,
                down,
            });
        }
    }

    fn report_size(&self) {
        let Some(document) = self.imp().document.get() else {
            return;
        };
        let (scale, past) = (self.scale(), self.past_a_pixel());
        // to the last device pixel the canvas reaches into
        let reach = |logical: i32, past: f64| whole((f64::from(logical) * scale + past).ceil());
        let (width, height) = (reach(self.width(), past.x), reach(self.height(), past.y));
        let size = Some((width, height, scale));
        if self.imp().reported.replace(size) != size {
            send(Command::ViewResize {
                document,
                width,
                height,
                scale,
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
        let Some(Some(frame)) = read(|board| board.frame(document)) else {
            return;
        };
        // a complete grid shows whole in one swap, which uploads it all anyway
        let budget = (frame.state != FrameState::Complete).then_some(DRAW_BYTES);
        let last = imp.drawn.take();
        let mut textures = imp.textures.borrow_mut();
        let order = frame.order(&last, |key| textures.contains_key(key));
        let waiting = make_textures(&mut textures, &order, budget);
        let shown = frame.shown(&last, |key| textures.contains_key(key));

        // Undo GTK's logical scale, and start on a whole device pixel, so tiles land on them.
        let (scale, past) = (self.scale(), self.past_a_pixel());
        snapshot.save();
        snapshot.translate(&graphene::Point::new(
            narrow(-past.x / scale),
            narrow(-past.y / scale),
        ));
        snapshot.scale(narrow(1.0 / scale), narrow(1.0 / scale));
        let drawn = self.lay(snapshot, &frame, shown, &textures);
        snapshot.restore();
        imp.drawn.replace(drawn);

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
        let (width, height, _) = self.imp().reported.get().unwrap_or_default();
        let [width, height] = [width, height].map(|side| i32::try_from(side).unwrap_or(i32::MAX));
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
    use super::whole;

    #[test]
    fn a_length_is_rounded_to_whole_pixels_and_never_negative() {
        for (length, pixels) in [(800.0, 800), (1001.25, 1001), (4.5, 5), (-4.0, 0)] {
            assert_eq!(whole(length), pixels, "{length}");
        }
    }
}
