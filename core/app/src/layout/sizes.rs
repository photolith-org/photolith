// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sizes of the dock's parts: what each starts at and can be given, a
//! size kept to those and to the room there is, a step without a drag, and
//! how an open column shares its length among its groups. The interface
//! measures; these say what follows, alike on every platform. Sizes are in
//! device-independent pixels.

use serde::{Deserialize, Serialize};

/// The sizes one kind of dock part can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SizeRange {
    /// The least it can be given.
    pub least: u32,
    /// Its size until it is given one.
    pub start: u32,
    /// The most it can be given.
    pub most: u32,
}

impl SizeRange {
    /// `size` within the range.
    pub(crate) fn clamp(self, size: u32) -> u32 {
        size.clamp(self.least, self.most)
    }
}

/// The sizes of the dock's parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DockSizes {
    /// A panel column's size across: its width, or its height when it lies
    /// across.
    pub column: SizeRange,
    /// A group's size along its column.
    pub group: SizeRange,
    /// How much one step without a drag changes a size.
    pub step: u32,
}

/// The dock's sizes, chosen. A column: room for a group's tabs at the
/// least, a third of a common screen at the most, and at the start room
/// for the widest default group's four tabs and its menu button at the
/// default text size (322 measured in GTK 4.24). A group: its tabs and a
/// few rows at the least. A step: a visible change, yet fine enough to
/// choose by.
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

/// A part of the dock the user can resize.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Resizable {
    /// An open column, across.
    Column,
    /// A group, along its column.
    Group,
}

/// Which way a step without a drag goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    /// A step larger.
    Larger,
    /// A step smaller.
    Smaller,
}

impl DockSizes {
    /// `size` for `part` kept within its range, and to `room`, the most the
    /// window has for it, while that is not under the least.
    #[must_use]
    pub fn kept(&self, part: Resizable, size: i32, room: i32) -> u32 {
        let range = match part {
            Resizable::Column => self.column,
            Resizable::Group => self.group,
        };
        let (least, most) = (whole(range.least), whole(range.most));
        let kept = size.clamp(least, most.min(room).max(least));
        u32::try_from(kept).unwrap_or_default()
    }

    /// `size` for `part` a step larger or smaller, `way`, kept as
    /// [`Self::kept`] keeps it.
    #[must_use]
    pub fn stepped(&self, part: Resizable, size: i32, way: Way, room: i32) -> u32 {
        let by = whole(self.step);
        let size = match way {
            Way::Larger => size.saturating_add(by),
            Way::Smaller => size.saturating_sub(by),
        };
        self.kept(part, size, room)
    }
}

/// A size the core gives unsigned, in the signed pixels layouts count in.
fn whole(size: u32) -> i32 {
    i32::try_from(size).unwrap_or(i32::MAX)
}

/// What one child of an open column asks of its length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Want {
    /// The least it can do with.
    pub least: i32,
    /// Its natural size.
    pub natural: i32,
    /// The size it was given, if any.
    pub given: Option<i32>,
}

impl Want {
    /// The size it takes with room: the one it was given, never under its
    /// least, or its natural one.
    #[must_use]
    pub fn wish(self) -> i32 {
        self.given
            .map_or(self.natural, |given| given.max(self.least))
    }
}

/// How an open column `length` long shares it among children wanting
/// `wants`, from its start: each takes its wish and the one at `filler` the
/// rest. Short of room, all but the filler give up size in proportion to
/// what they have above their least; the filler keeps its least. A given
/// size is a wish, never a minimum, so a short window still fits and the
/// sizes come back when it grows.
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
    // what rounding left, from the last back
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

#[cfg(test)]
mod tests {
    use super::{DockSizes, Resizable, SizeRange, Want, Way, share_length};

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
}
