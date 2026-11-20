// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where everything is in the window. One layout per interface design,
//! defined here as data; every user interface shows it as it is.

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::command::Direction;
use crate::text::{Message, Text};

/// One of the interface designs. Which one is shown follows the window's
/// size, never the platform. Only the desktop design exists so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Design {
    /// Laid out as the reference desktop editor's default workspace: the
    /// options bar across the top, tools on one side, panels on the other,
    /// and the status bar under the documents.
    Desktop,
}

/// A side of the window, as the user sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    /// The left edge.
    Left,
    /// The right edge.
    Right,
    /// The top edge.
    Top,
    /// The bottom edge.
    Bottom,
}

/// What a region of the window holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Region {
    /// The tools.
    Tools,
    /// The options of the current tool.
    Options,
    /// The panel dock: [`LayoutState::dock`].
    Panels,
    /// The status bar.
    Status,
}

/// A panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[expect(missing_docs, reason = "each panel's name says what it is")]
pub enum Panel {
    Color,
    Swatches,
    Gradients,
    Patterns,
    Properties,
    Adjustments,
    Layers,
    Channels,
    Paths,
    History,
    Actions,
    BrushSettings,
    Brushes,
    Character,
    CharacterStyles,
    CloneSource,
    Glyphs,
    Histogram,
    Info,
    LayerCompositions,
    MeasurementLog,
    Navigator,
    Notes,
    Paragraph,
    ParagraphStyles,
    Shapes,
    Styles,
    Timeline,
    ToolPresets,
}

/// Every panel with its name and its icon in the project's set, in the
/// order the enum declares them; the Window menu lists them so.
static PANELS: [(Panel, Message, &str); 29] = [
    (Panel::Color, Message::PanelColor {}, "palette"),
    (Panel::Swatches, Message::PanelSwatches {}, "swatch-book"),
    (Panel::Gradients, Message::PanelGradients {}, "opacity"),
    (Panel::Patterns, Message::PanelPatterns {}, "grid-3x3"),
    (
        Panel::Properties,
        Message::PanelProperties {},
        "sliders-horizontal",
    ),
    (Panel::Adjustments, Message::PanelAdjustments {}, "contrast"),
    (Panel::Layers, Message::PanelLayers {}, "layers"),
    (Panel::Channels, Message::PanelChannels {}, "blend"),
    (Panel::Paths, Message::PanelPaths {}, "spline"),
    (Panel::History, Message::PanelHistory {}, "history"),
    (Panel::Actions, Message::PanelActions {}, "play"),
    (
        Panel::BrushSettings,
        Message::PanelBrushSettings {},
        "paintbrush",
    ),
    (Panel::Brushes, Message::PanelBrushes {}, "brush"),
    (Panel::Character, Message::PanelCharacter {}, "type"),
    (
        Panel::CharacterStyles,
        Message::PanelCharacterStyles {},
        "a-large-small",
    ),
    (Panel::CloneSource, Message::PanelCloneSource {}, "stamp"),
    (Panel::Glyphs, Message::PanelGlyphs {}, "omega"),
    (Panel::Histogram, Message::PanelHistogram {}, "chart-column"),
    (Panel::Info, Message::PanelInfo {}, "info"),
    (
        Panel::LayerCompositions,
        Message::PanelLayerCompositions {},
        "gallery-vertical-end",
    ),
    (
        Panel::MeasurementLog,
        Message::PanelMeasurementLog {},
        "ruler",
    ),
    (Panel::Navigator, Message::PanelNavigator {}, "compass"),
    (Panel::Notes, Message::PanelNotes {}, "sticky-note"),
    (Panel::Paragraph, Message::PanelParagraph {}, "pilcrow"),
    (
        Panel::ParagraphStyles,
        Message::PanelParagraphStyles {},
        "letter-text",
    ),
    (Panel::Shapes, Message::PanelShapes {}, "shapes"),
    (Panel::Styles, Message::PanelStyles {}, "sparkles"),
    (Panel::Timeline, Message::PanelTimeline {}, "film"),
    (Panel::ToolPresets, Message::PanelToolPresets {}, "bookmark"),
];

/// Where a region sits in the design: at the edge where text starts or
/// where it ends, or at the top or bottom. Start and end become left and
/// right according to the writing direction, so panels mirror in
/// right-to-left languages and the canvas does not.
#[derive(Clone, Copy)]
enum Edge {
    Start,
    End,
    Top,
    Bottom,
}

