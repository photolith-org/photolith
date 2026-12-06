// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The icon pipeline. The project's icons are drawn with round strokes on a
//! 24-unit grid (`design/icons/`), and GTK draws a symbolic icon by filling
//! its shapes, so each icon becomes filled outlines: every stroke expanded,
//! then everything merged into one shape, so that crossing strokes leave no
//! holes.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use i_overlay::core::fill_rule::FillRule;
use i_overlay::float::simplify::SimplifyShape;
use kurbo::{BezPath, Circle, Ellipse, Line, PathEl, Point, RoundedRect, Shape, Stroke};

use crate::command::{Failure, Result};
use crate::{logo, workspace};

/// The sources and their manifest, from the workspace root.
const SOURCES: &str = "design/icons";
/// Where the GTK app's icons go.
const GTK_ICONS: &str = "apps/linux/data/icons";
/// The resource list that bundles them into the app.
const GTK_RESOURCES: &str = "apps/linux/data/icons.gresource.xml";
/// Where GTK looks for an app's own icons: under its resource base path,
/// which is its application ID as a path.
const GTK_PREFIX: &str = "/org/photolith/editor/icons/scalable/actions";
/// Where GTK looks for the app's own icon, and the name it looks for: the
/// application ID.
const GTK_APP_PREFIX: &str = "/org/photolith/editor/icons/scalable/apps";
const GTK_APP_ICON: &str = "org.photolith.editor.svg";
/// Starts every GTK icon name. GTK searches the system's icon theme before
/// an app's own icons, so an unprefixed name the theme also has would show
/// the theme's drawing.
const GTK_NAME: &str = "photolith-";

/// How far a flattened curve may stray from the true one, in grid units:
/// under 0.03 device pixels for an icon drawn 64 pixels wide.
const TOLERANCE: f64 = 0.01;

/// The root attributes every source shares, as the upstream set draws: a
/// 24-unit grid, strokes two units wide with round ends and corners.
const DRAWING: [(&str, &str); 8] = [
    ("width", "24"),
    ("height", "24"),
    ("viewBox", "0 0 24 24"),
    ("fill", "none"),
    ("stroke", "currentColor"),
    ("stroke-width", "2"),
    ("stroke-linecap", "round"),
    ("stroke-linejoin", "round"),
];

/// Writes every platform's icons from the sources.
pub(crate) fn run() -> Result<()> {
    let root = workspace::root()?;
    let outputs = outputs(&root)?;
    let icons = root.join(GTK_ICONS);
    fs::create_dir_all(&icons).map_err(|error| failed(&icons, &error))?;
    for stray in strays(&icons, &outputs)? {
        fs::remove_file(&stray).map_err(|error| failed(&stray, &error))?;
    }
    for output in &outputs {
        fs::write(&output.path, &output.text).map_err(|error| failed(&output.path, &error))?;
    }
    println!("{} icons written", outputs.len() - 1);
    Ok(())
}

/// Fails if the icons on disk are not what the sources make.
pub(crate) fn check() -> Result<()> {
    let root = workspace::root()?;
    let outputs = outputs(&root)?;
    let mut stale: Vec<PathBuf> = outputs
        .iter()
        .filter(|output| fs::read_to_string(&output.path).ok().as_ref() != Some(&output.text))
        .map(|output| output.path.clone())
        .collect();
    stale.extend(strays(&root.join(GTK_ICONS), &outputs)?);
    if stale.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = stale
        .iter()
        .map(|path| {
            path.strip_prefix(&root)
                .unwrap_or(path)
                .display()
                .to_string()
        })
        .collect();
    Err(Failure(format!(
        "out of date: {}; run `cargo xtask icons`",
        names.join(", ")
    )))
}

/// One generated file.
struct Output {
    path: PathBuf,
    text: String,
}

