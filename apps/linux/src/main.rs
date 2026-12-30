// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Photolith on Linux, with GTK 4 and libadwaita.

mod application;
mod canvas;
mod color;
#[cfg(feature = "devtools")]
mod devtools;
mod dock;
mod documents;
mod icon;
mod keys;
mod menu;
mod preferences;
mod services;
mod status;
mod strip;
mod theme;
mod tools;
mod window;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::application::Application;

fn main() -> glib::ExitCode {
    // Before GTK starts, as its icon theme may read the resource paths only once.
    let resources = [
        gio::resources_register_include!("icons.gresource"),
        gio::resources_register_include!("ui.gresource"),
    ];
    let app = Application::new();
    app.connect_startup(move |_| {
        for error in resources.iter().filter_map(|loaded| loaded.as_ref().err()) {
            log::error!("the app's resources could not be loaded: {error}");
        }
    });
    #[cfg(feature = "devtools")]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if let Some(code) = devtools::run(app.upcast_ref(), &args) {
            return code;
        }
    }
    app.run()
}

#[cfg(test)]
mod tests {
    use gtk::gio;

    use crate::application::APP_ID;

    #[test]
    fn the_resources_are_bundled_where_the_toolkit_looks_for_them() {
        gio::resources_register_include!("icons.gresource").unwrap();
        gio::resources_register_include!("ui.gresource").unwrap();
        let read = |path: &str| {
            let path = format!("/org/photolith/editor/{path}");
            let data = gio::resources_lookup_data(&path, gio::ResourceLookupFlags::NONE).unwrap();
            String::from_utf8_lossy(&data).into_owned()
        };
        let icon = "icons/scalable/actions/photolith-history-symbolic.svg";
        assert!(read(icon).contains("<path d=\"M"));
        let app = format!("icons/scalable/apps/{APP_ID}.svg");
        assert!(read(&app).contains("<clipPath id=\"body\">"));
        assert!(read("style.css").contains("canvas"));
        for template in [
            "window",
            "dock-column",
            "dock-group",
            "documents",
            "status-bar",
            "preferences",
        ] {
            assert!(read(&format!("ui/{template}.ui")).contains("<template class="));
        }
    }
}
