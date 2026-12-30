// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What stylesheets say of colors.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::mem::take;

/// What colors a widget. `unset` for all of them leaves it without a color of its own. A border is
/// one of them, as it is nothing but its color; so is an icon that a stylesheet draws.
pub(super) const COLORS: [&str; 18] = [
    "color",
    "background",
    "background-blend-mode",
    "border",
    "outline",
    "box-shadow",
    "text-shadow",
    "text-decoration-color",
    "caret-color",
    "-gtk-secondary-caret-color",
    "-gtk-icon-source",
    "-gtk-icon-style",
    "-gtk-icon-palette",
    "-gtk-icon-shadow",
    "-gtk-icon-filter",
    "filter",
    "backdrop-filter",
    "opacity",
];

/// What a user's stylesheet can say of the parts of a window.
const FILLS: [&str; 8] = [
    "color",
    "background",
    "background-color",
    "background-image",
    "border",
    "outline",
    "box-shadow",
    "text-shadow",
];

/// The parts of a window that a style fills or leaves bare. Controls are none of them: they show
/// their state by a color, which would be lost with the colors that the user's stylesheet brings.
const PARTS: [&str; 26] = [
    "window",
    "widget",
    "box",
    "clamp",
    "stack",
    "paned",
    "notebook",
    "scrolledwindow",
    "statuspage",
    "preferencespage",
    "headerbar",
    "toolbarview",
    "tabbar",
    "tabview",
    "overlay-split-view",
    "navigation-split-view",
    "navigation-view",
    "navigation-view-page",
    "multi-layout-view",
    "bottom-sheet",
    ".background",
    ".sidebar-pane",
    ".content-pane",
    ".overlay-pane",
    ".top-bar",
    ".bottom-bar",
];

/// Those of them that hold other large parts and no control.
const PANES: [&str; 7] = [
    "toolbarview",
    "tabview",
    "overlay-split-view",
    "navigation-split-view",
    "navigation-view",
    "navigation-view-page",
    ".content-pane",
];

/// All that a value can be made of, beside numbers and variables, without bringing a color.
const COLORLESS: [&str; 17] = [
    "none",
    "transparent",
    "currentcolor",
    "inherit",
    "unset",
    "solid",
    "dashed",
    "dotted",
    "inset",
    "image",
    "color-mix",
    "in",
    "srgb",
    "var",
    "calc",
    "+",
    "-",
];

struct Rule {
    /// The media queries around it.
    media: Vec<String>,
    selector: String,
    /// Names and values.
    declarations: Vec<(String, String)>,
}

/// The rules of `sheet` with nothing but their colors, each variable's name with `prefix`.
pub(super) fn colors_of(sheet: &str, prefix: &str) -> String {
    let mut css = String::new();
    for rule in rules(sheet) {
        let colors = rule.declarations.iter().filter(|(name, _)| is_color(name));
        write(&mut css, &rule.media, &rule.selector, colors, prefix);
    }
    css
}

/// The style in a user's `sheet`, each variable's name with `prefix`: which parts of a window are
/// filled, with the color of one of libadwaita's `variables`, and which are bare. A color that the
/// sheet brings is left out. What it imports is not looked at.
///
/// A sheet that leaves the sidebars bare shows the window through them, whose color is then theirs.
pub(super) fn style_of(sheet: &str, variables: &BTreeSet<&str>, prefix: &str) -> String {
    let rules = rules(sheet);
    let known = known_in(&rules, variables);
    let says = |(name, value): &&(String, String)| {
        let own = name.starts_with("--") && !variables.contains(name.as_str());
        (own || FILLS.contains(&name.as_str())) && is_colorless(value, &known)
    };
    let fill = ["background", "background-color"];
    let bare: BTreeSet<_> = clearing(&rules, ".sidebar-pane", &fill)
        .map(|rule| &rule.media)
        .collect();
    let mut css = String::new();
    for rule in &rules {
        let fills = |(name, _): &(String, String)| name.starts_with("background");
        for selector in selectors(&rule.selector).filter(|selector| is_part(selector)) {
            let said = rule.declarations.iter().filter(says);
            write(&mut css, &rule.media, selector, said, prefix);
            let brings = |one: &(String, String)| fills(one) && !says(&one);
            if element(subject(selector)) == "window" && rule.declarations.iter().any(brings) {
                let state = if subject(selector).contains(":backdrop") {
                    "backdrop"
                } else {
                    "bg"
                };
                let color = format!("var(--sidebar-{state}-color)");
                let color = ("background-color".to_owned(), color);
                for media in &bare {
                    let media = [rule.media.as_slice(), media.as_slice()].concat();
                    write(&mut css, &media, selector, [&color], prefix);
                }
            }
        }
    }
    css
}

