// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Linux interface: GTK 4 and libadwaita over the Photolith core. It
//! sends commands and shows what the core publishes; it decides nothing.

mod bridge;
mod canvas;
#[cfg(feature = "devtools")]
mod devtools;
mod menu;
mod services;
mod status;
mod window;

use adw::prelude::*;
use gtk::glib;

/// Also in the desktop file and the Flatpak manifest.
const APP_ID: &str = "org.photolith.editor";

fn main() -> glib::ExitCode {
    // one instance: a second launch activates this one
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(bridge::start);
    app.connect_activate(bridge::activate);
    app.connect_shutdown(|_| bridge::stop());
    #[cfg(feature = "devtools")]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        match devtools::Screenshot::from_args(&args) {
            Ok(Some(shot)) => return shot.run(&app),
            Ok(None) => {}
            Err(problem) => {
                log::error!("{problem}");
                return glib::ExitCode::FAILURE;
            }
        }
    }
    app.run()
}
