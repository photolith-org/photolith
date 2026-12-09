// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dock drag-and-drop hit testing, drop indicators, and drag previews.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use super::{ColumnEntry, Course, GroupEntry, Holds, LayoutState};
use crate::text::Text;
use crate::toolbox::TOOLS_ICON;
use crate::workspace::{ColumnId, DockItem, DockPlace, GroupId};

/// Share of the documents' size along each side where a dropped column lands. Chosen:
/// an easy target that leaves their middle, where nothing lands, wide.
const DOCUMENTS_REACH: f64 = 0.2;

/// Drop band depth in device-independent pixels along column sides and group ends.
/// Chosen: an easy target that leaves a group's middle for joining it.
const ZONE: f64 = 16.0;

/// Drop mark thickness in device-independent pixels. Chosen: a little bolder than a
/// 2-pixel focus ring, so it reads at a glance.
const LINE: f64 = 3.0;

/// Rectangle in device-independent pixels in the caller's widget coordinate space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

impl Bounds {
    fn contains(self, at: Pointer) -> bool {
        (self.x..self.x + self.width).contains(&at.x)
            && (self.y..self.y + self.height).contains(&at.y)
    }

    fn span(self, runs: Runs) -> (f64, f64) {
        match runs {
            Runs::Down => (self.y, self.y + self.height),
            Runs::Across => (self.x, self.x + self.width),
        }
    }

    /// The rectangle as a mirror along the middle of an area `width` wide shows it.
    fn mirrored(self, width: f64) -> Self {
        Self {
            x: width - self.x - self.width,
            ..self
        }
    }
}

/// Pointer coordinates in device-independent pixels relative to the queried widget.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pointer {
    /// Horizontal offset from left edge.
    pub x: f64,
    /// Vertical offset from top edge.
    pub y: f64,
}

impl Pointer {
    /// The point as a mirror along the middle of an area `width` wide shows it.
    fn mirrored(self, width: f64) -> Self {
        Self {
            x: width - self.x,
            ..self
        }
    }
}

/// Measured column geometry in column-local device-independent pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnShape {
    /// Column handle.
    pub column: ColumnId,
    /// Column width.
    pub width: f64,
    /// Column height.
    pub height: f64,
    /// Panel group bounds from the column's start (empty for the tool strip).
    pub groups: Vec<GroupShape>,
}

impl ColumnShape {
    /// The column as a mirror along its middle shows it, where a backward column runs forward.
    fn mirrored(&self) -> Self {
        let width = self.width;
        let groups = self
            .groups
            .iter()
            .map(|group| GroupShape {
                group: group.group,
                bounds: group.bounds.mirrored(width),
                tabs: group.tabs.as_ref().map(|row| TabRow {
                    bounds: row.bounds.mirrored(width),
                    gaps: row
                        .gaps
                        .iter()
                        .map(|gap| TabGap {
                            x: width - gap.x,
                            ..*gap
                        })
                        .collect(),
                }),
            })
            .collect();
        Self {
            column: self.column,
            width,
            height: self.height,
            groups,
        }
    }
}

/// Measured stage geometry in stage-local device-independent pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageShape {
    /// Document tabs and canvas area bounds.
    pub documents: Bounds,
    /// Dock column bounds within the stage.
    pub columns: Vec<ColumnBounds>,
}

/// Measured column rectangle within [`StageShape`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnBounds {
    /// Column handle.
    pub column: ColumnId,
    /// Column bounds.
    pub bounds: Bounds,
}

/// Measured panel group within [`ColumnShape`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupShape {
    /// Group handle.
    pub group: GroupId,
    /// Whole group bounds.
    pub bounds: Bounds,
    /// Tab strip metrics, or `None` when the column is folded to icons.
    pub tabs: Option<TabRow>,
}

/// Measured tab strip and insertion gap x-positions for a panel group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabRow {
    /// Tab strip rectangle.
    pub bounds: Bounds,
    /// Candidate insertion gaps before each visible tab and after the last.
    pub gaps: Vec<TabGap>,
}

/// Insertion gap between panel tabs.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabGap {
    /// Target tab index in the group's panel list.
    pub index: usize,
    /// Horizontal position in column-local device-independent pixels.
    pub x: f64,
}

/// Resolved drop target and visual indicator geometry.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Landing {
    /// Destination for [`crate::Command::DockMove`].
    pub to: DockPlace,
    /// Drop indicator geometry in the queried widget's coordinate space.
    pub mark: Mark,
}

