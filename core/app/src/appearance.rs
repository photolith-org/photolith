// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Appearance as data: the design tokens, and the ones a UI needs under the
//! chosen theme.

use std::num::NonZeroU32;

use photolith_render::Checker;
use serde::{Deserialize, Serialize};
use toml::{Table, Value};

/// Compiled in, so the core reads no file.
const TOKEN_FILE: &str = include_str!("../../../design/tokens/tokens.toml");

/// What a token holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// An sRGB color.
    Color,
    /// A length in device-independent pixels.
    Length,
}

/// Every token by key. Add new ones here and to the file; a test checks both
/// agree.
const SCHEMA: [(&str, Kind); 4] = [
    ("canvas.surround", Kind::Color),
    ("canvas.checker-light", Kind::Color),
    ("canvas.checker-dark", Kind::Color),
    ("canvas.checker-square", Kind::Length),
];

/// The value of a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TokenValue {
    /// An sRGB color: red, green and blue.
    Color([u8; 3]),
    /// A length in device-independent pixels.
    Length(u32),
}

/// One token.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenEntry {
    /// Its key, such as `canvas.surround`.
    pub key: String,
    /// Its value.
    pub value: TokenValue,
}

/// The look of the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    /// The platform's own look. The UI takes everything from its toolkit
    /// except the published tokens.
    #[default]
    System,
}

/// The appearance to show.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppearanceState {
    /// The chosen theme.
    pub theme: Theme,
    /// The tokens that apply under it.
    pub tokens: Vec<TokenEntry>,
}

/// The tokens, checked against the schema.
#[derive(Clone, Debug)]
pub(crate) struct Tokens(Vec<TokenEntry>);

fn color(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').filter(|hex| hex.len() == 6)?;
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// The tokens in `file`, or what is wrong with it.
fn read(file: &str) -> Result<Tokens, String> {
    let table: Table = toml::from_str(file).map_err(|error| error.to_string())?;
    let mut tokens = Vec::new();
    for (key, kind) in SCHEMA {
        let (group, name) = key
            .split_once('.')
            .ok_or_else(|| format!("`{key}` has no group"))?;
        let value = table
            .get(group)
            .and_then(Value::as_table)
            .and_then(|group| group.get(name))
            .ok_or_else(|| format!("`{key}` is missing"))?;
        let value = match (kind, value) {
            (Kind::Color, Value::String(text)) => color(text).map(TokenValue::Color),
            (Kind::Length, Value::Integer(length)) => {
                u32::try_from(*length).ok().map(TokenValue::Length)
            }
            _ => None,
        };
        let value = value.ok_or_else(|| format!("`{key}` is not a {kind:?}"))?;
        tokens.push(TokenEntry {
            key: key.to_owned(),
            value,
        });
    }
    let known = |group: &str, name: &str| {
        SCHEMA
            .iter()
            .any(|(key, _)| *key == format!("{group}.{name}"))
    };
    for (group, names) in &table {
        let Some(names) = names.as_table() else {
            if group != "version" {
                return Err(format!("`{group}` is not a group"));
            }
            continue;
        };
        if let Some(name) = names.keys().find(|name| !known(group, name)) {
            return Err(format!("`{group}.{name}` is not in the schema"));
        }
    }
    Ok(Tokens(tokens))
}

impl Tokens {
    /// The compiled-in tokens. A bad file fails a test; if one slips
    /// through anyway, it's logged and the tokens are left out.
    pub(crate) fn compiled() -> Self {
        read(TOKEN_FILE).unwrap_or_else(|problem| {
            log::error!("the token file is wrong: {problem}");
            Self(Vec::new())
        })
    }

    fn get(&self, key: &str) -> Option<TokenValue> {
        self.0
            .iter()
            .find(|token| token.key == key)
            .map(|token| token.value)
    }

    fn color(&self, key: &str) -> [u8; 3] {
        match self.get(key) {
            Some(TokenValue::Color(color)) => color,
            _ => [128; 3],
        }
    }

    /// The transparency checkerboard. Square size taken as device pixels
    /// until the display scale reaches the core.
    pub(crate) fn checker(&self) -> Checker {
        let square = match self.get("canvas.checker-square") {
            Some(TokenValue::Length(length)) => length,
            _ => 8,
        };
        Checker {
            light: self.color("canvas.checker-light"),
            dark: self.color("canvas.checker-dark"),
            square: NonZeroU32::new(square).unwrap_or(NonZeroU32::MIN),
        }
    }

    /// What a UI needs under `theme`. For the system theme: just the canvas
    /// tokens, which are the same on every platform.
    pub(crate) fn state(&self, theme: Theme) -> AppearanceState {
        let tokens = match theme {
            Theme::System => self
                .0
                .iter()
                .filter(|token| token.key.starts_with("canvas."))
                .cloned()
                .collect(),
        };
        AppearanceState { theme, tokens }
    }
}

#[cfg(test)]
mod tests {
    use super::{TOKEN_FILE, Theme, TokenValue, color, read};

    #[test]
    fn the_token_file_matches_the_schema() {
        let tokens = read(TOKEN_FILE).unwrap();
        assert_eq!(
            tokens.get("canvas.surround"),
            Some(TokenValue::Color([128, 128, 128]))
        );
        assert_eq!(tokens.checker().square.get(), 8);
    }

    #[test]
    fn a_token_missing_misnamed_or_of_the_wrong_kind_is_found() {
        let whole = "[canvas]\nsurround = \"#808080\"\nchecker-light = \"#ffffff\"\nchecker-dark = \"#cccccc\"\nchecker-square = 8\n";
        assert!(read(whole).is_ok());
        assert!(
            read(&whole.replace("surround", "around"))
                .unwrap_err()
                .contains("canvas.surround")
        );
        assert!(
            read(&whole.replace("8\n", "\"8\"\n"))
                .unwrap_err()
                .contains("checker-square")
        );
        assert!(
            read(&format!("{whole}extra = 1\n"))
                .unwrap_err()
                .contains("canvas.extra")
        );
        assert!(read(&whole.replace("#ffffff", "white")).is_err());
    }

    #[test]
    fn colors_are_six_hex_digits_after_a_hash() {
        assert_eq!(color("#0a1B2c"), Some([10, 27, 44]));
        assert_eq!(color("0a1b2c"), None);
        assert_eq!(color("#0a1b2"), None);
        assert_eq!(color("#0a1b2g"), None);
        assert_eq!(color("#éé1b2c"), None);
    }

    #[test]
    fn the_system_theme_publishes_the_canvas_tokens() {
        let state = read(TOKEN_FILE).unwrap().state(Theme::System);
        let keys: Vec<&str> = state
            .tokens
            .iter()
            .map(|token| token.key.as_str())
            .collect();
        assert_eq!(
            keys,
            [
                "canvas.surround",
                "canvas.checker-light",
                "canvas.checker-dark",
                "canvas.checker-square"
            ]
        );
    }
}
