// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The menus of the dock's parts, which also move a panel, a group or a
//! column without a drag. Each offers a few steps from where the part is
//! instead of every place it could go, so a menu is as short however many
//! groups there are.

use super::{Around, Fold};
use super::{Resizable, Way};
use crate::catalog::Catalog;
use crate::command::Command;
use crate::menu::{Ask, Chord, MenuEntry, MenuItem, MenuNode};
use crate::text::Message;
use crate::workspace::{Column, ColumnId, DockItem, DockPlace, Edge, Group, Holding};

/// What the menus of one dock are made from.
pub(super) struct Menus<'a> {
    /// The columns of panels in screen order, with their groups.
    columns: Vec<(ColumnId, &'a [Group])>,
    around: Around,
    catalog: &'a Catalog,
}

/// Where a column is: `index` of the `count` columns at `edge`, from the
/// documents outward.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub(super) edge: Edge,
    pub(super) index: usize,
    pub(super) count: usize,
}

impl Spot {
    fn place(self) -> DockPlace {
        DockPlace::Column {
            edge: self.edge,
            index: self.index,
        }
    }
}

/// Where a group is: at `index` of the `groups` of `column`, a column of
/// panels that is at `spot`.
#[derive(Clone, Copy)]
pub(super) struct GroupSpot<'a> {
    pub(super) column: ColumnId,
    pub(super) spot: Spot,
    pub(super) fold: Fold,
    pub(super) groups: &'a [Group],
    pub(super) index: usize,
}

impl<'a> GroupSpot<'a> {
    fn group(self) -> Option<&'a Group> {
        self.groups.get(self.index)
    }

    /// The place of its column, when the group has that to itself: moved
    /// there, it would stay as it is.
    fn alone(self) -> Option<DockPlace> {
        (self.groups.len() == 1).then(|| self.spot.place())
    }
}

impl<'a> Menus<'a> {
    /// For a dock whose `columns` are in screen order, with the places
    /// `around` the documents.
    pub(super) fn new(
        columns: impl Iterator<Item = &'a Column>,
        around: Around,
        catalog: &'a Catalog,
    ) -> Self {
        let columns = columns
            .filter_map(|column| match &column.holds {
                Holding::Panels { groups, .. } => Some((column.id, groups.as_slice())),
                Holding::Tools { .. } => None,
            })
            .collect();
        Self {
            columns,
            around,
            catalog,
        }
    }

    /// The menu of the column `id` at `spot`.
    pub(super) fn column(&self, id: ColumnId, spot: Spot) -> Vec<Vec<MenuNode>> {
        let item = DockItem::Column { column: id };
        let Spot { edge, index, count } = spot;
        // an index counts the places as they were, the column's own included
        let toward = index.checked_sub(1);
        let away = (index + 1 < count).then_some(index + 2);
        let at = |index: Option<usize>| index.map(|index| DockPlace::Column { edge, index });
        vec![
            vec![
                self.step("toward", &Message::DockToward {}, item, at(toward)),
                self.step("away", &Message::DockAway {}, item, at(away)),
            ],
            self.beside(item, Some(spot.place())),
        ]
    }

    /// The menu of the panel at `tab` of the group at `at`: for the panel,
    /// then for its group.
    pub(super) fn panel(&self, at: GroupSpot<'_>, tab: usize) -> Vec<Vec<MenuNode>> {
        let Some((group, panel)) = at
            .group()
            .and_then(|group| Some((group, *group.panels.get(tab)?)))
        else {
            return Vec::new();
        };
        let id = group.id;
        let mut sections = vec![vec![
            self.item(
                "close",
                &Message::DockClose {},
                Command::DockClose { panel },
            ),
            self.item(
                "close-group",
                &Message::DockCloseGroup {},
                Command::DockCloseGroup { group: id },
            ),
        ]];
        if let Fold::Open = at.fold {
            let name = if group.collapsed {
                Message::DockExpand {}
            } else {
                Message::DockCollapse {}
            };
            let command = Command::DockCollapse {
                group: id,
                collapsed: !group.collapsed,
            };
            sections.push(vec![self.item("collapse", &name, command)]);
        }
        sections.push(vec![
            self.menu(
                "move-panel",
                &Message::DockMovePanel {},
                self.panel_moves(at, group, tab),
            ),
            self.menu(
                "move-group",
                &Message::DockMoveGroup {},
                self.group_moves(at, group),
            ),
        ]);
        sections
    }