/// Every generated file, made from the sources.
fn outputs(root: &Path) -> Result<Vec<Output>> {
    let sources = root.join(SOURCES);
    let manifest_path = sources.join("manifest.toml");
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|error| failed(&manifest_path, &error))
        .and_then(|text| {
            manifest(&text)
                .map_err(|problem| Failure(format!("{SOURCES}/manifest.toml: {problem}")))
        })?;
    let mut outputs = Vec::new();
    for icon in &manifest {
        let path = sources.join(format!("{}.svg", icon.name));
        let source = fs::read_to_string(&path).map_err(|error| failed(&path, &error))?;
        let shapes = source
            .strip_prefix(&icon.header())
            .ok_or_else(|| "its SPDX lines do not match the manifest".to_owned())
            .and_then(outline)
            .map_err(|problem| Failure(format!("{SOURCES}/{}.svg: {problem}", icon.name)))?;
        outputs.push(Output {
            path: root
                .join(GTK_ICONS)
                .join(format!("{GTK_NAME}{}-symbolic.svg", icon.name)),
            text: gtk_icon(icon, &shapes),
        });
    }
    outputs.push(Output {
        path: root.join(GTK_RESOURCES),
        text: gtk_resources(&manifest),
    });
    Ok(outputs)
}

/// Icons in the output folder that the sources no longer make.
fn strays(folder: &Path, outputs: &[Output]) -> Result<Vec<PathBuf>> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Ok(Vec::new());
    };
    let mut strays = Vec::new();
    for entry in entries {
        let path = entry.map_err(|error| failed(folder, &error))?.path();
        if !outputs.iter().any(|output| output.path == path) {
            strays.push(path);
        }
    }
    Ok(strays)
}

fn failed(path: &Path, error: &std::io::Error) -> Failure {
    Failure(format!("{}: {error}", path.display()))
}

/// One icon of the manifest, with the copyright and license of each set it
/// comes from.
#[derive(Debug)]
struct Icon {
    name: String,
    origins: Vec<(String, String)>,
}

impl Icon {
    /// The SPDX lines its source starts with and its outputs carry.
    fn header(&self) -> String {
        let mut header = String::new();
        let mut licenses = Vec::new();
        for (copyright, license) in &self.origins {
            // REUSE-IgnoreStart
            let _ = writeln!(header, "<!-- SPDX-FileCopyrightText: {copyright} -->");
            licenses.push(license.as_str());
        }
        let _ = writeln!(
            header,
            "<!-- SPDX-License-Identifier: {} -->",
            licenses.join(" AND ")
        );
        // REUSE-IgnoreEnd
        header
    }
}

/// Reads the manifest: each icon with the sets it comes from.
fn manifest(text: &str) -> std::result::Result<Vec<Icon>, String> {
    let table: toml::Table = text.parse().map_err(|error| format!("{error}"))?;
    let upstream = table
        .get("upstream")
        .and_then(toml::Value::as_table)
        .ok_or("no [upstream] table")?;
    let icons = table
        .get("icons")
        .and_then(toml::Value::as_table)
        .ok_or("no [icons] table")?;
    let field = |set: &str, key: &str| {
        upstream
            .get(set)
            .and_then(|set| set.get(key))
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
            .ok_or(format!("upstream `{set}` has no `{key}`"))
    };
    icons
        .iter()
        .map(|(name, sets)| {
            let sets = sets
                .as_array()
                .filter(|sets| !sets.is_empty())
                .ok_or(format!("`{name}` must list the sets it comes from"))?;
            let origins = sets
                .iter()
                .map(|set| {
                    let set = set.as_str().ok_or(format!("`{name}`: a set is a name"))?;
                    Ok((field(set, "copyright")?, field(set, "license")?))
                })
                .collect::<std::result::Result<_, String>>()?;
            Ok(Icon {
                name: name.clone(),
                origins,
            })
        })
        .collect()
}

/// Filled contours: shapes, each an outer edge and its holes.
type Shapes = Vec<Vec<Vec<[f64; 2]>>>;

