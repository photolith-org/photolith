// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's stylesheet: libadwaita's color variables from the published
//! palette and accent, and the few rules for pieces of our own, their sizes
//! from the layout tokens.

use std::fmt::Write as _;

use photolith::{AppearanceState, Mode, TokenEntry, TokenValue};

/// Which libadwaita variables each surface role sets. The surround is
/// ours alone: [`class::CANVAS`].
const SURFACES: [(&str, &[&str]); 15] = [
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
        &["--sidebar-border-color", "--secondary-sidebar-border-color"],
    ),
    (
        "shade",
        &[
            "--shade-color",
            "--sidebar-shade-color",
            "--secondary-sidebar-shade-color",
            "--popover-shade-color",
        ],
    ),
    ("header-shade", &["--headerbar-shade-color"]),
    ("header-darker-shade", &["--headerbar-darker-shade-color"]),
    ("card-shade", &["--card-shade-color"]),
    ("scrollbar-outline", &["--scrollbar-outline-color"]),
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
    /// corners the canvas's, its edge the sidebar's border: the dock's
    /// columns and the document tabs. A panel also keeps what it holds to
    /// its corners, which the stylesheet cannot ask.
    pub(crate) const PANEL: &str = "panel";
    /// What a drag shows: a panel, but opaque always, as it floats over
    /// whatever lies under the pointer.
    pub(crate) const CHIP: &str = "chip";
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
    /// A strip along an edge where a dragged panel can land.
    pub(crate) const DROP_ZONE: &str = "drop-zone";
    /// The line a drop zone shows while something would land there.
    pub(crate) const DROP_LINE: &str = "drop-line";
    /// A handle that resizes a part of the dock: shows the focus, which
    /// libadwaita draws on no separator.
    pub(crate) const HANDLE: &str = "resize-handle";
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

/// The rules for our own pieces, in libadwaita's colors.
fn rules(tokens: &[TokenEntry]) -> String {
    let (
        Some(gap),
        Some(pad),
        Some(row),
        Some(line),
        Some(ring),
        Some(radius),
        Some(control),
        Some(corner),
        Some(border),
    ) = (
        length(tokens, "layout.gap"),
        length(tokens, "layout.padding"),
        length(tokens, "layout.row"),
        length(tokens, "layout.drop-line"),
        length(tokens, "layout.focus-ring"),
        length(tokens, "layout.content-radius"),
        length(tokens, "layout.control-radius"),
        length(tokens, "layout.corner-icon"),
        length(tokens, "layout.border"),
    )
    else {
        return String::new();
    };
    let canvas = class::CANVAS;
    let documents = class::DOCUMENTS;
    let surround = class::SURROUND;
    let below_tabs = class::BELOW_TABS;
    let chrome = class::CHROME;
    let panel = class::PANEL;
    let chip = class::CHIP;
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
    let zone = class::DROP_ZONE;
    let mark = class::DROP_LINE;
    let handle = class::HANDLE;
    // the tab row's tabs as far from its ends as from its top and foot:
    // libadwaita's tab box keeps them further, so it is pulled out by the
    // difference; as wide as it is pulled at least, so its least width
    // stays above nothing, which GTK requires
    let pull = TAB_BOX_SPACING - pad;
    let pulled = 2 * pull;
    // what a row holds inside its padding
    let inside = row - 2 * pad;
    // libadwaita keeps a row's name 12 pixels in, two gaps
    let inset = 2 * gap;
    // a color inside its button's edge
    let color_size = inside - 2 * pad;
    let around = color_token(tokens, "surface.surround")
        .unwrap_or_else(|| "var(--view-bg-color)".to_owned());
    // around the clear part the window's own tone, whole, or with
    // transparency effects its base share over the image blurred; the bars
    // and panels then add their own tone's share over that
    let share = |variable: &str, percent: u8| {
        format!("color-mix(in srgb, var({variable}) {percent}%, transparent)")
    };
    let (tint, translucent) = match (
        percent(tokens, "transparency.base"),
        percent(tokens, "transparency.surface"),
    ) {
        (Some(base), Some(over)) => (
            share("--window-bg-color", base),
            format!(
                "toolbarview.{chrome} > .top-bar.raised, toolbarview.{chrome} > .bottom-bar.raised {{ background-color: {}; }}
toolbarview.{chrome} > .top-bar.raised:backdrop, toolbarview.{chrome} > .bottom-bar.raised:backdrop {{ background-color: {}; }}
.{panel} {{ background-color: {}; }}",
                share("--headerbar-bg-color", over),
                share("--headerbar-backdrop-color", over),
                share("--sidebar-bg-color", over),
            ),
        ),
        _ => ("var(--window-bg-color)".to_owned(), String::new()),
    };
    format!(
        "
.{canvas} {{ background-color: {around}; }}
.{documents} {{ background-color: var(--view-bg-color); border-radius: calc(var(--window-radius) * 2); }}
.{surround} {{ border-radius: {radius}px; box-shadow: 0 0 0 {PAST_ANY_EDGE}px {tint}; }}
.{surround}.{below_tabs} {{ border-top-left-radius: 0; border-top-right-radius: 0; }}
.{panel}, .{chip} {{ background-color: var(--sidebar-bg-color); color: var(--sidebar-fg-color); --shade-color: var(--sidebar-shade-color); border-radius: {radius}px; box-shadow: 0 0 0 {border}px var(--sidebar-border-color); }}
{translucent}
.{controls} {{ padding: {pad}px; }}
.{status} {{ min-height: {inside}px; }}
.{grip} {{ min-width: {inside}px; min-height: {inside}px; }}
tabbar.{document_tabs} {{ border-bottom-left-radius: 0; border-bottom-right-radius: 0; }}
tabbar.{document_tabs} .box {{ padding: 0; }}
tabbar.{document_tabs} tabbox {{ padding-top: {pad}px; padding-bottom: {pad}px; margin-left: -{pull}px; margin-right: -{pull}px; min-width: {pulled}px; }}
.{tabs} > button {{ font-weight: normal; padding-left: {gap}px; padding-right: {gap}px; }}
.{swatch} {{ border-radius: {control}px; }}
button.{tight} {{ min-height: 0; min-width: 0; padding: 0; -gtk-icon-size: {corner}px; }}
.{colors} {{ padding: {inset}px; border-spacing: {gap}px; }}
button.{color} {{ min-width: {color_size}px; min-height: {color_size}px; padding: {pad}px; }}
.{disc} {{ border-radius: 50%; }}
.{check} {{ background-color: var(--accent-bg-color); color: var(--accent-fg-color); border-radius: 50%; -gtk-icon-size: {corner}px; }}
.{zone}:drop(active) {{ box-shadow: none; }}
.{zone} > .{mark} {{ min-width: {line}px; min-height: {line}px; border-radius: {line}px; }}
.{zone}:drop(active) > .{mark} {{ background-color: var(--accent-bg-color); }}
.{handle}:focus-visible {{ outline: {ring}px solid var(--accent-color); }}
"
    )
}

