// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where everything is in the window. One layout per interface design,
//! defined here as data; every user interface shows it as it is.

mod landing;
mod menus;
mod sizes;

use serde::{Deserialize, Serialize};

pub use self::landing::{
    Bounds, Chip, ColumnBounds, ColumnShape, DropSizes, GroupShape, Landing, Mark, Pointer,
    StageShape, TabGap, TabRow,
};
use self::menus::{GroupSpot, Menus, Spot};
pub use self::sizes::{Resizable, Want, Way, share_length};
use crate::catalog::Catalog;
use crate::command::{Command, Direction};
use crate::menu::MenuNode;
use crate::text::{Message, Text};
use crate::workspace::{
    COLUMN_SIZES, Column, ColumnId, DockPlace, Edge, GROUP_SIZES, GroupId, Holding, Lanes,
    SIZE_STEP, Workspace,
};

/// One of the interface designs. Which one is shown follows the window's
/// size, never the platform. Only the desktop design exists so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Design {
    /// Laid out as the reference desktop editor's default workspace: the
    /// options bar across the top, the tools at one side of the documents
    /// and the panels at the other, the status bar across the foot.
    Desktop,
}

/// An edge of the window a bar runs along.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    /// The top edge.
    Top,
    /// The bottom edge.
    Bottom,
}

/// What a bar of the window holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Region {
    /// The options of the current tool.
    Options,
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

/// Every panel with its stable name, its name for the user and its icon in
/// the project's set, in the order the enum declares them.
static PANELS: [(Panel, &str, Message, &str); 29] = [
    (Panel::Color, "color", Message::PanelColor {}, "palette"),
    (
        Panel::Swatches,
        "swatches",
        Message::PanelSwatches {},
        "swatch-book",
    ),
    (
        Panel::Gradients,
        "gradients",
        Message::PanelGradients {},
        "opacity",
    ),
    (
        Panel::Patterns,
        "patterns",
        Message::PanelPatterns {},
        "grid-3x3",
    ),
    (
        Panel::Properties,
        "properties",
        Message::PanelProperties {},
        "sliders-horizontal",
    ),
    (
        Panel::Adjustments,
        "adjustments",
        Message::PanelAdjustments {},
        "contrast",
    ),
    (Panel::Layers, "layers", Message::PanelLayers {}, "layers"),
    (
        Panel::Channels,
        "channels",
        Message::PanelChannels {},
        "blend",
    ),
    (Panel::Paths, "paths", Message::PanelPaths {}, "spline"),
    (
        Panel::History,
        "history",
        Message::PanelHistory {},
        "history",
    ),
    (Panel::Actions, "actions", Message::PanelActions {}, "play"),
    (
        Panel::BrushSettings,
        "brush-settings",
        Message::PanelBrushSettings {},
        "paintbrush",
    ),
    (Panel::Brushes, "brushes", Message::PanelBrushes {}, "brush"),
    (
        Panel::Character,
        "character",
        Message::PanelCharacter {},
        "type",
    ),
    (
        Panel::CharacterStyles,
        "character-styles",
        Message::PanelCharacterStyles {},
        "a-large-small",
    ),
    (
        Panel::CloneSource,
        "clone-source",
        Message::PanelCloneSource {},
        "stamp",
    ),
    (Panel::Glyphs, "glyphs", Message::PanelGlyphs {}, "omega"),
    (
        Panel::Histogram,
        "histogram",
        Message::PanelHistogram {},
        "chart-column",
    ),
    (Panel::Info, "info", Message::PanelInfo {}, "info"),
    (
        Panel::LayerCompositions,
        "layer-compositions",
        Message::PanelLayerCompositions {},
        "gallery-vertical-end",
    ),
    (
        Panel::MeasurementLog,
        "measurement-log",
        Message::PanelMeasurementLog {},
        "ruler",
    ),
    (
        Panel::Navigator,
        "navigator",
        Message::PanelNavigator {},
        "compass",
    ),
    (Panel::Notes, "notes", Message::PanelNotes {}, "sticky-note"),
    (
        Panel::Paragraph,
        "paragraph",
        Message::PanelParagraph {},
        "pilcrow",
    ),
    (
        Panel::ParagraphStyles,
        "paragraph-styles",
        Message::PanelParagraphStyles {},
        "letter-text",
    ),
    (Panel::Shapes, "shapes", Message::PanelShapes {}, "shapes"),
    (Panel::Styles, "styles", Message::PanelStyles {}, "sparkles"),
    (
        Panel::Timeline,
        "timeline",
        Message::PanelTimeline {},
        "film",
    ),
    (
        Panel::ToolPresets,
        "tool-presets",
        Message::PanelToolPresets {},
        "bookmark",
    ),
];