    fn panel_moves(&self, at: GroupSpot<'_>, group: &Group, tab: usize) -> Vec<Vec<MenuNode>> {
        let Some(&panel) = group.panels.get(tab) else {
            return Vec::new();
        };
        let item = DockItem::Panel { panel };
        let count = group.panels.len();
        let within = |index: Option<usize>| {
            index.map(|index| DockPlace::Tab {
                group: group.id,
                index,
            })
        };
        let groups = self.columns.iter().flat_map(|(_, groups)| groups.iter());
        let (before, after) = neighbors(groups, |other| other.id == group.id);
        let join = |other: Option<&Group>| {
            other.map(|other| DockPlace::Tab {
                group: other.id,
                index: other.panels.len(),
            })
        };
        let earlier = within(tab.checked_sub(1));
        let later = within((tab + 1 < count).then_some(tab + 2));
        let split = (count > 1).then_some(DockPlace::Group {
            column: at.column,
            index: at.index + 1,
        });
        let here = at.alone().filter(|_| count == 1);
        vec![
            vec![
                self.step("panel-earlier", &Message::DockTabEarlier {}, item, earlier),
                self.step("panel-later", &Message::DockTabLater {}, item, later),
            ],
            vec![
                self.step(
                    "panel-previous-group",
                    &Message::DockPreviousGroup {},
                    item,
                    join(before),
                ),
                self.step(
                    "panel-next-group",
                    &Message::DockNextGroup {},
                    item,
                    join(after),
                ),
                self.step("panel-new-group", &Message::DockNewGroup {}, item, split),
            ],
            self.beside(item, here),
        ]
    }

    fn group_moves(&self, at: GroupSpot<'_>, group: &Group) -> Vec<Vec<MenuNode>> {
        let item = DockItem::Group { group: group.id };
        let (column, index, count) = (at.column, at.index, at.groups.len());
        let within = |index: Option<usize>| index.map(|index| DockPlace::Group { column, index });
        // the way the column runs
        let (up, down) = match at.spot.edge {
            Edge::Start | Edge::End => (Message::DockUp {}, Message::DockDown {}),
            Edge::Top | Edge::Bottom => (Message::DockLeft {}, Message::DockRight {}),
        };
        let (before, after) = neighbors(self.columns.iter(), |(id, _)| *id == column);
        let join = |other: Option<&(ColumnId, &[Group])>| {
            other.map(|(column, groups)| DockPlace::Group {
                column: *column,
                index: groups.len(),
            })
        };
        let earlier = within(index.checked_sub(1));
        let later = within((index + 1 < count).then_some(index + 2));
        vec![
            vec![
                self.step("group-earlier", &up, item, earlier),
                self.step("group-later", &down, item, later),
            ],
            vec![
                self.step(
                    "group-previous-column",
                    &Message::DockPreviousColumn {},
                    item,
                    join(before),
                ),
                self.step(
                    "group-next-column",
                    &Message::DockNextColumn {},
                    item,
                    join(after),
                ),
            ],
            self.beside(item, at.alone()),
        ]
    }

    /// The moves of `item` to a column against each side of the documents,
    /// all but to the place it has to itself already, `here`.
    fn beside(&self, item: DockItem, here: Option<DockPlace>) -> Vec<MenuNode> {
        let prefix = match item {
            DockItem::Panel { .. } => "panel",
            DockItem::Group { .. } => "group",
            DockItem::Column { .. } => "column",
        };
        [
            ("left", Message::DockBesideLeft {}, self.around.left),
            ("right", Message::DockBesideRight {}, self.around.right),
            ("above", Message::DockAbove {}, self.around.top),
            ("below", Message::DockBelow {}, self.around.bottom),
        ]
        .into_iter()
        .map(|(side, name, place)| {
            let to = (Some(place) != here).then_some(place);
            self.step(&format!("{prefix}-{side}"), &name, item, to)
        })
        .collect()
    }

    /// The move of `item` to `to`, unavailable without a place to go.
    fn step(&self, id: &str, name: &Message, item: DockItem, to: Option<DockPlace>) -> MenuNode {
        self.node(id, name, to.map(|to| Command::DockMove { item, to }))
    }

    /// The menu of a handle that resizes `part`: a step larger and a step
    /// smaller, by the first and the second of `keys`.
    pub(super) fn resize(&self, part: Resizable, keys: [&str; 2]) -> Vec<Vec<MenuNode>> {
        let steps = [
            ("larger", Message::DockLarger {}, Way::Larger),
            ("smaller", Message::DockSmaller {}, Way::Smaller),
        ];
        let items = steps.into_iter().zip(keys).map(|((id, name, way), key)| {
            MenuNode::Item(MenuItem {
                id: id.to_owned(),
                name: self.catalog.text(&name),
                shortcuts: vec![Chord {
                    primary: false,
                    shift: false,
                    alt: false,
                    key: key.to_owned(),
                }],
                enabled: true,
                command: None,
                ask: Some(Ask::Resize { part, way }),
                checked: None,
            })
        });
        vec![items.collect()]
    }

