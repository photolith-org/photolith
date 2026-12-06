// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Context menu popover helper (secondary click and Menu/Shift+F10).

use adw::prelude::*;
use gtk::{gdk, glib};

const KEYS: &str = "Menu|<Shift>F10";

/// Parents `popover` to `from`, opening on secondary click in `area` or menu keys on `from`.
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
    let shown = popover.downgrade();
    click.connect_pressed(move |_, _, _, _| {
        if let Some(popover) = shown.upgrade() {
            popover.popup();
        }
    });
    area.add_controller(click);
    let shown = popover.downgrade();
    let open = gtk::CallbackAction::new(move |_, _| {
        if let Some(popover) = shown.upgrade() {
            popover.popup();
        }
        glib::Propagation::Stop
    });
    let keys = gtk::ShortcutController::new();
    let trigger = gtk::ShortcutTrigger::parse_string(KEYS);
    keys.add_shortcut(gtk::Shortcut::new(trigger, Some(open)));
    from.add_controller(keys);
    from.upcast_ref::<gtk::Widget>()
        .update_property(&[gtk::accessible::Property::HasPopup(true)]);
    // Unparent on destroy so GTK does not warn about leftover children.
    from.connect_destroy(move |_| popover.unparent());
}