/// The desktop design's bars, each across the whole window: the options
/// bar under the header, the status bar along the foot.
const DESKTOP: [(Region, Side); 2] = [(Region::Options, Side::Top), (Region::Status, Side::Bottom)];

/// Whether a dock column shows its panels or only their icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fold {
    /// The groups are open, each showing its front panel under its tabs.
    Open,
    /// Only the panels' icons show; each opens its panel beside the column.
    Icons,
}

/// The stable name of `panel`.
pub(crate) fn panel_id(panel: Panel) -> &'static str {
    // the table follows the declaration order, which a test checks
    PANELS[panel as usize].1
}

/// Every panel: its stable name and its name for the user.
pub(crate) fn panels() -> impl Iterator<Item = (Panel, &'static str, &'static Message)> {
    PANELS
        .iter()
        .map(|(panel, id, name, _)| (*panel, *id, name))
}

/// The layout to show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutState {
    /// The design it belongs to.
    pub design: Design,
    /// The bars, each along an edge of the whole window: the options bar
    /// and the status bar.
    pub regions: Vec<RegionEntry>,
    /// The dock's columns at the window's left, from its edge to the
    /// documents.
    pub left: Vec<ColumnEntry>,
    /// At its right, from the documents to its edge.
    pub right: Vec<ColumnEntry>,
    /// Lying across above the documents, from the window's top down to
    /// them.
    pub top: Vec<ColumnEntry>,
    /// Lying across below them, from the documents down to the window's
    /// foot.
    pub bottom: Vec<ColumnEntry>,
    /// Where a column dropped against each side of the documents goes.
    pub around: Around,
    /// The sizes the user can give the dock's parts.
    pub limits: DockLimits,
    /// The dock's own words.
    pub words: DockWords,
}

/// The places against the documents' four sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Around {
    /// Against their left side.
    pub left: DockPlace,
    /// Against their right side.
    pub right: DockPlace,
    /// Against their top.
    pub top: DockPlace,
    /// Against their foot.
    pub bottom: DockPlace,
}

/// The places against a column's two long sides, in screen order: its left
/// and right at a side of the documents, above and below it when it lies
/// across.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flanks {
    /// Against its left side, or its top.
    pub before: DockPlace,
    /// Against its right side, or its foot.
    pub after: DockPlace,
}

/// The sizes the user can give the dock's parts, in device-independent
/// pixels, least first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockLimits {
    /// A panel column's size across.
    pub columns: [u32; 2],
    /// A group's size along its column.
    pub groups: [u32; 2],
    /// How much one step without a drag changes a size.
    pub step: u32,
}

/// What the dock's own controls say.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockWords {
    /// Said in a panel that is not built yet.
    pub unavailable: Text,
    /// Names a panel's menu.
    pub menu: Text,
    /// Names the list of a group's panels whose tabs do not fit.
    pub more: Text,
    /// Names a group's row of tabs, for accessibility.
    pub tabs: Text,
    /// Names the handle that resizes a column.
    pub column_size: Text,
    /// Names the handle that resizes a group.
    pub group_size: Text,
}

impl Default for LayoutState {
    fn default() -> Self {
        let nowhere = DockPlace::Column {
            edge: Edge::End,
            index: 0,
        };
        Self {
            design: Design::Desktop,
            regions: Vec::new(),
            left: Vec::new(),
            right: Vec::new(),
            top: Vec::new(),
            bottom: Vec::new(),
            around: Around {
                left: nowhere,
                right: nowhere,
                top: nowhere,
                bottom: nowhere,
            },
            limits: LIMITS,
            words: DockWords::default(),
        }
    }
}

const LIMITS: DockLimits = DockLimits {
    columns: COLUMN_SIZES,
    groups: GROUP_SIZES,
    step: SIZE_STEP,
};

/// One bar of the window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionEntry {
    /// What it holds.
    pub region: Region,
    /// Its name, for accessibility.
    pub name: Text,
    /// The side it sits at.
    pub side: Side,
}

