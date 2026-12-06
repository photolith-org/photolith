// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The logo's forms. One drawing is the source, `design/logo/logo.svg`: a
//! 108-unit square whose inner 66 hold the mark, so that a platform which
//! masks or crops an icon has room to. From it come that inner square
//! alone, and the desktop app icon: the inner square with rounded corners
//! under one pane of glass, lit along its rim, over a soft shadow.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::command::{Failure, Result};
use crate::workspace;

/// The drawing, from the workspace root.
const SOURCE: &str = "design/logo/logo.svg";
/// The inner square alone.
const SQUARE: &str = "design/logo/square.svg";
/// The desktop app icon.
pub(crate) const APP: &str = "design/logo/app.svg";

/// The source's side, and the side of the inner square that holds the
/// mark: an adaptive icon's 108 and 66.
const SIDE: f64 = 108.0;
const INNER: f64 = 66.0;

/// The app icon's canvas, and the rounded square on it: nine tenths of the
/// canvas, centered, the rest just room for its shadow. Chosen by the
/// maintainer over the 104 of 128 of desktop icon grids, which left the
/// icon looking small beside others.
const CANVAS: f64 = 128.0;
const BODY: f64 = 0.9 * CANVAS;
/// The corners: their radius as a share of the side, and how gradually
/// they turn into the sides, from 0 (a circular arc) to 1. Together, the
/// continuous corners of desktop app icons. Chosen.
const RADIUS: f64 = 0.225;
const SMOOTHING: f64 = 0.6;
/// How far in from the edge the glass's lit rim reaches, in the canvas's
/// units: a pixel at 128 pixels. Chosen.
const RIM: f64 = 1.0;
/// The shadow: layers of the body's shape, each grown by the first number
/// and as opaque as the second, and how far below the body they fall.
/// Chosen; layered shapes draw the same in every renderer, where a blur
/// filter does not.
const SHADOW: [(f64, f64); 6] = [
    (3.0, 0.025),
    (2.4, 0.035),
    (1.8, 0.045),
    (1.2, 0.055),
    (0.6, 0.065),
    (0.0, 0.075),
];
const SHADOW_DROP: f64 = 1.5;
/// The identifiers the app icon adds to the drawing's.
const OWN_IDS: [&str; 5] = ["body", "shadow", "glass", "glass-sheen", "glass-rim"];

/// Writes the logo's forms from the drawing.
pub(crate) fn run() -> Result<()> {
    let root = workspace::root()?;
    for (path, text) in outputs(&root)? {
        fs::write(&path, text).map_err(|error| failed(&path, &error))?;
    }
    println!("logo written: {SQUARE}, {APP}");
    Ok(())
}

/// Fails if the forms on disk are not what the drawing makes.
pub(crate) fn check() -> Result<()> {
    let root = workspace::root()?;
    let stale: Vec<String> = outputs(&root)?
        .into_iter()
        .filter(|(path, text)| fs::read_to_string(path).ok().as_ref() != Some(text))
        .map(|(path, _)| {
            path.strip_prefix(&root)
                .unwrap_or(&path)
                .display()
                .to_string()
        })
        .collect();
    if stale.is_empty() {
        Ok(())
    } else {
        Err(Failure(format!(
            "out of date: {}; run `cargo xtask logo`",
            stale.join(", ")
        )))
    }
}

/// Each form with where it goes.
fn outputs(root: &Path) -> Result<[(PathBuf, String); 2]> {
    let path = root.join(SOURCE);
    let source = fs::read_to_string(&path).map_err(|error| failed(&path, &error))?;
    let drawing =
        Drawing::read(&source).map_err(|problem| Failure(format!("{SOURCE}: {problem}")))?;
    Ok([
        (root.join(SQUARE), square(&drawing)),
        (root.join(APP), app(&drawing)),
    ])
}

fn failed(path: &Path, error: &std::io::Error) -> Failure {
    Failure(format!("{}: {error}", path.display()))
}

