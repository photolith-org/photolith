// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the tools and panels are: the user's arrangement of the dock,
//! changed only by commands. Columns stand at either side of the documents
//! or lie across above or below them; one holds the tools, the others
//! groups of panel tabs. A group can collapse to its tabs, a panel column
//! fold to icons, and the tools stand in one lane of buttons or two.

pub(crate) mod file;

use serde::{Deserialize, Serialize};

use crate::layout::{Fold, Panel};
use crate::topics::Rejection;

/// Names a group of tabs while the app runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GroupId(pub u64);

/// Names a dock column while the app runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ColumnId(pub u64);

/// A side of the documents. Start and end follow the writing direction:
/// the start is where a line of text begins, the left in left-to-right
/// languages. A column at the top or bottom lies across.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Edge {
    /// Where lines of text begin.
    Start,
    /// Where they end.
    End,
    /// Above the documents.
    Top,
    /// Below them.
    Bottom,
}

impl Edge {
    /// Its place among the workspace's edges.
    const fn slot(self) -> usize {
        self as usize
    }
}

/// How many lanes of buttons the tools stand in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Lanes {
    /// One, the thinnest.
    One,
    /// Two side by side, half as long.
    Two,
}

/// What a drag in the dock carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "item", rename_all = "kebab-case")]
pub enum DockItem {
    /// One panel, by its tab or its icon.
    Panel {
        /// The panel.
        panel: Panel,
    },
    /// A whole group of tabs, by its header.
    Group {
        /// The group.
        group: GroupId,
    },
    /// A whole column, by the bar at its start.
    Column {
        /// The column.
        column: ColumnId,
    },
}

/// Where a moved item goes. Indexes count the places as they were before
/// the move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "into", rename_all = "kebab-case")]
pub enum DockPlace {
    /// Into a group, as its tabs at `index`; past the end means last.
    Tab {
        /// The group.
        group: GroupId,
        /// Where among its tabs.
        index: usize,
    },
    /// As a group at `index` in a panel column, from its start (its top,
    /// or its left when it lies across); past the end means last.
    Group {
        /// The column.
        column: ColumnId,
        /// Where among its groups.
        index: usize,
    },
    /// As a column at `index` beside the documents on `edge`, counted from
    /// them outward; past the end means outermost.
    Column {
        /// The side of the documents.
        edge: Edge,
        /// Where among the columns there.
        index: usize,
    },
}

/// The sizes a panel column can be given across, in device-independent
/// pixels: its width, or its height when it lies across. Chosen: room for a
/// group's tabs at the least, a third of a common screen at the most.
pub(crate) const COLUMN_SIZES: [u32; 2] = [220, 720];

/// The sizes a group of panels can be given along its column, in
/// device-independent pixels. Chosen: its tabs and a few rows at the least.
pub(crate) const GROUP_SIZES: [u32; 2] = [96, 2000];

/// How much a step without a drag changes a size, in device-independent
/// pixels. Chosen: a visible change, yet fine enough to choose by.
pub(crate) const SIZE_STEP: u32 = 16;

/// How the panels stand at first, and after a reset: the reference's
/// default without its online panels, beside the documents at their end
/// edge. Columns from the documents outward, each folded or open, with its
/// groups of tabs from the top. The tools stand alone at the start edge.
const DEFAULT_PANELS: [(Fold, &[&[Panel]]); 2] = [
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

/// The dock's arrangement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Workspace {
    /// The columns at each edge of the documents, by [`Edge::slot`], each
    /// from the documents outward.
    edges: [Vec<Column>; 4],
    next_id: u64,
}

/// One column of the dock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Column {
    pub(crate) id: ColumnId,
    pub(crate) holds: Holding,
}

/// What a column holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Holding {
    /// The tools.
    Tools { lanes: Lanes },
    /// Groups of panels, from its start.
    Panels {
        fold: Fold,
        /// The size across the user gave it, if any.
        size: Option<u32>,
        groups: Vec<Group>,
    },
}

/// Panels that share a place, one in front.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) id: GroupId,
    pub(crate) panels: Vec<Panel>,
    pub(crate) front: Panel,
    /// Showing only its tabs.
    pub(crate) collapsed: bool,
    /// The size along its column the user gave it, if any.
    pub(crate) size: Option<u32>,
}

/// What a move took out of the dock, on its way to its new place.
enum Taken {
    /// A panel, and the group and tab it left.
    Panel {
        panel: Panel,
        from: GroupId,
        index: usize,
    },
    Group(Group),
    Column(Column),
}

