// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Context menus for dock columns, panel groups, and resize handles.

use super::{Flanks, Fold, Heading, Resizable, Way};
use crate::catalog::Catalog;
use crate::command::{Command, Direction};
use crate::menu::{Ask, Chord, MenuEntry, MenuItem, MenuNode};
use crate::text::Message;
use crate::workspace::{Column, ColumnId, DockItem, DockPlace, Edge, Group, Holding};

pub(super) struct Menus<'a> {
    columns: Vec<(ColumnId, &'a [Group])>,
    pub(super) direction: Direction,
    pub(super) catalog: &'a Catalog,
}

/// Where a column stands: its place on an edge, counted outward from the documents.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub(super) edge: Edge,
    pub(super) index: usize,
    pub(super) count: usize,
    pub(super) direction: Direction,
}

impl Spot {
    fn place(self) -> DockPlace {
        DockPlace::Column {
            edge: self.edge,
            index: self.index,
        }
    }

    pub(super) fn flanks(self) -> Flanks {
        let inner = self.place();
        let outer = DockPlace::Column {
            edge: self.edge,
            index: self.index + 1,
        };
        if self.edge.leads() {
            Flanks {
                before: outer,
                after: inner,
            }
        } else {
            Flanks {
                before: inner,
                after: outer,
            }
        }
    }

    /// The way from the documents to the column.
    pub(super) const fn outward(self) -> Heading {
        match (self.edge, self.direction) {
            (Edge::Start, Direction::LeftToRight) | (Edge::End, Direction::RightToLeft) => {
                Heading::Left
            }
            (Edge::End, Direction::LeftToRight) | (Edge::Start, Direction::RightToLeft) => {
                Heading::Right
            }
            (Edge::Top, _) => Heading::Up,
            (Edge::Bottom, _) => Heading::Down,
        }
    }

    /// The way the column's groups follow one another.
    pub(super) const fn onward(self) -> Heading {
        match (self.edge, self.direction) {
            (Edge::Start | Edge::End, _) => Heading::Down,
            (_, Direction::LeftToRight) => Heading::Right,
            (_, Direction::RightToLeft) => Heading::Left,
        }
    }
}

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

    /// Returns the column's own place when this group is the sole occupant (moving there is a no-op).
    fn alone(self) -> Option<DockPlace> {
        (self.groups.len() == 1).then(|| self.spot.place())
    }
}

impl<'a> Menus<'a> {
    pub(super) fn new(
        columns: impl Iterator<Item = &'a Column>,
        direction: Direction,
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
            direction,
            catalog,
        }
    }

    pub(super) fn column(&self, id: ColumnId, spot: Spot) -> Vec<Vec<MenuNode>> {
        let item = DockItem::Column { column: id };
        let Spot {
            edge, index, count, ..
        } = spot;
        // Pre-move indices include the column itself, so shifting outward targets `index + 2`.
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
        let named = |heading| match heading {
            Heading::Up => Message::DockUp {},
            Heading::Down => Message::DockDown {},
            Heading::Left => Message::DockLeft {},
            Heading::Right => Message::DockRight {},
        };
        let onward = at.spot.onward();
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
                self.step("group-earlier", &named(onward.back()), item, earlier),
                self.step("group-later", &named(onward), item, later),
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

    fn beside(&self, item: DockItem, here: Option<DockPlace>) -> Vec<MenuNode> {
        let prefix = match item {
            DockItem::Panel { .. } => "panel",
            DockItem::Group { .. } => "group",
            DockItem::Column { .. } => "column",
        };
        let (left, right) = match self.direction {
            Direction::LeftToRight => (Edge::Start, Edge::End),
            Direction::RightToLeft => (Edge::End, Edge::Start),
        };
        [
            ("left", Message::DockBesideLeft {}, left),
            ("right", Message::DockBesideRight {}, right),
            ("above", Message::DockAbove {}, Edge::Top),
            ("below", Message::DockBelow {}, Edge::Bottom),
        ]
        .into_iter()
        .map(|(side, name, edge)| {
            let place = DockPlace::against_documents(edge);
            let to = (Some(place) != here).then_some(place);
            self.step(&format!("{prefix}-{side}"), &name, item, to)
        })
        .collect()
    }

    fn step(&self, id: &str, name: &Message, item: DockItem, to: Option<DockPlace>) -> MenuNode {
        self.node(id, name, to.map(|to| Command::DockMove { item, to }))
    }

    /// The menu of a handle that makes `part` larger when it moves toward `larger`.
    pub(super) fn resize(&self, part: Resizable, larger: Heading) -> Vec<Vec<MenuNode>> {
        let steps = [
            ("larger", Message::DockLarger {}, Way::Larger, larger),
            (
                "smaller",
                Message::DockSmaller {},
                Way::Smaller,
                larger.back(),
            ),
        ];
        let items = steps.map(|(id, name, way, toward)| {
            MenuNode::Item(MenuItem {
                id: id.to_owned(),
                name: self.catalog.text(&name),
                shortcuts: vec![Chord {
                    primary: false,
                    shift: false,
                    alt: false,
                    key: toward.key().to_owned(),
                }],
                enabled: true,
                command: None,
                ask: Some(Ask::Resize { part, way }),
                checked: None,
            })
        });
        vec![Vec::from(items)]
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
        [&layout.start, &layout.end, &layout.top, &layout.bottom]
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

    fn choose(workspace: &mut Workspace, panel: Panel, id: &str) {
        let items = panel_items(workspace, panel);
        let item = items.iter().find(|item| item.id == id).unwrap();
        let Some(Command::DockMove { item, to }) = item.command else {
            panic!("{id} moves nothing");
        };
        workspace.place(item, to).unwrap();
    }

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
    fn previous_and_next_follow_reading_in_either_direction() {
        let steps = |direction| {
            let layout = layout::desktop(&Workspace::default(), direction, &Catalog::new(&[]));
            let mut found = Vec::new();
            for column in columns(&layout) {
                if let Holds::Panels { groups, .. } = &column.holds {
                    for panel in groups.iter().flat_map(|group| &group.panels) {
                        items(&panel.menu, &mut found);
                    }
                }
            }
            found
                .into_iter()
                .filter(|item| item.id.contains("previous") || item.id.contains("next"))
                .map(|item| item.command.clone())
                .collect::<Vec<_>>()
        };
        let plain = steps(Direction::LeftToRight);
        assert!(plain.iter().any(Option::is_some));
        assert_eq!(steps(Direction::RightToLeft), plain);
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
