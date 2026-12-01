// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Appearance as data: the design tokens, and the ones that apply under the
//! chosen theme and accent.

use std::num::NonZeroU32;

use photolith_render::Checker;
use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::preferences::Choice;
use crate::text::Message;
use crate::topics::ColorLook;

/// Compiled in, so the core reads no file.
const TOKEN_FILE: &str = include_str!("../../../design/tokens/tokens.toml");

/// The theme that hands colors to the platform; every other theme is a
/// palette in the token file.
const SYSTEM: &str = "system";

/// The interface themes; each but `system` has a `theme-<id>` group.
pub(crate) static THEMES: [Choice; 3] = [
    Choice::new("dark", Message::ThemeDark {}),
    Choice::new("light", Message::ThemeLight {}),
    Choice::new(SYSTEM, Message::ThemeSystem {}),
];

/// The accents; each but `system` has an `accent-<id>` group.
pub(crate) static ACCENTS: [Choice; 11] = [
    Choice::new(SYSTEM, Message::AccentSystem {}),
    Choice::new("blue", Message::AccentBlue {}),
    Choice::new("teal", Message::AccentTeal {}),
    Choice::new("green", Message::AccentGreen {}),
    Choice::new("yellow", Message::AccentYellow {}),
    Choice::new("orange", Message::AccentOrange {}),
    Choice::new("red", Message::AccentRed {}),
    Choice::new("pink", Message::AccentPink {}),
    Choice::new("purple", Message::AccentPurple {}),
    Choice::new("slate", Message::AccentSlate {}),
    Choice::new("white", Message::AccentWhite {}),
];

/// The colors a preference chooses among.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Colors {
    /// The interface themes, each shown as its window's tone.
    Themes,
    /// The accents, each shown in the shade for the mode in use.
    Accents,
}

impl Colors {
    /// The colors, in the order to offer them.
    pub(crate) const fn choices(self) -> &'static [Choice] {
        match self {
            Self::Themes => &THEMES,
            Self::Accents => &ACCENTS,
        }
    }
}

/// The icon in the project's set for a color the system decides.
const SYSTEM_ICON: &str = "monitor";

/// Whether the bars and panels over the canvas let it show through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transparency {
    /// Opaque.
    Off,
    /// Translucent over the blurred canvas: the `transparency` tokens.
    On,
}

/// Surface colors every palette sets.
const ROLES: [&str; 10] = [
    "window", "view", "header", "sidebar", "card", "dialog", "popover", "text", "border", "shade",
];

/// Accent colors, as published: background, the text on it, standalone text.
const ACCENT_ROLES: [&str; 3] = ["background", "foreground", "text"];

/// Dark or light, for the toolkit's own controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Dark controls on dark surfaces.
    Dark,
    /// Light controls on light surfaces.
    Light,
}

impl Mode {
    const fn key(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

/// The value of a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TokenValue {
    /// An sRGB color: red, green, blue and straight alpha.
    Color([u8; 4]),
    /// A length in device-independent pixels.
    Length(u32),
    /// A share of full strength, in percent, from 0 to 100.
    Percent(u8),
}

/// One token.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenEntry {
    /// Its key: `canvas.checker-light`, `surface.window`, `accent.background`.
    pub key: String,
    /// Its value.
    pub value: TokenValue,
}

/// The appearance to show.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppearanceState {
    /// The theme's id: a palette such as `dark`, or `system`.
    pub theme: String,
    /// The toolkit's mode; none under `system`, which follows the platform.
    pub mode: Option<Mode>,
    /// `canvas.*` and `layout.*` always; `surface.*` unless the theme is
    /// `system`; `accent.*` unless the accent is `system`; `transparency.*`
    /// when transparency effects are on.
    pub tokens: Vec<TokenEntry>,
}

#[derive(Clone, Debug)]
struct Palette {
    id: String,
    mode: Mode,
    surfaces: Vec<TokenEntry>,
}

#[derive(Clone, Debug)]
struct Accent {
    id: String,
    dark: Vec<TokenEntry>,
    light: Vec<TokenEntry>,
}

