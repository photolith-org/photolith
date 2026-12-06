// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dragging a part of the dock: what the drag shows under the pointer, and
//! where the part lands. The interface measures what the pointer is over,
//! a column or the documents, and asks; the answer is the place to send
//! with `dock.move` and the mark that shows it, so what is shown is what
//! happens, alike on every platform.

use serde::{Deserialize, Serialize};

use super::{ColumnEntry, GroupEntry, Holds, LayoutState};
use crate::text::Text;
use crate::workspace::{ColumnId, DockItem, DockPlace, GroupId};

/// How far from a side of the documents a part dropped there lands against
/// it, as a share of their size that way. Chosen: an easy target that
/// leaves their middle, where nothing lands, wide.
const DOCUMENTS_REACH: f64 = 0.2;

/// The icon a dragged tools column shows, as it has no panels to show:
/// the first tool's.
const TOOLS_ICON: &str = "move";

/// A rectangle in device-independent pixels, in the space of whatever the
/// interface measured it in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The width.
    pub width: f64,
    /// The height.
    pub height: f64,
}

impl Bounds {
    fn contains(self, at: Pointer) -> bool {
        (self.x..self.x + self.width).contains(&at.x)
            && (self.y..self.y + self.height).contains(&at.y)
    }

    /// Where it starts and ends along `runs`.
    fn span(self, runs: Runs) -> (f64, f64) {
        match runs {
            Runs::Down => (self.y, self.y + self.height),
            Runs::Across => (self.x, self.x + self.width),
        }
    }
}

/// Where the pointer is, in device-independent pixels of what it is over.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pointer {
    /// From the left edge.
    pub x: f64,
    /// From the top edge.
    pub y: f64,
}

/// A dock column as the pointer meets it, measured by the interface in the
/// column's own pixels, its top-left corner at 0, 0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnShape {
    /// The column.
    pub column: ColumnId,
    /// Its width.
    pub width: f64,
    /// Its height.
    pub height: f64,
    /// Its groups, from its start; none in the tools' column.
    pub groups: Vec<GroupShape>,
}

/// The stage outside the columns, as the pointer meets it there: the
/// documents and where each column stands, measured by the interface in
/// one widget's pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageShape {
    /// All of the documents: their tabs and the canvas.
    pub documents: Bounds,
    /// Where each column of the dock stands.
    pub columns: Vec<ColumnBounds>,
}

/// Where one column stands.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnBounds {
    /// The column.
    pub column: ColumnId,
    /// Its whole extent.
    pub bounds: Bounds,
}

/// One group of a measured column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupShape {
    /// The group.
    pub group: GroupId,
    /// The whole group.
    pub bounds: Bounds,
    /// The row of its tabs; none for a folded column's icons.
    pub tabs: Option<TabRow>,
}

/// A group's row of tabs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabRow {
    /// The whole row.
    pub bounds: Bounds,
    /// Where a tab dropped at each index among the group's panels would
    /// stand across the row: before each tab shown, and after the last.
    pub gaps: Vec<TabGap>,
}

/// One place between tabs.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabGap {
    /// The index a tab dropped there takes among the group's panels.
    pub index: usize,
    /// Where across the row it stands.
    pub x: f64,
}

/// The sizes a drop is measured with, from the layout tokens.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DropSizes {
    /// How deep the bands reach along a column's long sides, where a part
    /// lands beside it, and at a group's ends, where it lands between
    /// groups: `layout.drop-zone`.
    pub zone: f64,
    /// Between panels: `layout.gap`.
    pub gap: f64,
    /// How thick the mark's lines are: `layout.drop-line`.
    pub line: f64,
}

/// Where a dragged part lands, and the mark that shows it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Landing {
    /// The place to send with `dock.move`.
    pub to: DockPlace,
    /// What shows it, in the pixels the question was asked in.
    pub mark: Mark,
}

