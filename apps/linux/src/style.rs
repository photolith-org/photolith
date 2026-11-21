// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's stylesheet: libadwaita's color variables from the published
//! palette and accent, and the few rules for pieces of our own, their sizes
//! from the layout tokens.

use std::fmt::Write as _;

use photolith::{AppearanceState, Mode, TokenEntry, TokenValue};

/// Which libadwaita variables each surface role sets.
const SURFACES: [(&str, &[&str]); 10] = [
    (
        "window",
        &["--window-bg-color", "--headerbar-backdrop-color"],
    ),
    ("view", &["--view-bg-color"]),
    ("header", &["--headerbar-bg-color"]),
    (
        "sidebar",
        &[
            "--sidebar-bg-color",
            "--sidebar-backdrop-color",
            "--secondary-sidebar-bg-color",
            "--secondary-sidebar-backdrop-color",
            "--overview-bg-color",
        ],
    ),
    ("card", &["--card-bg-color"]),
    ("dialog", &["--dialog-bg-color"]),
    ("popover", &["--popover-bg-color", "--thumbnail-bg-color"]),
    (
        "text",
        &[
            "--window-fg-color",
            "--view-fg-color",
            "--headerbar-fg-color",
            "--headerbar-border-color",
            "--sidebar-fg-color",
            "--secondary-sidebar-fg-color",
            "--card-fg-color",
            "--overview-fg-color",
            "--thumbnail-fg-color",
            "--active-toggle-fg-color",
            "--dialog-fg-color",
            "--popover-fg-color",
        ],
    ),
    (
        "border",
        &[
            "--sidebar-border-color",
            "--secondary-sidebar-border-color",
            "--scrollbar-outline-color",
        ],
    ),
    (
        "shade",
        &[
            "--shade-color",
            "--headerbar-shade-color",
            "--headerbar-darker-shade-color",
            "--sidebar-shade-color",
            "--secondary-sidebar-shade-color",
            "--card-shade-color",
            "--popover-shade-color",
        ],
    ),
];

/// Which libadwaita variables each accent role sets.
const ACCENT: [(&str, &str); 3] = [
    ("background", "--accent-bg-color"),
    ("foreground", "--accent-fg-color"),
    ("text", "--accent-color"),
];

/// Style classes of our own, for the code that builds those pieces.
pub(crate) mod class {
    /// The documents under the islands: the canvas's surface.
    pub(crate) const DOCUMENTS: &str = "documents";
    /// An island over the canvas: the card's tint over the window's tone,
    /// opaque, or translucent over the blurred image when the island
    /// tokens are published.
    pub(crate) const FLOATING: &str = "floating";
    /// A group's tabs.
    pub(crate) const TABS: &str = "dock-tabs";
    /// A slim bar, its buttons and fields small: a dock column's bar, the
    /// status.
    pub(crate) const SLIM: &str = "slim";
    /// A button no larger than what it shows: the swatches and their
    /// corner buttons under the tools.
    pub(crate) const TIGHT: &str = "tight";
    /// A strip along an edge where a dragged panel can land.
    pub(crate) const DROP_ZONE: &str = "drop-zone";
    /// The line a drop zone shows while something would land there.
    pub(crate) const DROP_LINE: &str = "drop-line";
}

/// Sets the toolkit's mode and the stylesheet the published tokens ask for.
pub(crate) fn apply(style: &gtk::CssProvider, state: &AppearanceState) {
    let scheme = match state.mode {
        Some(Mode::Dark) => adw::ColorScheme::ForceDark,
        Some(Mode::Light) => adw::ColorScheme::ForceLight,
        // the system theme follows the desktop
        None => adw::ColorScheme::PreferLight,
    };
    adw::StyleManager::default().set_color_scheme(scheme);
    let mut css = stylesheet(&state.tokens);
    css.push_str(&rules(&state.tokens));
    style.load_from_string(&css);
}

/// libadwaita's color variables, set from the surface and accent tokens.
fn stylesheet(tokens: &[TokenEntry]) -> String {
    let mut css = String::from(":root {\n");
    let mut set = |variable: &str, value: TokenValue| {
        if let TokenValue::Color([red, green, blue, alpha]) = value {
            let alpha = f64::from(alpha) / 255.0;
            // writing to a String cannot fail
            let _ = writeln!(
                css,
                "  {variable}: rgba({red}, {green}, {blue}, {alpha:.3});"
            );
        }
    };
    for token in tokens {
        if let Some(role) = token.key.strip_prefix("surface.") {
            let variables = SURFACES
                .iter()
                .find(|(known, _)| *known == role)
                .map_or(&[][..], |(_, variables)| variables);
            for variable in variables {
                set(variable, token.value);
            }
        } else if let Some(role) = token.key.strip_prefix("accent.")
            && let Some((_, variable)) = ACCENT.iter().find(|(known, _)| *known == role)
        {
            set(variable, token.value);
        }
    }
    css.push('}');
    css
}