    fn item(&self, id: &str, name: &Message, command: Command) -> MenuNode {
        self.node(id, name, Some(command))
    }

    fn node(&self, id: &str, name: &Message, command: Option<Command>) -> MenuNode {
        MenuNode::Item(MenuItem {
            id: id.to_owned(),
            name: self.catalog.text(name),
            shortcuts: Vec::new(),
            enabled: command.is_some(),
            command,
            ask: None,
            checked: None,
        })
    }

    fn menu(&self, id: &str, name: &Message, sections: Vec<Vec<MenuNode>>) -> MenuNode {
        MenuNode::Menu(MenuEntry {
            id: id.to_owned(),
            name: self.catalog.text(name),
            sections,
        })
    }
}

/// What stands before and after the one `is` finds.
fn neighbors<T>(all: impl Iterator<Item = T>, is: impl Fn(&T) -> bool) -> (Option<T>, Option<T>) {
    let mut before = None;
    let mut all = all;
    while let Some(one) = all.next() {
        if is(&one) {
            return (before, all.next());
        }
        before = Some(one);
    }
    (None, None)
}

#[cfg(test)]
mod tests {
    use crate::catalog::Catalog;
    use crate::command::{Command, Direction};
    use crate::layout::{self, ColumnEntry, Fold, Holds, LayoutState, Panel};
    use crate::menu::{MenuItem, MenuNode};
    use crate::workspace::{DockItem, DockPlace, Edge, Workspace};

    fn layout(workspace: &Workspace) -> LayoutState {
        layout::desktop(workspace, Direction::LeftToRight, &Catalog::new(&[]))
    }

    fn columns(layout: &LayoutState) -> Vec<&ColumnEntry> {
        [&layout.left, &layout.right, &layout.top, &layout.bottom]
            .into_iter()
            .flatten()
            .collect()
    }