impl Default for Workspace {
    fn default() -> Self {
        let mut workspace = Self {
            edges: Default::default(),
            next_id: 1,
        };
        let tools = ColumnId(workspace.new_id());
        workspace.edges[Edge::Start.slot()].push(Column {
            id: tools,
            holds: Holding::Tools { lanes: Lanes::One },
        });
        for (fold, groups) in DEFAULT_PANELS {
            let id = ColumnId(workspace.new_id());
            let groups = groups
                .iter()
                .filter_map(|panels| workspace.group(panels))
                .collect();
            workspace.edges[Edge::End.slot()].push(Column {
                id,
                holds: Holding::Panels {
                    fold,
                    size: None,
                    groups,
                },
            });
        }
        workspace
    }
}

impl Workspace {
    /// The columns at `edge`, from the documents outward.
    pub(crate) fn columns(&self, edge: Edge) -> &[Column] {
        &self.edges[edge.slot()]
    }

    /// Whether `panel` has a place in the dock.
    pub(crate) fn holds(&self, panel: Panel) -> bool {
        self.locate(panel).is_some()
    }

    /// Brings `panel` to the front of its group.
    pub(crate) fn select(&mut self, panel: Panel) -> Result<(), Rejection> {
        let (group, _) = self.locate(panel).ok_or(Rejection::NotDocked { panel })?;
        if let Some(found) = self.group_mut(group) {
            found.front = panel;
        }
        Ok(())
    }

    /// Collapses a group to its tabs, or opens it again.
    pub(crate) fn collapse(&mut self, group: GroupId, collapsed: bool) -> Result<(), Rejection> {
        self.group_mut(group)
            .ok_or(Rejection::UnknownGroup { group })?
            .collapsed = collapsed;
        Ok(())
    }

    /// Folds a panel column to icons, or opens it.
    pub(crate) fn fold(&mut self, column: ColumnId, fold: Fold) -> Result<(), Rejection> {
        match self.column_mut(column) {
            Some(Column {
                holds: Holding::Panels { fold: folded, .. },
                ..
            }) => {
                *folded = fold;
                Ok(())
            }
            Some(_) => Err(Rejection::NotPanelColumn { column }),
            None => Err(Rejection::UnknownColumn { column }),
        }
    }

    /// Stands the tools in `lanes`.
    pub(crate) fn arrange_tools(&mut self, lanes: Lanes) {
        for column in self.edges.iter_mut().flatten() {
            if let Holding::Tools { lanes: current } = &mut column.holds {
                *current = lanes;
            }
        }
    }

    /// Gives a panel column `size` across, kept within [`COLUMN_SIZES`].
    pub(crate) fn resize_column(&mut self, column: ColumnId, size: u32) -> Result<(), Rejection> {
        match self.column_mut(column) {
            Some(Column {
                holds: Holding::Panels { size: given, .. },
                ..
            }) => {
                *given = Some(size.clamp(COLUMN_SIZES[0], COLUMN_SIZES[1]));
                Ok(())
            }
            Some(_) => Err(Rejection::NotPanelColumn { column }),
            None => Err(Rejection::UnknownColumn { column }),
        }
    }

    /// Gives a group `size` along its column, kept within
    /// [`GROUP_SIZES`].
    pub(crate) fn resize_group(&mut self, group: GroupId, size: u32) -> Result<(), Rejection> {
        self.group_mut(group)
            .ok_or(Rejection::UnknownGroup { group })?
            .size = Some(size.clamp(GROUP_SIZES[0], GROUP_SIZES[1]));
        Ok(())
    }

    /// Takes `panel` out of the dock; the Window menu brings it back.
    pub(crate) fn close(&mut self, panel: Panel) -> Result<(), Rejection> {
        self.check(DockItem::Panel { panel })?;
        self.take(DockItem::Panel { panel });
        self.tidy();
        Ok(())
    }

    /// Takes a whole group out of the dock.
    pub(crate) fn close_group(&mut self, group: GroupId) -> Result<(), Rejection> {
        self.check(DockItem::Group { group })?;
        self.take(DockItem::Group { group });
        self.tidy();
        Ok(())
    }