impl Accent {
    /// Its shades for `mode`.
    fn shades(&self, mode: Mode) -> &[TokenEntry] {
        match mode {
            Mode::Dark => &self.dark,
            Mode::Light => &self.light,
        }
    }
}

/// The token file, checked against the schema.
#[derive(Clone, Debug)]
pub(crate) struct Tokens {
    canvas: Vec<TokenEntry>,
    palettes: Vec<Palette>,
    accents: Vec<Accent>,
    /// What transparency effects take: how opaque, how much blur behind.
    transparency: Vec<TokenEntry>,
}

fn color(text: &str) -> Option<[u8; 4]> {
    let hex = text
        .strip_prefix('#')
        .filter(|hex| hex.len() == 6 || hex.len() == 8)?;
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    let alpha = if hex.len() == 8 { channel(6)? } else { 255 };
    Some([channel(0)?, channel(2)?, channel(4)?, alpha])
}

/// One group of the file, its keys checked off as they're read.
struct Group<'a> {
    name: String,
    table: &'a Table,
    read: Vec<String>,
}

impl<'a> Group<'a> {
    fn new(file: &'a Table, name: String) -> Result<Self, String> {
        let table = file
            .get(&name)
            .and_then(Value::as_table)
            .ok_or_else(|| format!("`{name}` is missing"))?;
        Ok(Self {
            name,
            table,
            read: Vec::new(),
        })
    }

    fn value(&mut self, key: &str) -> Result<&'a Value, String> {
        self.read.push(key.to_owned());
        self.table
            .get(key)
            .ok_or_else(|| format!("`{}.{key}` is missing", self.name))
    }

    fn length(&mut self, key: &str, published: String) -> Result<TokenEntry, String> {
        let value = self
            .value(key)?
            .as_integer()
            .and_then(|length| u32::try_from(length).ok());
        let value = value.ok_or_else(|| format!("`{}.{key}` is not a length", self.name))?;
        Ok(TokenEntry {
            key: published,
            value: TokenValue::Length(value),
        })
    }

    fn percent(&mut self, key: &str, published: String) -> Result<TokenEntry, String> {
        let value = self
            .value(key)?
            .as_integer()
            .and_then(|share| u8::try_from(share).ok())
            .filter(|share| *share <= 100);
        let value = value.ok_or_else(|| format!("`{}.{key}` is not a percentage", self.name))?;
        Ok(TokenEntry {
            key: published,
            value: TokenValue::Percent(value),
        })
    }

    fn color(&mut self, key: &str, published: String) -> Result<TokenEntry, String> {
        let value = self.value(key)?.as_str().and_then(color);
        let value = value.ok_or_else(|| format!("`{}.{key}` is not a color", self.name))?;
        Ok(TokenEntry {
            key: published,
            value: TokenValue::Color(value),
        })
    }

    /// Fails on a key nothing read.
    fn finish(self) -> Result<(), String> {
        match self.table.keys().find(|key| !self.read.contains(key)) {
            Some(extra) => Err(format!("`{}.{extra}` is not in the schema", self.name)),
            None => Ok(()),
        }
    }
}