/// How a landing place shows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mark", rename_all = "kebab-case")]
pub enum Mark {
    /// A line where the part goes: beside a column or the documents,
    /// between groups or tabs.
    Line {
        /// The line.
        bounds: Bounds,
    },
    /// A ring around the group the part goes into.
    Ring {
        /// The group.
        bounds: Bounds,
    },
}

/// What a drag shows under the pointer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chip {
    /// Icons in the project's set: the panels that move.
    pub icons: Vec<String>,
    /// The name of what moves.
    pub name: Text,
}

/// The way a column runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Runs {
    /// From top to bottom, at the documents' left or right.
    Down,
    /// From left to right, above or below the documents.
    Across,
}

/// Before or after, in screen order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    Before,
    After,
}

/// Where a part lands in a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    /// As a column beside it.
    Beside(Order),
    /// As a group at this index among its groups.
    Between(usize),
    /// Among the tabs of this group.
    Tabs(usize),
    /// Into this group, after its tabs.
    Into(usize),
}

/// A side of the documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl LayoutState {
    /// What a drag of `item` shows: a panel's icon and name; a group's
    /// icons and its front panel's name; a column's icons, or the tools',
    /// and its name. None for an item the dock does not hold.
    #[must_use]
    pub fn chip(&self, item: DockItem) -> Option<Chip> {
        let icons = |groups: &[GroupEntry]| {
            groups
                .iter()
                .flat_map(|group| &group.panels)
                .map(|panel| panel.icon.clone())
                .collect()
        };
        match item {
            DockItem::Panel { panel } => {
                let entry = self
                    .groups()
                    .flat_map(|group| &group.panels)
                    .find(|entry| entry.panel == panel)?;
                Some(Chip {
                    icons: vec![entry.icon.clone()],
                    name: entry.name.clone(),
                })
            }
            DockItem::Group { group } => {
                let entry = self.group(group)?;
                let front = entry
                    .panels
                    .iter()
                    .find(|panel| panel.panel == entry.front)?;
                Some(Chip {
                    icons: icons(std::slice::from_ref(entry)),
                    name: front.name.clone(),
                })
            }
            DockItem::Column { column } => {
                let (entry, _) = self.column(column)?;
                let icons = match &entry.holds {
                    Holds::Tools { .. } => vec![TOOLS_ICON.to_owned()],
                    Holds::Panels { groups, .. } => icons(groups),
                };
                Some(Chip {
                    icons,
                    name: entry.name.clone(),
                })
            }
        }
    }

    /// Where `item` lands dropped `at` the pointer over the column `shape`
    /// measures, in its pixels, and the mark that shows it there. Near a
    /// long side it goes beside the column; elsewhere only a part that can
    /// stand among groups, anything but the tools, finds a place: near a
    /// group's end between groups, on its tabs among them, on its body
    /// into it. None where nothing lands.
    #[must_use]
    pub fn landing_in_column(
        &self,
        item: DockItem,
        shape: &ColumnShape,
        sizes: DropSizes,
        at: Pointer,
    ) -> Option<Landing> {
        let (entry, runs) = self.column(shape.column)?;
        let grouped = !self.is_tools(item);
        let line = |bounds| Mark::Line { bounds };
        Some(match spot(shape, runs, sizes.zone, grouped, at)? {
            Spot::Beside(order) => {
                let to = match order {
                    Order::Before => entry.flanks.before,
                    Order::After => entry.flanks.after,
                };
                Landing {
                    to,
                    mark: line(beside(shape, runs, sizes, order)),
                }
            }
            Spot::Between(index) => Landing {
                to: DockPlace::Group {
                    column: shape.column,
                    index,
                },
                mark: line(across(
                    shape,
                    runs,
                    sizes.line,
                    boundary(shape, runs, index),
                )),
            },
            Spot::Tabs(index) => {
                let group = shape.groups.get(index)?;
                let row = group.tabs.as_ref()?;
                let gap = row
                    .gaps
                    .iter()
                    .min_by(|one, other| (one.x - at.x).abs().total_cmp(&(other.x - at.x).abs()))?;
                Landing {
                    to: DockPlace::Tab {
                        group: group.group,
                        index: gap.index,
                    },
                    mark: line(Bounds {
                        x: gap.x - sizes.line / 2.0,
                        y: row.bounds.y,
                        width: sizes.line,
                        height: row.bounds.height,
                    }),
                }
            }
            Spot::Into(index) => {
                let group = shape.groups.get(index)?;
                let panels = self.group(group.group)?.panels.len();
                Landing {
                    to: DockPlace::Tab {
                        group: group.group,
                        index: panels,
                    },
                    mark: Mark::Ring {
                        bounds: group.bounds,
                    },
                }
            }
        })
    }

    /// Where a part dropped `at` the pointer on the stage outside the
    /// columns lands: in the documents, as a column against the side of them
    /// the pointer is nearest, within a share of their size of it; in the
    /// gap beside a column, beside that column, as its own edge takes it.
    /// The mark is a line in the middle of the gap where the column will
    /// stand, the one the column's edge shows, so it stays put as the
    /// pointer crosses from the gap to the column. None elsewhere.
    #[must_use]
    pub fn landing_on_stage(
        &self,
        stage: &StageShape,
        sizes: DropSizes,
        at: Pointer,
    ) -> Option<Landing> {
        if let Some(landing) = self.landing_by_documents(stage.documents, sizes, at) {
            return Some(landing);
        }
        stage
            .columns
            .iter()
            .filter_map(|placed| self.landing_in_gap(placed, sizes, at))
            .min_by(|(one, _), (other, _)| one.total_cmp(other))
            .map(|(_, landing)| landing)
    }

    /// Where a part dropped `at` the pointer lands in the gap beside the
    /// column at `placed`, and how far it is from the column; none when the
    /// pointer is not in that gap.
    fn landing_in_gap(
        &self,
        placed: &ColumnBounds,
        sizes: DropSizes,
        at: Pointer,
    ) -> Option<(f64, Landing)> {
        let (entry, runs) = self.column(placed.column)?;
        let Bounds {
            x,
            y,
            width,
            height,
        } = placed.bounds;
        let (across, along, start, thickness, run) = match runs {
            Runs::Down => (at.x, at.y, x, width, y..y + height),
            Runs::Across => (at.y, at.x, y, height, x..x + width),
        };
        if !run.contains(&along) {
            return None;
        }
        let (order, distance) = if across < start {
            (Order::Before, start - across)
        } else if across >= start + thickness {
            (Order::After, across - start - thickness)
        } else {
            return None;
        };
        if distance > sizes.gap {
            return None;
        }
        let shape = ColumnShape {
            column: placed.column,
            width,
            height,
            groups: Vec::new(),
        };
        let line = beside(&shape, runs, sizes, order);
        let to = match order {
            Order::Before => entry.flanks.before,
            Order::After => entry.flanks.after,
        };
        let mark = Mark::Line {
            bounds: Bounds {
                x: line.x + x,
                y: line.y + y,
                ..line
            },
        };
        Some((distance, Landing { to, mark }))
    }

    /// Where a part dropped `at` the pointer over the documents lands: as a
    /// column against the side of them the pointer is nearest, within a
    /// share of their size of it. `documents` is all of them, their tabs
    /// and the canvas, in the pointer's pixels; the mark stands in
    /// the middle of the gap outside that side, where the column will.
    fn landing_by_documents(
        &self,
        documents: Bounds,
        sizes: DropSizes,
        at: Pointer,
    ) -> Option<Landing> {
        let Bounds {
            x: left,
            y: top,
            width,
            height,
        } = documents;
        // the line's start in the gap before the documents' start, or after
        // their end
        let before = |start: f64| start - sizes.gap / 2.0 - sizes.line / 2.0;
        let after = |end: f64| end + sizes.gap / 2.0 - sizes.line / 2.0;
        let upright = |x| Bounds {
            x,
            y: top,
            width: sizes.line,
            height,
        };
        let lying = |y| Bounds {
            x: left,
            y,
            width,
            height: sizes.line,
        };
        let (to, bounds) = match side(documents, at)? {
            Side::Left => (self.around.left, upright(before(left))),
            Side::Right => (self.around.right, upright(after(left + width))),
            Side::Top => (self.around.top, lying(before(top))),
            Side::Bottom => (self.around.bottom, lying(after(top + height))),
        };
        Some(Landing {
            to,
            mark: Mark::Line { bounds },
        })
    }

    /// Every column with the way it runs.
    fn columns(&self) -> impl Iterator<Item = (&ColumnEntry, Runs)> {
        let down = self.left.iter().chain(&self.right).map(|c| (c, Runs::Down));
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

    fn groups(&self) -> impl Iterator<Item = &GroupEntry> {
        self.columns().flat_map(|(column, _)| match &column.holds {
            Holds::Panels { groups, .. } => groups.as_slice(),
            Holds::Tools { .. } => &[],
        })
    }

    fn group(&self, id: GroupId) -> Option<&GroupEntry> {
        self.groups().find(|group| group.id == id)
    }

    /// Whether `item` is the tools' column, which goes only where a
    /// column goes.
    fn is_tools(&self, item: DockItem) -> bool {
        let DockItem::Column { column } = item else {
            return false;
        };
        self.column(column)
            .is_some_and(|(entry, _)| matches!(entry.holds, Holds::Tools { .. }))
    }
}