/// The parts of the drawing the forms are made of, as written in it.
struct Drawing<'a> {
    /// Its SPDX lines, which every form carries.
    header: String,
    title: Option<String>,
    /// What its `defs` hold, each written for its place in a form's.
    defs: Vec<String>,
    /// What it draws, in order, each written for a place under the root.
    shapes: Vec<Placed<'a>>,
}

/// An element as written in the source, and how deep it stood there.
struct Placed<'a> {
    text: &'a str,
    depth: usize,
}

impl Placed<'_> {
    /// The element at `depth`, two spaces a level, its inner lines moved
    /// with it.
    fn at(&self, depth: usize) -> String {
        let mut lines = self.text.lines();
        let mut out = format!("{}{}", "  ".repeat(depth), lines.next().unwrap_or_default());
        let was = "  ".repeat(self.depth);
        for line in lines {
            let inner = line.strip_prefix(&was).unwrap_or(line);
            let _ = write!(out, "\n{}{inner}", "  ".repeat(depth));
        }
        out
    }
}

impl<'a> Drawing<'a> {
    fn read(source: &'a str) -> std::result::Result<Self, String> {
        let document = roxmltree::Document::parse(source).map_err(|error| error.to_string())?;
        let svg = document.root_element();
        let view = format!("0 0 {SIDE} {SIDE}");
        if svg.tag_name().name() != "svg" || svg.attribute("viewBox") != Some(view.as_str()) {
            return Err(format!(
                "its root must be an `svg` with the view box `{view}`"
            ));
        }
        let mut drawing = Self {
            header: String::new(),
            title: None,
            defs: Vec::new(),
            shapes: Vec::new(),
        };
        for comment in document
            .root()
            .children()
            .filter(roxmltree::Node::is_comment)
        {
            let text = comment.text().unwrap_or_default().trim();
            if text.starts_with("SPDX-") {
                let _ = writeln!(drawing.header, "<!-- {text} -->");
            }
        }
        if drawing.header.is_empty() {
            return Err("it has no SPDX lines".to_owned());
        }
        for child in svg.children().filter(roxmltree::Node::is_element) {
            match child.tag_name().name() {
                "title" => drawing.title = child.text().map(str::to_owned),
                "defs" => {
                    for def in child.children().filter(roxmltree::Node::is_element) {
                        let text = &source[def.range()];
                        drawing.defs.push(Placed { text, depth: 2 }.at(2));
                    }
                }
                _ => drawing.shapes.push(Placed {
                    text: &source[child.range()],
                    depth: 1,
                }),
            }
        }
        let taken = svg
            .descendants()
            .filter_map(|node| node.attribute("id"))
            .find(|id| OWN_IDS.contains(id));
        if let Some(id) = taken {
            return Err(format!("the identifier `{id}` is the app icon's own"));
        }
        Ok(drawing)
    }

    /// The opening lines of a form: the declaration, the SPDX lines, what
    /// made it, and its root.
    fn open(&self, what: &str, size: f64, view: &str) -> String {
        let mut out = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{}\
             <!-- made by `cargo xtask logo` from {SOURCE}: {what} -->\n\
             <svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"{view}\">\n",
            self.header
        );
        if let Some(title) = &self.title {
            let _ = writeln!(out, "  <title>{title}</title>");
        }
        out
    }
}

/// The inner square alone, as the drawing has it.
fn square(drawing: &Drawing) -> String {
    let margin = (SIDE - INNER) / 2.0;
    let mut out = drawing.open(
        "its inner square",
        INNER,
        &format!("{margin} {margin} {INNER} {INNER}"),
    );
    out.push_str("  <defs>\n");
    for def in &drawing.defs {
        let _ = writeln!(out, "{def}");
    }
    out.push_str("  </defs>\n");
    for shape in &drawing.shapes {
        let _ = writeln!(out, "{}", shape.at(1));
    }
    out.push_str("</svg>\n");
    out
}

