// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Workspace layout data model published to UIs.

mod landing;
mod menus;

use serde::{Deserialize, Serialize};

pub use self::landing::{
    Bounds, ColumnShape, DockShape, GroupShape, Landing, Mark, Pointer, TabGap, TabRow,
};
use self::menus::{GroupSpot, Menus, Spot};
use crate::catalog::Catalog;
use crate::command::{Command, Direction};
use crate::menu::MenuNode;
use crate::text::{Message, Text};
use crate::workspace::{
    Column, ColumnId, DockPlace, Edge, Group, GroupId, Holding, Lanes, Workspace,
};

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

/// Display mode of a panel dock column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fold {
    /// Each group shows its front panel.
    Open,
    /// An icon for each panel, which opens it for as long as it is used.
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

/// The dock as published.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutState {
    /// Columns at the documents' start, in reading order as on every side.
    pub start: Vec<ColumnEntry>,
    /// Columns at the documents' end.
    pub end: Vec<ColumnEntry>,
    /// Columns above the documents.
    pub top: Vec<ColumnEntry>,
    /// Columns below the documents.
    pub bottom: Vec<ColumnEntry>,
    /// Localized labels for dock chrome.
    pub words: DockWords,
}

/// Drop destinations on a column's long sides, in reading order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flanks {
    /// On the side nearer the start or the top.
    pub before: DockPlace,
    /// On the side nearer the end or the bottom.
    pub after: DockPlace,
}

/// Localized labels for shared dock controls.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockWords {
    /// Placeholder text inside unimplemented panels.
    pub unavailable: Text,
    /// Accessible name for panel group menus.
    pub menu: Text,
    /// Accessible name for panel tab lists.
    pub tabs: Text,
    /// Accessible name for column resize handles.
    pub column_size: Text,
    /// Accessible name for group resize handles.
    pub group_size: Text,
    /// Makes the part a resize handle belongs to larger.
    pub larger: Text,
    /// Makes it smaller.
    pub smaller: Text,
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
    /// Drop destinations on its long sides.
    pub flanks: Flanks,
    /// Column context menu sections.
    pub menu: Vec<Vec<MenuNode>>,
    /// The button of the handle that also moves the column.
    pub turn: Turn,
}

/// What brings a column to its other form: panels or icons, one or two columns of tools.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    /// Accessible name and tooltip.
    pub name: Text,
    /// Command sent on activation.
    pub command: Command,
}

/// Whether a part that is dragged to be `wished` long turns into its other form: once it is two
/// thirds of the way from the `least` length of the form it has to that of the other. It turns back
/// only after a third of the way, so a hand held still where it turned does not make it flicker.
#[must_use]
pub fn turns(wished: f64, least: f64, other: f64) -> bool {
    let way = other - least;
    way.abs() >= 1.0 && (wished - least) / way > 2.0 / 3.0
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
        /// Size across in device-independent pixels, once the user has chosen one.
        size: Option<u16>,
        /// Panel groups in reading order.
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
    /// Size along its column in device-independent pixels, once the user has chosen one.
    pub size: Option<u16>,
    /// Collapses the group to its tabs, or expands it.
    pub turn: Command,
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
    let in_order = Edge::ALL
        .into_iter()
        .flat_map(|edge| in_reading_order(workspace, edge))
        .map(|(_, column)| column);
    let menus = Menus::new(in_order, direction, catalog);
    let [start, end, top, bottom] = Edge::ALL.map(|edge| columns(workspace, edge, &menus));
    LayoutState {
        start,
        end,
        top,
        bottom,
        words: DockWords {
            unavailable: catalog.text(&Message::PanelUnavailable {}),
            menu: catalog.text(&Message::DockMenu {}),
            tabs: catalog.text(&Message::DockTabs {}),
            column_size: catalog.text(&Message::DockColumnSize {}),
            group_size: catalog.text(&Message::DockGroupSize {}),
            larger: catalog.text(&Message::DockLarger {}),
            smaller: catalog.text(&Message::DockSmaller {}),
        },
    }
}

fn in_reading_order(workspace: &Workspace, edge: Edge) -> Vec<(usize, &Column)> {
    let mut columns: Vec<(usize, &Column)> = workspace.columns(edge).iter().enumerate().collect();
    // the workspace counts columns outward from the documents
    if edge.leads() {
        columns.reverse();
    }
    columns
}