/// One column of the dock.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnEntry {
    /// The column, for the dock commands.
    pub id: ColumnId,
    /// Its name, for accessibility.
    pub name: Text,
    /// What it holds.
    pub holds: Holds,
    /// Where a column dropped against its long sides goes.
    pub flanks: Flanks,
    /// Its menu: sections of moves.
    pub menu: Vec<Vec<MenuNode>>,
    /// The button at its bar's outer end.
    pub toggle: Toggle,
    /// The menu of the handle that resizes it while it is open, with the
    /// keys that step it; empty otherwise.
    pub resize: Vec<Vec<MenuNode>>,
}

/// The button at a column bar's outer end, which folds or opens the
/// column, or stands the tools in one lane or two: its chevrons point the
/// way the column will change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Toggle {
    /// Its icon in the project's set.
    pub icon: String,
    /// What it does, for its tooltip and accessibility.
    pub name: Text,
    /// What it sends.
    pub command: Command,
}

/// What a dock column holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "holds", rename_all = "kebab-case")]
pub enum Holds {
    /// The tools, standing in `lanes`.
    Tools {
        /// One lane of buttons or two.
        lanes: Lanes,
    },
    /// Groups of panels.
    Panels {
        /// Whether it shows its panels or only their icons.
        fold: Fold,
        /// The size across the user gave it; without one, the design's.
        size: Option<u32>,
        /// Its groups of tabs, from its start.
        groups: Vec<GroupEntry>,
    },
}

/// Panels that share a place, one shown at a time under their tabs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupEntry {
    /// The group, for the dock commands.
    pub id: GroupId,
    /// The tabs, in order.
    pub panels: Vec<PanelEntry>,
    /// The panel shown.
    pub front: Panel,
    /// Whether only its tabs show.
    pub collapsed: bool,
    /// The size along its column the user gave it; without one, the
    /// design's.
    pub size: Option<u32>,
    /// Whether it takes what its open column has left: the last group that
    /// is not collapsed does.
    pub fills: bool,
    /// The menu of the separator after it in an open column, which resizes
    /// it, with the keys that step it; empty in a folded one.
    pub resize: Vec<Vec<MenuNode>>,
}

/// One panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelEntry {
    /// The panel.
    pub panel: Panel,
    /// Its name.
    pub name: Text,
    /// Its icon in the project's set.
    pub icon: String,
    /// Whether it works yet; one that does not says
    /// [`DockWords::unavailable`].
    pub available: bool,
    /// Its menu, for it and the group it is in.
    pub menu: Vec<Vec<MenuNode>>,
}

/// The desktop layout with the dock as `workspace` has it, for text that
/// runs in `direction`, in the words of `catalog`.
pub(crate) fn desktop(
    workspace: &Workspace,
    direction: Direction,
    catalog: &Catalog,
) -> LayoutState {
    let regions = DESKTOP
        .iter()
        .map(|&(region, side)| RegionEntry {
            region,
            name: catalog.text(&match region {
                Region::Options => Message::RegionOptions {},
                Region::Status => Message::RegionStatus {},
            }),
            side,
        })
        .collect();
    // the edge whose columns stand at the window's left
    let (left, right) = match direction {
        Direction::LeftToRight => (Edge::Start, Edge::End),
        Direction::RightToLeft => (Edge::End, Edge::Start),
    };
    let beside = |edge| DockPlace::Column { edge, index: 0 };
    let around = Around {
        left: beside(left),
        right: beside(right),
        top: beside(Edge::Top),
        bottom: beside(Edge::Bottom),
    };
    let sides = [
        (left, Outward::Before),
        (right, Outward::After),
        (Edge::Top, Outward::Before),
        (Edge::Bottom, Outward::After),
    ];
    let in_order = sides
        .iter()
        .flat_map(|&(edge, outward)| on_screen(workspace, edge, outward))
        .map(|(_, column)| column);
    let menus = Menus::new(in_order, around, catalog);
    let [left, right, top, bottom] =
        sides.map(|(edge, outward)| columns(workspace, edge, outward, &menus, catalog));
    LayoutState {
        design: Design::Desktop,
        regions,
        left,
        right,
        top,
        bottom,
        around,
        limits: LIMITS,
        words: DockWords {
            unavailable: catalog.text(&Message::PanelUnavailable {}),
            menu: catalog.text(&Message::DockMenu {}),
            more: catalog.text(&Message::DockMore {}),
            tabs: catalog.text(&Message::DockTabs {}),
            column_size: catalog.text(&Message::DockColumnSize {}),
            group_size: catalog.text(&Message::DockGroupSize {}),
        },
    }
}