/// The desktop app icon: the inner square on a rounded body under glass,
/// over its shadow. The light falls from the top left: a sheen there fades
/// out before the middle, a faint shade deepens toward the foot, and the
/// rim shines most at those two corners.
fn app(drawing: &Drawing) -> String {
    let at = (CANVAS - BODY) / 2.0;
    let radius = RADIUS * BODY;
    let body = squircle(at, at, BODY, radius);
    let scale = BODY / INNER;
    let shift = at - scale * (SIDE - INNER) / 2.0;
    let (start, end) = (number(at), number(at + BODY));
    // a stroke along the edge, of which the body's clip keeps the inner half
    let rim = number(2.0 * RIM);

    let mut out = drawing.open(
        "its inner square as a desktop app icon",
        CANVAS,
        &format!("0 0 {CANVAS} {CANVAS}"),
    );
    let _ = write!(
        out,
        "  <defs>\n    <clipPath id=\"body\">\n      <path d=\"{body}\"/>\n    </clipPath>\n\
         \x20   <linearGradient id=\"glass-sheen\" gradientUnits=\"userSpaceOnUse\" x1=\"{start}\" y1=\"{start}\" x2=\"{end}\" y2=\"{end}\">\n\
         \x20     <stop offset=\"0\" stop-color=\"#FFFFFF\" stop-opacity=\"0.2\"/>\n\
         \x20     <stop offset=\"0.55\" stop-color=\"#FFFFFF\" stop-opacity=\"0\"/>\n\
         \x20     <stop offset=\"0.55\" stop-color=\"#000000\" stop-opacity=\"0\"/>\n\
         \x20     <stop offset=\"1\" stop-color=\"#000000\" stop-opacity=\"0.12\"/>\n\
         \x20   </linearGradient>\n\
         \x20   <linearGradient id=\"glass-rim\" gradientUnits=\"userSpaceOnUse\" x1=\"{start}\" y1=\"{start}\" x2=\"{end}\" y2=\"{end}\">\n\
         \x20     <stop offset=\"0\" stop-color=\"#FFFFFF\" stop-opacity=\"0.7\"/>\n\
         \x20     <stop offset=\"0.35\" stop-color=\"#FFFFFF\" stop-opacity=\"0.15\"/>\n\
         \x20     <stop offset=\"0.7\" stop-color=\"#FFFFFF\" stop-opacity=\"0.05\"/>\n\
         \x20     <stop offset=\"1\" stop-color=\"#FFFFFF\" stop-opacity=\"0.35\"/>\n\
         \x20   </linearGradient>\n"
    );
    for def in &drawing.defs {
        let _ = writeln!(out, "{def}");
    }
    out.push_str("  </defs>\n  <g id=\"shadow\" fill=\"#000000\">\n");
    for (grow, opacity) in SHADOW {
        let layer = squircle(
            at - grow,
            at - grow + SHADOW_DROP,
            BODY + 2.0 * grow,
            radius + grow,
        );
        let _ = writeln!(out, "    <path fill-opacity=\"{opacity}\" d=\"{layer}\"/>");
    }
    let _ = writeln!(
        out,
        "  </g>\n  <g clip-path=\"url(#body)\">\n    <g transform=\"matrix({0} 0 0 {0} {1} {1})\">",
        number(scale),
        number(shift)
    );
    for shape in &drawing.shapes {
        let _ = writeln!(out, "{}", shape.at(3));
    }
    let _ = write!(
        out,
        "    </g>\n\
         \x20   <g id=\"glass\">\n\
         \x20     <path fill=\"url(#glass-sheen)\" d=\"{body}\"/>\n\
         \x20     <path fill=\"none\" stroke=\"url(#glass-rim)\" stroke-width=\"{rim}\" d=\"{body}\"/>\n\
         \x20   </g>\n  </g>\n\
         \x20 <path fill=\"none\" stroke=\"#000000\" stroke-opacity=\"0.22\" stroke-width=\"0.5\" d=\"{body}\"/>\n</svg>\n"
    );
    out
}