/// The desktop design. Each region takes its edge of the space the regions
/// before it left; the documents fill what remains. So the options bar runs
/// across the whole window and the status bar only under the documents.
const DESKTOP: [(Region, Edge); 4] = [
    (Region::Options, Edge::Top),
    (Region::Tools, Edge::Start),
    (Region::Panels, Edge::End),
    (Region::Status, Edge::Bottom),
];

/// How the panels stand at first, and after a reset: the reference's
/// default without its online panels. Columns from the documents outward,
/// each folded to icons or not, with its groups of tabs from the top.
const DEFAULT_DOCK: [(Fold, &[&[Panel]]); 2] = [
    (Fold::Icons, &[&[Panel::History]]),
    (
        Fold::Open,
        &[
            &[
                Panel::Color,
                Panel::Swatches,
                Panel::Gradients,
                Panel::Patterns,
            ],
            &[Panel::Properties, Panel::Adjustments],
            &[Panel::Layers, Panel::Channels, Panel::Paths],
        ],
    ),
];

/// Whether a dock column shows its panels or only their icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fold {
    /// The groups are open, each showing its front panel under its tabs.
    Open,
    /// Only the panels' icons show; each opens its panel beside the column.
    Icons,
}

/// Where the panels are: the user's arrangement, kept by the core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Workspace {
    columns: Vec<Column>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Column {
    fold: Fold,
    groups: Vec<Group>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Group {
    panels: Vec<Panel>,
    front: Panel,
}

impl Default for Workspace {
    fn default() -> Self {
        let columns = DEFAULT_DOCK
            .iter()
            .map(|&(fold, groups)| Column {
                fold,
                groups: groups
                    .iter()
                    .filter_map(|&panels| {
                        Some(Group {
                            front: *panels.first()?,
                            panels: panels.to_vec(),
                        })
                    })
                    .collect(),
            })
            .collect();
        Self { columns }
    }
}

/// The layout to show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutState {
    /// The design it belongs to.
    pub design: Design,
    /// The regions in order: each takes its side of the space the regions
    /// before it left. The documents fill what remains.
    pub regions: Vec<RegionEntry>,
    /// The panel dock, in the panels region: its columns from the
    /// documents outward.
    pub dock: Vec<ColumnEntry>,
    /// Said in a panel that is not built yet.
    pub unavailable: Text,
}

impl Default for LayoutState {
    fn default() -> Self {
        Self {
            design: Design::Desktop,
            regions: Vec::new(),
            dock: Vec::new(),
            unavailable: Text::default(),
        }
    }
}

/// One region of the window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionEntry {
    /// What it holds.
    pub region: Region,
    /// Its name, for accessibility.
    pub name: Text,
    /// The side it sits at.
    pub side: Side,
}

/// One column of the panel dock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnEntry {
    /// Whether it shows its panels or only their icons.
    pub fold: Fold,
    /// Its groups of tabs, from the top.
    pub groups: Vec<GroupEntry>,
}

/// Panels that share a place, one shown at a time under their tabs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupEntry {
    /// The tabs, in order.
    pub panels: Vec<PanelEntry>,
    /// The panel shown.
    pub front: Panel,
}

/// One panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelEntry {
    /// The panel.
    pub panel: Panel,
    /// Its name.
    pub name: Text,
    /// Its icon in the project's set.
    pub icon: String,
    /// Whether it works yet; one that does not says
    /// [`LayoutState::unavailable`].
    pub available: bool,
}

/// The desktop layout with the panels as `workspace` has them, for text
/// that runs in `direction`, in the words of `catalog`.
pub(crate) fn desktop(
    workspace: &Workspace,
    direction: Direction,
    catalog: &Catalog,
) -> LayoutState {
    let regions = DESKTOP
        .iter()
        .map(|&(region, edge)| RegionEntry {
            region,
            name: catalog.text(&match region {
                Region::Tools => Message::RegionTools {},
                Region::Options => Message::RegionOptions {},
                Region::Panels => Message::RegionPanels {},
                Region::Status => Message::RegionStatus {},
            }),
            side: match (edge, direction) {
                (Edge::Start, Direction::LeftToRight) | (Edge::End, Direction::RightToLeft) => {
                    Side::Left
                }
                (Edge::End, Direction::LeftToRight) | (Edge::Start, Direction::RightToLeft) => {
                    Side::Right
                }
                (Edge::Top, _) => Side::Top,
                (Edge::Bottom, _) => Side::Bottom,
            },
        })
        .collect();
    let dock = workspace
        .columns
        .iter()
        .map(|column| ColumnEntry {
            fold: column.fold,
            groups: column
                .groups
                .iter()
                .map(|group| GroupEntry {
                    panels: group
                        .panels
                        .iter()
                        .map(|&panel| entry(panel, catalog))
                        .collect(),
                    front: group.front,
                })
                .collect(),
        })
        .collect();
    LayoutState {
        design: Design::Desktop,
        regions,
        dock,
        unavailable: catalog.text(&Message::PanelUnavailable {}),
    }
}

