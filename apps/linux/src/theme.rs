// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The theme and the accent, as values of libadwaita's color variables.
//!
//! The core's colors go in as they are: the surfaces as `--theme-*`, from which `data/theme.css`
//! makes libadwaita's, the accent and the statuses under libadwaita's own names.
//!
//! Under a theme of the app's no other color shows, while the style of the desktop stays. A user's
//! own stylesheet can set those variables for any widget, or paint one without them. So above it lie
//! the color rules of libadwaita's stylesheet once more, with variables of names it does not know,
//! then what it says of which parts are filled ([`sheet::style_of`]), then the app's own stylesheet.

mod sheet;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt::Write as _;

use gtk::{gdk, gio, glib};
use photolith::{AppearanceState, Mode, TokenValue};

/// libadwaita's variables for the core's colors that go by the same name there.
const NAMED: [(&str, &[&str]); 12] = [
    ("accent.background", &["--accent-bg-color"]),
    ("accent.foreground", &["--accent-fg-color"]),
    ("accent.text", &["--accent-color"]),
    ("status.success.background", &["--success-bg-color"]),
    ("status.success.foreground", &["--success-fg-color"]),
    ("status.success.text", &["--success-color"]),
    ("status.warning.background", &["--warning-bg-color"]),
    ("status.warning.foreground", &["--warning-fg-color"]),
    ("status.warning.text", &["--warning-color"]),
    (
        "status.error.background",
        &["--error-bg-color", "--destructive-bg-color"],
    ),
    (
        "status.error.foreground",
        &["--error-fg-color", "--destructive-fg-color"],
    ),
    (
        "status.error.text",
        &["--error-color", "--destructive-color"],
    ),
];

const DERIVED: &str = include_str!("../data/theme.css");
const STYLE: &str = include_str!("../data/style.css");

/// The folder of libadwaita's stylesheet and its pictures, in its library.
const STOCK: &str = "/org/gnome/Adwaita/styles/";

/// What every variable's name starts with under a theme of the app's.
const PRIVATE: &str = "--photolith-";

/// The accent the system has, under a theme of the app's: the one thing taken from below.
const SYSTEM_ACCENT: &str = "\
:root {
  --photolith-accent-bg-color: var(--accent-bg-color);
  --photolith-accent-fg-color: var(--accent-fg-color);
  --photolith-accent-color: var(--accent-color);
}
";

/// The stylesheets that color the app. They lie above the user's own, or that would replace the
/// theme's colors.
pub(crate) struct Theme {
    stock: gtk::CssProvider,
    style: gtk::CssProvider,
    own: gtk::CssProvider,
    /// The user's stylesheet.
    users: String,
    /// Whether the theme is one of the app's.
    paints: Cell<bool>,
}

impl Theme {
    pub(crate) fn new(display: &gdk::Display) -> Self {
        let theme = Self {
            stock: gtk::CssProvider::new(),
            style: gtk::CssProvider::new(),
            own: gtk::CssProvider::new(),
            users: users(),
            paints: Cell::new(false),
        };
        for (above, provider) in (1..).zip(theme.providers()) {
            let priority = gtk::STYLE_PROVIDER_PRIORITY_USER + above;
            gtk::style_context_add_provider_for_display(display, provider, priority);
        }
        theme
    }

    /// From the lowest to the highest.
    fn providers(&self) -> [&gtk::CssProvider; 3] {
        [&self.stock, &self.style, &self.own]
    }

    pub(crate) fn apply(&self, state: &AppearanceState) {
        let style = adw::StyleManager::default();
        style.set_color_scheme(match state.mode {
            Some(Mode::Dark) => adw::ColorScheme::ForceDark,
            Some(Mode::Light) => adw::ColorScheme::ForceLight,
            // Light unless the desktop prefers dark.
            None => adw::ColorScheme::PreferLight,
        });
        // A provider answers a media query with what it was told, not with the desktop's.
        let scheme = if style.is_dark() {
            gtk::InterfaceColorScheme::Dark
        } else {
            gtk::InterfaceColorScheme::Light
        };
        let contrast = if style.is_high_contrast() {
            gtk::InterfaceContrast::More
        } else {
            gtk::InterfaceContrast::NoPreference
        };
        let paints = state.mode.is_some();
        let turned = self.paints.replace(paints) != paints;
        if turned && !paints {
            self.stock.load_from_string("");
            self.style.load_from_string("");
        }
        // Before a sheet is loaded, which GTK would read again for each.
        for provider in self.providers() {
            provider.set_prefers_color_scheme(scheme);
            provider.set_prefers_contrast(contrast);
        }
        if turned && paints {
            self.stock.load_from_string(&stock());
            let style = sheet::style_of(&self.users, &variables(), PRIVATE);
            self.style.load_from_string(&style);
        }
        self.own
            .load_from_string(&(stylesheet(state) + &left_out(&self.users)));
    }
}

/// The shadows that the app's own stylesheet gives like libadwaita's, but none where the `users` one
/// takes those of libadwaita's: it cannot know the app's parts. High contrast keeps them.
fn left_out(users: &str) -> String {
    let own = [
        (".top-bar", ".tool-options > .toolbar"),
        (
            ".sidebar-pane",
            ".parted-top documents stack scrolledwindow, .parted-bottom documents stack scrolledwindow",
        ),
    ];
    let taken = own.map(|(part, own)| sheet::without_shadow(users, part, own));
    let taken = taken.concat();
    format!("@media not (prefers-contrast: more) {{\n{taken}}}\n")
}