/// Where a part dropped `at` the pointer lands in `shape`, which runs `runs`,
/// its bands `zone` deep. Near a long side it goes beside the column;
/// elsewhere only a part that can stand among groups (`grouped`) finds a
/// place: near a group's end between groups, on its head among its tabs,
/// on its body into it.
fn spot(shape: &ColumnShape, runs: Runs, zone: f64, grouped: bool, at: Pointer) -> Option<Spot> {
    let whole = Bounds {
        x: 0.0,
        y: 0.0,
        width: shape.width,
        height: shape.height,
    };
    if !whole.contains(at) {
        return None;
    }
    let (along, across, thickness) = match runs {
        Runs::Down => (at.y, at.x, shape.width),
        Runs::Across => (at.x, at.y, shape.height),
    };
    // a narrow column keeps a middle for its groups
    let band = zone.min(thickness / 4.0);
    if across < band {
        return Some(Spot::Beside(Order::Before));
    }
    if across >= thickness - band {
        return Some(Spot::Beside(Order::After));
    }
    if !grouped || shape.groups.is_empty() {
        return None;
    }
    for (index, group) in shape.groups.iter().enumerate() {
        let (start, end) = group.bounds.span(runs);
        let band = zone.min((end - start) / 3.0);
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
    Some(Spot::Between(shape.groups.len()))
}

/// Where along a column's run the line stands for a group dropped at
/// `index`: at the first group's start, at the last one's end, or midway
/// between two.
fn boundary(shape: &ColumnShape, runs: Runs, index: usize) -> f64 {
    let span = |at: usize| shape.groups.get(at).map(|group| group.bounds.span(runs));
    let before = index.checked_sub(1).and_then(span);
    match (before, span(index)) {
        (Some((_, end)), Some((start, _))) => f64::midpoint(end, start),
        (None, Some((start, _))) => start,
        (Some((_, end)), None) => end,
        (None, None) => 0.0,
    }
}

/// A line `line` thick across the column at `at` along its run.
fn across(shape: &ColumnShape, runs: Runs, line: f64, at: f64) -> Bounds {
    let start = at - line / 2.0;
    match runs {
        Runs::Down => Bounds {
            x: 0.0,
            y: start,
            width: shape.width,
            height: line,
        },
        Runs::Across => Bounds {
            x: start,
            y: 0.0,
            width: line,
            height: shape.height,
        },
    }
}

/// The line beside the column, in the middle of the gap there.
fn beside(shape: &ColumnShape, runs: Runs, sizes: DropSizes, order: Order) -> Bounds {
    let thickness = match runs {
        Runs::Down => shape.width,
        Runs::Across => shape.height,
    };
    let middle = match order {
        Order::Before => -sizes.gap / 2.0,
        Order::After => thickness + sizes.gap / 2.0,
    };
    let start = middle - sizes.line / 2.0;
    match runs {
        Runs::Down => Bounds {
            x: start,
            y: 0.0,
            width: sizes.line,
            height: shape.height,
        },
        Runs::Across => Bounds {
            x: 0.0,
            y: start,
            width: shape.width,
            height: sizes.line,
        },
    }
}

/// The side of `documents` the pointer is nearest, while it lies within
/// [`DOCUMENTS_REACH`] of their size from it.
fn side(documents: Bounds, at: Pointer) -> Option<Side> {
    if !documents.contains(at) {
        return None;
    }
    let across = (at.x - documents.x) / documents.width;
    let down = (at.y - documents.y) / documents.height;
    let near = [
        (across, Side::Left),
        (1.0 - across, Side::Right),
        (down, Side::Top),
        (1.0 - down, Side::Bottom),
    ];
    near.into_iter()
        .filter(|(distance, _)| *distance < DOCUMENTS_REACH)
        .min_by(|(one, _), (other, _)| one.total_cmp(other))
        .map(|(_, side)| side)
}

#[cfg(test)]
mod tests {
    use super::{
        Bounds, ColumnBounds, ColumnShape, DropSizes, GroupShape, Landing, Mark, Order, Pointer,
        Runs, Side, Spot, StageShape, TabGap, TabRow, boundary, side, spot,
    };
    use crate::catalog::Catalog;
    use crate::command::Direction;
    use crate::layout::{Holds, LayoutState, desktop};
    use crate::workspace::{ColumnId, DockItem, DockPlace, GroupId, Workspace};

    fn bounds(x: f64, y: f64, width: f64, height: f64) -> Bounds {
        Bounds {
            x,
            y,
            width,
            height,
        }
    }

    const SIZES: DropSizes = DropSizes {
        zone: 16.0,
        gap: 6.0,
        line: 3.0,
    };

    /// A column 300 wide and 600 high: its bar 40 high, then two groups of
    /// 280, each with a 40-high row of tabs.
    fn down(groups: [GroupId; 2]) -> ColumnShape {
        let group = |group, top: f64| GroupShape {
            group,
            bounds: bounds(0.0, top, 300.0, 280.0),
            tabs: Some(TabRow {
                bounds: bounds(0.0, top, 300.0, 40.0),
                gaps: vec![
                    TabGap { index: 0, x: 0.0 },
                    TabGap { index: 1, x: 60.0 },
                    TabGap { index: 2, x: 140.0 },
                ],
            }),
        };
        ColumnShape {
            column: ColumnId(0),
            width: 300.0,
            height: 600.0,
            groups: vec![group(groups[0], 40.0), group(groups[1], 320.0)],
        }
    }

    const fn at(x: f64, y: f64) -> Pointer {
        Pointer { x, y }
    }

    fn spot_in(shape: &ColumnShape, grouped: bool, x: f64, y: f64) -> Option<Spot> {
        spot(shape, Runs::Down, SIZES.zone, grouped, at(x, y))
    }

    #[test]
    fn near_a_long_side_a_part_goes_beside_the_column() {
        let shape = down([GroupId(1), GroupId(2)]);
        assert_eq!(
            spot_in(&shape, true, 5.0, 200.0),
            Some(Spot::Beside(Order::Before))
        );
        assert_eq!(
            spot_in(&shape, true, 295.0, 200.0),
            Some(Spot::Beside(Order::After))
        );
        // the tools, which go only beside, find nothing in the middle
        assert_eq!(spot_in(&shape, false, 150.0, 200.0), None);
        assert_eq!(
            spot_in(&shape, false, 5.0, 200.0),
            Some(Spot::Beside(Order::Before))
        );
    }

    #[test]
    fn near_a_groups_end_a_part_goes_between_groups() {
        let shape = down([GroupId(1), GroupId(2)]);
        // the bar and the first group's top end: before the first
        assert_eq!(spot_in(&shape, true, 150.0, 20.0), Some(Spot::Between(0)));
        assert_eq!(spot_in(&shape, true, 150.0, 45.0), Some(Spot::Between(0)));
        // either side of the line between the two
        assert_eq!(spot_in(&shape, true, 150.0, 315.0), Some(Spot::Between(1)));
        assert_eq!(spot_in(&shape, true, 150.0, 325.0), Some(Spot::Between(1)));
        // the last group's foot
        assert_eq!(spot_in(&shape, true, 150.0, 595.0), Some(Spot::Between(2)));
    }

    #[test]
    fn the_line_for_a_new_group_stands_where_it_will_go() {
        let shape = down([GroupId(1), GroupId(2)]);
        assert!((boundary(&shape, Runs::Down, 0) - 40.0).abs() < 1e-9);
        assert!((boundary(&shape, Runs::Down, 1) - 320.0).abs() < 1e-9);
        assert!((boundary(&shape, Runs::Down, 2) - 600.0).abs() < 1e-9);
    }

    #[test]
    fn on_tabs_among_them_on_a_body_into_the_group() {
        let shape = down([GroupId(1), GroupId(2)]);
        assert_eq!(spot_in(&shape, true, 150.0, 70.0), Some(Spot::Tabs(0)));
        assert_eq!(spot_in(&shape, true, 150.0, 200.0), Some(Spot::Into(0)));
        assert_eq!(spot_in(&shape, true, 150.0, 350.0), Some(Spot::Tabs(1)));
        assert_eq!(spot_in(&shape, true, 150.0, 450.0), Some(Spot::Into(1)));
        assert_eq!(spot_in(&shape, true, 150.0, 700.0), None);
    }

    #[test]
    fn a_column_lying_across_turns_every_spot_with_it() {
        // above the documents: 800 wide, 200 high, its bar 40 wide at its
        // left, groups side by side, tabs along their tops
        let group = |left: f64| GroupShape {
            group: GroupId(1),
            bounds: bounds(left, 0.0, 380.0, 200.0),
            tabs: Some(TabRow {
                bounds: bounds(left, 0.0, 380.0, 40.0),
                gaps: Vec::new(),
            }),
        };
        let shape = ColumnShape {
            column: ColumnId(0),
            width: 800.0,
            height: 200.0,
            groups: vec![group(40.0), group(420.0)],
        };
        let spot_at = |x, y| spot(&shape, Runs::Across, SIZES.zone, true, at(x, y));
        // its long sides are its top and foot: a part dropped on the top
        // edge of the tabs goes above the column, lower among them
        assert_eq!(spot_at(200.0, 5.0), Some(Spot::Beside(Order::Before)));
        assert_eq!(spot_at(200.0, 30.0), Some(Spot::Tabs(0)));
        assert_eq!(spot_at(200.0, 195.0), Some(Spot::Beside(Order::After)));
        // groups part along its run, left to right
        assert_eq!(spot_at(415.0, 100.0), Some(Spot::Between(1)));
        assert_eq!(spot_at(600.0, 100.0), Some(Spot::Into(1)));
    }

    #[test]
    fn a_folded_column_takes_parts_into_its_groups_and_between_them() {
        let group = |top: f64| GroupShape {
            group: GroupId(1),
            bounds: bounds(0.0, top, 40.0, 120.0),
            tabs: None,
        };
        let shape = ColumnShape {
            column: ColumnId(0),
            width: 40.0,
            height: 300.0,
            groups: vec![group(40.0), group(161.0)],
        };
        // a band of a quarter of its width each side, the middle for groups
        assert_eq!(
            spot_in(&shape, true, 5.0, 100.0),
            Some(Spot::Beside(Order::Before))
        );
        assert_eq!(spot_in(&shape, true, 20.0, 100.0), Some(Spot::Into(0)));
        assert_eq!(spot_in(&shape, true, 20.0, 165.0), Some(Spot::Between(1)));
    }

    #[test]
    fn the_documents_take_a_column_at_the_side_the_pointer_is_nearest() {
        let documents = bounds(100.0, 50.0, 1000.0, 500.0);
        assert_eq!(side(documents, at(120.0, 300.0)), Some(Side::Left));
        assert_eq!(side(documents, at(1080.0, 300.0)), Some(Side::Right));
        assert_eq!(side(documents, at(600.0, 60.0)), Some(Side::Top));
        assert_eq!(side(documents, at(600.0, 540.0)), Some(Side::Bottom));
        // the middle, and outside, take nothing
        assert_eq!(side(documents, at(600.0, 300.0)), None);
        assert_eq!(side(documents, at(50.0, 300.0)), None);
        // a corner goes to the side nearer in shares of their size
        assert_eq!(side(documents, at(110.0, 70.0)), Some(Side::Left));
    }

    fn layout() -> LayoutState {
        desktop(
            &Workspace::default(),
            Direction::LeftToRight,
            &Catalog::new(&[]),
        )
    }

    /// The open column at the documents' right, measured as [`down`].
    fn open_column(layout: &LayoutState) -> ColumnShape {
        let entry = &layout.right[1];
        let Holds::Panels { groups, .. } = &entry.holds else {
            panic!("the open column holds panels");
        };
        ColumnShape {
            column: entry.id,
            ..down([groups[0].id, groups[1].id])
        }
    }

    fn tools(layout: &LayoutState) -> DockItem {
        DockItem::Column {
            column: layout.left[0].id,
        }
    }

    #[test]
    fn a_landing_names_the_place_the_mark_shows() {
        let layout = layout();
        let shape = open_column(&layout);
        let layers = DockItem::Panel {
            panel: crate::layout::Panel::Layers,
        };
        // beside: the column's own flank, the line in the middle of the gap
        let landing = layout.landing_in_column(layers, &shape, SIZES, at(5.0, 200.0));
        assert_eq!(
            landing,
            Some(Landing {
                to: layout.right[1].flanks.before,
                mark: Mark::Line {
                    bounds: bounds(-4.5, 0.0, 3.0, 600.0),
                },
            })
        );
        // among the tabs, at the gap nearest the pointer
        let landing = layout.landing_in_column(layers, &shape, SIZES, at(110.0, 60.0));
        assert_eq!(
            landing.map(|landing| landing.to),
            Some(DockPlace::Tab {
                group: shape.groups[0].group,
                index: 2,
            })
        );
        // into a body: after the group's tabs, a ring around it
        let landing = layout
            .landing_in_column(layers, &shape, SIZES, at(150.0, 200.0))
            .unwrap();
        let first = shape.groups[0].group;
        let Holds::Panels { groups, .. } = &layout.right[1].holds else {
            panic!("the open column holds panels");
        };
        assert_eq!(
            landing.to,
            DockPlace::Tab {
                group: first,
                index: groups[0].panels.len(),
            }
        );
        assert_eq!(
            landing.mark,
            Mark::Ring {
                bounds: shape.groups[0].bounds,
            }
        );
    }

    #[test]
    fn the_tools_land_only_beside_a_column_and_beside_them_only_columns() {
        let layout = layout();
        let shape = open_column(&layout);
        let tools = tools(&layout);
        assert_eq!(
            layout.landing_in_column(tools, &shape, SIZES, at(150.0, 200.0)),
            None
        );
        assert!(
            layout
                .landing_in_column(tools, &shape, SIZES, at(5.0, 200.0))
                .is_some()
        );
        // the tools' own column has no groups to land among
        let strip = ColumnShape {
            column: layout.left[0].id,
            width: 40.0,
            height: 600.0,
            groups: Vec::new(),
        };
        let color = DockItem::Panel {
            panel: crate::layout::Panel::Color,
        };
        assert_eq!(
            layout.landing_in_column(color, &strip, SIZES, at(20.0, 300.0)),
            None
        );
    }

    #[test]
    fn against_the_documents_the_line_stands_in_the_gap_outside_them() {
        let layout = layout();
        // the documents with their tabs, 40 high, at the top
        let documents = bounds(100.0, 50.0, 1000.0, 500.0);
        let landing = layout.landing_on_stage(&documents_only(documents), SIZES, at(600.0, 60.0));
        assert_eq!(
            landing,
            Some(Landing {
                to: layout.around.top,
                mark: Mark::Line {
                    bounds: bounds(100.0, 45.5, 1000.0, 3.0),
                },
            })
        );
        let landing = layout.landing_on_stage(&documents_only(documents), SIZES, at(1080.0, 300.0));
        assert_eq!(
            landing.map(|landing| (landing.to, landing.mark)),
            Some((
                layout.around.right,
                Mark::Line {
                    bounds: bounds(1101.5, 50.0, 3.0, 500.0),
                },
            ))
        );
    }

    fn documents_only(documents: Bounds) -> StageShape {
        StageShape {
            documents,
            columns: Vec::new(),
        }
    }

    #[test]
    fn in_the_gap_beside_a_column_a_part_lands_beside_it_as_at_its_edge() {
        let layout = layout();
        let (history, open) = (&layout.right[0], &layout.right[1]);
        // the documents, then the folded column 40 wide, then the open one,
        // a 6 gap before each, in the stage's pixels
        let place = |column, x, width| ColumnBounds {
            column,
            bounds: bounds(x, 77.0, width, 777.0),
        };
        let stage = StageShape {
            documents: bounds(52.0, 77.0, 800.0, 777.0),
            columns: vec![place(history.id, 858.0, 40.0), place(open.id, 904.0, 334.0)],
        };
        // the middle of the gap between the columns: one place, whichever
        // column names it, and the line the open column's edge shows
        let landing = layout.landing_on_stage(&stage, SIZES, at(901.0, 400.0));
        assert_eq!(history.flanks.after, open.flanks.before);
        let edge = layout
            .landing_in_column(
                DockItem::Panel {
                    panel: crate::layout::Panel::Color,
                },
                &ColumnShape {
                    column: open.id,
                    width: 334.0,
                    height: 777.0,
                    groups: Vec::new(),
                },
                SIZES,
                at(5.0, 400.0),
            )
            .unwrap();
        let Mark::Line { bounds: line } = edge.mark else {
            panic!("a line beside the column");
        };
        assert_eq!(
            landing,
            Some(Landing {
                to: open.flanks.before,
                mark: Mark::Line {
                    bounds: Bounds {
                        x: line.x + 904.0,
                        y: line.y + 77.0,
                        ..line
                    },
                },
            })
        );
        // between the documents and the first column: where the documents'
        // own side puts it
        let landing = layout.landing_on_stage(&stage, SIZES, at(855.0, 400.0));
        assert_eq!(landing.map(|landing| landing.to), Some(layout.around.right));
        assert_eq!(layout.around.right, history.flanks.before);
        // further than a gap from any column, or past its ends, nothing
        assert_eq!(
            layout.landing_on_stage(&stage, SIZES, at(1250.0, 400.0)),
            None
        );
        assert_eq!(
            layout.landing_on_stage(&stage, SIZES, at(901.0, 20.0)),
            None
        );
    }

    #[test]
    fn a_drag_shows_what_moves() {
        let layout = layout();
        let tools = layout.chip(tools(&layout)).unwrap();
        assert_eq!(tools.icons, ["move"]);
        assert_eq!(tools.name, layout.left[0].name);
        let Holds::Panels { groups, .. } = &layout.right[1].holds else {
            panic!("the open column holds panels");
        };
        let group = layout
            .chip(DockItem::Group {
                group: groups[0].id,
            })
            .unwrap();
        assert_eq!(group.icons.len(), groups[0].panels.len());
        let front = groups[0]
            .panels
            .iter()
            .find(|panel| panel.panel == groups[0].front)
            .unwrap();
        assert_eq!(group.name, front.name);
        assert_eq!(
            layout.chip(DockItem::Group {
                group: GroupId(9999)
            }),
            None
        );
    }
}
