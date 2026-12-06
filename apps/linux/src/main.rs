// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Linux interface: GTK 4 and libadwaita over the Photolith core. It
//! sends commands and shows what the core publishes; it decides nothing.

mod backdrop;
mod bridge;
mod canvas;
mod colors;
mod context;
#[cfg(feature = "devtools")]
mod devtools;
mod dock;
mod groups;
mod header;
mod icon;
mod menu;
mod metrics;
mod options;
mod preferences;
mod services;
mod stage;
mod status;
mod style;
mod tabs;
mod toolstrip;
mod window;

use adw::prelude::*;
use gtk::{gio, glib};

/// Also in the desktop file and the Flatpak manifest.
const APP_ID: &str = "org.photolith.editor";

fn main() -> glib::ExitCode {
    // before GTK starts, which may read the app's resource path for icons
    // only once
    let icons = gio::resources_register_include!("icons.gresource");
    // one instance: a second launch activates this one, or hands it the
    // files to open
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_startup(move |app| {
        // the system finds it by the desktop file once installed; this
        // names it before
        gtk::Window::set_default_icon_name(APP_ID);
        bridge::start(app);
        if let Err(error) = &icons {
            log::error!("the app's icons could not be loaded: {error}");
        }
    });
    app.connect_activate(bridge::activate);
    app.connect_open(|app, files, _| {
        bridge::activate(app);
        for file in files {
            bridge::open(file);
        }
    });
    app.connect_shutdown(|_| bridge::stop());
    #[cfg(feature = "devtools")]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if let Some(code) = devtools::run(&app, &args) {
            return code;
        }
    }
    app.run()
}

#[cfg(test)]
mod tests {
    use gtk::gio;

    #[test]
    fn the_icons_are_bundled_where_gtk_looks_for_them() {
        gio::resources_register_include!("icons.gresource").unwrap();
        // the app's resource base path is its ID as a path; GTK adds
        // `icons` under it to the icon theme
        let icon = gio::resources_lookup_data(
            "/org/photolith/editor/icons/scalable/actions/photolith-history-symbolic.svg",
            gio::ResourceLookupFlags::NONE,
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&icon).contains("<path d=\"M"));
        let app = gio::resources_lookup_data(
            &format!(
                "/org/photolith/editor/icons/scalable/apps/{}.svg",
                super::APP_ID
            ),
            gio::ResourceLookupFlags::NONE,
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&app).contains("<clipPath id=\"body\">"));
    }
}
