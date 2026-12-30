// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Static check rejecting literal colors, fonts, and pixel sizes in the UI code of `apps/`: Rust
//! source, interface templates, and style sheets, which may set lengths.

use std::io;
use std::path::Path;

use crate::command::{self, Failure, Result};
use crate::workspace;

const INTERFACES: &str = "apps";
/// Splits off trailing `#[cfg(test)]` modules (enforced by Clippy `items_after_test_module`).
const TESTS: &str = "\n#[cfg(test)]\n";
/// CSS length units; percentages are relative shares (e.g. `border-radius: 50%`).
const UNITS: [&str; 4] = ["px", "pt", "em", "rem"];
const COLOR_FUNCTIONS: [&str; 9] = [
    "rgb(", "rgba(", "hsl(", "hsla(", "hwb(", "lab(", "lch(", "oklab(", "oklch(",
];
const NO_COLORS: [&str; 6] = [
    "currentcolor",
    "inherit",
    "initial",
    "none",
    "transparent",
    "unset",
];
/// The names that turn up in practice, of the 148 that CSS has.
const NAMED_COLORS: [&str; 20] = [
    "black", "blue", "brown", "cyan", "gold", "gray", "green", "grey", "lime", "magenta", "maroon",
    "navy", "olive", "orange", "pink", "purple", "red", "silver", "white", "yellow",
];
const FONT_PROPERTIES: [&str; 3] = ["font:", "font-family:", "font-size:"];
const COLOR_CODE: [&str; 6] = [
    "RGBA::BLACK",
    "RGBA::BLUE",
    "RGBA::GREEN",
    "RGBA::RED",
    "RGBA::WHITE",
    "RGBA::parse",
];
const FONT_CODE: [&str; 3] = ["AttrFontDesc", "AttrSize", "FontDescription"];
/// GTK builder/setter methods (checked with or without `set_`) taking pixel sizes.
/// Character-based widths and generic names like `width` are intentionally excluded.
const SIZE_CALLS: [&str; 34] = [
    "bottom_margin",
    "child_spacing",
    "column_spacing",
    "content_height",
    "content_width",
    "default_height",
    "default_size",
    "default_width",
    "fixed_width",
    "height_request",
    "indent",
    "left_margin",
    "line_spacing",
    "margin_bottom",
    "margin_end",
    "margin_start",
    "margin_top",
    "max_content_height",
    "max_content_width",
    "max_sidebar_width",
    "maximum_size",
    "min_content_height",
    "min_content_width",
    "min_sidebar_width",
    "pixel_size",
    "right_margin",
    "row_spacing",
    "size_request",
    "spacing",
    "tightening_threshold",
    "top_margin",
    "width_request",
    "xpad",
    "ypad",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Literal {
    Color,
    Font,
    Size,
}

impl Literal {
    fn name(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Font => "font",
            Self::Size => "size",
        }
    }
}

pub(crate) fn check() -> Result<()> {
    let listing = command::output(
        "git",
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            INTERFACES,
        ],
    )?;
    let root = workspace::root()?;
    let mut files = 0_usize;
    let mut places = Vec::new();
    for path in listing.split('\0') {
        let Some(find) = reader(path) else {
            continue;
        };
        match std::fs::read_to_string(root.join(path)) {
            Ok(source) => {
                files += 1;
                places.extend(
                    find(&source)
                        .into_iter()
                        .map(|(line, literal)| format!("{path}:{line}: a {}", literal.name())),
                );
            }
            // Indexed file deleted from working tree.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Failure(format!("cannot read {path}: {error}"))),
        }
    }
    if files == 0 {
        return Err(Failure(format!("no UI code in `{INTERFACES}`")));
    }
    for place in &places {
        println!("    {place}");
    }
    if places.is_empty() {
        println!("    {files} files, no color, font or size written out");
        return Ok(());
    }
    Err(Failure(format!(
        "{} value(s) written out in UI code; use a design token or the toolkit's default",
        places.len()
    )))
}

/// A literal and the line it is on.
type Found = (usize, Literal);

