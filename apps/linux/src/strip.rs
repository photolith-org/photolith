// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Strips of buttons: the tools, a folded column's icons, a group's tabs.

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::canvas::notch;

/// A strip that scrolls when it is too long.
pub(crate) fn scrolled(
    strip: &impl IsA<gtk::Widget>,
    runs: gtk::Orientation,
) -> gtk::ScrolledWindow {
    let scrolled = gtk::ScrolledWindow::builder().child(strip).build();
    let_scroll(&scrolled, runs);
    scrolled
}

/// Lets a strip in `scrolled` scroll without a scroll bar, which would lie over its buttons; a shade
/// marks an end with more past it.
pub(crate) fn let_scroll(scrolled: &gtk::ScrolledWindow, runs: gtk::Orientation) {
    let (along, across) = (gtk::PolicyType::External, gtk::PolicyType::Never);
    let shades = if runs == gtk::Orientation::Vertical {
        scrolled.set_policy(across, along);
        ["undershoot-top", "undershoot-bottom"]
    } else {
        scrolled.set_policy(along, across);
        scrolled.add_controller(turned_wheel());
        ["undershoot-start", "undershoot-end"]
    };
    for shade in shades {
        scrolled.add_css_class(shade);
    }
    // The buttons take the focus themselves.
    scrolled.set_focusable(false);
    scrolled.set_propagate_natural_width(true);
    scrolled.set_propagate_natural_height(true);
}

/// A line between two sections of a strip, short of its sides as in a sidebar.
pub(crate) fn divider(runs: gtk::Orientation) -> gtk::Separator {
    let line = gtk::Separator::new(match runs {
        gtk::Orientation::Vertical => gtk::Orientation::Horizontal,
        _ => gtk::Orientation::Vertical,
    });
    line.add_css_class("divider");
    line
}

/// Lets a wheel that turns up and down scroll a strip that lies, as it does a tab bar.
fn turned_wheel() -> gtk::EventControllerScroll {
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    scroll.connect_scroll(|scroll, _, down| {
        let Some(strip) = scroll.widget().and_downcast::<gtk::ScrolledWindow>() else {
            return glib::Propagation::Proceed;
        };
        let step = match scroll.unit() {
            gdk::ScrollUnit::Wheel => notch(strip.width()),
            _ => 1.0,
        };
        let onward = match strip.direction() {
            gtk::TextDirection::Rtl => -1.0,
            _ => 1.0,
        };
        let place = strip.hadjustment();
        place.set_value(place.value() + down * step * onward);
        glib::Propagation::Stop
    });
    scroll
}
