// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Colors and themes as something to look at.

use gtk::prelude::*;
use gtk::{gdk, glib, graphene};
use photolith::WindowColors;

/// A picture of one sRGB color, in the shape its style `class` gives it.
pub(crate) fn tile(srgb: [u8; 3], class: &str) -> gtk::Picture {
    let texture = gdk::MemoryTexture::new(
        1,
        1,
        gdk::MemoryFormat::R8g8b8,
        &glib::Bytes::from(&srgb),
        srgb.len(),
    );
    picture(Some(&texture), class)
}

/// A small picture of the app's window in the colors of a theme, or of two side by side.
pub(crate) fn preview(windows: &[WindowColors]) -> gtk::Picture {
    /// Width and height, near those of the previews in GNOME's settings.
    const SIZE: (f32, f32) = (84.0, 60.0);

    let snapshot = gtk::Snapshot::new();
    for (window, from) in windows.iter().zip([0.0, SIZE.0 / 2.0]) {
        snapshot.push_clip(&graphene::Rect::new(from, 0.0, SIZE.0 - from, SIZE.1));
        draw(&snapshot, window, SIZE);
        snapshot.pop();
    }
    picture(snapshot.to_paintable(None).as_ref(), "preview")
}

fn picture(paintable: Option<&impl IsA<gdk::Paintable>>, class: &str) -> gtk::Picture {
    let picture = gtk::Picture::builder()
        .content_fit(gtk::ContentFit::Fill)
        .css_classes([class])
        .overflow(gtk::Overflow::Hidden)
        .build();
    picture.set_paintable(paintable);
    picture
}

/// The header with its menus, the toolbox, the names of two panels, the foot, and an image between
/// them.
fn draw(snapshot: &gtk::Snapshot, window: &WindowColors, (width, height): (f32, f32)) {
    const HEADER: f32 = 12.0;
    const FOOT: f32 = 5.0;
    const TOOLS: f32 = 8.0;
    const PANELS: f32 = 20.0;

    let fill = |[red, green, blue]: [u8; 3], alpha, (x, y), (width, height)| {
        let part = |part| f32::from(part) / 255.0;
        let color = gdk::RGBA::new(part(red), part(green), part(blue), alpha);
        snapshot.append_color(&color, &graphene::Rect::new(x, y, width, height));
    };
    let WindowColors {
        frame,
        document,
        text,
    } = *window;
    let (below, beside) = (height - HEADER - FOOT, width - PANELS);
    fill(document, 1.0, (0.0, 0.0), (width, height));
    fill(frame, 1.0, (0.0, 0.0), (width, HEADER));
    fill(frame, 1.0, (0.0, height - FOOT), (width, FOOT));
    fill(frame, 1.0, (0.0, HEADER), (TOOLS, below));
    fill(frame, 1.0, (beside, HEADER), (PANELS, below));
    fill(text, 0.6, (5.0, 5.0), (22.0, 2.0));
    let image = (beside - TOOLS - 14.0, below - 14.0);
    fill(text, 0.3, (TOOLS + 7.0, HEADER + 7.0), image);
    for y in [HEADER + 4.0, HEADER + 24.0] {
        fill(text, 0.6, (beside + 4.0, y), (12.0, 2.0));
    }
}