    /// Shows `panel`: in front of its group, opened if collapsed; one not
    /// in the dock joins the first folded column, or a new one next to
    /// the documents at their end edge.
    pub(crate) fn show(&mut self, panel: Panel) {
        if let Some((group, _)) = self.locate(panel) {
            if let Some(found) = self.group_mut(group) {
                found.front = panel;
                found.collapsed = false;
            }
            return;
        }
        let Some(group) = self.group(&[panel]) else {
            return;
        };
        // the folded column nearest the panels' own side first
        let folded = [Edge::End, Edge::Start, Edge::Top, Edge::Bottom]
            .into_iter()
            .find_map(|edge| {
                self.edges[edge.slot()]
                    .iter()
                    .position(|column| {
                        matches!(
                            column.holds,
                            Holding::Panels {
                                fold: Fold::Icons,
                                ..
                            }
                        )
                    })
                    .map(|index| (edge, index))
            })
            .and_then(
                |(edge, index)| match &mut self.edges[edge.slot()][index].holds {
                    Holding::Panels { groups, .. } => Some(groups),
                    Holding::Tools { .. } => None,
                },
            );
        if let Some(groups) = folded {
            groups.push(group);
        } else {
            let id = ColumnId(self.new_id());
            self.edges[Edge::End.slot()].insert(
                0,
                Column {
                    id,
                    holds: Holding::Panels {
                        fold: Fold::Icons,
                        size: None,
                        groups: vec![group],
                    },
                },
            );
        }
    }

    /// Moves `item` to `to`. Nothing moves unless both are valid together.
    pub(crate) fn place(&mut self, item: DockItem, to: DockPlace) -> Result<(), Rejection> {
        self.check(item)?;
        match to {
            DockPlace::Tab { group, .. } => {
                self.group_ref(group)
                    .ok_or(Rejection::UnknownGroup { group })?;
                match item {
                    // a group, or a column, into itself stays as it is
                    DockItem::Group { group: moved } if moved == group => return Ok(()),
                    DockItem::Column { column } if self.column_of(group) == Some(column) => {
                        return Ok(());
                    }
                    DockItem::Column { column } if !self.holds_panels(column) => {
                        return Err(Rejection::Misplaced { item, to });
                    }
                    _ => {}
                }
            }
            DockPlace::Group { column, .. } => {
                match self.column_ref(column) {
                    Some(Column {
                        holds: Holding::Panels { .. },
                        ..
                    }) => {}
                    Some(_) => return Err(Rejection::NotPanelColumn { column }),
                    None => return Err(Rejection::UnknownColumn { column }),
                }
                match item {
                    DockItem::Column { column: moved } if moved == column => return Ok(()),
                    DockItem::Column { column: moved } if !self.holds_panels(moved) => {
                        return Err(Rejection::Misplaced { item, to });
                    }
                    _ => {}
                }
            }
            DockPlace::Column { .. } => {}
        }
        // what leaves keeps its place empty until the end, so the indexes
        // of the target still count as the sender saw them
        let taken = self.take(item);
        self.put(taken, to);
        self.tidy();
        Ok(())
    }

    /// The column `group` stands in.
    fn column_of(&self, group: GroupId) -> Option<ColumnId> {
        self.edges
            .iter()
            .flatten()
            .find_map(|column| match &column.holds {
                Holding::Panels { groups, .. } if groups.iter().any(|found| found.id == group) => {
                    Some(column.id)
                }
                _ => None,
            })
    }

    /// Whether `column` holds panels, not the tools.
    fn holds_panels(&self, column: ColumnId) -> bool {
        matches!(
            self.column_ref(column),
            Some(Column {
                holds: Holding::Panels { .. },
                ..
            })
        )
    }

    /// Whether `item` is in the dock.
    fn check(&self, item: DockItem) -> Result<(), Rejection> {
        match item {
            DockItem::Panel { panel } if !self.holds(panel) => Err(Rejection::NotDocked { panel }),
            DockItem::Group { group } if self.group_ref(group).is_none() => {
                Err(Rejection::UnknownGroup { group })
            }
            DockItem::Column { column } if self.column_ref(column).is_none() => {
                Err(Rejection::UnknownColumn { column })
            }
            _ => Ok(()),
        }
    }