/// How far the surround's tint spreads from the clear part: past the edge
/// of any window, so it covers all of the canvas outside that part in one
/// shape, whose inner corners are the clear part's rounded ones.
const PAST_ANY_EDGE: i32 = 32_768;

/// How far libadwaita's tab bar keeps its tabs from the ends of its tab
/// box: `SPACING` in `adw-tab-box.c`, libadwaita 1.10.
const TAB_BOX_SPACING: i32 = 5;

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
        let mut tokens = layout();
        assert!(rules(&tokens).contains(".canvas { background-color: var(--view-bg-color); }"));
        tokens.push(token(
            "surface.surround",
            TokenValue::Color([119, 119, 119, 255]),
        ));
        assert!(
            rules(&tokens).contains(".canvas { background-color: rgba(119, 119, 119, 1.000); }")
        );
    }

    #[test]
    fn no_tokens_leave_the_platform_colors_alone() {
        assert_eq!(stylesheet(&[]), ":root {\n}");
        assert_eq!(rules(&[]), "");
    }

    fn layout() -> Vec<TokenEntry> {
        vec![
            token("layout.gap", TokenValue::Length(5)),
            token("layout.padding", TokenValue::Length(2)),
            token("layout.row", TokenValue::Length(30)),
            token("layout.drop-line", TokenValue::Length(4)),
            token("layout.focus-ring", TokenValue::Length(6)),
            token("layout.content-radius", TokenValue::Length(7)),
            token("layout.control-radius", TokenValue::Length(3)),
            token("layout.corner-icon", TokenValue::Length(11)),
            token("layout.border", TokenValue::Length(1)),
        ]
    }

    #[test]
    fn our_own_rules_take_their_sizes_from_the_tokens() {
        let css = rules(&layout());
        assert!(css.contains("padding-left: 5px"), "{css}");
        assert!(css.contains("min-height: 4px"), "{css}");
        assert!(css.contains("outline: 6px solid"), "{css}");
        assert!(css.contains("border-radius: 7px"), "{css}");
        assert!(css.contains("border-radius: 3px"), "{css}");
        assert!(css.contains(".control-row { padding: 2px; }"), "{css}");
        assert!(css.contains("min-height: 26px"), "{css}");
        // libadwaita's 5-pixel tab inset pulled out to the padding
        assert!(css.contains("margin-left: -3px"), "{css}");
        assert!(css.contains("min-width: 6px"), "{css}");
        assert!(css.contains("-gtk-icon-size: 11px"), "{css}");
        // a color and its button's edge are as large as a control: 26
        assert!(
            css.contains("min-width: 22px; min-height: 22px; padding: 2px;"),
            "{css}"
        );
        assert!(
            css.contains(".colors { padding: 10px; border-spacing: 5px; }"),
            "{css}"
        );
    }

    #[test]
    fn the_background_is_opaque_unless_the_transparency_tokens_say_how_translucent() {
        let opaque = rules(&layout());
        assert!(!opaque.contains("color-mix"), "{opaque}");
        assert!(opaque.contains("px var(--window-bg-color);"), "{opaque}");
        let mut tokens = layout();
        tokens.push(token("transparency.base", TokenValue::Percent(70)));
        tokens.push(token("transparency.surface", TokenValue::Percent(75)));
        tokens.push(token("transparency.blur", TokenValue::Length(20)));
        let translucent = rules(&tokens);
        // the ground at its base share, the bars and panels at theirs over
        // it; the chip a drag shows stays opaque
        assert!(
            translucent.contains("px color-mix(in srgb, var(--window-bg-color) 70%, transparent);"),
            "{translucent}"
        );
        assert!(
            translucent.contains(".panel { background-color: color-mix(in srgb, var(--sidebar-bg-color) 75%, transparent); }"),
            "{translucent}"
        );
        assert!(
            translucent.contains("toolbarview.chrome > .top-bar.raised, toolbarview.chrome > .bottom-bar.raised { background-color: color-mix(in srgb, var(--headerbar-bg-color) 75%"),
            "{translucent}"
        );
        assert!(
            !translucent
                .lines()
                .any(|line| line.contains(".chip") && line.contains("color-mix")),
            "{translucent}"
        );
        assert!(!translucent.contains("backdrop-filter"), "{translucent}");
    }
}