/// Path data for a square of `side` at `x`, `y`, its corners continuous:
/// each a circular arc of `radius`, eased into the sides on both ends by a
/// cubic curve, as far along each side as [`SMOOTHING`] asks. Clockwise
/// from the top side.
fn squircle(x: f64, y: f64, side: f64, radius: f64) -> String {
    let reach = (1.0 + SMOOTHING) * radius;
    // the arc in the middle of the corner, and how far its ends lie apart
    // each way
    let arc = 90.0 * (1.0 - SMOOTHING);
    let chord = (arc / 2.0).to_radians().sin() * radius * std::f64::consts::SQRT_2;
    // the curve's last control segment, from its end at the arc back along
    // the arc's tangent
    let alpha = (90.0 - arc) / 2.0;
    let tangent = radius * (alpha / 2.0).to_radians().tan();
    let beta = (45.0 * SMOOTHING).to_radians();
    let along = tangent * beta.cos();
    let across = along * beta.tan();
    // the rest of the reach, split one to two between the curve's first
    // two control segments
    let third = (reach - chord - along - across) / 3.0;
    let first = 2.0 * third;

    let into = [
        (first, 0.0),
        (first + third, 0.0),
        (first + third + along, across),
    ];
    let out_of = [
        (across, along),
        (across, third + along),
        (across, first + third + along),
    ];
    let straight = side - 2.0 * reach;
    // absolute points, each rounded on its own, so no error adds up
    let mut at = (x + side - reach, y);
    let point = |(px, py): (f64, f64)| format!("{} {}", number(px), number(py));
    let mut data = format!("M{}", point(at));
    for quarter in 0..4 {
        // each corner is the first turned by a quarter, clockwise
        let turn = |(dx, dy): (f64, f64)| (0..quarter).fold((dx, dy), |(dx, dy), _| (-dy, dx));
        let from = |start: (f64, f64), offset: (f64, f64)| {
            let (dx, dy) = turn(offset);
            (start.0 + dx, start.1 + dy)
        };
        let curve = |start: (f64, f64), points: &[(f64, f64); 3]| {
            let points = points.map(|offset| from(start, offset));
            (format!("C{}", points.map(point).join(" ")), points[2])
        };
        let (eased, end) = curve(at, &into);
        let arc_end = from(end, (chord, chord));
        let (out, end) = curve(arc_end, &out_of);
        let r = number(radius);
        let _ = write!(data, "{eased}A{r} {r} 0 0 1 {}{out}", point(arc_end));
        at = from(end, (0.0, straight));
        if quarter < 3 {
            let _ = write!(data, "L{}", point(at));
        }
    }
    data.push('Z');
    data
}

/// A number with at most three decimals, a thousandth of a unit, and no
/// `-0`.
fn number(value: f64) -> String {
    let rounded = (value * 1e3).round() / 1e3;
    format!("{}", rounded + 0.0)
}

#[cfg(test)]
mod tests {
    use kurbo::{BezPath, PathEl, Point, Shape, Vec2, flatten};

    use super::{BODY, CANVAS, Drawing, INNER, RADIUS, SHADOW, SHADOW_DROP, app, square, squircle};

