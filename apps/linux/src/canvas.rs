// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The canvas presenter: draws the frame the core published for one
//! document, tile by tile, at the device pixels the frame names. It does no
//! arithmetic about zoom or pan; it reports its size and draws.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene};
use photolith::{
    Command, DocumentId, GridId, InputEvent, Modifiers, Phase, Position, ScreenTile,
    ScreenTileCoord, Scroll, ScrollUnit, TokenValue,
};

use crate::bridge;

/// How many new textures one refresh may make; the rest wait a refresh.
/// Chosen; K1-23 measures it.
const TEXTURES_PER_REFRESH: usize = 24;

/// One tile's pixels: its grid, place and version.
type TileKey = (GridId, ScreenTileCoord, u64);

mod imp {
    use super::{Cell, HashMap, RefCell, TileKey};
    use super::{DocumentId, gdk, glib};
    use adw::subclass::prelude::*;

    #[derive(Default)]
    pub(crate) struct Canvas {
        pub(super) document: Cell<Option<DocumentId>>,
        pub(super) textures: RefCell<HashMap<TileKey, gdk::Texture>>,
        /// The device size last sent to the core.
        pub(super) reported: Cell<Option<(u32, u32)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "PhotolithCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Canvas {}

    impl WidgetImpl for Canvas {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            self.obj().report_size();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.obj().draw(snapshot);
        }
    }
}

glib::wrapper! {
    /// The canvas of one document.
    pub(crate) struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// Device pixels for `logical` widget pixels at `scale`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rounded, positive, and a widget is far smaller than u32's range"
)]
fn device(logical: i32, scale: f64) -> u32 {
    let device = (f64::from(logical) * scale).round();
    if device > 0.0 { device as u32 } else { 0 }
}

/// A rectangle for GSK, which takes `f32`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "screen coordinates are far inside f32's range"
)]
fn rect(x: f64, y: f64, width: f64, height: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, width as f32, height as f32)
}

/// A scale for GSK, which takes `f32`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a display scale is a small number"
)]
fn narrow(scale: f64) -> f32 {
    scale as f32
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

    /// Tells the core this view's size in device pixels, when it changed.
    fn report_size(&self) {
        let Some(document) = self.imp().document.get() else {
            return;
        };
        let scale = self.scale();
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
        let bounds = rect(0.0, 0.0, f64::from(self.width()), f64::from(self.height()));
        let surround = bridge::read(|board| {
            let appearance = board.appearance().state;
            let token = appearance
                .tokens
                .iter()
                .find(|token| token.key == "canvas.surround")
                .map(|token| token.value);
            match token {
                Some(TokenValue::Color([red, green, blue, alpha])) => Some(gdk::RGBA::new(
                    f32::from(red) / 255.0,
                    f32::from(green) / 255.0,
                    f32::from(blue) / 255.0,
                    f32::from(alpha) / 255.0,
                )),
                _ => None,
            }
        });
        if let Some(Some(surround)) = surround {
            snapshot.append_color(&surround, &bounds);
        }
        let Some(Some(frame)) = bridge::read(|board| board.frame(document)) else {
            return;
        };

        // device space: undo the widget's scale, place tiles at whole device
        // pixels; exact at any scale (spike S7)
        let scale = narrow(self.scale());
        snapshot.save();
        snapshot.scale(1.0 / scale, 1.0 / scale);
        let mut textures = self.imp().textures.borrow_mut();
        let mut made = 0;
        let mut waiting = false;
        let mut listed = Vec::with_capacity(frame.tiles.len() + frame.stale.len());
        let mut texture_for = |key: TileKey, tile: &ScreenTile| {
            listed.push(key);
            if let Some(texture) = textures.get(&key) {
                return Some(texture.clone());
            }
            if made == TEXTURES_PER_REFRESH {
                waiting = true;
                return None;
            }
            made += 1;
            let texture = texture(tile);
            textures.insert(key, texture.clone());
            Some(texture)
        };
        for stale in &frame.stale {
            if let Some(texture) =
                texture_for((stale.grid, stale.coord, stale.version), &stale.tile)
            {
                let area = rect(
                    stale.area.x,
                    stale.area.y,
                    stale.area.width,
                    stale.area.height,
                );
                snapshot.append_texture(&texture, &area);
            }
        }
        for tile in &frame.tiles {
            if let Some(texture) = texture_for((frame.grid, tile.coord, tile.version), &tile.tile) {
                let area = rect(
                    f64::from(tile.position.x),
                    f64::from(tile.position.y),
                    f64::from(tile.tile.width),
                    f64::from(tile.tile.height),
                );
                snapshot.append_texture(&texture, &area);
            }
        }
        snapshot.restore();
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
