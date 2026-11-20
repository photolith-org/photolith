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
    /// Tools on one side, panels on the other, the options bar above and the
    /// status bar below.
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
    /// A column of panels.
    Panels,
    /// The status bar.
    Status,
}

/// A panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Panel {
    /// The layers of the document.
    Layers,
    /// The steps that can be undone.
    History,
}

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
/// before it left; the canvas fills what remains.
const DESKTOP: [(Region, Edge, &[Panel]); 4] = [
    (Region::Options, Edge::Top, &[]),
    (Region::Status, Edge::Bottom, &[]),
    (Region::Tools, Edge::Start, &[]),
    (Region::Panels, Edge::End, &[Panel::Layers, Panel::History]),
];

/// The layout to show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutState {
    /// The design it belongs to.
    pub design: Design,
    /// The regions in order: each takes its side of the space the regions
    /// before it left. The canvas fills what remains.
    pub regions: Vec<RegionEntry>,
}

impl Default for LayoutState {
    fn default() -> Self {
        Self {
            design: Design::Desktop,
            regions: Vec::new(),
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
    /// The panels in it, from the top.
    pub panels: Vec<PanelEntry>,
}

/// One panel in a region.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelEntry {
    /// The panel.
    pub panel: Panel,
    /// Its name.
    pub name: Text,
}

const fn name(panel: Panel) -> Message {
    match panel {
        Panel::Layers => Message::PanelLayers {},
        Panel::History => Message::PanelHistory {},
    }
}

/// The desktop layout for text that runs in `direction`, in the words of
/// `catalog`.
pub(crate) fn desktop(direction: Direction, catalog: &Catalog) -> LayoutState {
    let regions = DESKTOP
        .iter()
        .map(|&(region, edge, panels)| RegionEntry {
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
            panels: panels
                .iter()
                .map(|&panel| PanelEntry {
                    panel,
                    name: catalog.text(&name(panel)),
                })
                .collect(),
        })
        .collect();
    LayoutState {
        design: Design::Desktop,
        regions,
    }
}

#[cfg(test)]
mod tests {
    use super::{Panel, Region, Side, desktop};
    use crate::catalog::Catalog;
    use crate::command::Direction;

    fn sides(direction: Direction) -> Vec<(Region, Side)> {
        let layout = desktop(direction, &Catalog::new(&[]));
        layout
            .regions
            .iter()
            .map(|entry| (entry.region, entry.side))
            .collect()
    }

    #[test]
    fn the_desktop_has_tools_on_the_left_and_panels_on_the_right() {
        assert_eq!(
            sides(Direction::LeftToRight),
            [
                (Region::Options, Side::Top),
                (Region::Status, Side::Bottom),
                (Region::Tools, Side::Left),
                (Region::Panels, Side::Right),
            ]
        );
    }

    #[test]
    fn right_to_left_mirrors_the_sides_and_nothing_else() {
        assert_eq!(
            sides(Direction::RightToLeft),
            [
                (Region::Options, Side::Top),
                (Region::Status, Side::Bottom),
                (Region::Tools, Side::Right),
                (Region::Panels, Side::Left),
            ]
        );
    }

    #[test]
    fn the_panel_column_names_its_panels() {
        let layout = desktop(Direction::LeftToRight, &Catalog::new(&[]));
        let panels: Vec<(Panel, &str)> = layout.regions[3]
            .panels
            .iter()
            .map(|entry| (entry.panel, entry.name.as_str()))
            .collect();
        assert_eq!(
            panels,
            [(Panel::Layers, "Layers"), (Panel::History, "History")]
        );
    }
}
