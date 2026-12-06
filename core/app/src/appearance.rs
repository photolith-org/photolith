// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Appearance as data: the design tokens, and the ones that apply under the
//! chosen theme and accent.

use std::collections::BTreeMap;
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

/// The interface themes, darkest first; each but `system` has a
/// `theme-<id>` group.
pub(crate) static THEMES: [Choice; 5] = [
    Choice::new("black", Message::ThemeBlack {}),
    Choice::new("dark", Message::ThemeDark {}),
    Choice::new("gray", Message::ThemeGray {}),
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

/// Whether the chrome over the canvas lets it show through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transparency {
    /// Opaque.
    Off,
    /// Translucent over the blurred canvas: the `transparency` tokens.
    On,
}

/// The color roles every palette sets.
const SURFACES: [&str; 16] = [
    "surround",
    "window",
    "header",
    "sidebar",
    "view",
    "card",
    "dialog",
    "popover",
    "thumbnail",
    "text",
    "border",
    "shade",
    "header-shade",
    "header-darker-shade",
    "card-shade",
    "scrollbar-outline",
];

/// The share of its text's opacity a palette keeps for dimmed text.
const DIM: &str = "dim";

/// The colors each accent and status has for each mode: background, the
/// text on it, standalone text.
const MODED: [&str; 3] = ["background", "foreground", "text"];

/// The statuses, each a `status-<id>` group.
const STATUSES: [&str; 3] = ["success", "warning", "error"];

/// The layer color labels.
const TAGS: [&str; 7] = ["red", "orange", "yellow", "green", "blue", "violet", "gray"];

/// The colors drawn on the canvas, under every theme.
const CANVAS_COLORS: [&str; 12] = [
    "checker-light",
    "checker-dark",
    "guide",
    "smart-guide",
    "grid",
    "pixel-grid",
    "quick-mask",
    "shade",
    "handle-fill",
    "handle-stroke",
    "selection-light",
    "selection-dark",
];

/// The layout's lengths.
const LAYOUT: [&str; 15] = [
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
    "border",
];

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
    /// `canvas.*`, `layout.*` and `tag.*` always; `surface.*` and
    /// `status.*` unless the theme is `system`; `accent.*` unless the
    /// accent is `system`; `transparency.*` when transparency effects are
    /// on.
    pub tokens: Vec<TokenEntry>,
}

#[derive(Clone, Debug)]
struct Palette {
    id: String,
    mode: Mode,
    surfaces: Vec<TokenEntry>,
}

/// Tokens with a value for each mode.
#[derive(Clone, Debug)]
struct Moded {
    id: String,
    dark: Vec<TokenEntry>,
    light: Vec<TokenEntry>,
}

impl Moded {
    /// Its values for `mode`.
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
    /// What applies under every theme: the canvas's and the layout's.
    always: Vec<TokenEntry>,
    palettes: Vec<Palette>,
    accents: Vec<Moded>,
    statuses: Vec<Moded>,
    tags: Moded,
    /// What transparency effects take: how opaque, how much blur behind.
    transparency: Vec<TokenEntry>,
}

/// The palette's tones: each family's colors by tone, CIELAB L*.
type Tones = BTreeMap<String, BTreeMap<u8, [u8; 3]>>;

fn hex(text: &str) -> Option<[u8; 4]> {
    let hex = text
        .strip_prefix('#')
        .filter(|hex| hex.len() == 6 || hex.len() == 8)?;
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    let alpha = if hex.len() == 8 { channel(6)? } else { 255 };
    Some([channel(0)?, channel(2)?, channel(4)?, alpha])
}