/// Which way, in screen order, an edge's columns run from the documents
/// outward: toward the left or the top, or toward the right or the foot.
#[derive(Clone, Copy)]
enum Outward {
    Before,
    After,
}

/// The columns at `edge` in screen order, each with its place from the
/// documents outward.
fn on_screen(workspace: &Workspace, edge: Edge, outward: Outward) -> Vec<(usize, &Column)> {
    let mut columns: Vec<(usize, &Column)> = workspace.columns(edge).iter().enumerate().collect();
    // kept from the documents outward, shown from the screen's start
    if let Outward::Before = outward {
        columns.reverse();
    }
    columns
}

/// The columns at `edge` in screen order, with the places against their
/// long sides and their `menus`.
fn columns(
    workspace: &Workspace,
    edge: Edge,
    outward: Outward,
    menus: &Menus<'_>,
    catalog: &Catalog,
) -> Vec<ColumnEntry> {
    let count = workspace.columns(edge).len();
    on_screen(workspace, edge, outward)
        .into_iter()
        .map(|(index, column)| {
            let inner = DockPlace::Column { edge, index };
            let outer = DockPlace::Column {
                edge,
                index: index + 1,
            };
            let flanks = match outward {
                Outward::Before => Flanks {
                    before: outer,
                    after: inner,
                },
                Outward::After => Flanks {
                    before: inner,
                    after: outer,
                },
            };
            let standing = Standing {
                spot: Spot { edge, index, count },
                flanks,
                runs_down: !matches!(edge, Edge::Top | Edge::Bottom),
                outward,
            };
            column_entry(column, standing, menus, catalog)
        })
        .collect()
}

/// Where a column stands: its spot among its edge's columns, the places
/// against its long sides, the way it runs, and which way the window's
/// edge lies from it.
#[derive(Clone, Copy)]
struct Standing {
    spot: Spot,
    flanks: Flanks,
    runs_down: bool,
    outward: Outward,
}

impl Standing {
    /// The chevrons pointing toward the documents, then toward the
    /// window's edge.
    const fn chevrons(self) -> [&'static str; 2] {
        match (self.runs_down, self.outward) {
            (true, Outward::Before) => ["chevrons-right", "chevrons-left"],
            (true, Outward::After) => ["chevrons-left", "chevrons-right"],
            (false, Outward::Before) => ["chevrons-down", "chevrons-up"],
            (false, Outward::After) => ["chevrons-up", "chevrons-down"],
        }
    }

    /// The arrow keys that move a column's handle toward the documents,
    /// making it larger, then back; each points the way the handle moves.
    const fn column_keys(self) -> [&'static str; 2] {
        match (self.runs_down, self.outward) {
            (true, Outward::Before) => ["Right", "Left"],
            (true, Outward::After) => ["Left", "Right"],
            (false, Outward::Before) => ["Down", "Up"],
            (false, Outward::After) => ["Up", "Down"],
        }
    }

    /// The arrow keys that move the separator after a group along its
    /// column, making the group larger, then smaller.
    const fn group_keys(self) -> [&'static str; 2] {
        if self.runs_down {
            ["Down", "Up"]
        } else {
            ["Right", "Left"]
        }
    }
}