    /// Takes `item` out, leaving an empty group or column where it was.
    /// The item must be in the dock.
    fn take(&mut self, item: DockItem) -> Option<Taken> {
        match item {
            DockItem::Panel { panel } => {
                let (from, index) = self.locate(panel)?;
                let group = self.group_mut(from)?;
                group.panels.remove(index);
                if group.front == panel
                    && let Some(next) = group
                        .panels
                        .get(index)
                        .or_else(|| group.panels.last())
                        .copied()
                {
                    group.front = next;
                }
                Some(Taken::Panel { panel, from, index })
            }
            DockItem::Group { group } => self.groups_mut().find_map(|found| {
                (found.id == group).then(|| Taken::Group(std::mem::replace(found, Group::hole())))
            }),
            DockItem::Column { column } => self
                .edges
                .iter_mut()
                .flatten()
                .find(|found| found.id == column)
                .map(|found| Taken::Column(std::mem::replace(found, Column::hole()))),
        }
    }

    /// Puts what was taken at `to`, which was checked to take it.
    fn put(&mut self, taken: Option<Taken>, to: DockPlace) {
        let Some(taken) = taken else {
            return;
        };
        match (taken, to) {
            (Taken::Panel { panel, from, index }, DockPlace::Tab { group, index: to }) => {
                if let Some(found) = self.group_mut(group) {
                    // the panel no longer counts in its own group
                    let to = if group == from && index < to {
                        to - 1
                    } else {
                        to
                    };
                    found.panels.insert(to.min(found.panels.len()), panel);
                    found.front = panel;
                    found.collapsed = false;
                }
            }
            (Taken::Group(moved), DockPlace::Tab { group, index }) => {
                if let Some(found) = self.group_mut(group) {
                    let at = index.min(found.panels.len());
                    found.panels.splice(at..at, moved.panels);
                    found.front = moved.front;
                    found.collapsed = false;
                }
            }
            (Taken::Column(moved), DockPlace::Tab { group, index }) => {
                // every panel of a column joins the group, the first front
                let Holding::Panels { groups: moved, .. } = moved.holds else {
                    return;
                };
                let front = moved.first().map(|first| first.front);
                let panels: Vec<Panel> = moved.into_iter().flat_map(|group| group.panels).collect();
                if let (Some(found), Some(front)) = (self.group_mut(group), front) {
                    let at = index.min(found.panels.len());
                    found.panels.splice(at..at, panels);
                    found.front = front;
                    found.collapsed = false;
                }
            }
            (taken, DockPlace::Group { column, index }) => {
                let moved = match taken {
                    Taken::Panel { panel, .. } => self.group(&[panel]).into_iter().collect(),
                    Taken::Group(group) => vec![group],
                    // a column's groups stand there in their order
                    Taken::Column(Column {
                        holds: Holding::Panels { groups, .. },
                        ..
                    }) => groups,
                    Taken::Column(_) => Vec::new(),
                };
                if let Some(Column {
                    holds: Holding::Panels { groups, .. },
                    ..
                }) = self.column_mut(column)
                {
                    let at = index.min(groups.len());
                    groups.splice(at..at, moved);
                }
            }
            (taken, DockPlace::Column { edge, index }) => {
                let column = match taken {
                    Taken::Column(column) => Some(column),
                    Taken::Panel { panel, .. } => {
                        self.group(&[panel]).map(|group| self.open(group))
                    }
                    Taken::Group(group) => Some(self.open(group)),
                };
                if let Some(column) = column {
                    let columns = &mut self.edges[edge.slot()];
                    columns.insert(index.min(columns.len()), column);
                }
            }
        }
    }

    /// Drops empty groups and the panel columns they leave empty.
    fn tidy(&mut self) {
        for columns in &mut self.edges {
            for column in columns.iter_mut() {
                if let Holding::Panels { groups, .. } = &mut column.holds {
                    groups.retain(|group| !group.panels.is_empty());
                }
            }
            columns.retain(|column| match &column.holds {
                Holding::Panels { groups, .. } => !groups.is_empty(),
                Holding::Tools { .. } => true,
            });
        }
    }

    /// The group holding `panel`, and its tab there.
    fn locate(&self, panel: Panel) -> Option<(GroupId, usize)> {
        self.groups().find_map(|group| {
            group
                .panels
                .iter()
                .position(|known| *known == panel)
                .map(|index| (group.id, index))
        })
    }

    fn groups(&self) -> impl Iterator<Item = &Group> {
        self.edges
            .iter()
            .flatten()
            .flat_map(|column| match &column.holds {
                Holding::Panels { groups, .. } => groups.as_slice(),
                Holding::Tools { .. } => &[],
            })
    }

