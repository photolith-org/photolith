// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Workspace layout data model published to UIs.

mod landing;
mod menus;
mod sizes;

use serde::{Deserialize, Serialize};

pub use self::landing::{
    Bounds, Chip, ColumnBounds, ColumnShape, GroupShape, Landing, Mark, Pointer, StageShape,
    TabGap, TabRow,
};
use self::menus::{GroupSpot, Menus, Spot};
pub(crate) use self::sizes::DOCK;
pub use self::sizes::{
    DockSizes, Resizable, SizeChange, SizeRange, Want, Way, fit_tabs, share_length, tabs_width,
};
use crate::catalog::Catalog;
use crate::command::{Command, Direction};
use crate::menu::MenuNode;
use crate::text::{Message, Text};
use crate::workspace::{Column, ColumnId, DockPlace, Edge, GroupId, Holding, Lanes, Workspace};

/// Interface design selected by window size rather than platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Design {
    /// Desktop layout: options bar on top, tools on start side, panels on end side, status bar at bottom.
    Desktop,
}

/// Window edge occupied by a full-width bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    /// Top edge.
    Top,
    /// Bottom edge.
    Bottom,
}

/// Content of a full-width window bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Region {
    /// Active tool options bar.
    Options,
    /// Status bar.
    Status,
}

/// Dockable panel identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[expect(
    missing_docs,
    reason = "variant names are self-explanatory panel names"
)]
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

/// Ordered identically to `Panel` discriminants (verified by unit test).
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

const DESKTOP: [(Region, Side); 2] = [(Region::Options, Side::Top), (Region::Status, Side::Bottom)];

/// Display mode of a panel dock column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fold {
    /// Expanded panel groups showing their front panel below tabs.
    Open,
    /// Icon strip; each icon opens its panel beside the column.
    Icons,
}

/// Direct index relies on `PANELS` matching `Panel` declaration order (verified by unit test).
pub(crate) fn panel_id(panel: Panel) -> &'static str {
    PANELS[panel as usize].1
}

pub(crate) fn panels() -> impl Iterator<Item = (Panel, &'static str, &'static Message)> {
    PANELS
        .iter()
        .map(|(panel, id, name, _)| (*panel, *id, name))
}

/// Published window and dock layout state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutState {
    /// Active interface design.
    pub design: Design,
    /// Full-width top and bottom bars.
    pub regions: Vec<RegionEntry>,
    /// Left dock columns, screen left-to-right.
    pub left: Vec<ColumnEntry>,
    /// Right dock columns, screen left-to-right.
    pub right: Vec<ColumnEntry>,
    /// Top dock rows, screen top-to-bottom.
    pub top: Vec<ColumnEntry>,
    /// Bottom dock rows, screen top-to-bottom.
    pub bottom: Vec<ColumnEntry>,
    /// Drop targets immediately adjacent to the document stage.
    pub around: Around,
    /// Dock size limits and keyboard step increment.
    pub sizes: DockSizes,
    /// Localized labels for dock chrome.
    pub words: DockWords,
}

/// Drop destinations along the four sides of the document stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Around {
    /// Left of documents.
    pub left: DockPlace,
    /// Right of documents.
    pub right: DockPlace,
    /// Above documents.
    pub top: DockPlace,
    /// Below documents.
    pub bottom: DockPlace,
}

/// Drop destinations flanking a column in screen order (left/right or top/bottom).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flanks {
    /// Before the column (left or top).
    pub before: DockPlace,
    /// After the column (right or bottom).
    pub after: DockPlace,
}

/// Localized labels for shared dock controls.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockWords {
    /// Placeholder text inside unimplemented panels.
    pub unavailable: Text,
    /// Accessible name for panel group menus.
    pub menu: Text,
    /// Accessible name for tab overflow menus.
    pub more: Text,
    /// Accessible name for panel tab lists.
    pub tabs: Text,
    /// Accessible name for column resize handles.
    pub column_size: Text,
    /// Accessible name for group resize handles.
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
            sizes: DOCK,
            words: DockWords::default(),
        }
    }
}

/// Full-width window bar entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionEntry {
    /// Bar type.
    pub region: Region,
    /// Accessible name.
    pub name: Text,
    /// Window edge.
    pub side: Side,
}