fn columns(workspace: &Workspace, edge: Edge, menus: &Menus<'_>) -> Vec<ColumnEntry> {
    let count = workspace.columns(edge).len();
    in_reading_order(workspace, edge)
        .into_iter()
        .map(|(index, column)| {
            let spot = Spot {
                edge,
                index,
                count,
                direction: menus.direction,
            };
            column_entry(column, spot, menus)
        })
        .collect()
}

/// A way on the screen, for a menu's words.
#[derive(Clone, Copy)]
enum Heading {
    Up,
    Down,
    Left,
    Right,
}

impl Heading {
    const fn back(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

fn column_entry(column: &Column, spot: Spot, menus: &Menus<'_>) -> ColumnEntry {
    let (name, holds) = match &column.holds {
        Holding::Tools { lanes } => (Message::RegionTools {}, Holds::Tools { lanes: *lanes }),
        Holding::Panels { fold, size, groups } => (
            Message::RegionPanels {},
            Holds::Panels {
                fold: *fold,
                size: *size,
                groups: group_entries(column.id, spot, *fold, groups, menus),
            },
        ),
    };
    let (words, command) = other_form(column, spot.edge);
    ColumnEntry {
        id: column.id,
        name: menus.catalog.text(&name),
        holds,
        flanks: spot.flanks(),
        menu: menus.column(column.id, spot, (&words, command.clone())),
        turn: Turn {
            name: menus.catalog.text(&words),
            command,
        },
    }
}

/// What brings a column to its other form, and its name in a menu.
fn other_form(column: &Column, edge: Edge) -> (Message, Command) {
    let lies = matches!(edge, Edge::Top | Edge::Bottom);
    match &column.holds {
        Holding::Tools { lanes: Lanes::One } => (
            if lies {
                Message::DockTwoRows {}
            } else {
                Message::DockTwoColumns {}
            },
            Command::DockLanes { lanes: Lanes::Two },
        ),
        Holding::Tools { lanes: Lanes::Two } => (
            if lies {
                Message::DockOneRow {}
            } else {
                Message::DockOneColumn {}
            },
            Command::DockLanes { lanes: Lanes::One },
        ),
        Holding::Panels { fold, .. } => other_fold(column.id, *fold),
    }
}

fn other_fold(column: ColumnId, fold: Fold) -> (Message, Command) {
    let (name, fold) = match fold {
        Fold::Open => (Message::DockFold {}, Fold::Icons),
        Fold::Icons => (Message::DockUnfold {}, Fold::Open),
    };
    (name, Command::DockFold { column, fold })
}

fn group_entries(
    column: ColumnId,
    spot: Spot,
    fold: Fold,
    groups: &[Group],
    menus: &Menus<'_>,
) -> Vec<GroupEntry> {
    let entry_at = |(index, group): (usize, &Group)| {
        let at = GroupSpot {
            column,
            spot,
            fold,
            groups,
            index,
        };
        let panels = group.panels.iter().enumerate();
        GroupEntry {
            id: group.id,
            panels: panels
                .map(|(tab, &panel)| entry(panel, menus.panel(at, tab), menus.catalog))
                .collect(),
            front: group.front,
            collapsed: group.collapsed,
            size: group.size,
            turn: Command::DockCollapse {
                group: group.id,
                collapsed: !group.collapsed,
            },
        }
    };
    groups.iter().enumerate().map(entry_at).collect()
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
    use super::{Flanks, Fold, Holds, LayoutState, PANELS, Panel, desktop, turns};
    use crate::catalog::Catalog;
    use crate::command::Direction;
    use crate::menu::MenuNode;
    use crate::workspace::{DockItem, DockPlace, Edge, Lanes, Workspace};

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

    #[test]
    fn a_dragged_part_turns_near_its_other_form_and_back_only_after_a_way() {
        // an open column 200 long at least, and its icons 50
        for (wished, folds) in [(300.0, false), (200.0, false), (101.0, false), (99.0, true)] {
            assert_eq!(turns(wished, 200.0, 50.0), folds, "{wished}");
        }
        for (wished, opens) in [(20.0, false), (149.0, false), (151.0, true), (900.0, true)] {
            assert_eq!(turns(wished, 50.0, 200.0), opens, "{wished}");
        }
        // the least lengths are measured in either form and may differ by a few pixels
        for wished in 0..300 {
            let wished = f64::from(wished);
            assert!(!(turns(wished, 200.0, 40.0) && turns(wished, 60.0, 210.0)));
        }
    }

    #[test]
    fn tools_that_lie_across_offer_rows() {
        let tools = |edge, lanes| {
            let mut dock = Workspace::default();
            dock.arrange_tools(lanes);
            let id = dock.columns(Edge::Start)[0].id;
            let to = DockPlace::Column { edge, index: 0 };
            dock.place(DockItem::Column { column: id }, to).unwrap();
            let layout = desktop(&dock, Direction::LeftToRight, &Catalog::new(&[]));
            let sides = [&layout.start, &layout.end, &layout.top, &layout.bottom];
            let mut columns = sides.into_iter().flatten();
            let column = columns.find(|column| column.id == id).unwrap();
            column.turn.name.as_str().to_owned()
        };
        for (edge, lanes, offered) in [
            (Edge::End, Lanes::One, "Show Tools in Two Columns"),
            (Edge::End, Lanes::Two, "Show Tools in One Column"),
            (Edge::Bottom, Lanes::One, "Show Tools in Two Rows"),
            (Edge::Top, Lanes::Two, "Show Tools in One Row"),
        ] {
            assert_eq!(tools(edge, lanes), offered);
        }
    }

    #[test]
    fn the_dock_starts_in_the_default_arrangement() {
        let layout = layout(Direction::LeftToRight);
        assert_eq!(row(&layout.start), [(None, vec![vec!["tools"]])]);
        assert_eq!(
            row(&layout.end),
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
        let Holds::Panels { groups, .. } = &layout.end[1].holds else {
            panic!("the open column holds panels");
        };
        let fronts: Vec<Panel> = groups.iter().map(|group| group.front).collect();
        assert_eq!(fronts, [Panel::Color, Panel::Properties, Panel::Layers]);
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
            layout.start[0].flanks,
            Flanks {
                before: column(Edge::Start, 1),
                after: column(Edge::Start, 0),
            }
        );
        assert_eq!(
            layout.end[1].flanks,
            Flanks {
                before: column(Edge::End, 1),
                after: column(Edge::End, 2),
            }
        );
        assert!(layout.top.is_empty() && layout.bottom.is_empty());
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

    /// The default dock with Paths in a column above the documents, and Layers, then Color, in a
    /// column below them.
    pub(super) fn with_columns_above_and_below(direction: Direction) -> LayoutState {
        let mut workspace = Workspace::default();
        let panel = |panel| DockItem::Panel { panel };
        let column_at = |edge| DockPlace::Column { edge, index: 0 };
        workspace
            .place(panel(Panel::Paths), column_at(Edge::Top))
            .unwrap();
        workspace
            .place(panel(Panel::Layers), column_at(Edge::Bottom))
            .unwrap();
        let column = workspace.columns(Edge::Bottom)[0].id;
        workspace
            .place(panel(Panel::Color), DockPlace::Group { column, index: 1 })
            .unwrap();
        desktop(&workspace, direction, &Catalog::new(&[]))
    }

    #[test]
    fn the_dock_stands_in_reading_order_whichever_way_text_runs() {
        let plain = with_columns_above_and_below(Direction::LeftToRight);
        let mirrored = with_columns_above_and_below(Direction::RightToLeft);
        for (plain, mirrored) in [
            (&plain.start, &mirrored.start),
            (&plain.end, &mirrored.end),
            (&plain.top, &mirrored.top),
            (&plain.bottom, &mirrored.bottom),
        ] {
            assert!(!plain.is_empty());
            assert_eq!(row(mirrored), row(plain));
            for (plain, mirrored) in plain.iter().zip(mirrored) {
                assert_eq!(mirrored.flanks, plain.flanks);
            }
        }
    }

    /// The message id that names the item `id` of a menu.
    fn named(sections: &[Vec<MenuNode>], id: &str) -> Option<String> {
        sections.iter().flatten().find_map(|node| match node {
            MenuNode::Item(item) => (item.id == id).then(|| item.name.id().to_owned()),
            MenuNode::Menu(menu) => named(&menu.sections, id),
        })
    }

    #[test]
    fn a_lying_columns_moves_go_the_way_they_say_on_screen() {
        for (direction, earlier, later) in [
            (Direction::LeftToRight, "dock-left", "dock-right"),
            (Direction::RightToLeft, "dock-right", "dock-left"),
        ] {
            let layout = with_columns_above_and_below(direction);
            let Holds::Panels { groups, .. } = &layout.bottom[0].holds else {
                panic!("the column below holds panels");
            };
            let menu = &groups[0].panels[0].menu;
            assert_eq!(named(menu, "group-earlier").unwrap(), earlier);
            assert_eq!(named(menu, "group-later").unwrap(), later);
        }
    }
}