    fn groups_mut(&mut self) -> impl Iterator<Item = &mut Group> {
        self.edges
            .iter_mut()
            .flatten()
            .flat_map(|column| match &mut column.holds {
                Holding::Panels { groups, .. } => groups.as_mut_slice(),
                Holding::Tools { .. } => &mut [],
            })
    }

    fn group_ref(&self, id: GroupId) -> Option<&Group> {
        self.groups().find(|group| group.id == id)
    }

    fn group_mut(&mut self, id: GroupId) -> Option<&mut Group> {
        self.groups_mut().find(|group| group.id == id)
    }

    fn column_ref(&self, id: ColumnId) -> Option<&Column> {
        self.edges.iter().flatten().find(|column| column.id == id)
    }

    fn column_mut(&mut self, id: ColumnId) -> Option<&mut Column> {
        self.edges
            .iter_mut()
            .flatten()
            .find(|column| column.id == id)
    }

    /// A new open column holding `group`.
    fn open(&mut self, group: Group) -> Column {
        Column {
            id: ColumnId(self.new_id()),
            holds: Holding::Panels {
                fold: Fold::Open,
                size: None,
                groups: vec![group],
            },
        }
    }

    /// A new group of `panels`, the first in front; `None` without any.
    fn group(&mut self, panels: &[Panel]) -> Option<Group> {
        let front = *panels.first()?;
        Some(Group {
            id: GroupId(self.new_id()),
            panels: panels.to_vec(),
            front,
            collapsed: false,
            size: None,
        })
    }

    fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

impl Group {
    /// The empty group a moved group leaves until the move is done.
    fn hole() -> Self {
        Self {
            id: GroupId(0),
            panels: Vec::new(),
            front: Panel::Color,
            collapsed: false,
            size: None,
        }
    }
}

impl Column {
    /// The empty column a moved column leaves until the move is done.
    fn hole() -> Self {
        Self {
            id: ColumnId(0),
            holds: Holding::Panels {
                fold: Fold::Open,
                size: None,
                groups: Vec::new(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        COLUMN_SIZES, ColumnId, DockItem, DockPlace, Edge, Fold, GROUP_SIZES, GroupId, Holding,
        Lanes, Panel, Workspace,
    };
    use crate::topics::Rejection;

    /// What each column at `edge` holds: the panels of each group, or
    /// nothing for the tools.
    fn shape(workspace: &Workspace, edge: Edge) -> Vec<Vec<Vec<Panel>>> {
        workspace
            .columns(edge)
            .iter()
            .map(|column| match &column.holds {
                Holding::Panels { groups, .. } => {
                    groups.iter().map(|group| group.panels.clone()).collect()
                }
                Holding::Tools { .. } => Vec::new(),
            })
            .collect()
    }

    fn group_of(workspace: &Workspace, panel: Panel) -> GroupId {
        workspace.locate(panel).unwrap().0
    }

    fn column_at(workspace: &Workspace, edge: Edge, index: usize) -> ColumnId {
        workspace.columns(edge)[index].id
    }

    fn panel(panel: Panel) -> DockItem {
        DockItem::Panel { panel }
    }

    #[test]
    fn the_tools_start_alone_at_the_start_edge_and_the_panels_at_the_end() {
        let workspace = Workspace::default();
        assert_eq!(shape(&workspace, Edge::Start), [Vec::<Vec<Panel>>::new()]);
        assert_eq!(
            shape(&workspace, Edge::End),
            [
                vec![vec![Panel::History]],
                vec![
                    vec![
                        Panel::Color,
                        Panel::Swatches,
                        Panel::Gradients,
                        Panel::Patterns
                    ],
                    vec![Panel::Properties, Panel::Adjustments],
                    vec![Panel::Layers, Panel::Channels, Panel::Paths],
                ],
            ]
        );
    }

    #[test]
    fn a_tab_moved_into_another_group_comes_to_the_front_there() {
        let mut workspace = Workspace::default();
        let layers = group_of(&workspace, Panel::Layers);
        let to = DockPlace::Tab {
            group: layers,
            index: 1,
        };
        workspace.place(panel(Panel::Swatches), to).unwrap();
        let open = &shape(&workspace, Edge::End)[1];
        assert_eq!(open[0], [Panel::Color, Panel::Gradients, Panel::Patterns]);
        assert_eq!(
            open[2],
            [
                Panel::Layers,
                Panel::Swatches,
                Panel::Channels,
                Panel::Paths
            ]
        );
        assert_eq!(workspace.group_ref(layers).unwrap().front, Panel::Swatches);
    }

    #[test]
    fn a_tab_moved_along_its_own_group_counts_places_as_they_were() {
        let mut workspace = Workspace::default();
        let color = group_of(&workspace, Panel::Color);
        let to = DockPlace::Tab {
            group: color,
            index: 3,
        };
        workspace.place(panel(Panel::Color), to).unwrap();
        assert_eq!(
            shape(&workspace, Edge::End)[1][0],
            [
                Panel::Swatches,
                Panel::Gradients,
                Panel::Color,
                Panel::Patterns
            ]
        );
    }

    #[test]
    fn the_front_tab_leaving_puts_its_neighbor_in_front() {
        let mut workspace = Workspace::default();
        let layers = group_of(&workspace, Panel::Layers);
        workspace.select(Panel::Channels).unwrap();
        workspace.close(Panel::Channels).unwrap();
        assert_eq!(workspace.group_ref(layers).unwrap().front, Panel::Paths);
        workspace.close(Panel::Paths).unwrap();
        assert_eq!(workspace.group_ref(layers).unwrap().front, Panel::Layers);
    }

    #[test]
    fn a_group_moved_within_its_column_lands_where_it_was_dropped() {
        let mut workspace = Workspace::default();
        let color = group_of(&workspace, Panel::Color);
        let open = column_at(&workspace, Edge::End, 1);
        let to = DockPlace::Group {
            column: open,
            index: 2,
        };
        workspace
            .place(DockItem::Group { group: color }, to)
            .unwrap();
        let fronts: Vec<Panel> = shape(&workspace, Edge::End)[1]
            .iter()
            .map(|panels| panels[0])
            .collect();
        assert_eq!(fronts, [Panel::Properties, Panel::Color, Panel::Layers]);
        // it is the same group, with its id
        assert!(workspace.group_ref(color).is_some());
    }

    #[test]
    fn a_group_dropped_on_another_joins_it_as_tabs() {
        let mut workspace = Workspace::default();
        let properties = group_of(&workspace, Panel::Properties);
        let layers = group_of(&workspace, Panel::Layers);
        let to = DockPlace::Tab {
            group: layers,
            index: 9,
        };
        workspace
            .place(DockItem::Group { group: properties }, to)
            .unwrap();
        let open = &shape(&workspace, Edge::End)[1];
        assert_eq!(open.len(), 2);
        assert_eq!(
            open[1],
            [
                Panel::Layers,
                Panel::Channels,
                Panel::Paths,
                Panel::Properties,
                Panel::Adjustments
            ]
        );
        assert_eq!(
            workspace.group_ref(layers).unwrap().front,
            Panel::Properties
        );
        // dropping a group on itself changes nothing
        let before = workspace.clone();
        let to = DockPlace::Tab {
            group: layers,
            index: 0,
        };
        workspace
            .place(DockItem::Group { group: layers }, to)
            .unwrap();
        assert_eq!(workspace, before);
    }

    #[test]
    fn the_last_panel_leaving_takes_its_group_and_column_with_it() {
        let mut workspace = Workspace::default();
        let open = column_at(&workspace, Edge::End, 1);
        let to = DockPlace::Group {
            column: open,
            index: 0,
        };
        workspace.place(panel(Panel::History), to).unwrap();
        let end = shape(&workspace, Edge::End);
        assert_eq!(end.len(), 1);
        assert_eq!(end[0][0], [Panel::History]);
    }

    #[test]
    fn a_panel_back_out_of_the_icon_column_starts_a_column_of_its_own() {
        let mut workspace = Workspace::default();
        let to = DockPlace::Column {
            edge: Edge::Start,
            index: 0,
        };
        workspace.place(panel(Panel::History), to).unwrap();
        // beside the documents, between them and the tools
        let start = shape(&workspace, Edge::Start);
        assert_eq!(start.len(), 2);
        assert_eq!(start[0], [vec![Panel::History]]);
        assert!(matches!(
            workspace.columns(Edge::Start)[1].holds,
            Holding::Tools { .. }
        ));
        assert!(matches!(
            workspace.columns(Edge::Start)[0].holds,
            Holding::Panels {
                fold: Fold::Open,
                ..
            }
        ));
        assert_eq!(shape(&workspace, Edge::End).len(), 1);
    }

    #[test]
    fn columns_move_whole_to_either_edge() {
        let mut workspace = Workspace::default();
        let tools = column_at(&workspace, Edge::Start, 0);
        let to = DockPlace::Column {
            edge: Edge::End,
            index: 9,
        };
        workspace
            .place(DockItem::Column { column: tools }, to)
            .unwrap();
        assert!(workspace.columns(Edge::Start).is_empty());
        let end = workspace.columns(Edge::End);
        assert_eq!(end.len(), 3);
        assert!(matches!(end[2].holds, Holding::Tools { .. }));

        // the folded column moved outward past the open one
        let folded = column_at(&workspace, Edge::End, 0);
        let to = DockPlace::Column {
            edge: Edge::End,
            index: 2,
        };
        workspace
            .place(DockItem::Column { column: folded }, to)
            .unwrap();
        let end = shape(&workspace, Edge::End);
        assert_eq!(end[1], [vec![Panel::History]]);
        assert_eq!(end.len(), 3);
    }

    #[test]
    fn columns_lie_across_above_and_below_the_documents() {
        let mut workspace = Workspace::default();
        let below = DockPlace::Column {
            edge: Edge::Bottom,
            index: 0,
        };
        workspace.place(panel(Panel::Layers), below).unwrap();
        let tools = column_at(&workspace, Edge::Start, 0);
        let above = DockPlace::Column {
            edge: Edge::Top,
            index: 0,
        };
        workspace
            .place(DockItem::Column { column: tools }, above)
            .unwrap();
        assert_eq!(shape(&workspace, Edge::Bottom), [vec![vec![Panel::Layers]]]);
        assert!(matches!(
            workspace.columns(Edge::Top)[0].holds,
            Holding::Tools { .. }
        ));
        assert!(workspace.columns(Edge::Start).is_empty());
    }

    #[test]
    fn a_panel_column_merges_into_another_as_groups_or_as_tabs() {
        // the folded column's group between the open column's first two
        let mut workspace = Workspace::default();
        let folded = column_at(&workspace, Edge::End, 0);
        let open = column_at(&workspace, Edge::End, 1);
        let between = DockPlace::Group {
            column: open,
            index: 1,
        };
        workspace
            .place(DockItem::Column { column: folded }, between)
            .unwrap();
        let end = shape(&workspace, Edge::End);
        assert_eq!(end.len(), 1);
        assert_eq!(end[0].len(), 4);
        assert_eq!(end[0][1], [Panel::History]);

        // into a group, every panel joins it, in front
        let mut workspace = Workspace::default();
        let layers = group_of(&workspace, Panel::Layers);
        let to = DockPlace::Tab {
            group: layers,
            index: 0,
        };
        workspace
            .place(DockItem::Column { column: folded }, to)
            .unwrap();
        let end = shape(&workspace, Edge::End);
        assert_eq!(end.len(), 1);
        assert_eq!(
            end[0][2],
            [Panel::History, Panel::Layers, Panel::Channels, Panel::Paths]
        );
        assert_eq!(
            workspace.group_ref(layers).map(|group| group.front),
            Some(Panel::History)
        );

        // into itself, nothing moves
        let before = workspace.clone();
        let open = column_at(&workspace, Edge::End, 0);
        let own = DockPlace::Group {
            column: open,
            index: 0,
        };
        workspace
            .place(DockItem::Column { column: open }, own)
            .unwrap();
        let into = DockPlace::Tab {
            group: layers,
            index: 1,
        };
        workspace
            .place(DockItem::Column { column: open }, into)
            .unwrap();
        assert_eq!(workspace, before);
    }

    #[test]
    fn the_tools_go_only_where_a_column_fits_and_panels_never_into_them() {
        let mut workspace = Workspace::default();
        let before = workspace.clone();
        let tools = column_at(&workspace, Edge::Start, 0);
        let layers = group_of(&workspace, Panel::Layers);
        let item = DockItem::Column { column: tools };
        let to = DockPlace::Tab {
            group: layers,
            index: 0,
        };
        assert_eq!(
            workspace.place(item, to),
            Err(Rejection::Misplaced { item, to })
        );
        let to = DockPlace::Group {
            column: tools,
            index: 0,
        };
        assert_eq!(
            workspace.place(panel(Panel::Color), to),
            Err(Rejection::NotPanelColumn { column: tools })
        );
        assert_eq!(
            workspace.fold(tools, Fold::Icons),
            Err(Rejection::NotPanelColumn { column: tools })
        );
        assert_eq!(workspace, before);
    }

    #[test]
    fn a_closed_panel_comes_back_in_the_folded_column() {
        let mut workspace = Workspace::default();
        workspace.close(Panel::Info).unwrap_err();
        workspace.show(Panel::Info);
        assert_eq!(
            shape(&workspace, Edge::End)[0],
            [vec![Panel::History], vec![Panel::Info]]
        );
        workspace.close(Panel::Layers).unwrap();
        assert!(!workspace.holds(Panel::Layers));
    }

    #[test]
    fn a_panel_shown_with_no_folded_column_gets_one_next_to_the_documents() {
        let mut workspace = Workspace::default();
        workspace.close(Panel::History).unwrap();
        assert_eq!(workspace.columns(Edge::End).len(), 1);
        workspace.show(Panel::Navigator);
        assert!(matches!(
            workspace.columns(Edge::End)[0].holds,
            Holding::Panels {
                fold: Fold::Icons,
                ..
            }
        ));
        assert_eq!(shape(&workspace, Edge::End)[0], [vec![Panel::Navigator]]);
    }

    #[test]
    fn a_closed_group_takes_all_its_tabs() {
        let mut workspace = Workspace::default();
        let color = group_of(&workspace, Panel::Color);
        workspace.close_group(color).unwrap();
        for gone in [
            Panel::Color,
            Panel::Swatches,
            Panel::Gradients,
            Panel::Patterns,
        ] {
            assert!(!workspace.holds(gone));
        }
        assert_eq!(
            workspace.close_group(color),
            Err(Rejection::UnknownGroup { group: color })
        );
    }

    #[test]
    fn groups_collapse_and_columns_fold_by_their_ids() {
        let mut workspace = Workspace::default();
        let layers = group_of(&workspace, Panel::Layers);
        workspace.collapse(layers, true).unwrap();
        let open = column_at(&workspace, Edge::End, 1);
        workspace.fold(open, Fold::Icons).unwrap();
        assert!(workspace.group_ref(layers).unwrap().collapsed);
        assert!(matches!(
            workspace.column_ref(open).unwrap().holds,
            Holding::Panels {
                fold: Fold::Icons,
                ..
            }
        ));
        // showing a panel opens its group again
        workspace.show(Panel::Paths);
        let group = workspace.group_ref(layers).unwrap();
        assert!(!group.collapsed);
        assert_eq!(group.front, Panel::Paths);
    }

    #[test]
    fn the_tools_take_one_lane_or_two() {
        let mut workspace = Workspace::default();
        workspace.arrange_tools(Lanes::Two);
        assert_eq!(
            workspace.columns(Edge::Start)[0].holds,
            Holding::Tools { lanes: Lanes::Two }
        );
    }

    #[test]
    fn sizes_are_kept_within_their_range() {
        let mut workspace = Workspace::default();
        let open = column_at(&workspace, Edge::End, 1);
        let layers = group_of(&workspace, Panel::Layers);
        workspace.resize_column(open, 1).unwrap();
        workspace.resize_group(layers, u32::MAX).unwrap();
        assert!(matches!(
            workspace.column_ref(open).unwrap().holds,
            Holding::Panels { size: Some(size), .. } if size == COLUMN_SIZES[0]
        ));
        assert_eq!(
            workspace.group_ref(layers).unwrap().size,
            Some(GROUP_SIZES[1])
        );
        let tools = column_at(&workspace, Edge::Start, 0);
        assert_eq!(
            workspace.resize_column(tools, 300),
            Err(Rejection::NotPanelColumn { column: tools })
        );
    }

    #[test]
    fn unknown_targets_are_refused_and_change_nothing() {
        let mut workspace = Workspace::default();
        let before = workspace.clone();
        let group = GroupId(999);
        assert_eq!(
            workspace.place(panel(Panel::Color), DockPlace::Tab { group, index: 0 }),
            Err(Rejection::UnknownGroup { group })
        );
        let column = ColumnId(999);
        assert_eq!(
            workspace.place(
                DockItem::Column { column },
                DockPlace::Column {
                    edge: Edge::End,
                    index: 0
                }
            ),
            Err(Rejection::UnknownColumn { column })
        );
        assert_eq!(
            workspace.select(Panel::Info),
            Err(Rejection::NotDocked { panel: Panel::Info })
        );
        assert_eq!(workspace, before);
    }
}