/// A color as the file writes it: a hex color, or a tone by name with an
/// opacity after it when not whole.
fn color(text: &str, tones: &Tones) -> Option<[u8; 4]> {
    if text.starts_with('#') {
        return hex(text);
    }
    let (name, opacity) = match text.split_once(' ') {
        Some((name, share)) => {
            let share: u16 = share.strip_suffix('%')?.parse().ok()?;
            (name, Some(share).filter(|share| *share <= 100)?)
        }
        None => (text, 100),
    };
    let (family, tone) = name.rsplit_once('-')?;
    let [red, green, blue] = *tones.get(family)?.get(&tone.parse().ok()?)?;
    // a share of 255, rounded: at most 255
    let alpha = u8::try_from((opacity * 255 + 50) / 100).ok()?;
    Some([red, green, blue, alpha])
}

/// The tones of the file's `tones` table.
fn tones(file: &Table) -> Result<Tones, String> {
    let table = file
        .get("tones")
        .and_then(Value::as_table)
        .ok_or("`tones` is missing")?;
    let mut tones = Tones::new();
    for (family, members) in table {
        let members = members
            .as_table()
            .ok_or_else(|| format!("`tones.{family}` is not a table"))?;
        let mut by_tone = BTreeMap::new();
        for (tone, value) in members {
            let number = tone.parse().ok().filter(|tone: &u8| *tone <= 100);
            let rgb = value
                .as_str()
                .and_then(hex)
                .filter(|[.., alpha]| *alpha == 255);
            match (number, rgb) {
                (Some(number), Some([red, green, blue, _])) => {
                    by_tone.insert(number, [red, green, blue]);
                }
                _ => return Err(format!("`tones.{family}.{tone}` is not an opaque tone")),
            }
        }
        tones.insert(family.clone(), by_tone);
    }
    Ok(tones)
}

/// One group of the file, its keys checked off as they're read.
struct Group<'a> {
    name: String,
    table: &'a Table,
    tones: &'a Tones,
    read: Vec<String>,
}