/// The rules for our own pieces, in libadwaita's colors.
fn rules(tokens: &[TokenEntry]) -> String {
    let (Some(gap), Some(line), Some(bar)) = (
        length(tokens, "layout.gap"),
        length(tokens, "layout.drop-line"),
        length(tokens, "layout.bar-padding"),
    ) else {
        return String::new();
    };
    let documents = class::DOCUMENTS;
    let floating = class::FLOATING;
    let tabs = class::TABS;
    let slim = class::SLIM;
    let tight = class::TIGHT;
    let zone = class::DROP_ZONE;
    let mark = class::DROP_LINE;
    // the island's own tone, whole or a share of it over the blurred image
    let island = match (
        percent(tokens, "islands.opacity"),
        length(tokens, "islands.blur"),
    ) {
        (Some(opacity), Some(blur)) => format!(
            "background-color: color-mix(in srgb, var(--window-bg-color) {opacity}%, transparent); backdrop-filter: blur({blur}px);"
        ),
        _ => "background-color: var(--window-bg-color);".to_owned(),
    };
    format!(
        "
.{documents} {{ background-color: var(--view-bg-color); }}
.{floating} {{ {island} background-image: linear-gradient(var(--card-bg-color), var(--card-bg-color)); }}
.{slim} {{ padding: {bar}px {gap}px; }}
.{slim} button {{ min-height: 0; min-width: 0; padding: {bar}px {gap}px; }}
.{slim} entry {{ min-height: 0; padding: {bar}px {gap}px; }}
button.{tight} {{ min-height: 0; min-width: 0; padding: 0; }}
toggle-group.{tabs} > toggle {{ font-weight: normal; padding-left: {gap}px; padding-right: {gap}px; }}
toggle-group.{tabs} > separator {{ margin: 0; }}
.{zone}:drop(active) {{ box-shadow: none; }}
.{zone} > .{mark} {{ min-width: {line}px; min-height: {line}px; border-radius: {line}px; }}
.{zone}:drop(active) > .{mark} {{ background-color: var(--accent-bg-color); }}
"
    )
}

/// A percentage token, if published.
fn percent(tokens: &[TokenEntry], key: &str) -> Option<u8> {
    tokens
        .iter()
        .find(|token| token.key == key)
        .and_then(|token| match token.value {
            TokenValue::Percent(share) => Some(share),
            _ => None,
        })
}

/// A length token in pixels, if published and in range.
pub(crate) fn length(tokens: &[TokenEntry], key: &str) -> Option<i32> {
    tokens
        .iter()
        .find(|token| token.key == key)
        .and_then(|token| match token.value {
            TokenValue::Length(length) => i32::try_from(length).ok(),
            TokenValue::Color(_) | TokenValue::Percent(_) => None,
        })
}

#[cfg(test)]
mod tests {
    use photolith::{TokenEntry, TokenValue};

    use super::{rules, stylesheet};

    fn token(key: &str, value: TokenValue) -> TokenEntry {
        TokenEntry {
            key: key.to_owned(),
            value,
        }
    }

    #[test]
    fn surface_and_accent_tokens_become_libadwaita_variables() {
        let css = stylesheet(&[
            token("surface.view", TokenValue::Color([29, 29, 29, 255])),
            token("accent.background", TokenValue::Color([0, 0, 0, 255])),
            token(
                "canvas.checker-dark",
                TokenValue::Color([128, 128, 128, 255]),
            ),
        ]);
        assert!(
            css.contains("--view-bg-color: rgba(29, 29, 29, 1.000);"),
            "{css}"
        );
        assert!(
            css.contains("--accent-bg-color: rgba(0, 0, 0, 1.000);"),
            "{css}"
        );
        assert!(!css.contains("128"), "{css}");
    }

    #[test]
    fn no_tokens_leave_the_platform_colors_alone() {
        assert_eq!(stylesheet(&[]), ":root {\n}");
        assert_eq!(rules(&[]), "");
    }

    fn layout() -> Vec<TokenEntry> {
        vec![
            token("layout.gap", TokenValue::Length(5)),
            token("layout.drop-line", TokenValue::Length(4)),
            token("layout.bar-padding", TokenValue::Length(1)),
        ]
    }

    #[test]
    fn our_own_rules_take_their_sizes_from_the_tokens() {
        let css = rules(&layout());
        assert!(css.contains("padding-left: 5px"), "{css}");
        assert!(css.contains("min-height: 4px"), "{css}");
        assert!(css.contains("padding: 1px 5px"), "{css}");
    }

    #[test]
    fn islands_are_opaque_unless_the_island_tokens_say_how_translucent() {
        let opaque = rules(&layout());
        assert!(!opaque.contains("backdrop-filter"), "{opaque}");
        let mut tokens = layout();
        tokens.push(token("islands.opacity", TokenValue::Percent(70)));
        tokens.push(token("islands.blur", TokenValue::Length(20)));
        let translucent = rules(&tokens);
        assert!(
            translucent.contains("var(--window-bg-color) 70%"),
            "{translucent}"
        );
        assert!(
            translucent.contains("backdrop-filter: blur(20px)"),
            "{translucent}"
        );
    }
}