/// What finds the literals in a file, or `None` where there is no UI code.
fn reader(path: &str) -> Option<fn(&str) -> Vec<Found>> {
    match Path::new(path).extension()?.to_str()? {
        "rs" => Some(literals),
        "css" => Some(in_style_sheet),
        "ui" => Some(in_template),
        _ => None,
    }
}

fn in_style_sheet(source: &str) -> Vec<Found> {
    let sheet = without_comments(source);
    let named = |text: &str| names_color(text).then_some(Literal::Color);
    let lines = (1..).zip(sheet.lines());
    lines
        .flat_map(|(line, text)| {
            let mut found: Vec<Literal> = in_string(text).collect();
            if !found.contains(&Literal::Color) {
                found.extend(named(text));
            }
            found.into_iter().map(move |literal| (line, literal))
        })
        .filter(|(_, literal)| *literal != Literal::Size)
        .collect()
}

fn in_template(source: &str) -> Vec<Found> {
    let size = |text: &str| {
        let (_, property) = text.split_once("<property name=\"")?;
        let (name, value) = property.split_once("\">")?;
        let value = value.split('<').next()?;
        let sizes = SIZE_CALLS.contains(&name.replace('-', "_").as_str());
        (sizes && is_size(value)).then_some(Literal::Size)
    };
    let lines = (1..).zip(source.lines());
    lines
        .filter_map(|(line, text)| Some((line, size(text)?)))
        .collect()
}

fn literals(source: &str) -> Vec<Found> {
    let source = source.split(TESTS).next().unwrap_or_default();
    let Parts { code, strings } = Parts::of(source);
    let mut found = in_calls(&code);
    for (line, text) in (1..).zip(code.lines()) {
        found.extend(in_code(text).map(|literal| (line, literal)));
    }
    for (line, text) in (1..).zip(strings.lines()) {
        found.extend(in_string(text).map(|literal| (line, literal)));
    }
    found.sort_by_key(|(line, _)| *line);
    found
}

/// Source split into code-only and string-only masks, preserving newlines for line numbers.
#[derive(Default)]
struct Parts {
    code: String,
    strings: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Code,
    String,
    Neither,
}

impl Parts {
    fn of(source: &str) -> Self {
        let chars: Vec<char> = source.chars().collect();
        let mut parts = Self::default();
        let mut at = 0;
        while at < chars.len() {
            let (kind, length) = piece(&chars, at);
            let end = (at + length).min(chars.len());
            for &char in &chars[at..end] {
                let kept = |wanted| {
                    if kind == wanted || char == '\n' {
                        char
                    } else {
                        ' '
                    }
                };
                parts.code.push(kept(Kind::Code));
                parts.strings.push(kept(Kind::String));
            }
            at = end;
        }
        parts
    }
}

fn piece(chars: &[char], at: usize) -> (Kind, usize) {
    let rest = &chars[at..];
    match rest {
        ['/', '/', ..] => {
            let line = rest.iter().take_while(|char| **char != '\n');
            (Kind::Neither, line.count())
        }
        ['/', '*', ..] => (Kind::Neither, block_comment(rest)),
        ['"', ..] => (Kind::String, string(rest, raw_hashes(&chars[..at]))),
        ['\'', '\\', _, tail @ ..] => {
            let escape = tail.iter().take_while(|char| **char != '\'');
            (Kind::Neither, 4 + escape.count())
        }
        // Distinguish char literals from lifetimes, which have no closing quote.
        ['\'', _, '\'', ..] => (Kind::Neither, 3),
        _ => (Kind::Code, 1),
    }
}

fn block_comment(rest: &[char]) -> usize {
    let (mut depth, mut at) = (0_usize, 0);
    while at < rest.len() {
        match rest[at..] {
            ['/', '*', ..] => {
                depth += 1;
                at += 2;
            }
            ['*', '/', ..] => {
                depth -= 1;
                at += 2;
                if depth == 0 {
                    break;
                }
            }
            _ => at += 1,
        }
    }
    at
}

fn raw_hashes(before: &[char]) -> Option<usize> {
    let hashes = before.iter().rev().take_while(|char| **char == '#').count();
    (before.iter().rev().nth(hashes) == Some(&'r')).then_some(hashes)
}