impl<'a> Group<'a> {
    fn new(file: &'a Table, tones: &'a Tones, name: String) -> Result<Self, String> {
        let table = file
            .get(&name)
            .and_then(Value::as_table)
            .ok_or_else(|| format!("`{name}` is missing"))?;
        Ok(Self {
            name,
            table,
            tones,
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
        let tones = self.tones;
        let value = self
            .value(key)?
            .as_str()
            .and_then(|text| color(text, tones));
        let value = value.ok_or_else(|| format!("`{}.{key}` is not a color", self.name))?;
        Ok(TokenEntry {
            key: published,
            value: TokenValue::Color(value),
        })
    }

    /// The colors of `roles` for each mode, as `<mode>-<role>`, published
    /// as `<prefix>.<role>`.
    fn moded(&mut self, roles: &[&str], prefix: &str, id: &str) -> Result<Moded, String> {
        let mut shades = |mode: Mode| -> Result<Vec<TokenEntry>, String> {
            roles
                .iter()
                .map(|role| {
                    self.color(
                        &format!("{}-{role}", mode.key()),
                        format!("{prefix}.{role}"),
                    )
                })
                .collect()
        };
        Ok(Moded {
            id: id.to_owned(),
            dark: shades(Mode::Dark)?,
            light: shades(Mode::Light)?,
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
    let tones = tones(&table)?;
    let mut groups = vec!["tones".to_owned()];
    let mut group = |name: &str| -> Result<Group<'_>, String> {
        groups.push(name.to_owned());
        Group::new(&table, &tones, name.to_owned())
    };

    let mut always = Vec::new();
    let mut canvas = group("canvas")?;
    for key in CANVAS_COLORS {
        always.push(canvas.color(key, format!("canvas.{key}"))?);
    }
    always.push(canvas.length("checker-square", "canvas.checker-square".to_owned())?);
    canvas.finish()?;
    let mut layout = group("layout")?;
    for key in LAYOUT {
        always.push(layout.length(key, format!("layout.{key}"))?);
    }
    layout.finish()?;
    let mut effects = group("transparency")?;
    let transparency = vec![
        effects.percent("base", "transparency.base".to_owned())?,
        effects.percent("surface", "transparency.surface".to_owned())?,
        effects.length("blur", "transparency.blur".to_owned())?,
    ];
    effects.finish()?;

    let mut palettes = Vec::new();
    for theme in THEMES.iter().filter(|theme| theme.id != SYSTEM) {
        let name = format!("theme-{}", theme.id);
        let mut palette = group(&name)?;
        let mode = match palette.value("mode")?.as_str() {
            Some("dark") => Mode::Dark,
            Some("light") => Mode::Light,
            _ => return Err(format!("`{name}.mode` is neither dark nor light")),
        };
        let mut surfaces = SURFACES
            .iter()
            .map(|role| palette.color(role, format!("surface.{role}")))
            .collect::<Result<Vec<_>, _>>()?;
        surfaces.push(palette.percent(DIM, format!("surface.{DIM}"))?);
        palette.finish()?;
        palettes.push(Palette {
            id: theme.id.to_owned(),
            mode,
            surfaces,
        });
    }

    let mut accents = Vec::new();
    for accent in ACCENTS.iter().filter(|accent| accent.id != SYSTEM) {
        let mut moded = group(&format!("accent-{}", accent.id))?;
        accents.push(moded.moded(&MODED, "accent", accent.id)?);
        moded.finish()?;
    }
    let mut statuses = Vec::new();
    for status in STATUSES {
        let mut moded = group(&format!("status-{status}"))?;
        statuses.push(moded.moded(&MODED, &format!("status.{status}"), status)?);
        moded.finish()?;
    }
    let mut labels = group("tags")?;
    let tags = labels.moded(&TAGS, "tag", "tags")?;
    labels.finish()?;

    if let Some(extra) = table
        .keys()
        .find(|key| *key != "version" && !groups.contains(key))
    {
        return Err(format!("`{extra}` is not in the schema"));
    }
    Ok(Tokens {
        always,
        palettes,
        accents,
        statuses,
        tags,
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
                always: Vec::new(),
                palettes: Vec::new(),
                accents: Vec::new(),
                statuses: Vec::new(),
                tags: Moded {
                    id: String::new(),
                    dark: Vec::new(),
                    light: Vec::new(),
                },
                transparency: Vec::new(),
            }
        })
    }

    fn always(&self, key: &str) -> Option<TokenValue> {
        self.always
            .iter()
            .find(|token| token.key == key)
            .map(|token| token.value)
    }

    /// The transparency checkerboard. Square size taken as device pixels
    /// until the display scale reaches the core.
    pub(crate) fn checker(&self) -> Checker {
        let color = |key| match self.always(key) {
            Some(TokenValue::Color([red, green, blue, _])) => [red, green, blue],
            _ => [128; 3],
        };
        let square = match self.always("canvas.checker-square") {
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

    fn accent(&self, id: &str) -> Option<&Moded> {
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
        let mode = self.mode(theme, platform);
        let mut tokens = self.always.clone();
        tokens.extend(self.tags.shades(mode).iter().cloned());
        let palette = self.palette(theme);
        if let Some(palette) = palette {
            tokens.extend(palette.surfaces.iter().cloned());
            for status in &self.statuses {
                tokens.extend(status.shades(mode).iter().cloned());
            }
        }
        if let Some(accent) = self.accent(accent) {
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
        ACCENTS, ColorLook, Colors, MODED, Mode, SURFACES, SYSTEM_ICON, THEMES, TOKEN_FILE,
        TokenValue, Tokens, Transparency, color, hex, read,
    };

    fn value(state: &super::AppearanceState, key: &str) -> Option<TokenValue> {
        state
            .tokens
            .iter()
            .find(|token| token.key == key)
            .map(|token| token.value)
    }

    /// WCAG 2.2's relative luminance of an opaque sRGB color.
    fn luminance(rgb: [f64; 3]) -> f64 {
        let linear = rgb.map(|channel| {
            if channel <= 0.040_45 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
    }

    /// WCAG 2.2's contrast ratio of two opaque colors.
    fn contrast(one: [f64; 3], other: [f64; 3]) -> f64 {
        let (one, other) = (luminance(one), luminance(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    /// CIELAB L* of an opaque color.
    fn lightness(rgb: [f64; 3]) -> f64 {
        let y = luminance(rgb);
        if y > 216.0 / 24389.0 {
            116.0 * y.cbrt() - 16.0
        } else {
            y * 24389.0 / 27.0
        }
    }

    /// Oklch chroma and hue, in degrees, of an opaque color.
    fn chroma_and_hue(rgb: [f64; 3]) -> (f64, f64) {
        let linear = rgb.map(|channel| {
            if channel <= 0.040_45 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        });
        let times =
            |row: [f64; 3], of: [f64; 3]| row.iter().zip(of).map(|(k, v)| k * v).sum::<f64>();
        // the Oklab matrices, linear sRGB to cone responses and on
        let cones = [
            [0.412_221_470_8, 0.536_332_536_3, 0.051_445_992_9],
            [0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6],
            [0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5],
        ]
        .map(|row| times(row, linear).cbrt());
        let green_red = times([1.977_998_495_1, -2.428_592_205, 0.450_593_709_9], cones);
        let blue_yellow = times([0.025_904_037_1, 0.782_771_766_2, -0.808_675_766], cones);
        (
            green_red.hypot(blue_yellow),
            blue_yellow.atan2(green_red).to_degrees().rem_euclid(360.0),
        )
    }

    /// `over` at its alpha on an opaque `under`, as sRGB values blend.
    fn over(over: [u8; 4], under: [f64; 3]) -> [f64; 3] {
        let alpha = f64::from(over[3]) / 255.0;
        std::array::from_fn(|channel| {
            alpha * f64::from(over[channel]) / 255.0 + (1.0 - alpha) * under[channel]
        })
    }

    fn opaque(color: [u8; 4]) -> [f64; 3] {
        over(color, [0.0; 3])
    }

    fn color_of(state: &super::AppearanceState, key: &str) -> [u8; 4] {
        match value(state, key) {
            Some(TokenValue::Color(color)) => color,
            other => panic!("{key}: {other:?}"),
        }
    }

    fn share(state: &super::AppearanceState, key: &str) -> u8 {
        match value(state, key) {
            Some(TokenValue::Percent(share)) => share,
            other => panic!("{key}: {other:?}"),
        }
    }

    /// `color` with `share` percent of its opacity.
    fn faded([red, green, blue, alpha]: [u8; 4], share: u8) -> [u8; 4] {
        let alpha = (u16::from(alpha) * u16::from(share) + 50) / 100;
        [red, green, blue, u8::try_from(alpha).unwrap()]
    }

    /// Every palette theme's state with each accent, transparency on.
    fn palettes() -> Vec<(&'static str, Vec<super::AppearanceState>)> {
        let tokens = read(TOKEN_FILE).unwrap();
        THEMES
            .iter()
            .filter(|theme| theme.id != "system")
            .map(|theme| {
                let states = ACCENTS
                    .iter()
                    .filter(|accent| accent.id != "system")
                    .map(|accent| tokens.state(theme.id, accent.id, Transparency::On, Mode::Dark))
                    .collect();
                (theme.id, states)
            })
            .collect()
    }

    /// The text colors to check on a surface: text, dimmed text, the
    /// accent's and every status's text.
    fn texts(state: &super::AppearanceState) -> Vec<(String, [u8; 4])> {
        let text = color_of(state, "surface.text");
        let mut texts = vec![
            ("text".to_owned(), text),
            (
                "dimmed text".to_owned(),
                faded(text, share(state, "surface.dim")),
            ),
            ("accent text".to_owned(), color_of(state, "accent.text")),
        ];
        for status in ["success", "warning", "error"] {
            let key = format!("status.{status}.text");
            texts.push((key.clone(), color_of(state, &key)));
        }
        texts
    }

    #[test]
    fn the_token_file_has_every_palette_accent_and_status() {
        let tokens = read(TOKEN_FILE).unwrap();
        assert_eq!(tokens.palettes.len(), 4);
        assert_eq!(tokens.accents.len(), 10);
        assert_eq!(tokens.statuses.len(), 3);
        assert_eq!(tokens.checker().square.get(), 8);
    }

    #[test]
    fn transparency_effects_get_their_tokens_and_none_without_them() {
        let tokens = read(TOKEN_FILE).unwrap();
        let opaque = tokens.state("dark", "system", Transparency::Off, Mode::Dark);
        assert_eq!(value(&opaque, "transparency.base"), None);
        let translucent = tokens.state("dark", "system", Transparency::On, Mode::Dark);
        for key in ["transparency.base", "transparency.surface"] {
            assert!(matches!(
                value(&translucent, key),
                Some(TokenValue::Percent(share)) if share <= 100
            ));
        }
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
        assert!(broken("window = \"gray-13\"", "window = \"gray\"").contains("theme-dark.window"));
        assert!(
            broken("window = \"gray-13\"", "window = \"gray-14\"").contains("theme-dark.window")
        );
        assert!(
            broken("card = \"gray-100 8%\"", "card = \"gray-100 108%\"")
                .contains("theme-dark.card")
        );
        assert!(broken("mode = \"light\"", "mode = \"dim\"").contains("theme-light.mode"));
        assert!(broken("[accent-teal]", "[accent-cyan]").contains("accent-teal"));
        assert!(broken("[status-warning]", "[status-caution]").contains("status-warning"));
        assert!(broken("dark-violet =", "dark-purple =").contains("tags.dark-violet"));
        assert!(
            broken(
                "view = \"gray-11\"",
                "view = \"gray-11\"\nglow = \"#ffffff\""
            )
            .contains("theme-dark.glow")
        );
        assert!(broken("[canvas]", "[later]\nkey = 1\n\n[canvas]").contains("`later`"));
        assert!(broken("base = 88", "base = 188").contains("transparency.base"));
        assert!(broken("13 = \"#222222\"", "13 = \"#222\"").contains("tones.gray.13"));
    }

    #[test]
    fn colors_are_hex_with_optional_alpha_or_tones_with_an_opacity() {
        assert_eq!(hex("#0a1B2c"), Some([10, 27, 44, 255]));
        assert_eq!(hex("#0a1b2c80"), Some([10, 27, 44, 128]));
        for bad in ["0a1b2c", "#0a1b2", "#0a1b2g", "#éé1b2c", "#0a1b2c8"] {
            assert_eq!(hex(bad), None, "{bad}");
        }
        let tones = super::tones(&toml::from_str(TOKEN_FILE).unwrap()).unwrap();
        assert_eq!(color("gray-13", &tones), Some([0x22, 0x22, 0x22, 255]));
        assert_eq!(color("gray-0 50%", &tones), Some([0, 0, 0, 128]));
        assert_eq!(color("gray-0 80%", &tones), Some([0, 0, 0, 204]));
        for bad in [
            "gray-14",
            "grey-13",
            "gray-13 50",
            "gray-13 101%",
            "gray-13  50%",
            "13",
        ] {
            assert_eq!(color(bad, &tones), None, "{bad}");
        }
    }

    #[test]
    fn each_tone_is_what_its_name_says() {
        let tones = super::tones(&toml::from_str(TOKEN_FILE).unwrap()).unwrap();
        for (family, members) in &tones {
            let hues: Vec<f64> = members
                .values()
                .map(|rgb| chroma_and_hue(rgb.map(|channel| f64::from(channel) / 255.0)))
                .filter(|(chroma, _)| *chroma > 0.02)
                .map(|(_, hue)| hue)
                .collect();
            for (tone, bytes) in members {
                let rgb = bytes.map(|channel| f64::from(channel) / 255.0);
                let off = (lightness(rgb) - f64::from(*tone)).abs();
                if family == "gray" {
                    // neutral, and the 8-bit gray nearest that lightness
                    assert!(bytes[0] == bytes[1] && bytes[1] == bytes[2], "gray-{tone}");
                    for neighbor in [rgb[0] - 1.0 / 255.0, rgb[0] + 1.0 / 255.0] {
                        let closer = (lightness([neighbor; 3]) - f64::from(*tone)).abs() < off;
                        assert!(!closer || !(0.0..=1.0).contains(&neighbor), "gray-{tone}");
                    }
                } else {
                    assert!(off < 0.6, "{family}-{tone} is L* {}", lightness(rgb));
                }
            }
            // one hue for the family, where there is color enough to have one
            for hue in &hues {
                let apart = (hue - hues[0] + 180.0).rem_euclid(360.0) - 180.0;
                assert!(apart.abs() < 4.0, "{family}: hues {hues:?}");
            }
        }
    }

    #[test]
    fn the_themes_go_from_darkest_to_lightest() {
        let tokens = read(TOKEN_FILE).unwrap();
        let windows: Vec<f64> = THEMES
            .iter()
            .filter(|theme| theme.id != "system")
            .map(|theme| {
                let state = tokens.state(theme.id, "system", Transparency::Off, Mode::Dark);
                luminance(opaque(color_of(&state, "surface.window")))
            })
            .collect();
        assert!(
            windows.is_sorted_by(|darker, lighter| darker < lighter),
            "{windows:?}"
        );
        assert_eq!(THEMES.last().map(|theme| theme.id), Some("system"));
    }

    #[test]
    fn every_text_reaches_wcag_aa_on_every_surface_of_its_theme() {
        for (theme, states) in palettes() {
            for state in states {
                let surface = |role: &str| opaque(color_of(&state, &format!("surface.{role}")));
                let mut surfaces: Vec<(String, [f64; 3])> = [
                    "window",
                    "header",
                    "sidebar",
                    "view",
                    "dialog",
                    "popover",
                    "thumbnail",
                ]
                .iter()
                .map(|role| ((*role).to_owned(), surface(role)))
                .collect();
                for under in ["window", "sidebar", "view"] {
                    let card = over(color_of(&state, "surface.card"), surface(under));
                    surfaces.push((format!("a card on {under}"), card));
                }
                for (name, ground) in &surfaces {
                    for (what, text) in texts(&state) {
                        let ratio = contrast(over(text, *ground), *ground);
                        assert!(ratio >= 4.5, "{theme}: {what} on {name}: {ratio:.2}");
                    }
                }
                for prefix in ["accent", "status.success", "status.warning", "status.error"] {
                    let ground = opaque(color_of(&state, &format!("{prefix}.background")));
                    let text = over(color_of(&state, &format!("{prefix}.foreground")), ground);
                    let ratio = contrast(text, ground);
                    assert!(ratio >= 4.5, "{theme}: {prefix} text on it: {ratio:.2}");
                }
            }
        }
    }

    #[test]
    fn text_on_the_translucent_chrome_reaches_wcag_aa_over_any_image() {
        for (theme, states) in palettes() {
            for state in states {
                let (base, surface) = (
                    share(&state, "transparency.base"),
                    share(&state, "transparency.surface"),
                );
                let window = color_of(&state, "surface.window");
                for image in [[0.0; 3], [1.0; 3], [0.5; 3]] {
                    // the options and status bars stand on the ground itself
                    let ground = over(faded(window, base), image);
                    let header = color_of(&state, "surface.header");
                    let sidebar = color_of(&state, "surface.sidebar");
                    let chrome = [
                        ("ground", ground),
                        ("header", over(faded(header, surface), ground)),
                        ("sidebar", over(faded(sidebar, surface), ground)),
                    ];
                    for (role, under) in chrome {
                        for (what, text) in texts(&state) {
                            let ratio = contrast(over(text, under), under);
                            assert!(
                                ratio >= 4.5,
                                "{theme}: {what} on {role} over {image:?}: {ratio:.2}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn layer_labels_stand_out_from_every_panel() {
        let tokens = read(TOKEN_FILE).unwrap();
        for theme in THEMES.iter().filter(|theme| theme.id != "system") {
            let state = tokens.state(theme.id, "system", Transparency::Off, Mode::Dark);
            for tag in super::TAGS {
                let label = opaque(color_of(&state, &format!("tag.{tag}")));
                for role in ["sidebar", "view", "card"] {
                    let ground = over(
                        color_of(&state, &format!("surface.{role}")),
                        opaque(color_of(&state, "surface.sidebar")),
                    );
                    let ratio = contrast(label, ground);
                    assert!(ratio >= 3.0, "{}: {tag} on {role}: {ratio:.2}", theme.id);
                }
            }
        }
    }

    #[test]
    fn a_palette_sets_the_surfaces_the_statuses_and_the_mode() {
        let tokens = read(TOKEN_FILE).unwrap();
        let dark = tokens.state("dark", "system", Transparency::Off, Mode::Light);
        assert_eq!(dark.mode, Some(Mode::Dark));
        assert_eq!(
            value(&dark, "surface.window"),
            Some(TokenValue::Color([0x22, 0x22, 0x22, 255]))
        );
        for role in SURFACES {
            assert!(value(&dark, &format!("surface.{role}")).is_some(), "{role}");
        }
        assert!(matches!(
            value(&dark, "surface.dim"),
            Some(TokenValue::Percent(_))
        ));
        assert!(value(&dark, "status.error.background").is_some());
        assert_eq!(
            value(&dark, "canvas.checker-light"),
            Some(TokenValue::Color([255, 255, 255, 255]))
        );
        assert_eq!(value(&dark, "accent.background"), None);
    }

    #[test]
    fn the_system_theme_leaves_surfaces_statuses_and_mode_to_the_platform() {
        let tokens = read(TOKEN_FILE).unwrap();
        let system = tokens.state("system", "system", Transparency::Off, Mode::Dark);
        assert_eq!(system.mode, None);
        assert!(
            system.tokens.iter().all(
                |token| !token.key.starts_with("surface.") && !token.key.starts_with("status.")
            )
        );
        // the app's own drawing, under every theme
        for key in ["layout.panels-width", "canvas.guide", "tag.red"] {
            assert!(value(&system, key).is_some(), "{key}");
        }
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
        let dark_text = text("dark", Mode::Light);
        let light_text = text("light", Mode::Dark);
        assert_ne!(dark_text, light_text);
        assert_eq!(text("gray", Mode::Light), dark_text);
        assert_eq!(text("black", Mode::Light), dark_text);
        // under the system theme the platform's mode decides
        assert_eq!(text("system", Mode::Light), light_text);
        assert_eq!(MODED.len(), 3);
    }

    #[test]
    fn a_theme_is_shown_as_its_windows_tone_and_an_accent_in_the_shade_in_use() {
        let tokens = read(TOKEN_FILE).unwrap();
        let theme = |id| tokens.look(Colors::Themes, id, Mode::Dark);
        assert_eq!(theme("black"), ColorLook::Swatch([0; 3]));
        assert_eq!(theme("dark"), ColorLook::Swatch([0x22; 3]));
        assert_eq!(theme("light"), ColorLook::Swatch([0xf9; 3]));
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

    #[test]
    fn the_compiled_tokens_are_the_files() {
        assert_eq!(Tokens::compiled().palettes.len(), 4);
    }
}