fn column_entry(
    column: &Column,
    standing: Standing,
    menus: &Menus<'_>,
    catalog: &Catalog,
) -> ColumnEntry {
    let Standing { spot, flanks, .. } = standing;
    let [inward, outward] = standing.chevrons();
    let toggle = |icon: &str, name: Message, command| Toggle {
        icon: icon.to_owned(),
        name: catalog.text(&name),
        command,
    };
    let lanes_to = |lanes| Command::DockLanes { lanes };
    let fold_to = |fold| Command::DockFold {
        column: column.id,
        fold,
    };
    let (name, holds, toggle) = match &column.holds {
        Holding::Tools { lanes } => {
            // one lane widens toward the documents, two narrow back
            let toggle = match lanes {
                Lanes::One => toggle(inward, Message::DockTwoLanes {}, lanes_to(Lanes::Two)),
                Lanes::Two => toggle(outward, Message::DockOneLane {}, lanes_to(Lanes::One)),
            };
            (
                Message::RegionTools {},
                Holds::Tools { lanes: *lanes },
                toggle,
            )
        }
        Holding::Panels { fold, size, groups } => {
            let fills = groups.iter().rposition(|group| !group.collapsed);
            let open = *fold == Fold::Open;
            let entries = groups
                .iter()
                .enumerate()
                .map(|(index, group)| {
                    let at = GroupSpot {
                        column: column.id,
                        spot,
                        fold: *fold,
                        groups,
                        index,
                    };
                    let panels = group.panels.iter().enumerate();
                    GroupEntry {
                        id: group.id,
                        panels: panels
                            .map(|(tab, &panel)| entry(panel, menus.panel(at, tab), catalog))
                            .collect(),
                        front: group.front,
                        collapsed: group.collapsed,
                        size: group.size,
                        fills: Some(index) == fills,
                        resize: if open {
                            menus.resize(Resizable::Group, standing.group_keys())
                        } else {
                            Vec::new()
                        },
                    }
                })
                .collect();
            let toggle = if open {
                toggle(outward, Message::DockFold {}, fold_to(Fold::Icons))
            } else {
                toggle(inward, Message::DockUnfold {}, fold_to(Fold::Open))
            };
            (
                Message::RegionPanels {},
                Holds::Panels {
                    fold: *fold,
                    size: *size,
                    groups: entries,
                },
                toggle,
            )
        }
    };
    let resize = match &holds {
        Holds::Panels {
            fold: Fold::Open, ..
        } => menus.resize(Resizable::Column, standing.column_keys()),
        _ => Vec::new(),
    };
    ColumnEntry {
        id: column.id,
        name: catalog.text(&name),
        holds,
        flanks,
        menu: menus.column(column.id, spot),
        toggle,
        resize,
    }
}

fn entry(panel: Panel, menu: Vec<Vec<MenuNode>>, catalog: &Catalog) -> PanelEntry {
    // the table follows the declaration order, which a test checks
    let (_, _, name, icon) = &PANELS[panel as usize];
    PanelEntry {
        panel,
        name: catalog.text(name),
        icon: (*icon).to_owned(),
        // none works yet; each says so until its phase builds it
        available: false,
        menu,
    }
}

#[cfg(test)]
mod tests {
    use super::{Around, Flanks, Fold, Holds, LayoutState, PANELS, Panel, Region, Side, desktop};
    use crate::catalog::Catalog;
    use crate::command::Direction;
    use crate::workspace::{DockPlace, Edge, Workspace};

    fn layout(direction: Direction) -> LayoutState {
        desktop(&Workspace::default(), direction, &Catalog::new(&[]))
    }

    /// What each column holds, left to right: "tools", or its groups' tab
    /// names with its fold.
    fn row(columns: &[super::ColumnEntry]) -> Vec<(Option<Fold>, Vec<Vec<&str>>)> {
        columns
            .iter()
            .map(|column| match &column.holds {
                Holds::Tools { .. } => (None, vec![vec!["tools"]]),
                Holds::Panels { fold, groups, .. } => (
                    Some(*fold),
                    groups
                        .iter()
                        .map(|group| group.panels.iter().map(|tab| tab.name.as_str()).collect())
                        .collect(),
                ),
            })
            .collect()
    }