/// The filled outline of a source drawing.
fn outline(source: &str) -> std::result::Result<Shapes, String> {
    let document = roxmltree::Document::parse(source).map_err(|error| error.to_string())?;
    let svg = document.root_element();
    if svg.tag_name().name() != "svg" {
        return Err("the drawing is not an `svg` element".to_owned());
    }
    for attribute in svg.attributes() {
        let known = DRAWING
            .iter()
            .any(|(name, value)| attribute.name() == *name && attribute.value() == *value);
        if !known && attribute.name() != "class" {
            return Err(format!(
                "unexpected `{}=\"{}\"` on the drawing",
                attribute.name(),
                attribute.value()
            ));
        }
    }
    let stroke = Stroke::new(2.0);
    let mut contours = Vec::new();
    for element in svg.children().filter(roxmltree::Node::is_element) {
        let (path, filled) = shape(&element)?;
        let mut own = contours_of(&kurbo::stroke(
            path.iter(),
            &stroke,
            &kurbo::StrokeOpts::default(),
            TOLERANCE,
        ));
        if filled {
            own.extend(contours_of(&path));
        }
        // each element merged on its own first, so that its outer edges run
        // one way round and its holes the other; merging them all then only
        // adds coverage and never cuts a hole where two strokes cross
        for shape in own.simplify_shape(FillRule::NonZero) {
            contours.extend(shape);
        }
    }
    Ok(contours.simplify_shape(FillRule::NonZero))
}

/// An element's path, and whether it is filled as well as stroked.
fn shape(element: &roxmltree::Node) -> std::result::Result<(BezPath, bool), String> {
    let tag = element.tag_name().name();
    let allowed: &[&str] = match tag {
        "path" => &["d"],
        "circle" => &["cx", "cy", "r", "fill"],
        "ellipse" => &["cx", "cy", "rx", "ry"],
        "rect" => &["x", "y", "width", "height", "rx", "ry", "fill"],
        "line" => &["x1", "y1", "x2", "y2"],
        "polyline" | "polygon" => &["points"],
        other => return Err(format!("unexpected element `{other}`")),
    };
    for attribute in element.attributes() {
        if !allowed.contains(&attribute.name()) {
            return Err(format!("unexpected `{}` on `{tag}`", attribute.name()));
        }
    }
    let filled = match element.attribute("fill") {
        None => false,
        Some("currentColor") => true,
        Some(other) => return Err(format!("unexpected fill `{other}`")),
    };
    let number = |name: &str| -> std::result::Result<f64, String> {
        element
            .attribute(name)
            .ok_or(format!("`{tag}` without `{name}`"))?
            .parse()
            .map_err(|_| format!("`{name}` on `{tag}` is not a number"))
    };
    let optional = |name: &str| element.attribute(name).map(|_| number(name)).transpose();
    let path = match tag {
        "path" => BezPath::from_svg(element.attribute("d").ok_or("`path` without `d`")?)
            .map_err(|error| format!("path data: {error}"))?,
        "circle" => Circle::new((number("cx")?, number("cy")?), number("r")?).to_path(TOLERANCE),
        "ellipse" => Ellipse::new(
            (number("cx")?, number("cy")?),
            (number("rx")?, number("ry")?),
            0.0,
        )
        .to_path(TOLERANCE),
        "rect" => {
            let (x, y) = (number("x")?, number("y")?);
            let radius = match (optional("rx")?, optional("ry")?) {
                (Some(rx), Some(ry)) if (rx - ry).abs() > f64::EPSILON => {
                    return Err("a `rect` with elliptical corners".to_owned());
                }
                (Some(radius), _) | (None, Some(radius)) => radius,
                (None, None) => 0.0,
            };
            RoundedRect::new(x, y, x + number("width")?, y + number("height")?, radius)
                .to_path(TOLERANCE)
        }
        "line" => Line::new(
            (number("x1")?, number("y1")?),
            (number("x2")?, number("y2")?),
        )
        .to_path(TOLERANCE),
        _ => polyline(
            element.attribute("points").ok_or("no `points`")?,
            tag == "polygon",
        )?,
    };
    Ok((path, filled))
}

/// The path through `points`, closed for a polygon.
fn polyline(points: &str, closed: bool) -> std::result::Result<BezPath, String> {
    let numbers: Vec<f64> = points
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .map(|word| word.parse().map_err(|_| format!("`{word}` in `points`")))
        .collect::<std::result::Result<_, _>>()?;
    if numbers.len() < 4 || !numbers.len().is_multiple_of(2) {
        return Err("`points` needs at least two pairs".to_owned());
    }
    let mut path = BezPath::new();
    for (index, [x, y]) in numbers.as_chunks::<2>().0.iter().enumerate() {
        let point = Point::new(*x, *y);
        if index == 0 {
            path.move_to(point);
        } else {
            path.line_to(point);
        }
    }
    if closed {
        path.close_path();
    }
    Ok(path)
}

