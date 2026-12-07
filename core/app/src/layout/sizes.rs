// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dock sizing rules, clamping, column space allocation, and tab-strip overflow layout,
//! in device-independent pixels.

use serde::{Deserialize, Serialize};

use crate::workspace::Edge;

/// Allowed size bounds and default for a dock element in device-independent pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SizeRange {
    /// Minimum size.
    pub least: u32,
    /// Default size when unset.
    pub start: u32,
    /// Maximum size.
    pub most: u32,
}

impl SizeRange {
    pub(crate) fn clamp(self, size: u32) -> u32 {
        size.clamp(self.least, self.most)
    }
}

/// Dock column/group size bounds and keyboard resize increment (in device-independent pixels).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockSizes {
    /// Cross-axis bounds for a panel column (width when vertical, height when horizontal).
    pub column: SizeRange,
    /// Main-axis bounds for a panel group along its column.
    pub group: SizeRange,
    /// Keyboard/menu resize step increment.
    pub step: u32,
}

/// Chosen. Column: at least a group's tabs, at most a third of a common screen, at
/// first the widest default group's four tabs and menu button (322, measured in GTK
/// 4.24). Group: at least its tabs and a few rows. Step: visible, yet fine enough.
pub(crate) const DOCK: DockSizes = DockSizes {
    column: SizeRange {
        least: 220,
        start: 334,
        most: 720,
    },
    group: SizeRange {
        least: 96,
        start: 240,
        most: 2000,
    },
    step: 16,
};

/// Resizable dock element category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Resizable {
    /// Open panel column cross-axis size.
    Column,
    /// Panel group main-axis size.
    Group,
}

/// Discrete resize direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    /// Increase by one step.
    Larger,
    /// Decrease by one step.
    Smaller,
}

/// Requested change of a dock column's or group's size, in device-independent pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "kebab-case")]
pub enum SizeChange {
    /// An exact size, as a drag ends on it, kept to the part's limits.
    To {
        /// Size in device-independent pixels.
        size: u32,
    },
    /// One step from the size the core holds, kept to the part's limits and to `most`.
    Step {
        /// Direction of the step.
        way: Way,
        /// Largest size the part fits now, as the interface measured it.
        most: u32,
    },
}

impl DockSizes {
    fn range(&self, part: Resizable) -> SizeRange {
        match part {
            Resizable::Column => self.column,
            Resizable::Group => self.group,
        }
    }

    /// Clamps `size` to `part`'s `[least, min(most, room).max(least)]` range.
    #[must_use]
    pub fn kept(&self, part: Resizable, size: i32, room: i32) -> u32 {
        let range = self.range(part);
        let (least, most) = (whole(range.least), whole(range.most));
        let kept = size.clamp(least, most.min(room).max(least));
        u32::try_from(kept).unwrap_or_default()
    }

    /// Steps by `self.step` in direction `way` and clamps via [`Self::kept`]. Larger starts from
    /// `size` and keeps it where `room` allows no more; smaller starts from `size`, or from
    /// `room` where `size` exceeds it.
    fn stepped(&self, part: Resizable, size: i32, way: Way, room: i32) -> u32 {
        let by = whole(self.step);
        match way {
            Way::Larger if size >= room => self.kept(part, size, size),
            Way::Larger => self.kept(part, size.saturating_add(by), room),
            Way::Smaller => self.kept(part, size.min(room).saturating_sub(by), room),
        }
    }

    /// The size `part` takes after `change`, from the size it holds now.
    pub(crate) fn changed(&self, part: Resizable, held: u32, change: SizeChange) -> u32 {
        match change {
            SizeChange::To { size } => self.range(part).clamp(size),
            SizeChange::Step { way, most } => self.stepped(part, whole(held), way, whole(most)),
        }
    }

    /// Size of a panel column on `edge` that holds none: a column's default width at the sides,
    /// a group's default height above or below the documents.
    pub(crate) fn column_start(&self, edge: Edge) -> u32 {
        if edge.runs_down() {
            self.column.start
        } else {
            self.group.start
        }
    }
}

fn whole(size: u32) -> i32 {
    i32::try_from(size).unwrap_or(i32::MAX)
}

/// Child size request along a layout axis in device-independent pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Want {
    /// Minimum usable size.
    pub least: i32,
    /// Natural/preferred size.
    pub natural: i32,
    /// Explicit user-chosen size, if any.
    pub given: Option<i32>,
}

impl Want {
    /// Effective target size: `given.max(least)` when set, otherwise `natural`.
    #[must_use]
    pub fn wish(self) -> i32 {
        self.given
            .map_or(self.natural, |given| given.max(self.least))
    }
}