    /// Each item's key and what it asks.
    fn steps(menu: &[Vec<crate::menu::MenuNode>]) -> Vec<(String, Option<crate::menu::Ask>)> {
        menu.iter()
            .flatten()
            .filter_map(|node| match node {
                crate::menu::MenuNode::Item(item) => {
                    Some((item.shortcuts.first()?.key.clone(), item.ask))
                }
                crate::menu::MenuNode::Menu(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_columns_button_and_handles_point_the_way_they_change_it() {
        use super::{Resizable, Way};
        use crate::command::Command;
        use crate::menu::Ask;
        use crate::workspace::Lanes;
        let layout = layout(Direction::LeftToRight);
        // the tools at the left widen toward the documents
        let tools = &layout.left[0].toggle;
        assert_eq!(tools.icon, "chevrons-right");
        assert_eq!(tools.command, Command::DockLanes { lanes: Lanes::Two });
        assert!(layout.left[0].resize.is_empty());
        // the open column at the right folds toward the window's edge; its
        // handle grows toward the documents, its separators down the run
        let open = &layout.right[1];
        assert_eq!(open.toggle.icon, "chevrons-right");
        let ask = |part, way| Some(Ask::Resize { part, way });
        assert_eq!(
            steps(&open.resize),
            [
                ("Left".to_owned(), ask(Resizable::Column, Way::Larger)),
                ("Right".to_owned(), ask(Resizable::Column, Way::Smaller)),
            ]
        );
        let Holds::Panels { groups, .. } = &open.holds else {
            panic!("the open column holds panels");
        };
        assert_eq!(
            steps(&groups[0].resize),
            [
                ("Down".to_owned(), ask(Resizable::Group, Way::Larger)),
                ("Up".to_owned(), ask(Resizable::Group, Way::Smaller)),
            ]
        );
        // the folded one opens toward the documents and has no handles
        assert_eq!(layout.right[0].toggle.icon, "chevrons-left");
        assert!(layout.right[0].resize.is_empty());
        // right to left, the tools stand at the right and widen leftward
        let mirrored = self::layout(Direction::RightToLeft);
        let tools = mirrored.right.last().unwrap();
        assert!(matches!(tools.holds, Holds::Tools { .. }));
        assert_eq!(tools.toggle.icon, "chevrons-left");
    }

    #[test]
    fn the_options_bar_runs_under_the_header_and_the_status_bar_at_the_foot() {
        let regions: Vec<(Region, Side)> = layout(Direction::LeftToRight)
            .regions
            .iter()
            .map(|entry| (entry.region, entry.side))
            .collect();
        assert_eq!(
            regions,
            [(Region::Options, Side::Top), (Region::Status, Side::Bottom)]
        );
    }

    #[test]
    fn the_dock_starts_as_the_reference_default() {
        let layout = layout(Direction::LeftToRight);
        assert_eq!(row(&layout.left), [(None, vec![vec!["tools"]])]);
        assert_eq!(
            row(&layout.right),
            [
                (Some(Fold::Icons), vec![vec!["History"]]),
                (
                    Some(Fold::Open),
                    vec![
                        vec!["Color", "Swatches", "Gradients", "Patterns"],
                        vec!["Properties", "Adjustments"],
                        vec!["Layers", "Channels", "Paths"],
                    ]
                ),
            ]
        );
        let Holds::Panels { groups, .. } = &layout.right[1].holds else {
            panic!("the open column holds panels");
        };
        let fronts: Vec<Panel> = groups.iter().map(|group| group.front).collect();
        assert_eq!(fronts, [Panel::Color, Panel::Properties, Panel::Layers]);
        let fills: Vec<bool> = groups.iter().map(|group| group.fills).collect();
        assert_eq!(fills, [false, false, true]);
        assert_eq!(groups[2].panels[0].icon, "layers");
        assert!(!groups[2].panels[0].available);
        assert_eq!(
            layout.words.unavailable.as_str(),
            "Not available in this version."
        );
    }

    #[test]
    fn the_places_at_column_sides_count_from_the_documents_outward() {
        let layout = layout(Direction::LeftToRight);
        let column = |edge, index| DockPlace::Column { edge, index };
        assert_eq!(
            layout.around,
            Around {
                left: column(Edge::Start, 0),
                right: column(Edge::End, 0),
                top: column(Edge::Top, 0),
                bottom: column(Edge::Bottom, 0),
            }
        );
        assert_eq!(
            layout.left[0].flanks,
            Flanks {
                before: column(Edge::Start, 1),
                after: column(Edge::Start, 0),
            }
        );
        assert_eq!(
            layout.right[1].flanks,
            Flanks {
                before: column(Edge::End, 1),
                after: column(Edge::End, 2),
            }
        );
        assert!(layout.top.is_empty() && layout.bottom.is_empty());
    }

    #[test]
    fn right_to_left_mirrors_the_dock_and_nothing_else() {
        let mirrored = layout(Direction::RightToLeft);
        let plain = layout(Direction::LeftToRight);
        let mut panels = row(&plain.right);
        panels.reverse();
        assert_eq!(row(&mirrored.left), panels);
        assert_eq!(row(&mirrored.right), row(&plain.left));
        assert_eq!(mirrored.regions, plain.regions);
        // the documents' left side is now their end edge
        assert_eq!(
            mirrored.around.left,
            DockPlace::Column {
                edge: Edge::End,
                index: 0
            }
        );
    }

    #[test]
    fn every_panel_is_listed_in_the_order_the_enum_declares() {
        for (index, (panel, ..)) in PANELS.iter().enumerate() {
            assert_eq!(*panel as usize, index, "{panel:?}");
        }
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
        for (panel, _, _, icon) in &PANELS {
            assert!(icons.contains_key(*icon), "{panel:?}: {icon}");
        }
    }
}
