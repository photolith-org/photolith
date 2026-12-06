// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where a dragged part would land, from the pointer and the shape of what
//! it is over. The drop target asks this, and the mark shows the answer,
//! so what is shown is always what happens.

/// A rectangle in the pixels of what it is measured in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rect {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) width: f64,
    pub(super) height: f64,
}

impl Rect {
    fn contains(self, x: f64, y: f64) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    /// Where it starts and ends along `runs`.
    fn span(self, runs: Runs) -> (f64, f64) {
        match runs {
            Runs::Down => (self.y, self.y + self.height),
            Runs::Across => (self.x, self.x + self.width),
        }
    }
}

/// The way a column runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Runs {
    /// From top to bottom, at the documents' left or right.
    Down,
    /// From left to right, above or below the documents.
    Across,
}

/// A column as the pointer meets it, in the column's own pixels.
#[derive(Clone, Debug)]
pub(super) struct Shape {
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) runs: Runs,
    /// How deep the bands reach: along its long sides, where a column lands
    /// beside it, and at each group's ends, where a group lands between.
    pub(super) depth: f64,
    /// Its groups in order, each with its head where tabs land; none in
    /// the tools' column.
    pub(super) groups: Vec<Group>,
}

/// One group of a column.
#[derive(Clone, Copy, Debug)]
pub(super) struct Group {
    pub(super) bounds: Rect,
    /// The row of its tabs; none for a folded column's icons.
    pub(super) head: Option<Rect>,
}

/// Before or after, in screen order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Before,
    After,
}

/// Where a part lands in a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    /// As a column beside it.
    Beside(Order),
    /// As a group at this index among its groups.
    Between(usize),
    /// Among the tabs of this group.
    Tabs(usize),
    /// Into this group, after its tabs.
    Into(usize),
}