fn string(rest: &[char], raw: Option<usize>) -> usize {
    let mut at = 1;
    while let Some(char) = rest.get(at) {
        match (char, raw) {
            ('\\', None) => at += 2,
            ('"', None) => return at + 1,
            ('"', Some(hashes)) => {
                at += 1;
                let closing = rest[at..].iter().take_while(|char| **char == '#');
                if closing.count() >= hashes {
                    return at;
                }
            }
            _ => at += 1,
        }
    }
    rest.len()
}

fn in_code(line: &str) -> impl Iterator<Item = Literal> {
    let names = |words: &[&str]| words.iter().any(|word| line.contains(word));
    let color = names(&COLOR_CODE).then_some(Literal::Color);
    let font = names(&FONT_CODE).then_some(Literal::Font);
    color.into_iter().chain(font)
}

fn in_calls(code: &str) -> Vec<Found> {
    let mut found = Vec::new();
    for (open, _) in code.match_indices('(') {
        let (before, after) = (&code[..open], &code[open + 1..]);
        let head = before.trim_end_matches(is_word);
        let name = &before[head.len()..];
        let call = name.strip_prefix("set_").unwrap_or(name);
        let literal = if before.ends_with("RGBA::new") {
            let first = arguments(after).first().copied().unwrap_or_default();
            number(first).map(|_| Literal::Color)
        } else if SIZE_CALLS.contains(&call) || before.ends_with("gtk::Box::new") {
            arguments(after)
                .into_iter()
                .any(is_size)
                .then_some(Literal::Size)
        } else {
            None
        };
        if let Some(literal) = literal {
            found.push((1 + before.matches('\n').count(), literal));
        }
    }
    found
}

