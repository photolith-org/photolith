// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Raw input on a view, as a UI reports it: what happened and where, in
//! device pixels; and keys. The core decides what it means.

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

/// A key pressed outside text fields, menus and dialogs, as a UI reports
/// it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyPress {
    /// The character it types in the layout in use, if it types one.
    pub typed: Option<char>,
    /// Whether the layout in use has Latin letters, and what to go by if not.
    pub layout: KeyLayout,
    /// Where on the keyboard it is, under the name the W3C's UI Events
    /// `code` values give that place whatever the layout: `KeyV`. `None`
    /// for a place the UI does not name.
    pub place: Option<String>,
    /// The modifier keys held.
    pub modifiers: Modifiers,
    /// Whether the key was held already, and only repeats.
    pub repeated: bool,
}

/// Whether the keyboard layout in use has Latin letters. It is the layout
/// that counts, not the character typed: where there are no Latin letters,
/// a letter's key may type a sign, as W does in the Hebrew layout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "letters", rename_all = "kebab-case")]
pub enum KeyLayout {
    /// It has.
    Latin,
    /// It has none, and another of the user's layouts has.
    Beside {
        /// What the key types there without Shift, in the first such
        /// layout; `None` for nothing.
        typed: Option<char>,
    },
    /// None of the user's layouts has, as far as the UI can tell.
    Without,
}

impl KeyPress {
    /// The letter, `a` to `z`, that the press stands for: the one it types
    /// or, in a layout without Latin letters, the one it types in the
    /// user's Latin layout, and without such a layout the one in its place
    /// on a US keyboard. A layout with Latin letters has `a` to `z` on keys
    /// of their own, so its other characters stand for none.
    pub(crate) fn letter(&self) -> Option<char> {
        let letter = match (self.typed, &self.layout) {
            // the letter i, as the Turkish alphabet writes its two
            (Some('ı' | 'İ'), _) => 'i',
            (Some(typed), _) if typed.is_ascii_alphabetic() => typed,
            (_, KeyLayout::Latin) => return None,
            (_, KeyLayout::Beside { typed }) => (*typed)?,
            (_, KeyLayout::Without) => {
                let mut name = self.place.as_deref()?.strip_prefix("Key")?.chars();
                let letter = name.next()?;
                name.next().is_none().then_some(letter)?
            }
        };
        letter
            .is_ascii_alphabetic()
            .then(|| letter.to_ascii_lowercase())
    }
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