/// Rules that take the shadow from `own` where `sheet` takes from libadwaita's `part` of a window, a
/// style class, the one that is its border or parts it from what it lies over.
pub(super) fn without_shadow(sheet: &str, part: &str, own: &str) -> String {
    let mut css = String::new();
    let none = ("box-shadow".to_owned(), "none".to_owned());
    for rule in clearing(&rules(sheet), part, &["box-shadow"]) {
        write(&mut css, &rule.media, own, [&none], "--");
    }
    css
}

/// Those of `rules` that set one of `properties` of `part` to nothing in every window.
fn clearing<'a>(
    rules: &'a [Rule],
    part: &str,
    properties: &[&str],
) -> impl Iterator<Item = &'a Rule> {
    let nothing = |(name, value): &(String, String)| {
        properties.contains(&name.as_str()) && ["none", "transparent"].contains(&value.as_str())
    };
    // libadwaita has the shadow of a bar on a raised one.
    let beside = ["raised", "border", "dir(ltr)", "dir(rtl)"];
    let every = move |one: &str| {
        let subject = subject(one);
        let mut said = subject[element(subject).len()..].split(['.', ':']).skip(1);
        // One in another of its kind is bare in libadwaita too.
        one.matches(part).count() == 1
            && subject.contains(part)
            && !one.contains(":backdrop")
            && said.all(|said| said == &part[1..] || beside.contains(&said))
    };
    rules.iter().filter(move |rule| {
        selectors(&rule.selector).any(every) && rule.declarations.iter().any(nothing)
    })
}

/// The variables that `css` sets.
pub(super) fn set_in(css: &str) -> BTreeSet<&str> {
    let lines = css.lines().map(str::trim);
    let set = lines.filter(|line| line.starts_with("--"));
    set.filter_map(|line| Some(line.split_once(':')?.0))
        .collect()
}

/// libadwaita's `variables`, and those of `rules` that never hold a color they bring.
fn known_in<'a>(rules: &'a [Rule], variables: &BTreeSet<&'a str>) -> BTreeSet<&'a str> {
    let set = rules.iter().flat_map(|rule| &rule.declarations);
    let set = set.filter(|(name, _)| name.starts_with("--"));
    let set = set.filter(|(name, _)| !variables.contains(name.as_str()));
    let mut known = variables.clone();
    known.extend(set.clone().map(|(name, _)| name.as_str()));
    loop {
        let brings = |(name, value): &&(String, String)| {
            known.contains(name.as_str()) && !is_colorless(value, &known)
        };
        // One can be made from another.
        let Some((name, _)) = set.clone().find(brings) else {
            return known;
        };
        known.remove(name.as_str());
    }
}

/// Whether `value` is made of nothing but numbers, `known` variables, and words that are no color.
fn is_colorless(value: &str, known: &BTreeSet<&str>) -> bool {
    let words = value.split(|sign: char| sign.is_whitespace() || ",()/*".contains(sign));
    words.filter(|word| !word.is_empty()).all(|word| {
        let number = word.trim_start_matches(['-', '+', '.']);
        let number = number.starts_with(|sign: char| sign.is_ascii_digit())
            && number
                .chars()
                .all(|sign| sign.is_ascii_alphanumeric() || ".%".contains(sign));
        number || known.contains(word) || COLORLESS.contains(&word.to_ascii_lowercase().as_str())
    })
}

