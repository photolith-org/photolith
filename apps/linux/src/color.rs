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

/// A small window in the colors of a theme, or of two side by side.
pub(crate) fn preview(windows: &[WindowColors]) -> gtk::Picture {
    /// Five fit in a row of the preferences.
    const SIZE: (f32, f32) = (88.0, 66.0);

    let snapshot = gtk::Snapshot::new();
    // Each in its own part: one under another would show through the round corners.
    let part = if windows.len() > 1 {
        SIZE.0 / 2.0
    } else {
        SIZE.0
    };
    for (&window, from) in windows.iter().zip([0.0, part]) {
        snapshot.push_clip(&graphene::Rect::new(from, 0.0, part, SIZE.1));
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

/// The document in a frame of a header and a side panel.
fn draw(snapshot: &gtk::Snapshot, window: WindowColors, (width, height): (f32, f32)) {
    const HEADER: f32 = 13.0;
    const PANEL: f32 = 26.0;

    let fill = |[red, green, blue]: [u8; 3], (x, y), (width, height)| {
        let part = |part| f32::from(part) / 255.0;
        let color = gdk::RGBA::new(part(red), part(green), part(blue), 1.0);
        snapshot.append_color(&color, &graphene::Rect::new(x, y, width, height));
    };
    let start = match gtk::Widget::default_direction() {
        gtk::TextDirection::Rtl => PANEL,
        _ => 0.0,
    };
    fill(window.frame, (0.0, 0.0), (width, height));
    fill(
        window.document,
        (start, HEADER),
        (width - PANEL, height - HEADER),
    );
}
