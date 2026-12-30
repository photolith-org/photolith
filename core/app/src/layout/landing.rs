// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where a dragged dock part lands.
//!
//! Every position is counted from the side where reading starts: from the left, and in
//! right-to-left languages from the right.

use serde::{Deserialize, Serialize};

use super::{ColumnEntry, GroupEntry, Holds, LayoutState};
use crate::workspace::{ColumnId, DockItem, DockPlace, Edge, GroupId};

/// Share of the documents' size along each side where a dropped column lands. Chosen:
/// an easy target that leaves their middle, where nothing lands, wide.
const DOCUMENTS_REACH: f64 = 0.2;

/// Drop band depth in device-independent pixels along column sides and group ends.
/// Chosen: an easy target that leaves a group's middle for joining it.
const ZONE: f64 = 16.0;

/// Rectangle in device-independent pixels of the widget that holds the dock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    /// The edge nearer the start.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// A point in device-independent pixels of the widget that holds the dock.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pointer {
    /// Offset from the start.
    pub x: f64,
    /// Offset from the top edge.
    pub y: f64,
}

/// The dock as an interface measured it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DockShape {
    /// What the columns stand around.
    pub documents: Bounds,
    /// Every column.
    pub columns: Vec<ColumnShape>,
}

/// A measured dock column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnShape {
    /// Column handle.
    pub column: ColumnId,
    /// The whole column.
    pub bounds: Bounds,
    /// Its groups in reading order; none for the tools.
    pub groups: Vec<GroupShape>,
}

/// A measured panel group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupShape {
    /// Group handle.
    pub group: GroupId,
    /// The whole group.
    pub bounds: Bounds,
    /// Its row of tabs, unless the column is folded to icons.
    pub tabs: Option<TabRow>,
}

/// A measured row of tabs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabRow {
    /// The row.
    pub bounds: Bounds,
    /// Where a tab can go: before each tab shown, and after the last.
    pub gaps: Vec<TabGap>,
}

/// A place between two tabs.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabGap {
    /// Index a tab placed here takes in its group.
    pub index: usize,
    /// Offset from the start.
    pub x: f64,
}

/// Where a part would land, and what shows it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Landing {
    /// Destination for [`crate::Command::DockMove`].
    pub to: DockPlace,
    /// What to mark; how it looks is the interface's.
    pub mark: Mark,
}