/// Distributes `length` across column children; `filler` absorbs surplus space, while shortfalls
/// shrink non-filler children proportionally down to their `least` sizes.
#[must_use]
pub fn share_length(wants: &[Want], filler: Option<usize>, length: i32) -> Vec<i32> {
    let mut shares: Vec<i32> = wants.iter().map(|want| want.wish()).collect();
    let others = |index: usize| Some(index) != filler;
    let taken: i32 = (0..wants.len())
        .filter(|&index| others(index))
        .map(|index| shares[index])
        .sum();
    let least_filler = filler
        .and_then(|filler| wants.get(filler))
        .map_or(0, |want| want.least);
    let room = length - taken;
    if let Some(filler) = filler.filter(|&filler| filler < shares.len()) {
        shares[filler] = room.max(least_filler);
    }
    if room >= least_filler {
        return shares;
    }
    let mut short = least_filler - room;
    let slack: i32 = (0..wants.len())
        .filter(|&index| others(index))
        .map(|index| shares[index] - wants[index].least)
        .sum();
    if slack <= 0 {
        return shares;
    }
    let wanted = short.min(slack);
    for index in (0..wants.len()).filter(|&index| others(index)) {
        let above = shares[index] - wants[index].least;
        let give = i64::from(above) * i64::from(wanted) / i64::from(slack);
        let give = i32::try_from(give).unwrap_or(0);
        shares[index] -= give;
        short -= give;
    }
    // Distribute integer-division remainder from the end.
    for index in (0..wants.len()).rev().filter(|&index| others(index)) {
        if short <= 0 {
            break;
        }
        let give = (shares[index] - wants[index].least).min(short);
        shares[index] -= give;
        short -= give;
    }
    shares
}

/// Returns `(minimum_width, natural_width)` of a tab strip with overflow button width `more`:
/// minimum fits the truncated `front` tab (plus `more` if other tabs exist); natural fits all tabs.
#[must_use]
pub fn tabs_width(tabs: &[Want], front: usize, more: i32) -> (i32, i32) {
    let front = tabs.get(front).map_or(0, |tab| tab.least);
    let list = if tabs.len() > 1 { more } else { 0 };
    let least = front + list;
    let whole: i32 = tabs.iter().map(|tab| tab.natural).sum();
    (least, whole.max(least))
}

