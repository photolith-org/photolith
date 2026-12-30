// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Raw viewport pointer/gesture events and keyboard events forwarded from the UI.

use serde::{Deserialize, Serialize};

use crate::command::Position;

/// Lifecycle phase of a continuous gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// Gesture started.
    Begin,
    /// Gesture moved or updated.
    Update,
    /// Gesture finished or cancelled.
    End,
}

/// Active modifier keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers {
    /// Platform primary shortcut modifier: Control, or Command where that is primary.
    pub primary: bool,
    /// Shift modifier.
    pub shift: bool,
    /// Alt / Option modifier.
    pub alt: bool,
}

/// Keyboard press outside text entries, menus, and dialogs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyPress {
    /// Character produced in the active layout, if any.
    pub typed: Option<char>,
    /// Latin-layout status and fallback mapping for non-Latin layouts.
    pub layout: KeyLayout,
    /// Physical key location using W3C UI Events `code` names (e.g. `KeyV`).
    pub place: Option<String>,
    /// The key's name, for a key that types nothing and has one here.
    pub named: Option<NamedKey>,
    /// Active modifier keys.
    pub modifiers: Modifiers,
    /// `true` for OS key-repeat events.
    pub repeated: bool,
}

/// A key that types nothing, by its W3C UI Events `key` name; the keypad's count as the main ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NamedKey {
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Home.
    Home,
    /// End.
    End,
}

/// Latin-letter availability of the active keyboard layout for shortcut resolution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "letters", rename_all = "kebab-case")]
pub enum KeyLayout {
    /// Active layout produces Latin letters.
    Latin,
    /// Active layout is non-Latin, but another configured layout has Latin letters.
    Beside {
        /// Unshifted character produced on the user's first Latin layout.
        typed: Option<char>,
    },
    /// No Latin layout is configured; resolve shortcuts by physical key `place`.
    Without,
}

impl KeyPress {
    /// Resolves the ASCII shortcut letter `a..=z`: typed char in Latin layouts, secondary Latin
    /// layout char when present, or physical `Key*` code.
    pub(crate) fn letter(&self) -> Option<char> {
        if let Some(letter) = self.typed.and_then(shortcut_letter) {
            return Some(letter);
        }
        match &self.layout {
            KeyLayout::Latin => None,
            KeyLayout::Beside { typed } => typed.and_then(shortcut_letter),
            KeyLayout::Without => {
                let [b'K', b'e', b'y', letter @ b'A'..=b'Z'] = self.place.as_deref()?.as_bytes()
                else {
                    return None;
                };
                Some(char::from(letter.to_ascii_lowercase()))
            }
        }
    }
}

/// `letter` as a lowercase ASCII shortcut letter; Turkish dotless and dotted I count as I (0018).
fn shortcut_letter(letter: char) -> Option<char> {
    let letter = match letter {
        'ı' | 'İ' => 'i',
        other => other,
    };
    letter
        .is_ascii_alphabetic()
        .then(|| letter.to_ascii_lowercase())
}

/// Unit of [`Scroll`] deltas.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScrollUnit {
    /// Discrete mouse wheel detents, with how far the platform scrolls for one along each axis,
    /// in device pixels.
    Wheel {
        /// Sideways.
        across: f64,
        /// Up or down.
        down: f64,
    },
    /// Continuous touchpad or smooth-wheel device pixels.
    Surface,
}

/// Wheel or touchpad scroll event.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scroll {
    /// Delta measurement unit.
    pub unit: ScrollUnit,
    /// Horizontal delta (+right).
    pub dx: f64,
    /// Vertical delta (+down).
    pub dy: f64,
    /// Pointer position in viewport device pixels.
    pub at: Position,
    /// Active modifier keys.
    pub modifiers: Modifiers,
}

/// What the wheel and a touchpad's two-finger scroll do without Alt; with Alt they do the other
/// (0030).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wheel {
    /// Scroll the view; the default.
    Scrolls,
    /// Zoom the view at the pointer.
    Zooms,
}

/// Viewport input event in device pixels relative to the viewport top-left.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum InputEvent {
    /// Pointer drag.
    Drag {
        /// Gesture phase.
        phase: Phase,
        /// Pointer position in device pixels.
        at: Position,
    },
    /// Wheel or touchpad scroll.
    Scroll(Scroll),
    /// The fingers on a touchpad lifted, ending a scroll.
    ScrollEnd,
    /// Two-finger pinch gesture.
    Pinch(Pinch),
}

/// Step of a two-finger pinch; only an update carries a scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "kebab-case")]
pub enum Pinch {
    /// Fingers down; the scale starts at 1.
    Begin,
    /// Fingers moved.
    Update {
        /// Cumulative scale factor since the begin (`2.0` = doubled).
        scale: f64,
        /// Midpoint between fingers in device pixels.
        center: Position,
    },
    /// Fingers lifted, or the gesture was cancelled.
    End,
}

impl InputEvent {
    pub(crate) fn finite(&self) -> bool {
        let position = |at: &Position| at.x.is_finite() && at.y.is_finite();
        match self {
            Self::Drag { at, .. } => position(at),
            Self::Scroll(scroll) => {
                let detent = match scroll.unit {
                    ScrollUnit::Wheel { across, down } => {
                        let step = |length: f64| length.is_finite() && length >= 0.0;
                        step(across) && step(down)
                    }
                    ScrollUnit::Surface => true,
                };
                detent && scroll.dx.is_finite() && scroll.dy.is_finite() && position(&scroll.at)
            }
            Self::Pinch(Pinch::Update { scale, center }) => {
                scale.is_finite() && *scale > 0.0 && position(center)
            }
            Self::ScrollEnd | Self::Pinch(Pinch::Begin | Pinch::End) => true,
        }
    }
}
