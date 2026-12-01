// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Popovers that open on request: by a secondary click or the menu keys.

use adw::prelude::*;
use gtk::{gdk, glib};

/// The keys that ask for a context menu.
const KEYS: &str = "Menu|<Shift>F10";

/// Opens `popover` at `from` on a secondary click anywhere in `area`, and
/// by the menu keys while the focus is in `from`. The popover lives as long
/// as `from`.
pub(crate) fn opens(
    popover: &impl IsA<gtk::Popover>,
    from: &impl IsA<gtk::Widget>,
    area: &impl IsA<gtk::Widget>,
) {
    let popover = popover.clone().upcast::<gtk::Popover>();
    popover.set_parent(from);
    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .build();
    let shown = popover.clone();
    click.connect_pressed(move |_, _, _, _| shown.popup());
    area.add_controller(click);
    let shown = popover.clone();
    let open = gtk::CallbackAction::new(move |_, _| {
        shown.popup();
        glib::Propagation::Stop
    });
    let keys = gtk::ShortcutController::new();
    let trigger = gtk::ShortcutTrigger::parse_string(KEYS);
    keys.add_shortcut(gtk::Shortcut::new(trigger, Some(open)));
    from.add_controller(keys);
    from.upcast_ref::<gtk::Widget>()
        .update_property(&[gtk::accessible::Property::HasPopup(true)]);
    // the popover is a child only for its place
    from.connect_destroy(move |_| popover.unparent());
}