/// Whether the property or variable `name` colors something.
fn is_color(name: &str) -> bool {
    let ends = |ends: &[&str]| ends.iter().any(|end| name.ends_with(end));
    if name.starts_with("--") {
        return ends(&["-color", "-opacity", "-oklab"]);
    }
    let part = |color: &&str| {
        let part = name.strip_prefix(*color);
        part.is_some_and(|part| part.is_empty() || part.starts_with('-'))
    };
    !ends(&["-radius", "-spacing", "-offset"]) && COLORS.iter().any(part)
}

/// Whether what `selector` stands for is a large part of a window, or a child of one by its place.
fn is_part(selector: &str) -> bool {
    let named = |one: &str, among: &[&str]| {
        let element = element(one);
        let class = |part: &&str| {
            let more = one.strip_prefix(*part);
            part.starts_with('.') && more.is_some_and(|more| !more.starts_with(is_named))
        };
        among.contains(&element) || element.is_empty() && among.iter().any(class)
    };
    let subject = subject(selector);
    if subject.starts_with(":not(") {
        // libadwaita has a plain `widget` around a pane, and also around the buttons of a header.
        let holder = holder(selector).map(|holder| match element(self::subject(holder)) {
            "widget" => self::holder(holder).unwrap_or_default(),
            _ => holder,
        });
        return holder.is_some_and(|holder| named(self::subject(holder), &PANES));
    }
    subject.starts_with(":root") || named(subject, &PARTS)
}

/// What `selector` says of the widget that directly holds the one it stands for.
fn holder(selector: &str) -> Option<&str> {
    let before = selector.trim_end().strip_suffix(subject(selector))?;
    before.trim_end().strip_suffix('>')
}

/// Whether `sign` can be in the name of an element or a class.
fn is_named(sign: char) -> bool {
    sign.is_ascii_alphanumeric() || sign == '-'
}

/// Each of the selectors in a list of them.
fn selectors(list: &str) -> impl Iterator<Item = &str> {
    split_outside(list, |sign| sign == ',').map(str::trim)
}

/// The last part of `selector`, which tells the widget itself.
fn subject(selector: &str) -> &str {
    parts(selector).last().unwrap_or_default()
}

/// What `selector` says of each widget on the way to the one it stands for.
fn parts(selector: &str) -> impl Iterator<Item = &str> {
    split_outside(selector, |sign| {
        sign.is_whitespace() || ">+~".contains(sign)
    })
}

/// The name of the element in a part of a selector, if it has one.
fn element(subject: &str) -> &str {
    let end = subject.find(|sign| !is_named(sign));
    &subject[..end.unwrap_or(subject.len())]
}

/// Splits `text` where `splits` says so outside of parentheses.
fn split_outside(text: &str, splits: impl Fn(char) -> bool) -> impl Iterator<Item = &str> {
    let mut depth = 0_i32;
    let split = text.split(move |sign| {
        depth = match sign {
            '(' => depth + 1,
            ')' => (depth - 1).max(0),
            _ => depth,
        };
        depth == 0 && splits(sign)
    });
    split.filter(|part| !part.is_empty())
}

fn write<'a>(
    css: &mut String,
    media: &[String],
    selector: &str,
    declarations: impl IntoIterator<Item = &'a (String, String)>,
    prefix: &str,
) {
    let said = declarations.into_iter().fold(String::new(), |said, one| {
        said + &format!("{}: {}; ", one.0, one.1).replace("--", prefix)
    });
    if !said.is_empty() {
        let open = media.iter().map(|query| query.to_owned() + " { ");
        let open: String = open.collect();
        let _ = writeln!(
            css,
            "{open}{selector} {{ {said}}}{}",
            " }".repeat(media.len())
        );
    }
}

