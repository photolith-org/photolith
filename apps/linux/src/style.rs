// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's stylesheet: libadwaita's color variables from the published
//! palette and accent, and the few rules for pieces of our own, which line
//! up with libadwaita's own sizes. Lines and shadows stay libadwaita's.

use std::fmt::Write as _;

use photolith::{AppearanceState, Mode, TokenEntry, TokenValue};

use crate::backdrop::Glass;

use crate::metrics::{
    CARD_RADIUS, CONTROL, CORNER_ICON, FOCUS_RING, GAP, PADDING, SWATCH_RADIUS, TAB_BOX_SPACING,
};

/// Which libadwaita variables each surface role sets. The surround is
/// ours alone: [`class::CANVAS`].
const SURFACES: [(&str, &[&str]); 9] = [
    (
        "window",
        &["--window-bg-color", "--headerbar-backdrop-color"],
    ),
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
    ("view", &["--view-bg-color"]),
    ("card", &["--card-bg-color"]),
    ("dialog", &["--dialog-bg-color"]),
    ("popover", &["--popover-bg-color"]),
    ("thumbnail", &["--thumbnail-bg-color"]),
    (
        "text",
        &[
            "--window-fg-color",
            "--view-fg-color",
            "--headerbar-fg-color",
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
];

/// Which libadwaita variables the accent and each status set: background,
/// the text on it, standalone text. Errors also mark what destroys.
const MODED: [(&str, [&str; 3]); 5] = [
    (
        "accent",
        ["--accent-bg-color", "--accent-fg-color", "--accent-color"],
    ),
    (
        "status.success",
        [
            "--success-bg-color",
            "--success-fg-color",
            "--success-color",
        ],
    ),
    (
        "status.warning",
        [
            "--warning-bg-color",
            "--warning-fg-color",
            "--warning-color",
        ],
    ),
    (
        "status.error",
        ["--error-bg-color", "--error-fg-color", "--error-color"],
    ),
    (
        "status.error",
        [
            "--destructive-bg-color",
            "--destructive-fg-color",
            "--destructive-color",
        ],
    ),
];

/// Style classes of our own, for the code that builds those pieces.
pub(crate) mod class {
    /// A document's canvas: the theme's surround, or without one the view's
    /// color.
    pub(crate) const CANVAS: &str = "canvas";
    /// The documents under the chrome: the empty page's surface. Its corners
    /// round well inside the window's, so none of the image shows along
    /// the edge of the window's corners, where libadwaita's clip blends
    /// what lies under the chrome's tint into the edge.
    pub(crate) const DOCUMENTS: &str = "documents";
    /// Over the canvas's clear part, rounding its corners: tints all
    /// around it in the window's tone, whole or, when the transparency
    /// tokens are published, their base share of it.
    pub(crate) const SURROUND: &str = "surround";
    /// The surround under the document tabs, which round its upper
    /// corners.
    pub(crate) const BELOW_TABS: &str = "below-tabs";
    /// The bars across the main window, which turn translucent with the
    /// panels; libadwaita's elsewhere, in dialogs, stay as they are.
    pub(crate) const CHROME: &str = "chrome";
    /// A panel on the window's ground, in libadwaita's sidebar colors, its
    /// corners the canvas's: the dock's columns and the document tabs. A
    /// dock column stands apart and takes libadwaita's card for its edge;
    /// the tabs head the canvas and have none. A panel also keeps what it
    /// holds to its corners, which the stylesheet cannot ask.
    pub(crate) const PANEL: &str = "panel";
    /// The document tabs, the head of the canvas's clear part: its upper
    /// corners round, its tabs inset by the padding all round as a row's
    /// controls are.
    pub(crate) const DOCUMENT_TABS: &str = "document-tabs";
    /// A row of controls in a panel, or a strip of its buttons: padded
    /// as libadwaita's compact bars, so a row of buttons is as high as a
    /// strip of them is wide.
    pub(crate) const ROW: &str = "control-row";
    /// The status bar: a control high even when it shows none.
    pub(crate) const STATUS: &str = "status";
    /// A column bar's grip: in a square a control's size, so its icon
    /// stands where a button's would.
    pub(crate) const GRIP: &str = "grip";
    /// A panel group's tabs: flat toggles, their names in regular weight.
    pub(crate) const TABS: &str = "dock-tabs";
    /// A color swatch, rounded as libadwaita rounds its own.
    pub(crate) const SWATCH: &str = "swatch";
    /// A button no larger than what it shows, its icon small: the swatches
    /// and their corner buttons under the tools.
    pub(crate) const TIGHT: &str = "tight";
    /// A preference's name over the colors it offers, as far inside its row
    /// as libadwaita keeps a row's name.
    pub(crate) const COLORS: &str = "colors";
    /// A color a preference offers: a round button a control's size, its
    /// edge showing around the color while it is pressed or pointed at.
    pub(crate) const COLOR: &str = "color";
    /// The color itself, or its icon, round.
    pub(crate) const DISC: &str = "disc";
    /// The check mark on the chosen color: in the accent, so it reads on
    /// any color.
    pub(crate) const CHECK: &str = "check";
    /// A dock column or the documents, where a dragged part can land: the
    /// mark shows where, so libadwaita's ring around the whole stays off.
    pub(crate) const DROP_AREA: &str = "drop-area";
    /// The mark that shows where a dragged part would land, in the accent.
    pub(crate) const DROP_MARK: &str = "drop-mark";
    /// A handle that resizes a part of the dock: shows the focus, which
    /// libadwaita draws on no separator.
    pub(crate) const HANDLE: &str = "resize-handle";
    /// Never drawn: hold the ground's, the header's and the panels' colors
    /// as their `color`, for the backdrop to draw them with transparency
    /// effects on.
    pub(crate) const GLASS_GROUND: &str = "glass-ground";
    pub(crate) const GLASS_HEADER: &str = "glass-header";
    pub(crate) const GLASS_PANEL: &str = "glass-panel";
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

/// libadwaita's color variables, set from the surface, accent and status
/// tokens. Dimmed text follows the theme only while the desktop asks for no
/// more contrast; with more, libadwaita's own share holds.
fn stylesheet(tokens: &[TokenEntry]) -> String {
    let mut css = String::from(":root {\n");
    let mut set = |variable: &str, value: TokenValue| {
        if let TokenValue::Color(rgba) = value {
            // writing to a String cannot fail
            let _ = writeln!(css, "  {variable}: {};", css_color(rgba));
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
        } else if let Some((group, role)) = token.key.rsplit_once('.') {
            let at = ["background", "foreground", "text"]
                .iter()
                .position(|known| *known == role);
            for (_, variables) in MODED.iter().filter(|(known, _)| *known == group) {
                if let Some(at) = at {
                    set(variables[at], token.value);
                }
            }
        }
    }
    css.push('}');
    if let Some(dim) = percent(tokens, "surface.dim") {
        // a share of what is written, which no rgba() needs here
        let _ = write!(
            css,
            "\n@media (prefers-contrast: no-preference) {{ :root {{ --dim-opacity: {dim}%; }} }}"
        );
    }
    css
}

/// The rules for our own pieces, in libadwaita's colors and sizes.
fn rules(tokens: &[TokenEntry]) -> String {
    let (gap, pad, ring, radius) = (GAP, PADDING, FOCUS_RING, CARD_RADIUS);
    let (swatch_radius, corner) = (SWATCH_RADIUS, CORNER_ICON);
    let canvas = class::CANVAS;
    let documents = class::DOCUMENTS;
    let surround = class::SURROUND;
    let below_tabs = class::BELOW_TABS;
    let chrome = class::CHROME;
    let panel = class::PANEL;
    let status = class::STATUS;
    let document_tabs = class::DOCUMENT_TABS;
    let controls = class::ROW;
    let tabs = class::TABS;
    let grip = class::GRIP;
    let swatch = class::SWATCH;
    let tight = class::TIGHT;
    let colors = class::COLORS;
    let color = class::COLOR;
    let disc = class::DISC;
    let check = class::CHECK;
    let area = class::DROP_AREA;
    let mark = class::DROP_MARK;
    let handle = class::HANDLE;
    // the tab row's tabs as far from its ends as from its top and foot:
    // libadwaita's tab box keeps them further, so it is pulled out by the
    // difference; as wide as it is pulled at least, so its least width
    // stays above nothing, which GTK requires
    let pull = TAB_BOX_SPACING - pad;
    let pulled = 2 * pull;
    // libadwaita keeps a row's name 12 pixels in, two gaps
    let inset = 2 * gap;
    // a color inside its button's edge
    let color_size = CONTROL - 2 * pad;
    let around = color_token(tokens, "surface.surround")
        .unwrap_or_else(|| "var(--view-bg-color)".to_owned());
    let (glass_ground, glass_header, glass_panel) =
        (class::GLASS_GROUND, class::GLASS_HEADER, class::GLASS_PANEL);
    // around the clear part the window's own tone: the ground, which the
    // options and status bars stand on with no material of their own. With
    // transparency effects on, the backdrop draws it and the header's and
    // panels' surfaces, the image blurred through them, so their own
    // widgets are clear
    let (tint, clear) = if percent(tokens, "transparency.base").is_some() {
        (
            "transparent",
            format!(
                "toolbarview.{chrome} > .top-bar.raised, toolbarview.{chrome} > .top-bar.raised:backdrop, .{panel} {{ background-color: transparent; }}"
            ),
        )
    } else {
        ("var(--window-bg-color)", String::new())
    };
    format!(
        "
.{canvas} {{ background-color: {around}; }}
.{documents} {{ background-color: var(--view-bg-color); border-radius: calc(var(--window-radius) * 2); }}
.{surround} {{ border-radius: {radius}px; box-shadow: 0 0 0 {PAST_ANY_EDGE}px {tint}; }}
.{surround}.{below_tabs} {{ border-top-left-radius: 0; border-top-right-radius: 0; }}
.{panel} {{ background-color: var(--sidebar-bg-color); color: var(--sidebar-fg-color); --shade-color: var(--sidebar-shade-color); border-radius: {radius}px; }}
{clear}
.{glass_ground} {{ color: var(--window-bg-color); }}
.{glass_header} {{ color: var(--headerbar-bg-color); }}
.{glass_header}:backdrop {{ color: var(--headerbar-backdrop-color); }}
.{glass_panel} {{ color: var(--sidebar-bg-color); }}
.{glass_panel}:backdrop {{ color: var(--sidebar-backdrop-color); }}
.{controls} {{ padding: {pad}px; }}
.{status} {{ min-height: {CONTROL}px; }}
.{grip} {{ min-width: {CONTROL}px; min-height: {CONTROL}px; }}
tabbar.{document_tabs} {{ border-bottom-left-radius: 0; border-bottom-right-radius: 0; }}
tabbar.{document_tabs} .box {{ padding: 0; }}
tabbar.{document_tabs} tabbox {{ padding-top: {pad}px; padding-bottom: {pad}px; margin-left: -{pull}px; margin-right: -{pull}px; min-width: {pulled}px; }}
.{tabs} > button {{ font-weight: normal; padding-left: {gap}px; padding-right: {gap}px; }}
.{swatch} {{ border-radius: {swatch_radius}px; }}
button.{tight} {{ min-height: 0; min-width: 0; padding: 0; -gtk-icon-size: {corner}px; }}
.{colors} {{ padding: {inset}px; border-spacing: {gap}px; }}
button.{color} {{ min-width: {color_size}px; min-height: {color_size}px; padding: {pad}px; }}
.{disc} {{ border-radius: 50%; }}
.{check} {{ background-color: var(--accent-bg-color); color: var(--accent-fg-color); border-radius: 50%; -gtk-icon-size: {corner}px; }}
.{area}:drop(active) {{ box-shadow: none; }}
.{mark} {{ color: var(--accent-bg-color); }}
.{handle}:focus-visible {{ outline: {ring}px solid var(--accent-color); }}
"
    )
}

/// How far the surround's tint spreads from the clear part: past the edge
/// of any window, so it covers all of the canvas outside that part in one
/// shape, whose inner corners are the clear part's rounded ones.
const PAST_ANY_EDGE: i32 = 32_768;

/// How the image shows through the chrome, when the transparency tokens
/// are published: transparency effects are on.
pub(crate) fn glass(tokens: &[TokenEntry]) -> Option<Glass> {
    let share = |key| percent(tokens, key).map(|share| f32::from(share) / 100.0);
    Some(Glass {
        ground: share("transparency.base")?,
        surface: share("transparency.surface")?,
    })
}

/// A color as CSS writes it.
fn css_color([red, green, blue, alpha]: [u8; 4]) -> String {
    let alpha = f64::from(alpha) / 255.0;
    format!("rgba({red}, {green}, {blue}, {alpha:.3})")
}

/// A color token as CSS writes it, if published.
fn color_token(tokens: &[TokenEntry], key: &str) -> Option<String> {
    tokens
        .iter()
        .find(|token| token.key == key)
        .and_then(|token| match token.value {
            TokenValue::Color(rgba) => Some(css_color(rgba)),
            _ => None,
        })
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
    fn statuses_set_their_own_and_errors_the_destructive_colors() {
        let css = stylesheet(&[
            token("status.error.background", TokenValue::Color([1, 2, 3, 255])),
            token(
                "status.warning.foreground",
                TokenValue::Color([0, 0, 0, 204]),
            ),
        ]);
        assert!(
            css.contains("--error-bg-color: rgba(1, 2, 3, 1.000);"),
            "{css}"
        );
        assert!(
            css.contains("--destructive-bg-color: rgba(1, 2, 3, 1.000);"),
            "{css}"
        );
        assert!(
            css.contains("--warning-fg-color: rgba(0, 0, 0, 0.800);"),
            "{css}"
        );
        assert!(!css.contains("--accent-bg-color"), "{css}");
    }

    #[test]
    fn dimmed_text_follows_the_theme_only_without_more_contrast() {
        let css = stylesheet(&[token("surface.dim", TokenValue::Percent(70))]);
        assert!(
            css.contains(
                "@media (prefers-contrast: no-preference) { :root { --dim-opacity: 70%; } }"
            ),
            "{css}"
        );
    }

    #[test]
    fn the_canvas_is_around_on_the_surround_or_else_the_view() {
        assert!(rules(&[]).contains(".canvas { background-color: var(--view-bg-color); }"));
        let surround = token("surface.surround", TokenValue::Color([119, 119, 119, 255]));
        assert!(
            rules(&[surround])
                .contains(".canvas { background-color: rgba(119, 119, 119, 1.000); }")
        );
    }

    #[test]
    fn no_tokens_leave_the_platform_colors_alone() {
        assert_eq!(stylesheet(&[]), ":root {\n}");
        // our own pieces keep their shapes, in libadwaita's colors
        let css = rules(&[]);
        assert!(css.contains(".control-row"), "{css}");
        assert!(!css.contains("rgba("), "{css}");
    }

    #[test]
    fn with_transparency_effects_the_backdrop_draws_the_surfaces() {
        let opaque = rules(&[]);
        assert!(opaque.contains("px var(--window-bg-color);"), "{opaque}");
        assert!(
            !opaque.contains("background-color: transparent"),
            "{opaque}"
        );
        let glass = rules(&[
            token("transparency.base", TokenValue::Percent(88)),
            token("transparency.surface", TokenValue::Percent(38)),
        ]);
        // the ground's tint gone, the header's and the panels' clear
        assert!(glass.contains("px transparent;"), "{glass}");
        assert!(
            glass.contains(".top-bar.raised:backdrop, .panel { background-color: transparent; }"),
            "{glass}"
        );
        // the colors the backdrop draws them in, from libadwaita
        assert!(
            glass.contains(".glass-panel { color: var(--sidebar-bg-color); }"),
            "{glass}"
        );
        assert!(!glass.contains("backdrop-filter"), "{glass}");
    }
}