/// The tokens in `file`, or what is wrong with it.
fn read(file: &str) -> Result<Tokens, String> {
    let table: Table = toml::from_str(file).map_err(|error| error.to_string())?;
    let mut groups = vec![
        "canvas".to_owned(),
        "layout".to_owned(),
        "transparency".to_owned(),
    ];

    let mut canvas = Group::new(&table, "canvas".to_owned())?;
    let mut tokens = Vec::new();
    for key in ["checker-light", "checker-dark"] {
        tokens.push(canvas.color(key, format!("canvas.{key}"))?);
    }
    tokens.push(canvas.length("checker-square", "canvas.checker-square".to_owned())?);
    canvas.finish()?;
    let mut layout = Group::new(&table, "layout".to_owned())?;
    for key in [
        "panels-width",
        "group-height",
        "gap",
        "padding",
        "row",
        "content-radius",
        "control-radius",
        "corner-icon",
        "tab-least",
        "preferences-width",
        "preferences-height",
        "drop-zone",
        "drop-line",
        "focus-ring",
    ] {
        tokens.push(layout.length(key, format!("layout.{key}"))?);
    }
    layout.finish()?;
    let mut group = Group::new(&table, "transparency".to_owned())?;
    let transparency = vec![
        group.percent("opacity", "transparency.opacity".to_owned())?,
        group.length("blur", "transparency.blur".to_owned())?,
    ];
    group.finish()?;

    let mut palettes = Vec::new();
    for theme in THEMES.iter().filter(|theme| theme.id != SYSTEM) {
        let name = format!("theme-{}", theme.id);
        let mut group = Group::new(&table, name.clone())?;
        let mode = match group.value("mode")?.as_str() {
            Some("dark") => Mode::Dark,
            Some("light") => Mode::Light,
            _ => return Err(format!("`{name}.mode` is neither dark nor light")),
        };
        let surfaces = ROLES
            .iter()
            .map(|role| group.color(role, format!("surface.{role}")))
            .collect::<Result<_, _>>()?;
        group.finish()?;
        palettes.push(Palette {
            id: theme.id.to_owned(),
            mode,
            surfaces,
        });
        groups.push(name);
    }

    let mut accents = Vec::new();
    for accent in ACCENTS.iter().filter(|accent| accent.id != SYSTEM) {
        let name = format!("accent-{}", accent.id);
        let mut group = Group::new(&table, name.clone())?;
        let mut mode = |mode: Mode| -> Result<Vec<TokenEntry>, String> {
            ACCENT_ROLES
                .iter()
                .map(|role| {
                    group.color(&format!("{}-{role}", mode.key()), format!("accent.{role}"))
                })
                .collect()
        };
        let dark = mode(Mode::Dark)?;
        let light = mode(Mode::Light)?;
        group.finish()?;
        accents.push(Accent {
            id: accent.id.to_owned(),
            dark,
            light,
        });
        groups.push(name);
    }

    if let Some(extra) = table
        .keys()
        .find(|key| *key != "version" && !groups.contains(key))
    {
        return Err(format!("`{extra}` is not in the schema"));
    }
    Ok(Tokens {
        canvas: tokens,
        palettes,
        accents,
        transparency,
    })
}

impl Tokens {
    /// The compiled-in tokens. A bad file fails a test; if one slips
    /// through anyway, it's logged and the tokens are left out.
    pub(crate) fn compiled() -> Self {
        read(TOKEN_FILE).unwrap_or_else(|problem| {
            log::error!("the token file is wrong: {problem}");
            Self {
                canvas: Vec::new(),
                palettes: Vec::new(),
                accents: Vec::new(),
                transparency: Vec::new(),
            }
        })
    }

    fn canvas(&self, key: &str) -> Option<TokenValue> {
        self.canvas
            .iter()
            .find(|token| token.key == key)
            .map(|token| token.value)
    }

    /// The transparency checkerboard. Square size taken as device pixels
    /// until the display scale reaches the core.
    pub(crate) fn checker(&self) -> Checker {
        let color = |key| match self.canvas(key) {
            Some(TokenValue::Color([red, green, blue, _])) => [red, green, blue],
            _ => [128; 3],
        };
        let square = match self.canvas("canvas.checker-square") {
            Some(TokenValue::Length(length)) => length,
            _ => 8,
        };
        Checker {
            light: color("canvas.checker-light"),
            dark: color("canvas.checker-dark"),
            square: NonZeroU32::new(square).unwrap_or(NonZeroU32::MIN),
        }
    }

    fn palette(&self, theme: &str) -> Option<&Palette> {
        self.palettes.iter().find(|palette| palette.id == theme)
    }

    fn accent(&self, id: &str) -> Option<&Accent> {
        self.accents.iter().find(|accent| accent.id == id)
    }

    /// The mode in use under `theme`: its palette's, or under the system
    /// theme `platform`, the system's own.
    pub(crate) fn mode(&self, theme: &str, platform: Mode) -> Mode {
        self.palette(theme).map_or(platform, |palette| palette.mode)
    }

