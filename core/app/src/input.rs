// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Raw input on a view, as a UI reports it: what happened and where, in
//! device pixels. The core decides what it means.

use serde::{Deserialize, Serialize};

use crate::command::Position;

/// Where a gesture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// It started.
    Begin,
    /// It moved on.
    Update,
    /// It ended.
    End,
}

/// The modifier keys held during an event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers {
    /// Control, or Command where that is the platform's primary modifier.
    pub primary: bool,
    /// Shift.
    pub shift: bool,
    /// Alt, or Option.
    pub alt: bool,
}

/// What a scroll's amounts count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScrollUnit {
    /// Notches of a mouse wheel.
    Wheel,
    /// Device pixels, from a touchpad or a smooth wheel.
    Surface,
}

/// A wheel or touchpad scroll.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scroll {
    /// What the amounts count.
    pub unit: ScrollUnit,
    /// To the right, positive.
    pub dx: f64,
    /// Down, positive.
    pub dy: f64,
    /// The pointer.
    pub at: Position,
    /// Keys held.
    pub modifiers: Modifiers,
}

/// One input event on a view. Positions are device pixels from the view's
/// top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum InputEvent {
    /// A pointer dragged with a button held.
    Drag {
        /// Where the drag is.
        phase: Phase,
        /// The pointer.
        at: Position,
    },
    /// A wheel or a touchpad scrolled.
    Scroll(Scroll),
    /// Two fingers pinched.
    Pinch {
        /// Where the pinch is.
        phase: Phase,
        /// The scale since the pinch began; 2 is twice as far apart.
        scale: f64,
        /// The point between the fingers.
        center: Position,
    },
}

impl InputEvent {
    /// Whether every number in the event is finite.
    pub(crate) fn finite(&self) -> bool {
        let position = |at: &Position| at.x.is_finite() && at.y.is_finite();
        match self {
            Self::Drag { at, .. } => position(at),
            Self::Scroll(scroll) => {
                scroll.dx.is_finite() && scroll.dy.is_finite() && position(&scroll.at)
            }
            Self::Pinch { scale, center, .. } => {
                scale.is_finite() && *scale > 0.0 && position(center)
            }
        }
    }
}