/// Where a part dropped at `x`, `y` lands in `shape`. Near a long side it
/// goes beside the column; elsewhere only a part that can stand among
/// groups (`grouped`) finds a place: near a group's end between groups, on
/// its head among its tabs, on its body into it.
pub(super) fn spot(shape: &Shape, grouped: bool, x: f64, y: f64) -> Option<Spot> {
    let whole = Rect {
        x: 0.0,
        y: 0.0,
        width: shape.width,
        height: shape.height,
    };
    if !whole.contains(x, y) {
        return None;
    }
    let (along, across, thickness) = match shape.runs {
        Runs::Down => (y, x, shape.width),
        Runs::Across => (x, y, shape.height),
    };
    // a narrow column keeps a middle for its groups
    let band = shape.depth.min(thickness / 4.0);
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
        let (start, end) = group.bounds.span(shape.runs);
        let band = shape.depth.min((end - start) / 3.0);
        if along < start + band {
            return Some(Spot::Between(index));
        }
        if along < end - band {
            let on_head = group.head.is_some_and(|head| head.contains(x, y));
            return Some(if on_head {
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
pub(super) fn boundary(shape: &Shape, index: usize) -> f64 {
    let span = |at: usize| {
        shape
            .groups
            .get(at)
            .map(|group| group.bounds.span(shape.runs))
    };
    let before = index.checked_sub(1).and_then(span);
    match (before, span(index)) {
        (Some((_, end)), Some((start, _))) => f64::midpoint(end, start),
        (None, Some((start, _))) => start,
        (Some((_, end)), None) => end,
        (None, None) => 0.0,
    }
}

/// A side of the documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// The side of the documents' clear part `x`, `y` is nearest, while it is
/// within `share` of the part's size from it.
pub(super) fn side(clear: Rect, share: f64, x: f64, y: f64) -> Option<Side> {
    if !clear.contains(x, y) {
        return None;
    }
    let across = (x - clear.x) / clear.width;
    let down = (y - clear.y) / clear.height;
    let near = [
        (across, Side::Left),
        (1.0 - across, Side::Right),
        (down, Side::Top),
        (1.0 - down, Side::Bottom),
    ];
    near.into_iter()
        .filter(|(distance, _)| *distance < share)
        .min_by(|(one, _), (other, _)| one.total_cmp(other))
        .map(|(_, side)| side)
}

#[cfg(test)]
mod tests {
    use super::{Group, Order, Rect, Runs, Shape, Side, Spot, boundary, side, spot};

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// A column 300 wide and 600 high: its bar 40 high, then two groups of
    /// 280, each with a 40-high head.
    fn down() -> Shape {
        let group = |top: f64| Group {
            bounds: rect(0.0, top, 300.0, 280.0),
            head: Some(rect(0.0, top, 300.0, 40.0)),
        };
        Shape {
            width: 300.0,
            height: 600.0,
            runs: Runs::Down,
            depth: 16.0,
            groups: vec![group(40.0), group(320.0)],
        }
    }

    #[test]
    fn near_a_long_side_a_part_goes_beside_the_column() {
        let shape = down();
        assert_eq!(
            spot(&shape, true, 5.0, 200.0),
            Some(Spot::Beside(Order::Before))
        );
        assert_eq!(
            spot(&shape, true, 295.0, 200.0),
            Some(Spot::Beside(Order::After))
        );
        // the tools, which go only beside, find nothing in the middle
        assert_eq!(spot(&shape, false, 150.0, 200.0), None);
        assert_eq!(
            spot(&shape, false, 5.0, 200.0),
            Some(Spot::Beside(Order::Before))
        );
    }

    #[test]
    fn near_a_groups_end_a_part_goes_between_groups() {
        let shape = down();
        // the bar and the first group's top end: before the first
        assert_eq!(spot(&shape, true, 150.0, 20.0), Some(Spot::Between(0)));
        assert_eq!(spot(&shape, true, 150.0, 45.0), Some(Spot::Between(0)));
        // either side of the line between the two
        assert_eq!(spot(&shape, true, 150.0, 315.0), Some(Spot::Between(1)));
        assert_eq!(spot(&shape, true, 150.0, 325.0), Some(Spot::Between(1)));
        // the last group's foot
        assert_eq!(spot(&shape, true, 150.0, 595.0), Some(Spot::Between(2)));
    }

    #[test]
    fn the_line_for_a_new_group_stands_where_it_will_go() {
        let shape = down();
        assert!((boundary(&shape, 0) - 40.0).abs() < 1e-9);
        assert!((boundary(&shape, 1) - 320.0).abs() < 1e-9);
        assert!((boundary(&shape, 2) - 600.0).abs() < 1e-9);
    }

    #[test]
    fn on_a_head_among_the_tabs_on_a_body_into_the_group() {
        let shape = down();
        assert_eq!(spot(&shape, true, 150.0, 70.0), Some(Spot::Tabs(0)));
        assert_eq!(spot(&shape, true, 150.0, 200.0), Some(Spot::Into(0)));
        assert_eq!(spot(&shape, true, 150.0, 350.0), Some(Spot::Tabs(1)));
        assert_eq!(spot(&shape, true, 150.0, 450.0), Some(Spot::Into(1)));
        assert_eq!(spot(&shape, true, 150.0, 700.0), None);
    }

    #[test]
    fn a_column_lying_across_turns_every_spot_with_it() {
        // above the documents: 800 wide, 200 high, its bar 40 wide at its
        // left, groups side by side, heads along their tops
        let group = |left: f64| Group {
            bounds: rect(left, 0.0, 380.0, 200.0),
            head: Some(rect(left, 0.0, 380.0, 40.0)),
        };
        let shape = Shape {
            width: 800.0,
            height: 200.0,
            runs: Runs::Across,
            depth: 16.0,
            groups: vec![group(40.0), group(420.0)],
        };
        // its long sides are its top and foot: a part dropped on the top
        // edge of the tabs goes above the column, lower among them
        assert_eq!(
            spot(&shape, true, 200.0, 5.0),
            Some(Spot::Beside(Order::Before))
        );
        assert_eq!(spot(&shape, true, 200.0, 30.0), Some(Spot::Tabs(0)));
        assert_eq!(
            spot(&shape, true, 200.0, 195.0),
            Some(Spot::Beside(Order::After))
        );
        // groups part along its run, left to right
        assert_eq!(spot(&shape, true, 415.0, 100.0), Some(Spot::Between(1)));
        assert_eq!(spot(&shape, true, 600.0, 100.0), Some(Spot::Into(1)));
    }

    #[test]
    fn a_folded_column_takes_parts_into_its_groups_and_between_them() {
        let shape = Shape {
            width: 40.0,
            height: 300.0,
            runs: Runs::Down,
            depth: 16.0,
            groups: vec![
                Group {
                    bounds: rect(0.0, 40.0, 40.0, 120.0),
                    head: None,
                },
                Group {
                    bounds: rect(0.0, 161.0, 40.0, 120.0),
                    head: None,
                },
            ],
        };
        // a band of a quarter of its width each side, the middle for groups
        assert_eq!(
            spot(&shape, true, 5.0, 100.0),
            Some(Spot::Beside(Order::Before))
        );
        assert_eq!(spot(&shape, true, 20.0, 100.0), Some(Spot::Into(0)));
        assert_eq!(spot(&shape, true, 20.0, 165.0), Some(Spot::Between(1)));
    }

    #[test]
    fn the_documents_take_a_column_at_the_side_the_pointer_is_nearest() {
        let clear = rect(100.0, 50.0, 1000.0, 500.0);
        assert_eq!(side(clear, 0.2, 120.0, 300.0), Some(Side::Left));
        assert_eq!(side(clear, 0.2, 1080.0, 300.0), Some(Side::Right));
        assert_eq!(side(clear, 0.2, 600.0, 60.0), Some(Side::Top));
        assert_eq!(side(clear, 0.2, 600.0, 540.0), Some(Side::Bottom));
        // the middle, and outside, take nothing
        assert_eq!(side(clear, 0.2, 600.0, 300.0), None);
        assert_eq!(side(clear, 0.2, 50.0, 300.0), None);
        // a corner goes to the side nearer in shares of the part's size
        assert_eq!(side(clear, 0.2, 110.0, 70.0), Some(Side::Left));
    }
}