    fn items<'a>(sections: &'a [Vec<MenuNode>], found: &mut Vec<&'a MenuItem>) {
        for node in sections.iter().flatten() {
            match node {
                MenuNode::Item(item) => found.push(item),
                MenuNode::Menu(menu) => items(&menu.sections, found),
            }
        }
    }

    /// The items of the menu of `panel`.
    fn panel_items(workspace: &Workspace, panel: Panel) -> Vec<MenuItem> {
        let layout = layout(workspace);
        for column in columns(&layout) {
            let Holds::Panels { groups, .. } = &column.holds else {
                continue;
            };
            for entry in groups.iter().flat_map(|group| &group.panels) {
                if entry.panel == panel {
                    let mut found = Vec::new();
                    items(&entry.menu, &mut found);
                    return found.into_iter().cloned().collect();
                }
            }
        }
        panic!("{panel:?} is not in the dock");
    }

    /// Chooses `id` in the menu of `panel`.
    fn choose(workspace: &mut Workspace, panel: Panel, id: &str) {
        let items = panel_items(workspace, panel);
        let item = items.iter().find(|item| item.id == id).unwrap();
        let Some(Command::DockMove { item, to }) = item.command else {
            panic!("{id} moves nothing");
        };
        workspace.place(item, to).unwrap();
    }

    /// The panels of each group, in screen order.
    fn groups(workspace: &Workspace) -> Vec<Vec<Panel>> {
        columns(&layout(workspace))
            .into_iter()
            .filter_map(|column| match &column.holds {
                Holds::Panels { groups, .. } => Some(groups),
                Holds::Tools { .. } => None,
            })
            .flatten()
            .map(|group| group.panels.iter().map(|entry| entry.panel).collect())
            .collect()
    }

    /// The dock as it starts, then with columns along every edge, one
    /// holding a single panel.
    fn arrangements() -> [Workspace; 2] {
        let mut spread = Workspace::default();
        for (panel, edge) in [
            (Panel::Layers, Edge::Bottom),
            (Panel::Color, Edge::Top),
            (Panel::Paths, Edge::Start),
        ] {
            let to = DockPlace::Column { edge, index: 0 };
            spread.place(DockItem::Panel { panel }, to).unwrap();
        }
        [Workspace::default(), spread]
    }

    #[test]
    fn every_move_offered_is_taken_and_changes_the_dock() {
        for workspace in arrangements() {
            let layout = layout(&workspace);
            let mut found = Vec::new();
            for column in columns(&layout) {
                items(&column.menu, &mut found);
                if let Holds::Panels { groups, .. } = &column.holds {
                    for panel in groups.iter().flat_map(|group| &group.panels) {
                        items(&panel.menu, &mut found);
                    }
                }
            }
            let mut tried = 0;
            for offered in found {
                assert_eq!(offered.enabled, offered.command.is_some());
                if let Some(Command::DockMove { item, to }) = offered.command {
                    let mut moved = workspace.clone();
                    moved.place(item, to).unwrap();
                    assert_ne!(shape(&moved), shape(&workspace), "{}", offered.id);
                    tried += 1;
                }
            }
            assert!(tried > 50);
        }
    }

    /// Each column's edge and groups, without ids, which a move renews.
    fn shape(workspace: &Workspace) -> Vec<(Edge, Vec<Vec<Panel>>)> {
        let mut shape = Vec::new();
        for edge in [Edge::Start, Edge::End, Edge::Top, Edge::Bottom] {
            for column in workspace.columns(edge) {
                let groups = match &column.holds {
                    super::Holding::Panels { groups, .. } => {
                        groups.iter().map(|group| group.panels.clone()).collect()
                    }
                    super::Holding::Tools { .. } => Vec::new(),
                };
                shape.push((edge, groups));
            }
        }
        shape
    }

    #[test]
    fn no_two_items_of_a_menu_share_an_id() {
        for workspace in arrangements() {
            for panel in groups(&workspace).into_iter().flatten() {
                let mut ids: Vec<String> = panel_items(&workspace, panel)
                    .into_iter()
                    .map(|item| item.id)
                    .collect();
                let count = ids.len();
                ids.sort();
                ids.dedup();
                assert_eq!(ids.len(), count);
            }
        }
    }

    #[test]
    fn a_panel_steps_along_its_tabs_and_between_groups() {
        use Panel::{Adjustments, Color, Gradients, Patterns, Properties, Swatches};
        let mut workspace = Workspace::default();
        choose(&mut workspace, Color, "panel-later");
        assert_eq!(
            groups(&workspace)[1],
            [Swatches, Color, Gradients, Patterns]
        );
        choose(&mut workspace, Color, "panel-earlier");
        choose(&mut workspace, Color, "panel-next-group");
        assert_eq!(groups(&workspace)[2], [Properties, Adjustments, Color]);
        choose(&mut workspace, Color, "panel-new-group");
        assert_eq!(groups(&workspace)[3], [Color]);
        choose(&mut workspace, Color, "group-earlier");
        assert_eq!(groups(&workspace)[2], [Color]);
        // into the column of icons, the one before
        choose(&mut workspace, Color, "group-previous-column");
        assert_eq!(groups(&workspace)[..2], [vec![Panel::History], vec![Color]]);
    }

    #[test]
    fn what_cannot_go_further_is_shown_and_unavailable() {
        let unavailable = |workspace: &Workspace, panel| -> Vec<String> {
            panel_items(workspace, panel)
                .into_iter()
                .filter(|item| !item.enabled)
                .map(|item| item.id)
                .collect()
        };
        // alone in the first column of panels, against the documents
        assert_eq!(
            unavailable(&Workspace::default(), Panel::History),
            [
                "panel-earlier",
                "panel-later",
                "panel-previous-group",
                "panel-new-group",
                "panel-right",
                "group-earlier",
                "group-later",
                "group-previous-column",
                "group-right",
            ]
        );
    }

    #[test]
    fn left_and_right_are_the_screens_in_either_direction() {
        let goes = |direction, id: &str| {
            let workspace = Workspace::default();
            let layout = layout::desktop(&workspace, direction, &Catalog::new(&[]));
            let mut found = Vec::new();
            for column in columns(&layout) {
                items(&column.menu, &mut found);
            }
            found
                .into_iter()
                .filter(|item| item.id == id)
                .find_map(|item| match item.command {
                    Some(Command::DockMove {
                        to: DockPlace::Column { edge, .. },
                        ..
                    }) => Some(edge),
                    _ => None,
                })
        };
        let (plain, mirrored) = (Direction::LeftToRight, Direction::RightToLeft);
        assert_eq!(goes(plain, "column-left"), Some(Edge::Start));
        assert_eq!(goes(plain, "column-right"), Some(Edge::End));
        assert_eq!(goes(mirrored, "column-left"), Some(Edge::End));
        assert_eq!(goes(mirrored, "column-right"), Some(Edge::Start));
    }

    #[test]
    fn only_a_group_in_an_open_column_collapses() {
        let collapses = |fold| {
            let mut workspace = Workspace::default();
            let column = workspace.columns(Edge::End)[1].id;
            workspace.fold(column, fold).unwrap();
            panel_items(&workspace, Panel::Layers)
                .iter()
                .any(|item| item.id == "collapse")
        };
        assert!(collapses(Fold::Open));
        assert!(!collapses(Fold::Icons));
    }
}