/// Drop indicator shape.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mark", rename_all = "kebab-case")]
pub enum Mark {
    /// Insertion bar beside a column/stage or between groups/tabs.
    Line {
        /// Bar rectangle in device-independent pixels.
        bounds: Bounds,
    },
    /// Highlight ring around a target panel group.
    Ring {
        /// Group rectangle in device-independent pixels.
        bounds: Bounds,
        /// Inner stroke thickness in device-independent pixels.
        width: f64,
    },
}

impl Mark {
    /// The mark as a mirror along the middle of an area `width` wide shows it.
    fn mirrored(self, width: f64) -> Self {
        match self {
            Self::Line { bounds } => Self::Line {
                bounds: bounds.mirrored(width),
            },
            Self::Ring {
                bounds,
                width: line,
            } => Self::Ring {
                bounds: bounds.mirrored(width),
                width: line,
            },
        }
    }
}

/// Drag-preview badge content.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chip {
    /// Icon names from the project icon set.
    pub icons: Vec<String>,
    /// Localized label of the dragged item.
    pub name: Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Runs {
    Down,
    Across,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl LayoutState {
    /// Returns drag-preview badge data for `item`, or `None` if not present in this layout.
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
                // a dragged tools column has no panels to show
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

    /// Resolves drop target and mark for `item` hovered at `at` over column `shape` with inter-column
    /// spacing `gap` (device-independent pixels). Returns `None` if no drop target matches.
    #[must_use]
    pub fn landing_in_column(
        &self,
        item: DockItem,
        shape: &ColumnShape,
        gap: f64,
        at: Pointer,
    ) -> Option<Landing> {
        let (entry, runs) = self.column(shape.column)?;
        let grouped = !self.is_tools(item);
        let width = shape.width;
        let whole = Bounds {
            x: 0.0,
            y: 0.0,
            width,
            height: shape.height,
        };
        // asked as measured: a mirror turns a span's open and closed ends round
        if !whole.contains(at) {
            return None;
        }
        // a backward column is read in its mirror image, where it runs forward
        let (seen, at) = match entry.course {
            Course::Forward => (Cow::Borrowed(shape), at),
            Course::Backward => (Cow::Owned(shape.mirrored()), at.mirrored(width)),
        };
        let shape: &ColumnShape = &seen;
        let line = |bounds| Mark::Line { bounds };
        let landing = match spot(shape, runs, grouped, at)? {
            Spot::Beside(order) => {
                let to = match order {
                    Order::Before => entry.flanks.before,
                    Order::After => entry.flanks.after,
                };
                Landing {
                    to,
                    mark: line(beside(shape, runs, gap, order)),
                }
            }
            Spot::Between(index) => Landing {
                to: DockPlace::Group {
                    column: shape.column,
                    index,
                },
                mark: line(across(shape, runs, boundary(shape, runs, index))),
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
                        x: gap.x - LINE / 2.0,
                        y: row.bounds.y,
                        width: LINE,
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
                        width: LINE,
                    },
                }
            }
        };
        Some(match entry.course {
            Course::Forward => landing,
            Course::Backward => Landing {
                mark: landing.mark.mirrored(width),
                ..landing
            },
        })
    }

    /// Resolves drop target and mark for a drag hovered over the stage outside dock columns: along
    /// the edges of `stage.documents` or inside inter-column `gap` gutters (device-independent pixels).
    #[must_use]
    pub fn landing_on_stage(&self, stage: &StageShape, gap: f64, at: Pointer) -> Option<Landing> {
        if let Some(landing) = self.landing_by_documents(stage.documents, gap, at) {
            return Some(landing);
        }
        stage
            .columns
            .iter()
            .filter_map(|placed| self.landing_in_gap(placed, gap, at))
            .min_by(|(one, _), (other, _)| one.total_cmp(other))
            .map(|(_, landing)| landing)
    }

    fn landing_in_gap(
        &self,
        placed: &ColumnBounds,
        gap: f64,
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
        if distance > gap {
            return None;
        }
        let shape = ColumnShape {
            column: placed.column,
            width,
            height,
            groups: Vec::new(),
        };
        let line = beside(&shape, runs, gap, order);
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

    fn landing_by_documents(&self, documents: Bounds, gap: f64, at: Pointer) -> Option<Landing> {
        let Bounds {
            x: left,
            y: top,
            width,
            height,
        } = documents;
        let before = |start: f64| start - gap / 2.0 - LINE / 2.0;
        let after = |end: f64| end + gap / 2.0 - LINE / 2.0;
        let upright = |x| Bounds {
            x,
            y: top,
            width: LINE,
            height,
        };
        let lying = |y| Bounds {
            x: left,
            y,
            width,
            height: LINE,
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

    fn is_tools(&self, item: DockItem) -> bool {
        let DockItem::Column { column } = item else {
            return false;
        };
        self.column(column)
            .is_some_and(|(entry, _)| matches!(entry.holds, Holds::Tools { .. }))
    }
}

/// Where a part dropped at `at`, a point over the column, would go.
fn spot(shape: &ColumnShape, runs: Runs, grouped: bool, at: Pointer) -> Option<Spot> {
    let (along, across, thickness) = match runs {
        Runs::Down => (at.y, at.x, shape.width),
        Runs::Across => (at.x, at.y, shape.height),
    };
    // Cap edge bands to 1/4 width so narrow/folded columns keep a center drop zone.
    let band = ZONE.min(thickness / 4.0);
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
    Some(Spot::Between(shape.groups.len()))
}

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

fn across(shape: &ColumnShape, runs: Runs, at: f64) -> Bounds {
    let start = at - LINE / 2.0;
    match runs {
        Runs::Down => Bounds {
            x: 0.0,
            y: start,
            width: shape.width,
            height: LINE,
        },
        Runs::Across => Bounds {
            x: start,
            y: 0.0,
            width: LINE,
            height: shape.height,
        },
    }
}

fn beside(shape: &ColumnShape, runs: Runs, gap: f64, order: Order) -> Bounds {
    let thickness = match runs {
        Runs::Down => shape.width,
        Runs::Across => shape.height,
    };
    let middle = match order {
        Order::Before => -gap / 2.0,
        Order::After => thickness + gap / 2.0,
    };
    let start = middle - LINE / 2.0;
    match runs {
        Runs::Down => Bounds {
            x: start,
            y: 0.0,
            width: LINE,
            height: shape.height,
        },
        Runs::Across => Bounds {
            x: 0.0,
            y: start,
            width: shape.width,
            height: LINE,
        },
    }
}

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
        Bounds, ColumnBounds, ColumnShape, GroupShape, LINE, Landing, Mark, Order, Pointer, Runs,
        Side, Spot, StageShape, TabGap, TabRow, beside, boundary, side, spot,
    };
    use crate::catalog::Catalog;
    use crate::command::Direction;
    use crate::layout::tests::with_columns_above_and_below;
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

    /// libadwaita's toolbar spacing.
    const GAP: f64 = 6.0;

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
        spot(shape, Runs::Down, grouped, at(x, y))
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
        let spot_at = |x, y| spot(&shape, Runs::Across, true, at(x, y));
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
        let landing = layout.landing_in_column(layers, &shape, GAP, at(5.0, 200.0));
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
        let landing = layout.landing_in_column(layers, &shape, GAP, at(110.0, 60.0));
        assert_eq!(
            landing.map(|landing| landing.to),
            Some(DockPlace::Tab {
                group: shape.groups[0].group,
                index: 2,
            })
        );
        // into a body: after the group's tabs, a ring around it
        let landing = layout
            .landing_in_column(layers, &shape, GAP, at(150.0, 200.0))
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
                width: LINE,
            }
        );
        // past the column's end: nowhere
        let landing = layout.landing_in_column(layers, &shape, GAP, at(150.0, 700.0));
        assert_eq!(landing, None);
    }

    #[test]
    fn the_tools_land_only_beside_a_column_and_beside_them_only_columns() {
        let layout = layout();
        let shape = open_column(&layout);
        let tools = tools(&layout);
        assert_eq!(
            layout.landing_in_column(tools, &shape, GAP, at(150.0, 200.0)),
            None
        );
        assert!(
            layout
                .landing_in_column(tools, &shape, GAP, at(5.0, 200.0))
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
            layout.landing_in_column(color, &strip, GAP, at(20.0, 300.0)),
            None
        );
    }

    #[test]
    fn against_the_documents_the_line_stands_in_the_gap_outside_them() {
        let layout = layout();
        // the documents with their tabs, 40 high, at the top
        let documents = bounds(100.0, 50.0, 1000.0, 500.0);
        let landing = layout.landing_on_stage(&documents_only(documents), GAP, at(600.0, 60.0));
        assert_eq!(
            landing,
            Some(Landing {
                to: layout.around.top,
                mark: Mark::Line {
                    bounds: bounds(100.0, 45.5, 1000.0, 3.0),
                },
            })
        );
        let landing = layout.landing_on_stage(&documents_only(documents), GAP, at(1080.0, 300.0));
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
        let landing = layout.landing_on_stage(&stage, GAP, at(901.0, 400.0));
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
                GAP,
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
        let landing = layout.landing_on_stage(&stage, GAP, at(855.0, 400.0));
        assert_eq!(landing.map(|landing| landing.to), Some(layout.around.right));
        assert_eq!(layout.around.right, history.flanks.before);
        // further than a gap from any column, or past its ends, nothing
        assert_eq!(
            layout.landing_on_stage(&stage, GAP, at(1250.0, 400.0)),
            None
        );
        assert_eq!(layout.landing_on_stage(&stage, GAP, at(901.0, 20.0)), None);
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

    #[test]
    fn a_backward_column_takes_a_drop_as_its_mirror_image_would() {
        let layout = with_columns_above_and_below(Direction::RightToLeft);
        let entry = &layout.bottom[0];
        let Holds::Panels { groups, .. } = &entry.holds else {
            panic!("the column below holds panels");
        };
        // laid out from the right: its first group on the right, its second on the left, each
        // with its tab at its right end and the gaps measured from there
        let group = |group, x: f64| GroupShape {
            group,
            bounds: bounds(x, 0.0, 300.0, 300.0),
            tabs: Some(TabRow {
                bounds: bounds(x, 0.0, 300.0, 40.0),
                gaps: vec![
                    TabGap {
                        index: 0,
                        x: x + 300.0,
                    },
                    TabGap {
                        index: 1,
                        x: x + 220.0,
                    },
                ],
            }),
        };
        let shape = ColumnShape {
            column: entry.id,
            width: 600.0,
            height: 300.0,
            groups: vec![group(groups[0].id, 300.0), group(groups[1].id, 0.0)],
        };
        let history = DockItem::Panel {
            panel: crate::layout::Panel::History,
        };
        let land = |x, y| layout.landing_in_column(history, &shape, GAP, at(x, y));
        let between = |index, x| {
            Some(Landing {
                to: DockPlace::Group {
                    column: entry.id,
                    index,
                },
                mark: Mark::Line {
                    bounds: bounds(x, 0.0, LINE, 300.0),
                },
            })
        };
        // before the first group at the right end, after the last at the left one, its very first
        // pixel too; between the two from either side of their seam
        assert_eq!(land(595.0, 150.0), between(0, 598.5));
        assert_eq!(land(5.0, 150.0), between(2, -1.5));
        assert_eq!(land(0.0, 150.0), between(2, -1.5));
        assert_eq!(land(305.0, 150.0), between(1, 298.5));
        assert_eq!(land(295.0, 150.0), between(1, 298.5));
        // just past its right end: nowhere
        assert_eq!(land(600.0, 150.0), None);
        // near its long sides beside it, the line as long as the column
        for (y, order, to) in [
            (5.0, Order::Before, entry.flanks.before),
            (295.0, Order::After, entry.flanks.after),
        ] {
            let mark = Mark::Line {
                bounds: beside(&shape, Runs::Across, GAP, order),
            };
            assert_eq!(land(150.0, y), Some(Landing { to, mark }));
        }
        // among the first group's tabs at the gap nearest the pointer, marked where it stands
        assert_eq!(
            land(530.0, 20.0),
            Some(Landing {
                to: DockPlace::Tab {
                    group: groups[0].id,
                    index: 1,
                },
                mark: Mark::Line {
                    bounds: bounds(518.5, 0.0, LINE, 40.0),
                },
            })
        );
        // on the left body into the second group, ringed where it stands
        assert_eq!(
            land(150.0, 150.0),
            Some(Landing {
                to: DockPlace::Tab {
                    group: groups[1].id,
                    index: groups[1].panels.len(),
                },
                mark: Mark::Ring {
                    bounds: bounds(0.0, 0.0, 300.0, 300.0),
                    width: LINE,
                },
            })
        );
    }
}