/// The path flattened into closed contours of points.
fn contours_of(path: &BezPath) -> Vec<Vec<[f64; 2]>> {
    let mut contours: Vec<Vec<[f64; 2]>> = Vec::new();
    kurbo::flatten(path.iter(), TOLERANCE, |element| match element {
        PathEl::MoveTo(point) => contours.push(vec![[point.x, point.y]]),
        PathEl::LineTo(point) => {
            if let Some(contour) = contours.last_mut() {
                contour.push([point.x, point.y]);
            }
        }
        // flattening leaves only moves, lines and closes
        PathEl::QuadTo(..) | PathEl::CurveTo(..) | PathEl::ClosePath => {}
    });
    contours.retain(|contour| contour.len() > 2);
    contours
}

/// An icon as GTK draws it: a symbolic icon of one filled path.
fn gtk_icon(icon: &Icon, shapes: &Shapes) -> String {
    format!(
        "{}<!-- made by `cargo xtask icons` from {SOURCES}/{}.svg -->\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\" viewBox=\"0 0 24 24\">\
         <path d=\"{}\"/></svg>\n",
        icon.header(),
        icon.name,
        path_data(shapes)
    )
}

/// The resource list that bundles the GTK icons into the app, with the
/// app's own icon, which `cargo xtask logo` makes.
fn gtk_resources(icons: &[Icon]) -> String {
    let mut files = String::new();
    for icon in icons {
        let _ = writeln!(
            files,
            "    <file compressed=\"true\">{GTK_NAME}{}-symbolic.svg</file>",
            icon.name
        );
    }
    // REUSE-IgnoreStart
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!-- SPDX-FileCopyrightText: 2026 Photolith contributors -->\n\
         <!-- SPDX-License-Identifier: GPL-3.0-or-later -->\n\
         <!-- made by `cargo xtask icons` -->\n\
         <gresources>\n  <gresource prefix=\"{GTK_PREFIX}\">\n{files}  </gresource>\n\
         \x20 <gresource prefix=\"{GTK_APP_PREFIX}\">\n\
         \x20   <file compressed=\"true\" alias=\"{GTK_APP_ICON}\">{app}</file>\n\
         \x20 </gresource>\n</gresources>\n",
        app = logo::APP.rsplit('/').next().unwrap_or_default()
    )
    // REUSE-IgnoreEnd
}

/// SVG path data for the shapes, in thousandths of a grid unit.
fn path_data(shapes: &Shapes) -> String {
    let mut data = String::new();
    for contour in shapes.iter().flatten() {
        for (index, [x, y]) in contour.iter().enumerate() {
            let command = if index == 0 { 'M' } else { 'L' };
            let _ = write!(data, "{command}{} {}", number(*x), number(*y));
        }
        data.push('Z');
    }
    data
}