fn entry(panel: Panel, catalog: &Catalog) -> PanelEntry {
    // the table follows the declaration order, which a test checks
    let (_, name, icon) = &PANELS[panel as usize];
    PanelEntry {
        panel,
        name: catalog.text(name),
        icon: (*icon).to_owned(),
        // none works yet; each says so until its phase builds it
        available: false,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{DEFAULT_DOCK, Fold, PANELS, Panel, Region, Side, Workspace, desktop};
    use crate::catalog::Catalog;
    use crate::command::Direction;

    fn sides(direction: Direction) -> Vec<(Region, Side)> {
        let layout = desktop(&Workspace::default(), direction, &Catalog::new(&[]));
        layout
            .regions
            .iter()
            .map(|entry| (entry.region, entry.side))
            .collect()
    }

    #[test]
    fn the_options_bar_spans_the_window_and_the_status_bar_the_documents() {
        assert_eq!(
            sides(Direction::LeftToRight),
            [
                (Region::Options, Side::Top),
                (Region::Tools, Side::Left),
                (Region::Panels, Side::Right),
                (Region::Status, Side::Bottom),
            ]
        );
    }

    #[test]
    fn right_to_left_mirrors_the_sides_and_nothing_else() {
        assert_eq!(
            sides(Direction::RightToLeft),
            [
                (Region::Options, Side::Top),
                (Region::Tools, Side::Right),
                (Region::Panels, Side::Left),
                (Region::Status, Side::Bottom),
            ]
        );
    }

    #[test]
    fn the_dock_starts_as_the_reference_default() {
        let layout = desktop(
            &Workspace::default(),
            Direction::LeftToRight,
            &Catalog::new(&[]),
        );
        let columns: Vec<(Fold, Vec<Vec<&str>>)> = layout
            .dock
            .iter()
            .map(|column| {
                let groups = column
                    .groups
                    .iter()
                    .map(|group| group.panels.iter().map(|tab| tab.name.as_str()).collect())
                    .collect();
                (column.fold, groups)
            })
            .collect();
        assert_eq!(
            columns,
            [
                (Fold::Icons, vec![vec!["History"]]),
                (
                    Fold::Open,
                    vec![
                        vec!["Color", "Swatches", "Gradients", "Patterns"],
                        vec!["Properties", "Adjustments"],
                        vec!["Layers", "Channels", "Paths"],
                    ]
                ),
            ]
        );
        let fronts: Vec<Panel> = layout.dock[1]
            .groups
            .iter()
            .map(|group| group.front)
            .collect();
        assert_eq!(fronts, [Panel::Color, Panel::Properties, Panel::Layers]);
        assert_eq!(layout.dock[1].groups[2].panels[0].icon, "layers");
        assert!(!layout.dock[1].groups[2].panels[0].available);
        assert_eq!(
            layout.unavailable.as_str(),
            "Not available in this version."
        );
    }

    #[test]
    fn every_panel_is_listed_in_order_and_the_dock_holds_each_at_most_once() {
        for (index, (panel, ..)) in PANELS.iter().enumerate() {
            assert_eq!(*panel as usize, index, "{panel:?}");
        }
        let docked: Vec<Panel> = DEFAULT_DOCK
            .iter()
            .flat_map(|(_, groups)| groups.iter().flat_map(|panels| panels.iter().copied()))
            .collect();
        let unique: HashSet<Panel> = docked.iter().copied().collect();
        assert_eq!(unique.len(), docked.len());
    }

    #[test]
    fn every_panel_icon_is_in_the_projects_set() {
        let manifest: toml::Table = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../design/icons/manifest.toml"
        ))
        .parse()
        .unwrap();
        let icons = manifest["icons"].as_table().unwrap();
        for (panel, _, icon) in &PANELS {
            assert!(icons.contains_key(*icon), "{panel:?}: {icon}");
        }
    }
}