/// Dock column display state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnEntry {
    /// Column handle.
    pub id: ColumnId,
    /// Accessible name.
    pub name: Text,
    /// Column contents (tools or panel groups).
    pub holds: Holds,
    /// Adjacent column drop destinations in screen order.
    pub flanks: Flanks,
    /// Column context menu sections.
    pub menu: Vec<Vec<MenuNode>>,
    /// Fold/lane toggle button in the column header.
    pub toggle: Toggle,
    /// Column resize handle menu and keyboard shortcuts (empty unless open panels).
    pub resize: Vec<Vec<MenuNode>>,
}

/// Column header toggle button (fold/unfold panels or 1/2 tool lanes).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Toggle {
    /// Icon name from the project icon set.
    pub icon: String,
    /// Accessible name and tooltip.
    pub name: Text,
    /// Command sent on activation.
    pub command: Command,
}

/// Contents of a dock column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "holds", rename_all = "kebab-case")]
pub enum Holds {
    /// Tool strip.
    Tools {
        /// One or two button lanes.
        lanes: Lanes,
    },
    /// Panel groups.
    Panels {
        /// Expanded or icon-strip mode.
        fold: Fold,
        /// Cross-axis size in device-independent pixels.
        size: u32,
        /// Panel groups in display order.
        groups: Vec<GroupEntry>,
    },
}

/// Tabbed panel group within a dock column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupEntry {
    /// Group handle.
    pub id: GroupId,
    /// Panels in tab order.
    pub panels: Vec<PanelEntry>,
    /// Active panel in this group.
    pub front: Panel,
    /// `true` when collapsed to its tab header.
    pub collapsed: bool,
    /// Requested main-axis size in device-independent pixels.
    pub size: u32,
    /// `true` for the last uncollapsed group, which absorbs remaining column length.
    pub fills: bool,
    /// Separator resize handle menu and shortcuts (empty when column is folded).
    pub resize: Vec<Vec<MenuNode>>,
}

/// Single panel entry within a [`GroupEntry`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelEntry {
    /// Panel identifier.
    pub panel: Panel,
    /// Localized title.
    pub name: Text,
    /// Icon name from the project icon set.
    pub icon: String,
    /// `true` if implemented; `false` renders [`DockWords::unavailable`].
    pub available: bool,
    /// Panel/group context menu sections.
    pub menu: Vec<Vec<MenuNode>>,
}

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
        sizes: DOCK,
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

/// Direction from the document stage outward in screen coordinates.
#[derive(Clone, Copy)]
enum Outward {
    Before,
    After,
}

fn on_screen(workspace: &Workspace, edge: Edge, outward: Outward) -> Vec<(usize, &Column)> {
    let mut columns: Vec<(usize, &Column)> = workspace.columns(edge).iter().enumerate().collect();
    // Workspace stores columns stage-outward; reverse for left/top edges to get screen order.
    if let Outward::Before = outward {
        columns.reverse();
    }
    columns
}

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

#[derive(Clone, Copy)]
struct Standing {
    spot: Spot,
    flanks: Flanks,
    runs_down: bool,
    outward: Outward,
}

impl Standing {
    /// Returns `[inward_icon, outward_icon]` relative to the document stage.
    const fn chevrons(self) -> [&'static str; 2] {
        match (self.runs_down, self.outward) {
            (true, Outward::Before) => ["chevrons-right", "chevrons-left"],
            (true, Outward::After) => ["chevrons-left", "chevrons-right"],
            (false, Outward::Before) => ["chevrons-down", "chevrons-up"],
            (false, Outward::After) => ["chevrons-up", "chevrons-down"],
        }
    }

    /// Returns `[larger_key, smaller_key]` matching the direction the column edge moves.
    const fn column_keys(self) -> [&'static str; 2] {
        match (self.runs_down, self.outward) {
            (true, Outward::Before) => ["Right", "Left"],
            (true, Outward::After) => ["Left", "Right"],
            (false, Outward::Before) => ["Down", "Up"],
            (false, Outward::After) => ["Up", "Down"],
        }
    }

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
                        size: group.size.unwrap_or(DOCK.group.start),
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
            // Horizontal top/bottom columns default to group height rather than vertical column width.
            let start = if standing.runs_down {
                DOCK.column.start
            } else {
                DOCK.group.start
            };
            (
                Message::RegionPanels {},
                Holds::Panels {
                    fold: *fold,
                    size: size.unwrap_or(start),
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
    // Indexed by `Panel` declaration order (verified by unit test).
    let (_, _, name, icon) = &PANELS[panel as usize];
    PanelEntry {
        panel,
        name: catalog.text(name),
        icon: (*icon).to_owned(),
        // no panel is built yet; each says so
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