fn number(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    // no "-0"
    format!("{}", rounded + 0.0)
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::{manifest, outline, path_data};

    fn drawing(body: &str) -> String {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" \
             viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" \
             stroke-linecap=\"round\" stroke-linejoin=\"round\">{body}</svg>"
        )
    }

    /// The filled area of the outline of `body`, and how many contours it has.
    fn area(body: &str) -> (f64, usize) {
        let shapes = outline(&drawing(body)).unwrap();
        let mut total = 0.0;
        let mut count = 0;
        for contour in shapes.iter().flatten() {
            count += 1;
            let mut twice = 0.0;
            for (index, [x0, y0]) in contour.iter().enumerate() {
                let [x1, y1] = contour[(index + 1) % contour.len()];
                twice += x0 * y1 - x1 * y0;
            }
            total += twice / 2.0;
        }
        (total.abs(), count)
    }

    /// Flattening at the tolerance cuts curves short by a few hundredths of
    /// a unit of area; a wrong outline is off by whole units.
    fn near(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 0.15
    }

    #[test]
    fn a_line_becomes_a_bar_with_round_ends() {
        let (area, contours) = area("<line x1=\"2\" y1=\"12\" x2=\"22\" y2=\"12\"/>");
        assert!(near(area, 20.0 * 2.0 + PI), "{area}");
        assert_eq!(contours, 1);
    }

    #[test]
    fn a_circle_becomes_a_ring_not_a_disc() {
        let (area, contours) = area("<circle cx=\"12\" cy=\"12\" r=\"10\"/>");
        assert!(near(area, PI * (11.0 * 11.0 - 9.0 * 9.0)), "{area}");
        assert_eq!(contours, 2);
    }

    #[test]
    fn crossing_strokes_merge_without_a_hole() {
        let bar = 20.0 * 2.0 + PI;
        let (area, contours) =
            area("<path d=\"M2 12h20\"/><line x1=\"12\" y1=\"2\" x2=\"12\" y2=\"22\"/>");
        // the two bars overlap in a 2 by 2 square
        assert!(near(area, 2.0 * bar - 4.0), "{area}");
        assert_eq!(contours, 1);
    }

    #[test]
    fn a_filled_circle_is_filled_out_to_its_stroke() {
        let (area, _) = area("<circle cx=\"12\" cy=\"12\" r=\"1\" fill=\"currentColor\"/>");
        assert!(near(area, PI * 2.0 * 2.0), "{area}");
    }

    #[test]
    fn a_filled_rectangle_is_filled_out_to_its_stroke() {
        let (area, contours) =
            area("<rect x=\"4\" y=\"4\" width=\"6\" height=\"6\" fill=\"currentColor\"/>");
        // eight across, its corners rounded by the stroke's round joins
        assert!(near(area, 64.0 - 4.0 + PI), "{area}");
        assert_eq!(contours, 1);
    }

    #[test]
    fn rounded_rectangles_ellipses_and_polylines_are_read() {
        for body in [
            "<rect x=\"3\" y=\"3\" width=\"18\" height=\"18\" rx=\"2\"/>",
            "<ellipse cx=\"12\" cy=\"12\" rx=\"10\" ry=\"6\"/>",
            "<polyline points=\"4 12 12 4 20 12\"/>",
            "<polygon points=\"4,20 12,4 20,20\"/>",
        ] {
            assert!(area(body).0 > 10.0, "{body}");
        }
    }

    #[test]
    fn anything_unknown_is_refused() {
        for (source, problem) in [
            (drawing("<g><path d=\"M2 2h4\"/></g>"), "element `g`"),
            (
                drawing("<path d=\"M2 2h4\" transform=\"scale(2)\"/>"),
                "`transform`",
            ),
            (
                drawing("<circle cx=\"1\" cy=\"1\" r=\"1\" fill=\"red\"/>"),
                "fill",
            ),
            (
                drawing("<rect x=\"1\" y=\"1\" width=\"4\" height=\"4\" rx=\"1\" ry=\"2\"/>"),
                "elliptical",
            ),
            (
                drawing("").replace("stroke-width=\"2\"", "stroke-width=\"1.5\""),
                "stroke-width",
            ),
        ] {
            let error = outline(&source).unwrap_err();
            assert!(error.contains(problem), "{error}");
        }
    }

    #[test]
    fn path_data_is_compact_and_has_no_negative_zero() {
        let shapes = vec![vec![vec![[0.0, -0.0001], [1.5, 0.0], [1.0, 2.123_456]]]];
        assert_eq!(path_data(&shapes), "M0 0L1.5 0L1 2.123Z");
    }

    #[test]
    fn the_manifest_gives_each_icon_its_copyrights_and_licenses() {
        let icons = manifest(
            "[upstream.a]\ncopyright = \"2026 A\"\nlicense = \"ISC\"\n\
             [upstream.b]\ncopyright = \"2013 B\"\nlicense = \"MIT\"\n\
             [icons]\none = [\"a\"]\ntwo = [\"a\", \"b\"]\n",
        )
        .unwrap();
        assert!(icons[1].header().contains("ISC AND MIT"));
        assert!(icons[1].header().contains("2013 B"));
        assert!(!icons[0].header().contains("MIT"));
        assert!(manifest("[upstream]\n[icons]\nthree = [\"c\"]\n").is_err());
    }
}