/// The place a landing marks.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mark", rename_all = "kebab-case")]
pub enum Mark {
    /// The line where the part goes in.
    Line {
        /// One end.
        from: Pointer,
        /// The other end.
        to: Pointer,
    },
    /// The group the part joins.
    Group {
        /// The whole group.
        bounds: Bounds,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Runs {
    Down,
    Across,
}

impl Runs {
    const fn turned(self) -> Self {
        match self {
            Self::Down => Self::Across,
            Self::Across => Self::Down,
        }
    }
}

impl Bounds {
    fn contains(self, at: Pointer) -> bool {
        // both ends, as counting from the right puts the first pixel at the far one
        let within = |runs| {
            let (start, end) = self.span(runs);
            (start..=end).contains(&at.along(runs))
        };
        within(Runs::Down) && within(Runs::Across)
    }

    fn span(self, runs: Runs) -> (f64, f64) {
        match runs {
            Runs::Down => (self.y, self.y + self.height),
            Runs::Across => (self.x, self.x + self.width),
        }
    }

    /// The line through the rectangle at `at` along the way it `runs`.
    fn line(self, runs: Runs, at: f64) -> Mark {
        let (start, end) = self.span(runs.turned());
        let point = |across| match runs {
            Runs::Down => Pointer { x: across, y: at },
            Runs::Across => Pointer { x: at, y: across },
        };
        Mark::Line {
            from: point(start),
            to: point(end),
        }
    }
}

impl Pointer {
    fn along(self, runs: Runs) -> f64 {
        match runs {
            Runs::Down => self.y,
            Runs::Across => self.x,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Beside(Order),
    Between(usize),
    Tabs(usize),
    Into(usize),
}

impl LayoutState {
    /// Returns where `item` lands when it is let go `at` a point of the dock measured as `shape`.
    #[must_use]
    pub fn landing(&self, item: DockItem, shape: &DockShape, at: Pointer) -> Option<Landing> {
        if let Some(column) = shape.columns.iter().find(|part| part.bounds.contains(at)) {
            return self.landing_in_column(item, column, at);
        }
        if shape.documents.contains(at) {
            return landing_by_documents(shape.documents, at);
        }
        // between two parts: beside the nearest column that runs past the point
        let (column, order, _) = shape
            .columns
            .iter()
            .filter_map(|column| {
                let (_, runs) = self.column(column.column)?;
                let (start, end) = column.bounds.span(runs);
                let (near, far) = column.bounds.span(runs.turned());
                let across = at.along(runs.turned());
                let (order, distance) = if across <= near {
                    (Order::Before, near - across)
                } else {
                    (Order::After, across - far)
                };
                let passes = (start..=end).contains(&at.along(runs));
                passes.then_some((column, order, distance))
            })
            .min_by(|(.., one), (.., other)| one.total_cmp(other))?;
        self.beside(column, order)
    }

    fn beside(&self, column: &ColumnShape, order: Order) -> Option<Landing> {
        let (entry, runs) = self.column(column.column)?;
        let (near, far) = column.bounds.span(runs.turned());
        let (to, edge) = match order {
            Order::Before => (entry.flanks.before, near),
            Order::After => (entry.flanks.after, far),
        };
        Some(Landing {
            to,
            mark: column.bounds.line(runs.turned(), edge),
        })
    }

    fn landing_in_column(
        &self,
        item: DockItem,
        column: &ColumnShape,
        at: Pointer,
    ) -> Option<Landing> {
        let (_, runs) = self.column(column.column)?;
        match spot(column, runs, !self.is_tools(item), at)? {
            Spot::Beside(order) => self.beside(column, order),
            Spot::Between(index) => Some(Landing {
                to: DockPlace::Group {
                    column: column.column,
                    index,
                },
                mark: column.bounds.line(runs, boundary(column, runs, index)),
            }),
            Spot::Tabs(index) => {
                let group = column.groups.get(index)?;
                let row = group.tabs.as_ref()?;
                let gap = row
                    .gaps
                    .iter()
                    .min_by(|one, other| (one.x - at.x).abs().total_cmp(&(other.x - at.x).abs()))?;
                Some(Landing {
                    to: DockPlace::Tab {
                        group: group.group,
                        index: gap.index,
                    },
                    mark: row.bounds.line(Runs::Across, gap.x),
                })
            }
            Spot::Into(index) => {
                let group = column.groups.get(index)?;
                Some(Landing {
                    to: DockPlace::Tab {
                        group: group.group,
                        index: self.group(group.group)?.panels.len(),
                    },
                    mark: Mark::Group {
                        bounds: group.bounds,
                    },
                })
            }
        }
    }

    fn columns(&self) -> impl Iterator<Item = (&ColumnEntry, Runs)> {
        let down = self.start.iter().chain(&self.end).map(|c| (c, Runs::Down));
        let across = self
            .top
            .iter()
            .chain(&self.bottom)
            .map(|c| (c, Runs::Across));
        down.chain(across)
    }

    fn column(&self, id: ColumnId) -> Option<(&ColumnEntry, Runs)> {
        self.columns().find(|(column, _)| column.id == id)
    }

    /// Every group of panels, whatever its column.
    pub fn groups(&self) -> impl Iterator<Item = &GroupEntry> {
        self.columns().flat_map(|(column, _)| match &column.holds {
            Holds::Panels { groups, .. } => groups.as_slice(),
            Holds::Tools { .. } => &[],
        })
    }

    fn group(&self, id: GroupId) -> Option<&GroupEntry> {
        self.groups().find(|group| group.id == id)
    }

    fn is_tools(&self, item: DockItem) -> bool {
        let DockItem::Column { column } = item else {
            return false;
        };
        self.column(column)
            .is_some_and(|(entry, _)| matches!(entry.holds, Holds::Tools { .. }))
    }
}

/// Where a part dropped at `at`, a point over the column, would go.
fn spot(column: &ColumnShape, runs: Runs, grouped: bool, at: Pointer) -> Option<Spot> {
    let (near, far) = column.bounds.span(runs.turned());
    let across = at.along(runs.turned());
    // Cap edge bands to 1/4 width so narrow/folded columns keep a center drop zone.
    let band = ZONE.min((far - near) / 4.0);
    if across < near + band {
        return Some(Spot::Beside(Order::Before));
    }
    if across >= far - band {
        return Some(Spot::Beside(Order::After));
    }
    if !grouped || column.groups.is_empty() {
        return None;
    }
    let along = at.along(runs);
    for (index, group) in column.groups.iter().enumerate() {
        let (start, end) = group.bounds.span(runs);
        let band = ZONE.min((end - start) / 3.0);
        if along < start + band {
            return Some(Spot::Between(index));
        }
        if along < end - band {
            let on_tabs = group
                .tabs
                .as_ref()
                .is_some_and(|row| row.bounds.contains(at));
            return Some(if on_tabs {
                Spot::Tabs(index)
            } else {
                Spot::Into(index)
            });
        }
        if along < end {
            return Some(Spot::Between(index + 1));
        }
    }
    Some(Spot::Between(column.groups.len()))
}

fn boundary(column: &ColumnShape, runs: Runs, index: usize) -> f64 {
    let span = |at: usize| column.groups.get(at).map(|group| group.bounds.span(runs));
    let before = index.checked_sub(1).and_then(span);
    match (before, span(index)) {
        (Some((_, end)), Some((start, _))) => f64::midpoint(end, start),
        (None, Some((start, _))) => start,
        (Some((_, end)), None) => end,
        (None, None) => column.bounds.span(runs).0,
    }
}

fn landing_by_documents(documents: Bounds, at: Pointer) -> Option<Landing> {
    let edge = nearest(documents, at)?;
    let (start, end) = documents.span(Runs::Across);
    let (top, bottom) = documents.span(Runs::Down);
    let mark = match edge {
        Edge::Start => documents.line(Runs::Across, start),
        Edge::End => documents.line(Runs::Across, end),
        Edge::Top => documents.line(Runs::Down, top),
        Edge::Bottom => documents.line(Runs::Down, bottom),
    };
    Some(Landing {
        to: DockPlace::against_documents(edge),
        mark,
    })
}

/// The edge of the documents whose reach `at` is in, the nearest one at a corner.
fn nearest(documents: Bounds, at: Pointer) -> Option<Edge> {
    let across = (at.x - documents.x) / documents.width;
    let down = (at.y - documents.y) / documents.height;
    let near = [
        (across, Edge::Start),
        (1.0 - across, Edge::End),
        (down, Edge::Top),
        (1.0 - down, Edge::Bottom),
    ];
    near.into_iter()
        .filter(|(distance, _)| *distance < DOCUMENTS_REACH)
        .min_by(|(one, _), (other, _)| one.total_cmp(other))
        .map(|(_, edge)| edge)
}

#[cfg(test)]
mod tests {
    use super::{
        Bounds, ColumnShape, DockShape, GroupShape, Landing, Mark, Order, Pointer, Runs, Spot,
        TabGap, TabRow, boundary, nearest, spot,
    };
    use crate::catalog::Catalog;
    use crate::command::Direction;
    use crate::layout::tests::with_columns_above_and_below;
    use crate::layout::{Holds, LayoutState, Panel, desktop};
    use crate::workspace::{ColumnId, DockItem, DockPlace, Edge, GroupId, Workspace};

    fn bounds(x: f64, y: f64, width: f64, height: f64) -> Bounds {
        Bounds {
            x,
            y,
            width,
            height,
        }
    }

    const fn at(x: f64, y: f64) -> Pointer {
        Pointer { x, y }
    }

    fn line(from: (f64, f64), to: (f64, f64)) -> Mark {
        Mark::Line {
            from: at(from.0, from.1),
            to: at(to.0, to.1),
        }
    }

    /// A column 300 wide and 600 high at (1000, 50): its bar, then two groups with their tabs.
    fn down(column: ColumnId, groups: [GroupId; 2]) -> ColumnShape {
        let group = |group, top: f64| GroupShape {
            group,
            bounds: bounds(1000.0, top, 300.0, 280.0),
            tabs: Some(TabRow {
                bounds: bounds(1000.0, top, 300.0, 40.0),
                gaps: vec![
                    TabGap {
                        index: 0,
                        x: 1000.0,
                    },
                    TabGap {
                        index: 1,
                        x: 1060.0,
                    },
                    TabGap {
                        index: 2,
                        x: 1140.0,
                    },
                ],
            }),
        };
        ColumnShape {
            column,
            bounds: bounds(1000.0, 50.0, 300.0, 600.0),
            groups: vec![group(groups[0], 90.0), group(groups[1], 370.0)],
        }
    }

    fn any_column() -> ColumnShape {
        down(ColumnId(0), [GroupId(1), GroupId(2)])
    }

    #[test]
    fn near_a_long_side_a_part_goes_beside_the_column() {
        let column = any_column();
        let spot = |grouped, x| spot(&column, Runs::Down, grouped, at(x, 250.0));
        assert_eq!(spot(true, 1005.0), Some(Spot::Beside(Order::Before)));
        assert_eq!(spot(true, 1295.0), Some(Spot::Beside(Order::After)));
        // the tools, which go only beside, find nothing in the middle
        assert_eq!(spot(false, 1150.0), None);
        assert_eq!(spot(false, 1005.0), Some(Spot::Beside(Order::Before)));
    }

    #[test]
    fn a_part_goes_between_groups_among_tabs_or_into_a_body() {
        let column = any_column();
        let spot = |y| spot(&column, Runs::Down, true, at(1150.0, y));
        // the bar and the first group's top end: before the first
        assert_eq!(spot(70.0), Some(Spot::Between(0)));
        assert_eq!(spot(95.0), Some(Spot::Between(0)));
        assert_eq!(spot(120.0), Some(Spot::Tabs(0)));
        assert_eq!(spot(250.0), Some(Spot::Into(0)));
        // either side of the line between the two
        assert_eq!(spot(365.0), Some(Spot::Between(1)));
        assert_eq!(spot(375.0), Some(Spot::Between(1)));
        assert_eq!(spot(500.0), Some(Spot::Into(1)));
        // the last group's foot
        assert_eq!(spot(645.0), Some(Spot::Between(2)));
        for (index, edge) in [(0, 90.0), (1, 370.0), (2, 650.0)] {
            assert!((boundary(&column, Runs::Down, index) - edge).abs() < 1e-9);
        }
    }

    #[test]
    fn a_column_lying_across_turns_every_spot_with_it() {
        // above the documents: 800 wide, 200 high, its bar 40 wide at its start, groups side by
        // side, tabs along their tops
        let group = |start: f64| GroupShape {
            group: GroupId(1),
            bounds: bounds(start, 0.0, 380.0, 200.0),
            tabs: Some(TabRow {
                bounds: bounds(start, 0.0, 380.0, 40.0),
                gaps: Vec::new(),
            }),
        };
        let column = ColumnShape {
            column: ColumnId(0),
            bounds: bounds(0.0, 0.0, 800.0, 200.0),
            groups: vec![group(40.0), group(420.0)],
        };
        let spot = |x, y| spot(&column, Runs::Across, true, at(x, y));
        assert_eq!(spot(200.0, 5.0), Some(Spot::Beside(Order::Before)));
        assert_eq!(spot(200.0, 30.0), Some(Spot::Tabs(0)));
        assert_eq!(spot(200.0, 195.0), Some(Spot::Beside(Order::After)));
        assert_eq!(spot(415.0, 100.0), Some(Spot::Between(1)));
        assert_eq!(spot(600.0, 100.0), Some(Spot::Into(1)));
    }

    #[test]
    fn a_folded_column_takes_parts_into_its_groups_and_between_them() {
        let group = |top: f64| GroupShape {
            group: GroupId(1),
            bounds: bounds(0.0, top, 40.0, 120.0),
            tabs: None,
        };
        let column = ColumnShape {
            column: ColumnId(0),
            bounds: bounds(0.0, 0.0, 40.0, 300.0),
            groups: vec![group(40.0), group(161.0)],
        };
        let spot = |x, y| spot(&column, Runs::Down, true, at(x, y));
        // a band of a quarter of its width each side, the middle for groups
        assert_eq!(spot(5.0, 100.0), Some(Spot::Beside(Order::Before)));
        assert_eq!(spot(20.0, 100.0), Some(Spot::Into(0)));
        assert_eq!(spot(20.0, 165.0), Some(Spot::Between(1)));
    }

    #[test]
    fn the_documents_take_a_column_at_the_side_the_pointer_is_nearest() {
        let documents = bounds(100.0, 50.0, 1000.0, 500.0);
        for (x, y, edge) in [
            (120.0, 300.0, Some(Edge::Start)),
            (1080.0, 300.0, Some(Edge::End)),
            (600.0, 60.0, Some(Edge::Top)),
            (600.0, 540.0, Some(Edge::Bottom)),
            // the middle takes nothing, a corner goes to the side nearer in shares of their size
            (600.0, 300.0, None),
            (110.0, 70.0, Some(Edge::Start)),
        ] {
            assert_eq!(nearest(documents, at(x, y)), edge, "{x}, {y}");
        }
    }

    fn layout() -> LayoutState {
        desktop(
            &Workspace::default(),
            Direction::LeftToRight,
            &Catalog::new(&[]),
        )
    }

    fn groups(layout: &LayoutState) -> [GroupId; 2] {
        let Holds::Panels { groups, .. } = &layout.end[1].holds else {
            panic!("the open column holds panels");
        };
        [groups[0].id, groups[1].id]
    }

    /// The default dock: the tools, the documents, History folded, and the open column, with a
    /// pixel between each two.
    fn shape(layout: &LayoutState) -> DockShape {
        let folded = |column, x| ColumnShape {
            column,
            bounds: bounds(x, 50.0, 40.0, 600.0),
            groups: Vec::new(),
        };
        DockShape {
            documents: bounds(41.0, 50.0, 917.0, 600.0),
            columns: vec![
                folded(layout.start[0].id, 0.0),
                folded(layout.end[0].id, 959.0),
                down(layout.end[1].id, groups(layout)),
            ],
        }
    }

    const LAYERS: DockItem = DockItem::Panel {
        panel: Panel::Layers,
    };

    #[test]
    fn a_landing_names_the_place_the_mark_shows() {
        let layout = layout();
        let shape = shape(&layout);
        let land = |x, y| layout.landing(LAYERS, &shape, at(x, y));
        let [first, _] = groups(&layout);
        // beside the column, along its side
        assert_eq!(
            land(1005.0, 250.0),
            Some(Landing {
                to: layout.end[1].flanks.before,
                mark: line((1000.0, 50.0), (1000.0, 650.0)),
            })
        );
        // among the tabs, at the gap nearest the pointer
        assert_eq!(
            land(1110.0, 120.0),
            Some(Landing {
                to: DockPlace::Tab {
                    group: first,
                    index: 2,
                },
                mark: line((1140.0, 90.0), (1140.0, 130.0)),
            })
        );
        // into a body: after the group's tabs
        assert_eq!(
            land(1150.0, 250.0),
            Some(Landing {
                to: DockPlace::Tab {
                    group: first,
                    index: 4,
                },
                mark: Mark::Group {
                    bounds: bounds(1000.0, 90.0, 300.0, 280.0),
                },
            })
        );
        // against the documents
        assert_eq!(
            land(500.0, 60.0),
            Some(Landing {
                to: DockPlace::against_documents(Edge::Top),
                mark: line((41.0, 50.0), (958.0, 50.0)),
            })
        );
        // outside the dock
        assert_eq!(land(1150.0, 700.0), None);
    }

    #[test]
    fn between_two_parts_the_nearest_columns_side_takes_the_part() {
        let layout = layout();
        let shape = shape(&layout);
        let land = |x, y| layout.landing(LAYERS, &shape, at(x, y)).map(|it| it.to);
        let (history, open) = (&layout.end[0], &layout.end[1]);
        assert_eq!(land(958.6, 300.0), Some(history.flanks.before));
        assert_eq!(land(999.5, 300.0), Some(open.flanks.before));
        assert_eq!(history.flanks.after, open.flanks.before);
        // up to both ends of the column, and no further
        assert_eq!(land(999.5, 650.0), Some(open.flanks.before));
        assert_eq!(land(999.5, 651.0), None);
        // the column's own first and last pixel are its sides
        assert_eq!(land(1000.0, 300.0), Some(open.flanks.before));
        assert_eq!(land(1300.0, 300.0), Some(open.flanks.after));
        // the documents' far edge
        let documents = Some(DockPlace::against_documents(Edge::End));
        assert_eq!(land(958.0, 300.0), documents);
    }

    #[test]
    fn the_tools_land_only_beside_a_column_and_beside_them_only_columns() {
        let layout = layout();
        let shape = shape(&layout);
        let tools = DockItem::Column {
            column: layout.start[0].id,
        };
        assert_eq!(layout.landing(tools, &shape, at(1150.0, 250.0)), None);
        assert!(layout.landing(tools, &shape, at(1005.0, 250.0)).is_some());
        // the tools' own column has no groups to land among
        assert_eq!(layout.landing(LAYERS, &shape, at(20.0, 300.0)), None);
    }

    #[test]
    fn a_part_lands_the_same_whichever_way_text_runs() {
        let [plain, mirrored] =
            [Direction::LeftToRight, Direction::RightToLeft].map(with_columns_above_and_below);
        // the column below the documents, its two groups side by side
        let landings = |layout: &LayoutState| {
            let entry = &layout.bottom[0];
            let Holds::Panels { groups, .. } = &entry.holds else {
                panic!("the column below holds panels");
            };
            let group = |group, start: f64| GroupShape {
                group,
                bounds: bounds(start, 400.0, 300.0, 300.0),
                tabs: None,
            };
            let shape = DockShape {
                documents: bounds(0.0, 0.0, 600.0, 400.0),
                columns: vec![ColumnShape {
                    column: entry.id,
                    bounds: bounds(0.0, 400.0, 600.0, 300.0),
                    groups: vec![group(groups[0].id, 0.0), group(groups[1].id, 300.0)],
                }],
            };
            [5.0, 150.0, 305.0, 450.0, 595.0].map(|x| layout.landing(LAYERS, &shape, at(x, 550.0)))
        };
        assert!(landings(&plain).iter().all(Option::is_some));
        assert_eq!(landings(&mirrored), landings(&plain));
    }
}