fn arguments(after: &str) -> Vec<&str> {
    let mut arguments = Vec::new();
    let (mut depth, mut start) = (0_usize, 0);
    for (at, char) in after.char_indices() {
        match char {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth > 0 => depth -= 1,
            ')' | ']' | '}' => {
                arguments.push(&after[start..at]);
                break;
            }
            ',' if depth == 0 => {
                arguments.push(&after[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    arguments
}

/// 0 clears spacing and -1 leaves a GTK size request unset.
fn is_size(argument: &str) -> bool {
    argument.trim() != "-1" && number(argument).is_some_and(is_positive)
}

fn number(argument: &str) -> Option<&str> {
    let number = argument.trim().trim_start_matches('-');
    let alone = number.chars().all(|char| is_word(char) || char == '.');
    let digits =
        number.trim_start_matches(|char: char| char.is_ascii_digit() || "._".contains(char));
    let digits = &number[..number.len() - digits.len()];
    (alone && number.starts_with(|char: char| char.is_ascii_digit())).then_some(digits)
}

fn in_string(line: &str) -> impl Iterator<Item = Literal> {
    let color = has_hex_color(line) || has_color_function(line) || has_named_color(line);
    let color = color.then_some(Literal::Color);
    let font = has_font(line).then_some(Literal::Font);
    let size = has_length(line).then_some(Literal::Size);
    color.into_iter().chain(font).chain(size)
}

fn has_hex_color(text: &str) -> bool {
    text.match_indices('#').any(|(at, _)| {
        let after = &text[at + 1..];
        let rest = after.trim_start_matches(|char: char| char.is_ascii_hexdigit());
        matches!(after.len() - rest.len(), 3 | 4 | 6 | 8) && !rest.starts_with(is_word)
    })
}

/// A style sheet without its comments, each line where it was. Unlike in Rust, `//` starts none.
fn without_comments(source: &str) -> String {
    let mut sheet = String::new();
    let mut chars = source.chars().peekable();
    let mut quote = None;
    while let Some(char) = chars.next() {
        if char == '\\' {
            sheet.push(char);
            sheet.extend(chars.next());
            continue;
        }
        if quote.is_none() && char == '/' && chars.next_if_eq(&'*').is_some() {
            sheet.push(' ');
            let mut last = ' ';
            for inside in chars.by_ref() {
                if inside == '\n' {
                    sheet.push(inside);
                }
                if (last, inside) == ('*', '/') {
                    break;
                }
                last = inside;
            }
            continue;
        }
        if quote == Some(char) {
            quote = None;
        } else if quote.is_none() && matches!(char, '"' | '\'') {
            quote = Some(char);
        }
        sheet.push(char);
    }
    sheet
}

/// Whether a line of a style sheet has a named color in any of its values.
fn names_color(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    let word = |char: char| is_word(char) || ".-#".contains(char);
    let mut words = line.split(|char| !word(char));
    words.any(|word| NAMED_COLORS.contains(&word))
}

fn has_color_function(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    COLOR_FUNCTIONS.iter().any(|function| {
        values(&text, function)
            .any(|value| value.starts_with(|char: char| char.is_ascii_digit() || char == '.'))
    })
}

fn has_named_color(text: &str) -> bool {
    values(text, "color:").any(|value| {
        let rest = value.trim_start_matches(|char: char| char.is_ascii_alphabetic());
        let word = value[..value.len() - rest.len()].to_ascii_lowercase();
        // Exclude CSS functions such as `var(` and `color-mix(`.
        !word.is_empty() && !rest.starts_with(['(', '-']) && !NO_COLORS.contains(&word.as_str())
    })
}

fn has_font(text: &str) -> bool {
    let text = &text.to_ascii_lowercase();
    let chosen = FONT_PROPERTIES.iter().any(|property| {
        values(text, property)
            .any(|value| !value.is_empty() && !value.starts_with('{') && !value.starts_with("var("))
    });
    chosen || values(text, "font-weight:").any(|value| value.starts_with(is_digit))
}

fn has_length(text: &str) -> bool {
    UNITS.iter().any(|unit| {
        text.match_indices(unit).any(|(at, _)| {
            let (before, after) = (&text[..at], &text[at + unit.len()..]);
            let head = before.trim_end_matches(|char: char| is_digit(char) || char == '.');
            is_positive(&before[head.len()..])
                && !head.ends_with(is_word)
                && !after.starts_with(is_word)
        })
    })
}

fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    text.match_indices(key)
        .map(move |(at, _)| text[at + key.len()..].trim_start())
}

fn is_positive(digits: &str) -> bool {
    digits.contains(|char: char| ('1'..='9').contains(&char))
}

fn is_digit(char: char) -> bool {
    char.is_ascii_digit()
}

fn is_word(char: char) -> bool {
    char.is_alphanumeric() || char == '_'
}

#[cfg(test)]
mod tests {
    use super::Literal::{Color, Font, Size};
    use super::{Literal, Parts, in_style_sheet, in_template, literals};

    fn kinds(source: &str) -> Vec<Literal> {
        let found = literals(source);
        found.into_iter().map(|(_, literal)| literal).collect()
    }

    #[test]
    fn a_color_written_out_is_found() {
        for source in [
            r#""color: #fff;""#,
            r###"(r##"fill="#1d1d1dff" "##)"###,
            r#""background: rgba(0, 0, 0, 0.5)""#,
            r#""oklch( .7 0.1 200)""#,
            r#""border-color: Red;""#,
            "gdk::RGBA::WHITE",
            "RGBA::parse(name)",
            "gdk::RGBA::new(0.0, green, blue, 1.0)",
        ] {
            assert_eq!(kinds(source), [Color], "{source}");
        }
    }

    #[test]
    fn a_font_written_out_is_found() {
        for source in [
            r#""font-family: Sans;""#,
            r#""font-size: small;""#,
            r#""font: {}", "font: bold""#,
            r#""font-weight: 600;""#,
            "pango::FontDescription::new()",
            "pango::AttrSize::new(size)",
        ] {
            assert_eq!(kinds(source), [Font], "{source}");
        }
    }

    #[test]
    fn a_size_written_out_is_found() {
        for source in [
            r#""padding: 12px;""#,
            r#""margin: 0 1.5em""#,
            r#""min-width:2rem}}""#,
            "row.set_spacing(6)",
            "builder.margin_start(12_i32)",
            "window.set_default_size(width, 900)",
            "WidgetExt::set_size_request(&strip, -1, 4)",
            "gtk::Box::new(gtk::Orientation::Vertical, 6)",
            "builder\n    .pixel_size(\n        16,\n    )",
        ] {
            assert_eq!(kinds(source), [Size], "{source}");
        }
    }

    #[test]
    fn tokens_toolkit_values_and_nothing_pass() {
        for source in [
            r#""color: var(--accent-fg-color); background-color: {tone};""#,
            r#""color: currentColor; background-color: transparent;""#,
            r#""background-color: color-mix(in srgb, var(--a) {share}%, transparent)""#,
            r#""{name}: rgba({red}, {green}, {blue}, {alpha:.3});""#,
            r#""font-weight: normal; font-size: {size}px; font-family: var(--font)""#,
            r#""padding: 0px {gap}px; border-radius: 50%;""#,
            r#""h264px, 3pts, {value:#06x}, issue #12""#,
            "row.set_spacing(0)",
            "row.set_spacing(0_i32)",
            "strip.set_size_request(-1, depth)",
            "strip.set_size_request(2 * gap, least(6, 4))",
            "entry.max_width_chars(5)",
            "gtk::Box::new(runs, 0)",
            "Box::new(5)",
            "gdk::RGBA::new(red, green, blue, 1.0)",
        ] {
            assert_eq!(kinds(source), [], "{source}");
        }
    }

    #[test]
    fn a_style_sheet_may_set_lengths_but_no_color_or_font() {
        let source = "\
/* color: #fff; */
.a { padding: 3px; color: var(--accent-color); }
.b { background-color: #fff; }
.c { font-size: small; }
";
        assert_eq!(in_style_sheet(source), [(3, Color), (4, Font)]);
        for color in [
            "background: red;",
            "background:red;",
            "border: 1px solid/* a */red;",
            "background: url(\"a/*b\"); color: red;",
            "background: url(\"a\\\"/*b\"); color: red;",
            "background: url(\"resource://a\"), red;",
            "border: 1px solid Black;",
            "color: RGB(255 0 0);",
            "background: color-mix(in srgb, white 5%, transparent);",
        ] {
            assert_eq!(in_style_sheet(color), [(1, Color)], "{color}");
        }
        assert_eq!(in_style_sheet("font-family: \"Some Sans\";"), [(1, Font)]);
        assert_eq!(in_style_sheet(".white-red > red-x { top: 0; }"), []);
    }

    #[test]
    fn a_template_sets_no_size() {
        let source = "\
<property name=\"margin-top\">6</property>
<property name=\"spacing\">0</property>
<property name=\"width-chars\">9</property>
";
        assert_eq!(in_template(source), [(1, Size)]);
    }

    #[test]
    fn comments_and_tests_are_left_out() {
        let source = "\
// set_spacing(6), \"12px\"
/* set_spacing(6) /* \"#fff\" */ \"12px\" */
fn shown() {}

#[cfg(test)]
mod tests {
    const CSS: &str = \"12px\";
}
";
        assert_eq!(literals(source), []);
        assert_eq!(kinds("(\"// /*\", \"12px\")"), [Size]);
    }

    #[test]
    fn each_is_reported_on_its_line() {
        let source = "\
fn style<'a>(quote: char, name: &'a str) -> String {
    let marks = ['\"', '\\'', '\\\\', '\\u{22}'];
    format!(
        \"
.a {{ color: red; }}
.b {{ padding: 3px; }} \\\" {name}\"
    );
    row.set_spacing(
        6,
    );
}
";
        assert_eq!(literals(source), [(5, Color), (6, Size), (8, Size)]);
    }

    #[test]
    fn source_is_told_apart_and_lines_stay() {
        let Parts { code, strings } = Parts::of("a(r#\"b\"c\"#, 'd')\n// e\n\"f\\\"g\" h");
        assert_eq!(code, "a(r#     #,    )\n    \n       h");
        assert_eq!(strings, "    \"b\"c\"       \n    \n\"f\\\"g\"  ");
        for source in [
            "\"", "\"\\", "r#\"a\"", "/*", "/* /* */", "'", "'\\", "'\\n",
        ] {
            assert_eq!(Parts::of(source).code.len(), source.len(), "{source}");
        }
    }
}