/// Reads a stylesheet, without its comments, animations and whatever else is no rule.
fn rules(sheet: &str) -> Vec<Rule> {
    enum Block {
        Media(String),
        Rule(String, Vec<(String, String)>),
        Other,
    }

    let mut rules = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut text = String::new();
    let mut signs = sheet.chars().peekable();
    while let Some(sign) = signs.next() {
        match sign {
            '/' if signs.next_if_eq(&'*').is_some() => {
                while let Some(sign) = signs.next() {
                    if sign == '*' && signs.next_if_eq(&'/').is_some() {
                        break;
                    }
                }
            }
            '"' | '\'' => {
                text.push(sign);
                while let Some(inner) = signs.next() {
                    text.push(inner);
                    if inner == '\\' {
                        text.extend(signs.next());
                    } else if inner == sign {
                        break;
                    }
                }
            }
            '{' => {
                let head = take(&mut text).trim().to_owned();
                let media = head.to_ascii_lowercase().starts_with("@media");
                blocks.push(match blocks.last() {
                    Some(Block::Rule(..) | Block::Other) => Block::Other,
                    _ if media => Block::Media(head),
                    _ if head.starts_with('@') => Block::Other,
                    _ => Block::Rule(head, Vec::new()),
                });
            }
            ';' | '}' => {
                let said = take(&mut text);
                if let (Some(Block::Rule(_, declarations)), Some((name, value))) =
                    (blocks.last_mut(), said.split_once(':'))
                {
                    declarations.push((name.trim().to_owned(), value.trim().to_owned()));
                }
                if sign == '}'
                    && let Some(Block::Rule(selector, declarations)) = blocks.pop()
                {
                    let media = blocks.iter().filter_map(|block| match block {
                        Block::Media(query) => Some(query.clone()),
                        _ => None,
                    });
                    rules.push(Rule {
                        media: media.collect(),
                        selector,
                        declarations,
                    });
                }
            }
            _ => text.push(sign),
        }
    }
    rules
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{colors_of, style_of, without_shadow};

    #[test]
    fn a_rule_is_left_with_its_colors_alone() {
        let sheet = "/* a; note { */ @define-color red #f00;\n\
            button { min-height: 24px; /* why; */ color: red; border-radius: 9px; border: 1px }\n\
            box { margin: 6px; outline-offset: 2px; }\n\
            @media (prefers-contrast: more) { a, b { padding: 0; outline-color: red; }\n\
            c { opacity: 50%; } }\n\
            @keyframes k { from { color: red; } to { color: blue; }}\n\
            :root { --card-bg-color: var(--red-color); --window-radius: 15px; }";
        assert_eq!(
            colors_of(sheet, "--my-"),
            "button { color: red; border: 1px; }\n\
             @media (prefers-contrast: more) { a, b { outline-color: red; } }\n\
             @media (prefers-contrast: more) { c { opacity: 50%; } }\n\
             :root { --my-card-bg-color: var(--my-red-color); }\n"
        );
    }

    fn style(sheet: &str) -> String {
        let variables = BTreeSet::from(["--view-bg-color", "--sidebar-bg-color"]);
        style_of(sheet, &variables, "--")
    }

    #[test]
    fn which_parts_are_filled_or_bare_is_a_stylesheets_style() {
        for said in [
            "headerbar { background: none; }\n",
            "stack { background-color: var(--view-bg-color); box-shadow: none; }\n",
            "toolbarview > :not(.top-bar, .a) { border: 1px solid currentColor; }\n",
            "overlay-split-view > widget:not(.sidebar-pane) > :not(.a) { border: 1px solid currentColor; }\n",
            "box { background: color-mix(in srgb, var(--view-bg-color) 50%, transparent); }\n",
            ":root { --island: var(--view-bg-color); --gap: 5px; }\nbox { background: var(--island); }\n",
        ] {
            assert_eq!(style(said), said);
        }
    }

    #[test]
    fn no_color_that_a_stylesheet_brings_is_its_style() {
        for brought in [
            "box { background-color: #ff00ff }",
            "box { color: Magenta; }",
            "box { color: m\\61genta; }",
            "box { border: 1px solid#ff00ff; }",
            "box { border: 1px solid@pink; }",
            "box { border: 1px solid rgba(255, 0, 255, 0.5); }",
            "box { background-color: rgb(from var(--view-bg-color) 255 0 255); }",
            "box { background-color: oklch(from currentColor 0.7 0.3 328); }",
            "box { background: image(@pink); }",
            "box { background-image: URL(\"pink;}.png\"); }",
            "box { background-image: -gtk-icontheme('pink'); }",
            "box { background-color: var(--view-bg-color, magenta); }",
            "box { background-color: var(--unknown); }",
            "box { filter: hue-rotate(90deg); opacity : 0.2; background-blend-mode : difference; }",
            ":root { --view-bg-color : magenta; }",
            ":root { --pink : magenta; --glass: var(--pink); }\nbox { background: var(--glass); }",
            "box { background: none /* ; } box { color: magenta; }",
            "@KEYFRAMES k { from { background: none; } }",
        ] {
            assert_eq!(style(brought), "", "{brought}");
        }
    }

    #[test]
    fn a_control_keeps_the_colors_of_its_states() {
        assert_eq!(style("button { background: none; }"), "");
        assert_eq!(style("headerbar button.flat { background: none; }"), "");
        for of_any in [
            ":not(.raised)",
            "window :not(.raised)",
            "toolbarview :not(.raised)",
            "headerbar > :not(.raised)",
            "button > :not(.raised)",
            "headerbar widget > :not(.raised)",
            "widget > :not(.raised)",
            ".top-bar-button",
        ] {
            assert_eq!(
                style(&format!("{of_any} {{ background: none; }}")),
                "",
                "{of_any}"
            );
        }
        assert_eq!(
            style("row, headerbar { background: none; }"),
            "headerbar { background: none; }\n"
        );
    }

    #[test]
    fn a_shadow_goes_where_a_stylesheet_takes_libadwaitas() {
        let gone = |sheet: &str, part| without_shadow(sheet, part, "own");
        for sheet in [
            "window .sidebar-pane:dir(ltr) { box-shadow: none; }",
            ".a, .sidebar-pane { color: red; box-shadow: none }",
        ] {
            let own = "own { box-shadow: none; }\n";
            assert_eq!(gone(sheet, ".sidebar-pane"), own, "{sheet}");
        }
        for sheet in [
            ".sidebar-pane .sidebar-pane { box-shadow: none; }",
            ".sidebar-pane { box-shadow: inset 1px 0 red; }",
            ".sidebar-pane button { box-shadow: none; }",
            ".sidebar-pane-item { box-shadow: none; }",
            "widget:not(.sidebar-pane) { box-shadow: none; }",
            ".sidebar-pane:not(.end) { box-shadow: none; }",
            ".sidebar-pane:backdrop { box-shadow: none; }",
            "window:backdrop .sidebar-pane { box-shadow: none; }",
            ".top-bar { box-shadow: none; }",
        ] {
            assert_eq!(gone(sheet, ".sidebar-pane"), "", "{sheet}");
        }
        let raised = "toolbarview > .top-bar.raised.border { box-shadow: none; }";
        assert_eq!(gone(raised, ".top-bar"), "own { box-shadow: none; }\n");
        let light = "@media (prefers-color-scheme: light)";
        assert_eq!(
            gone(
                &format!("{light} {{ .raised.top-bar {{ box-shadow: none; }} }}"),
                ".top-bar"
            ),
            format!("{light} {{ own {{ box-shadow: none; }} }}\n")
        );
    }

    #[test]
    fn a_window_seen_through_bare_sidebars_has_their_color() {
        let shell = "window.csd, windowcontrols { background-color: #333; }\n\
            window:backdrop { background: #222; }\n";
        assert_eq!(style(shell), "");
        let nested = ".sidebar-pane .sidebar-pane { background-color: transparent; }\n";
        assert_eq!(style(&format!("{shell}{nested}")), nested);
        let plain = ".sidebar-pane { background-image: none; }\n";
        assert_eq!(style(&format!("{shell}{plain}")), plain);
        assert_eq!(
            style(&format!(
                "{shell}window .sidebar-pane {{ background: none; }}"
            )),
            "window.csd { background-color: var(--sidebar-bg-color); }\n\
             window:backdrop { background-color: var(--sidebar-backdrop-color); }\n\
             window .sidebar-pane { background: none; }\n"
        );
        let light = "@media (prefers-color-scheme: light)";
        let bare = format!("{light} {{ .sidebar-pane {{ background: none; }} }}\n");
        let window = "window { background-color: var(--sidebar-bg-color); }";
        assert_eq!(
            style(&format!("window {{ background: #333; }} {bare}")),
            format!("{light} {{ {window} }}\n{bare}")
        );
    }
}