    fn drawing(view: &str, id: &str) -> String {
        // REUSE-IgnoreStart
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!-- SPDX-FileCopyrightText: 2026 Photolith contributors -->\n\
             <!-- SPDX-License-Identifier: GPL-3.0-or-later -->\n\
             <svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{view}\">\n  <title>Mark</title>\n  <defs>\n    <linearGradient id=\"shade\">\n      <stop offset=\"0\"/>\n    </linearGradient>\n  </defs>\n  <g id=\"{id}\">\n    <rect width=\"108\" height=\"108\"/>\n  </g>\n</svg>\n"
        )
        // REUSE-IgnoreEnd
    }

    /// Every point where the outline changes direction, in order.
    fn outline(data: &str) -> Vec<Point> {
        let path = BezPath::from_svg(data).unwrap();
        let mut points = Vec::new();
        flatten(path, 0.0005, |element| match element {
            PathEl::MoveTo(point) | PathEl::LineTo(point) => points.push(point),
            _ => {}
        });
        points
    }

    #[test]
    fn the_rounded_square_fills_its_square_and_turns_without_a_kink() {
        let data = squircle(12.0, 12.0, 104.0, RADIUS * 104.0);
        let bounds = BezPath::from_svg(&data).unwrap().bounding_box();
        for (edge, expected) in [
            (bounds.x0, 12.0),
            (bounds.y0, 12.0),
            (bounds.x1, 116.0),
            (bounds.y1, 116.0),
        ] {
            assert!((edge - expected).abs() < 1e-3, "{bounds:?}");
        }
        let points = outline(&data);
        let mut turning = 0.0;
        for window in points.windows(3) {
            let (a, b): (Vec2, Vec2) = (window[1] - window[0], window[2] - window[1]);
            if a.hypot() < 1e-9 || b.hypot() < 1e-9 {
                continue;
            }
            let angle = a.cross(b).atan2(a.dot(b));
            // clockwise on screen, never back, and never a corner
            assert!(angle > -1e-6, "turns back at {}", window[1]);
            assert!(angle.to_degrees() < 2.0, "a kink at {}", window[1]);
            turning += angle;
        }
        // all the way round, once
        assert!((turning.to_degrees() - 360.0).abs() < 5.0, "{turning}");
    }

    #[test]
    fn the_square_is_the_inner_part_of_the_drawing() {
        let source = drawing("0 0 108 108", "mark");
        let square = square(&Drawing::read(&source).unwrap());
        assert!(square.contains(&format!("width=\"{INNER}\"")));
        assert!(square.contains("viewBox=\"21 21 66 66\""), "{square}");
        assert!(square.contains("  <title>Mark</title>\n"), "{square}");
        assert!(square.contains("\n    <linearGradient id=\"shade\">\n      <stop offset=\"0\"/>\n    </linearGradient>\n"), "{square}");
        assert!(
            square.contains(
                "\n  <g id=\"mark\">\n    <rect width=\"108\" height=\"108\"/>\n  </g>\n"
            ),
            "{square}"
        );
        // REUSE-IgnoreStart
        assert!(square.contains("SPDX-License-Identifier: GPL-3.0-or-later"));
        // REUSE-IgnoreEnd
    }

    #[test]
    fn the_app_icon_draws_the_inner_square_inside_its_rounded_body() {
        let source = drawing("0 0 108 108", "mark");
        let icon = app(&Drawing::read(&source).unwrap());
        // 66 units fill the 115.2 of the body, which starts 6.4 in
        let clipped = icon.find("<g clip-path=\"url(#body)\">").unwrap();
        let mark = icon.find("<g id=\"mark\">").unwrap();
        assert!(clipped < mark);
        assert!(
            icon.contains("matrix(1.745 0 0 1.745 -30.255 -30.255)"),
            "{icon}"
        );
        assert!(roxmltree::Document::parse(&icon).is_ok());
    }

    #[test]
    fn every_layer_of_the_shadow_stays_on_the_canvas() {
        let at = (CANVAS - BODY) / 2.0;
        for (grow, _) in SHADOW {
            let (side, radius) = (BODY + 2.0 * grow, RADIUS * BODY + grow);
            let data = squircle(at - grow, at - grow + SHADOW_DROP, side, radius);
            let bounds = BezPath::from_svg(&data).unwrap().bounding_box();
            for edge in [bounds.x0, bounds.y0, bounds.x1, bounds.y1] {
                assert!((0.0..=CANVAS).contains(&edge), "{grow}: {bounds:?}");
            }
        }
    }

    #[test]
    fn a_drawing_of_another_size_or_with_a_clashing_identifier_is_refused() {
        assert!(Drawing::read(&drawing("0 0 100 100", "mark")).is_err());
        assert!(Drawing::read(&drawing("0 0 108 108", "body")).is_err());
        assert!(Drawing::read(&drawing("0 0 108 108", "mark").replace("SPDX", "Note")).is_err());
    }
}