    /// How the color `id` among `colors` is shown while `mode` is in use.
    /// The system's own has no tokens here, so it is an icon.
    pub(crate) fn look(&self, colors: Colors, id: &str, mode: Mode) -> ColorLook {
        let (tokens, key) = match colors {
            Colors::Themes => {
                let palette = self.palette(id);
                (palette.map(|palette| &*palette.surfaces), "surface.window")
            }
            Colors::Accents => {
                let accent = self.accent(id);
                (
                    accent.map(|accent| accent.shades(mode)),
                    "accent.background",
                )
            }
        };
        let color = tokens
            .and_then(|tokens| tokens.iter().find(|token| token.key == key))
            .map(|token| token.value);
        match color {
            Some(TokenValue::Color([red, green, blue, _])) => ColorLook::Swatch([red, green, blue]),
            _ => ColorLook::Icon(SYSTEM_ICON.to_owned()),
        }
    }

    /// What applies under `theme`, `accent` and `transparency`. `platform`
    /// is the system's own mode, which picks the accent's shades under the
    /// system theme.
    pub(crate) fn state(
        &self,
        theme: &str,
        accent: &str,
        transparency: Transparency,
        platform: Mode,
    ) -> AppearanceState {
        let mut tokens = self.canvas.clone();
        let palette = self.palette(theme);
        if let Some(palette) = palette {
            tokens.extend(palette.surfaces.iter().cloned());
        }
        if let Some(accent) = self.accent(accent) {
            let mode = self.mode(theme, platform);
            tokens.extend(accent.shades(mode).iter().cloned());
        }
        if transparency == Transparency::On {
            tokens.extend(self.transparency.iter().cloned());
        }
        AppearanceState {
            theme: theme.to_owned(),
            mode: palette.map(|palette| palette.mode),
            tokens,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ColorLook, Colors, Mode, SYSTEM_ICON, TOKEN_FILE, TokenValue, Transparency, color, read,
    };

    fn value(state: &super::AppearanceState, key: &str) -> Option<TokenValue> {
        state
            .tokens
            .iter()
            .find(|token| token.key == key)
            .map(|token| token.value)
    }

    #[test]
    fn the_token_file_has_every_palette_and_accent() {
        let tokens = read(TOKEN_FILE).unwrap();
        assert_eq!(tokens.palettes.len(), 2);
        assert_eq!(tokens.accents.len(), 10);
        assert_eq!(tokens.checker().square.get(), 8);
    }

    #[test]
    fn transparency_effects_get_their_tokens_and_none_without_them() {
        let tokens = read(TOKEN_FILE).unwrap();
        let opaque = tokens.state("dark", "system", Transparency::Off, Mode::Dark);
        assert_eq!(value(&opaque, "transparency.opacity"), None);
        let translucent = tokens.state("dark", "system", Transparency::On, Mode::Dark);
        assert!(matches!(
            value(&translucent, "transparency.opacity"),
            Some(TokenValue::Percent(share)) if share <= 100
        ));
        assert!(matches!(
            value(&translucent, "transparency.blur"),
            Some(TokenValue::Length(_))
        ));
    }

    #[test]
    fn a_missing_misnamed_or_wrong_token_is_found() {
        let broken = |from: &str, to: &str| {
            let file = TOKEN_FILE.replacen(from, to, 1);
            assert_ne!(file, TOKEN_FILE, "{from}");
            read(&file).unwrap_err()
        };
        assert!(broken("checker-light =", "light =").contains("canvas.checker-light"));
        assert!(broken("checker-square = 8", "checker-square = \"8\"").contains("checker-square"));
        assert!(broken("window = \"#2e2e2e\"", "window = \"gray\"").contains("theme-dark.window"));
        assert!(broken("mode = \"light\"", "mode = \"dim\"").contains("theme-light.mode"));
        assert!(broken("[accent-teal]", "[accent-cyan]").contains("accent-teal"));
        assert!(
            broken(
                "view = \"#1d1d1d\"",
                "view = \"#1d1d1d\"\nglow = \"#ffffff\""
            )
            .contains("theme-dark.glow")
        );
        assert!(broken("[canvas]", "[later]\nkey = 1\n\n[canvas]").contains("`later`"));
        assert!(broken("opacity = 80", "opacity = 180").contains("transparency.opacity"));
    }

    #[test]
    fn colors_are_hex_with_optional_alpha() {
        assert_eq!(color("#0a1B2c"), Some([10, 27, 44, 255]));
        assert_eq!(color("#0a1b2c80"), Some([10, 27, 44, 128]));
        for bad in ["0a1b2c", "#0a1b2", "#0a1b2g", "#éé1b2c", "#0a1b2c8"] {
            assert_eq!(color(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_palette_sets_the_surfaces_and_the_mode() {
        let tokens = read(TOKEN_FILE).unwrap();
        let dark = tokens.state("dark", "system", Transparency::Off, Mode::Light);
        assert_eq!(dark.mode, Some(Mode::Dark));
        assert_eq!(
            value(&dark, "surface.window"),
            Some(TokenValue::Color([0x2e, 0x2e, 0x2e, 255]))
        );
        assert_eq!(
            value(&dark, "canvas.checker-light"),
            Some(TokenValue::Color([255, 255, 255, 255]))
        );
        assert_eq!(value(&dark, "accent.background"), None);
    }

    #[test]
    fn the_system_theme_leaves_surfaces_and_mode_to_the_platform() {
        let tokens = read(TOKEN_FILE).unwrap();
        let system = tokens.state("system", "system", Transparency::Off, Mode::Dark);
        assert_eq!(system.mode, None);
        assert!(
            system
                .tokens
                .iter()
                .all(|token| !token.key.starts_with("surface."))
        );
        // layout is the app's own under every theme
        assert!(matches!(
            value(&system, "layout.panels-width"),
            Some(TokenValue::Length(_))
        ));
    }

    #[test]
    fn an_accent_takes_the_shades_of_the_mode_in_use() {
        let tokens = read(TOKEN_FILE).unwrap();
        let text = |theme, platform| {
            value(
                &tokens.state(theme, "blue", Transparency::Off, platform),
                "accent.text",
            )
        };
        assert_eq!(
            text("dark", Mode::Light),
            Some(TokenValue::Color([0x81, 0xd0, 0xff, 255]))
        );
        assert_eq!(
            text("light", Mode::Dark),
            Some(TokenValue::Color([0x04, 0x61, 0xbe, 255]))
        );
        // under the system theme the platform's mode decides
        assert_eq!(
            text("system", Mode::Light),
            Some(TokenValue::Color([0x04, 0x61, 0xbe, 255]))
        );
    }

    #[test]
    fn a_theme_is_shown_as_its_windows_tone_and_an_accent_in_the_shade_in_use() {
        let tokens = read(TOKEN_FILE).unwrap();
        let theme = |id| tokens.look(Colors::Themes, id, Mode::Dark);
        assert_eq!(theme("dark"), ColorLook::Swatch([0x2e; 3]));
        assert_eq!(theme("light"), ColorLook::Swatch([0xeb; 3]));
        let white = |mode| tokens.look(Colors::Accents, "white", mode);
        assert_eq!(white(Mode::Dark), ColorLook::Swatch([0xff; 3]));
        assert_eq!(white(Mode::Light), ColorLook::Swatch([0; 3]));
    }

    #[test]
    fn only_the_systems_own_color_is_shown_as_an_icon() {
        let tokens = read(TOKEN_FILE).unwrap();
        for colors in [Colors::Themes, Colors::Accents] {
            let icons: Vec<&str> = colors
                .choices()
                .iter()
                .map(|choice| choice.id)
                .filter(|id| {
                    tokens.look(colors, id, Mode::Dark) == ColorLook::Icon(SYSTEM_ICON.to_owned())
                })
                .collect();
            assert_eq!(icons, ["system"], "{colors:?}");
        }
        let manifest: toml::Table = include_str!("../../../design/icons/manifest.toml")
            .parse()
            .unwrap();
        assert!(manifest["icons"].get(SYSTEM_ICON).is_some());
    }

    #[test]
    fn white_turns_black_on_a_light_theme() {
        let tokens = read(TOKEN_FILE).unwrap();
        let background = |theme| {
            value(
                &tokens.state(theme, "white", Transparency::Off, Mode::Dark),
                "accent.background",
            )
        };
        assert_eq!(
            background("dark"),
            Some(TokenValue::Color([255, 255, 255, 255]))
        );
        assert_eq!(background("light"), Some(TokenValue::Color([0, 0, 0, 255])));
    }
}