/// Computes per-tab widths inside `room` (`None` = moved into the overflow menu of width `more`).
/// Keeps `front` visible first, packs remaining tabs in order, then distributes spare width
/// proportionally toward each tab's natural width.
#[must_use]
pub fn fit_tabs(tabs: &[Want], front: usize, more: i32, room: i32) -> Vec<Option<i32>> {
    let least: i32 = tabs.iter().map(|tab| tab.least).sum();
    let (shown, room) = if least <= room {
        (vec![true; tabs.len()], room)
    } else {
        let room = room - more;
        let mut shown = vec![false; tabs.len()];
        let mut used = 0;
        let order = std::iter::once(front).chain((0..tabs.len()).filter(|&index| index != front));
        for index in order {
            let Some(tab) = tabs.get(index) else {
                continue;
            };
            // Always keep the active tab visible regardless of available width.
            if index != front && used + tab.least > room {
                break;
            }
            shown[index] = true;
            used += tab.least;
        }
        (shown, room)
    };
    let visible = || tabs.iter().zip(&shown).filter(|(_, show)| **show);
    let base: i32 = visible().map(|(tab, _)| tab.least).sum();
    let lack: i32 = visible().map(|(tab, _)| tab.natural - tab.least).sum();
    let spare = (room - base).clamp(0, lack.max(0));
    tabs.iter()
        .zip(&shown)
        .map(|(tab, show)| {
            show.then(|| {
                let more = if lack > 0 {
                    i64::from(tab.natural - tab.least) * i64::from(spare) / i64::from(lack)
                } else {
                    0
                };
                tab.least + i32::try_from(more).unwrap_or(0)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        DockSizes, Resizable, SizeChange, SizeRange, Want, Way, fit_tabs, share_length, tabs_width,
    };
    use crate::workspace::Edge;

    const LIMITS: DockSizes = DockSizes {
        column: SizeRange {
            least: 100,
            start: 200,
            most: 500,
        },
        group: SizeRange {
            least: 50,
            start: 100,
            most: 400,
        },
        step: 16,
    };

    #[test]
    fn a_size_keeps_to_its_limits_and_to_the_room_there_is() {
        let kept = |size, room| LIMITS.kept(Resizable::Column, size, room);
        assert_eq!(kept(300, 400), 300);
        assert_eq!(kept(450, 400), 400);
        assert_eq!(kept(900, 800), 500);
        assert_eq!(kept(20, 400), 100);
        // with less room than the least, the least
        assert_eq!(kept(300, 60), 100);
        assert_eq!(LIMITS.kept(Resizable::Group, 20, 400), 50);
    }

    #[test]
    fn a_step_goes_one_step_and_keeps_to_the_same_bounds() {
        let stepped = |size, way| LIMITS.stepped(Resizable::Group, size, way, 300);
        assert_eq!(stepped(200, Way::Larger), 216);
        assert_eq!(stepped(200, Way::Smaller), 184);
        assert_eq!(stepped(295, Way::Larger), 300);
        assert_eq!(stepped(55, Way::Smaller), 50);
    }

    #[test]
    fn a_squeezed_part_shrinks_from_where_it_stands_and_keeps_its_size_without_room() {
        // a group a short column squeezes to 300 still holds 350
        let stepped = |way| LIMITS.stepped(Resizable::Group, 350, way, 300);
        assert_eq!(stepped(Way::Smaller), 284);
        assert_eq!(stepped(Way::Larger), 350);
    }

    #[test]
    fn a_change_is_an_exact_size_or_a_step_from_the_size_held() {
        let changed = |held, change| LIMITS.changed(Resizable::Column, held, change);
        let to = |size| SizeChange::To { size };
        let step = |way| SizeChange::Step { way, most: 400 };
        assert_eq!(changed(300, to(250)), 250);
        assert_eq!(changed(300, to(900)), 500);
        assert_eq!(changed(300, step(Way::Larger)), 316);
        assert_eq!(changed(300, step(Way::Smaller)), 284);
        assert_eq!(changed(390, step(Way::Larger)), 400);
    }

    #[test]
    fn a_column_that_holds_no_size_starts_as_wide_as_a_column_or_as_tall_as_a_group() {
        assert_eq!(LIMITS.column_start(Edge::Start), 200);
        assert_eq!(LIMITS.column_start(Edge::End), 200);
        assert_eq!(LIMITS.column_start(Edge::Top), 100);
        assert_eq!(LIMITS.column_start(Edge::Bottom), 100);
    }

    fn want(least: i32, wish: i32) -> Want {
        Want {
            least,
            natural: wish,
            given: None,
        }
    }

    #[test]
    fn a_given_size_is_a_wish_never_under_the_least() {
        let given = |given| Want {
            least: 80,
            natural: 120,
            given: Some(given),
        };
        assert_eq!(share_length(&[given(200)], None, 600), [200]);
        assert_eq!(share_length(&[given(30)], None, 600), [80]);
        assert_eq!(share_length(&[want(80, 120)], None, 600), [120]);
    }

    #[test]
    fn with_room_each_takes_its_wish_and_the_filler_the_rest() {
        let wants = [want(50, 240), want(6, 6), want(80, 100)];
        assert_eq!(share_length(&wants, Some(2), 600), [240, 6, 354]);
        // nothing fills: the room stays at the foot
        assert_eq!(share_length(&wants[..2], None, 600), [240, 6]);
    }

    #[test]
    fn short_of_room_the_others_give_in_proportion_down_to_their_least() {
        // the filler keeps its least; 140 more is needed, from 190 and 90
        // of slack, about two thirds and one third
        let wants = [want(50, 240), want(6, 6), want(60, 150), want(80, 100)];
        let shares = share_length(&wants, Some(3), 396);
        assert_eq!(shares.iter().sum::<i32>(), 396);
        assert_eq!(shares[3], 80);
        assert!(shares[0] < 240 && shares[0] >= 50);
        assert!(shares[2] < 150 && shares[2] >= 60);
    }

    #[test]
    fn too_short_for_everyone_least_they_all_keep_it() {
        let wants = [want(50, 240), want(6, 6), want(80, 100)];
        assert_eq!(share_length(&wants, Some(2), 10), [50, 6, 80]);
    }

    fn tab(least: i32, natural: i32) -> Want {
        Want {
            least,
            natural,
            given: None,
        }
    }

    #[test]
    fn tabs_share_what_is_left_toward_their_whole_widths() {
        let tabs = [tab(60, 100), tab(60, 60), tab(60, 80)];
        // room for their least widths and half of what they lack
        assert_eq!(fit_tabs(&tabs, 0, 30, 210), [Some(80), Some(60), Some(70)]);
        // with room, each whole
        assert_eq!(fit_tabs(&tabs, 0, 30, 500), [Some(100), Some(60), Some(80)]);
    }

    #[test]
    fn short_of_room_the_tab_in_front_stays_and_the_others_leave_in_order() {
        let tabs = [tab(60, 100), tab(60, 60), tab(60, 80)];
        // 150 wide: the drop-down takes 30, the front tab 60, one more fits
        assert_eq!(fit_tabs(&tabs, 2, 30, 150), [Some(60), None, Some(60)]);
        // too narrow for any but the one in front
        assert_eq!(fit_tabs(&tabs, 1, 30, 50), [None, Some(60), None]);
    }

    #[test]
    fn a_row_is_at_least_its_front_tab_and_the_drop_down() {
        let tabs = [tab(60, 100), tab(40, 50)];
        assert_eq!(tabs_width(&tabs, 1, 30), (70, 150));
        // a lone tab lists nothing
        assert_eq!(tabs_width(&tabs[..1], 0, 30), (60, 100));
    }
}