/// The stylesheet the user has for every app, if any.
fn users() -> String {
    let path = glib::user_config_dir().join("gtk-4.0").join("gtk.css");
    std::fs::read_to_string(&path).unwrap_or_else(|error| {
        if error.kind() != std::io::ErrorKind::NotFound {
            log::warn!("{} could not be read: {error}", path.display());
        }
        String::new()
    })
}

/// The color variables of libadwaita's, which a theme sets.
fn variables() -> BTreeSet<&'static str> {
    let named = NAMED.iter().flat_map(|(_, variables)| *variables).copied();
    named.chain(sheet::set_in(DERIVED)).collect()
}

/// libadwaita's colors for every widget, and none for what it gives none.
fn stock() -> String {
    let path = format!("{STOCK}gtk.css");
    match gio::resources_lookup_data(&path, gio::ResourceLookupFlags::NONE) {
        Ok(sheet) => {
            let unset = sheet::COLORS
                .map(|name| format!("{name}: unset; "))
                .concat();
            let sheet = String::from_utf8_lossy(&sheet);
            let sheet = sheet.replace("all: unset;", &unset);
            let colors = sheet::colors_of(&sheet, PRIVATE);
            let here = format!("url(\"resource://{STOCK}assets/");
            format!("* {{ {unset}}}\n{colors}").replace("url(\"assets/", &here)
        }
        Err(error) => {
            log::error!("libadwaita's stylesheet could not be read: {error}");
            String::new()
        }
    }
}

fn stylesheet(state: &AppearanceState) -> String {
    let mut css = String::from(":root {\n");
    for token in &state.tokens {
        match (token.value, token.key.strip_prefix("surface.")) {
            (TokenValue::Color(color), Some(surface)) => {
                let _ = writeln!(css, "  --theme-{surface}: {};", rgba(color));
            }
            (TokenValue::Color(color), None) => {
                let named = NAMED.iter().find(|(key, _)| *key == token.key);
                for variable in named.map_or(&[][..], |(_, variables)| variables) {
                    let _ = writeln!(css, "  {variable}: {};", rgba(color));
                }
            }
            (TokenValue::Percent(share), Some("dim")) => {
                let _ = writeln!(css, "  --dim-opacity: {share}%;");
            }
            (TokenValue::Percent(_) | TokenValue::Length(_), _) => {}
        }
    }
    css.push_str("}\n");
    if state.mode.is_none() {
        return css;
    }
    // The app's own rules whole: they shape parts that no other stylesheet knows.
    let own = [css.as_str(), DERIVED, STYLE].concat();
    SYSTEM_ACCENT.to_owned() + &own.replace("--", PRIVATE)
}

fn rgba([red, green, blue, alpha]: [u8; 4]) -> String {
    let alpha = f64::from(alpha) / 255.0;
    format!("rgba({red}, {green}, {blue}, {alpha:.3})")
}

#[cfg(test)]
mod tests {
    use photolith::AppearanceState;

    use super::sheet::set_in;
    use super::{DERIVED, PRIVATE, stylesheet, variables};
    use crate::application::tests::core;

    /// libadwaita 1.10's color variables, from "CSS Variables" in its documentation, but for the
    /// named accents and the opacities.
    const VARIABLES: &str = "\
        --accent-bg-color --accent-color --accent-fg-color --active-toggle-bg-color \
        --active-toggle-fg-color --card-bg-color --card-fg-color --card-shade-color \
        --destructive-bg-color --destructive-color --destructive-fg-color --dialog-bg-color \
        --dialog-fg-color --error-bg-color --error-color --error-fg-color \
        --headerbar-backdrop-color --headerbar-bg-color --headerbar-border-color \
        --headerbar-darker-shade-color --headerbar-fg-color --headerbar-shade-color \
        --overview-bg-color --overview-fg-color --popover-bg-color --popover-fg-color \
        --popover-shade-color --scrollbar-outline-color --secondary-sidebar-backdrop-color \
        --secondary-sidebar-bg-color --secondary-sidebar-border-color \
        --secondary-sidebar-fg-color --secondary-sidebar-shade-color --shade-color \
        --sidebar-backdrop-color --sidebar-bg-color --sidebar-border-color \
        --sidebar-fg-color --sidebar-shade-color --success-bg-color --success-color \
        --success-fg-color --thumbnail-bg-color --thumbnail-fg-color --view-bg-color \
        --view-fg-color --warning-bg-color --warning-color --warning-fg-color --window-bg-color \
        --window-fg-color";

    #[test]
    fn a_theme_sets_every_color_of_libadwaita() {
        let set = variables();
        let missing = VARIABLES.split(' ').filter(|name| !set.contains(name));
        assert_eq!(missing.collect::<Vec<_>>(), Vec::<&str>::new());
    }

    #[test]
    fn every_color_that_libadwaitas_are_made_from_is_the_cores() {
        let css = stylesheet(&core().board().appearance().state);
        let set = set_in(&css);
        for used in DERIVED.replace("--", PRIVATE).split("var(").skip(1) {
            let name = used.split(')').next().unwrap();
            assert!(set.contains(name), "{name}");
        }
    }

    #[test]
    fn under_a_theme_of_the_apps_only_the_systems_accent_comes_from_outside() {
        let css = stylesheet(&core().board().appearance().state);
        let outside = css
            .split("var(")
            .skip(1)
            .filter(|used| !used.starts_with(PRIVATE));
        let names: Vec<&str> = outside
            .map(|used| used.split(')').next().unwrap())
            .collect();
        assert_eq!(
            names,
            ["--accent-bg-color", "--accent-fg-color", "--accent-color"]
        );
    }

    #[test]
    fn under_the_system_theme_the_platforms_colors_stay() {
        assert_eq!(stylesheet(&AppearanceState::default()), ":root {\n}\n");
    }
}
