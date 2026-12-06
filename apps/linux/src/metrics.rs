// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! libadwaita's own sizes, which the pieces this interface puts together
//! line up with, each as libadwaita 1.10's stylesheet sets it. Lines,
//! shadows, corners and spacing are the platform's; the core's tokens hold
//! only colors and what Photolith draws itself.

/// Between panels, and between a panel and the window's bare edge: as a
/// toolbar spaces its controls (`.toolbar`, `border-spacing: 6px`). The
/// window's corners round 15 and a button's 9, so a control a gap from the
/// edge stands concentric with the window's corner.
pub(crate) const GAP: i32 = 6;

/// Around and between the controls of a row or a strip: a compact bar's
/// padding (`.collapse-spacing`, 3 above and below).
pub(crate) const PADDING: i32 = 3;

/// A control's height and an icon button's width (`button`, `min-height:
/// 24px`, `padding: 5px`). With the padding above and below, every bar and
/// panel head is as tall as a compact header bar.
pub(crate) const CONTROL: i32 = 34;

/// A card's corners (`.card`, `border-radius: 12px`), which the panels and
/// the canvas's clear part share: a button's 9 inset by the padding.
pub(crate) const CARD_RADIUS: i32 = 12;

/// A color's corners, as a color button rounds its swatch (`colorswatch`,
/// `border-radius: 4px`).
pub(crate) const SWATCH_RADIUS: i32 = 4;

/// A focus ring's width (`outline: 2px solid`).
pub(crate) const FOCUS_RING: i32 = 2;

/// How far the tab bar keeps its tabs from its ends: `SPACING` in
/// `adw-tab-box.c`.
pub(crate) const TAB_BOX_SPACING: i32 = 5;

/// The preferences window: a preferences dialog's 640 beside a sidebar's
/// least width, 180, and a preferences dialog's height.
pub(crate) const PREFERENCES: (i32, i32) = (820, 576);

/// The least a panel's tab is cut down to before it leaves the row for the
/// drop-down. Chosen: about five letters at the default text size, enough to
/// tell panels apart.
pub(crate) const TAB_LEAST: i32 = 64;

/// The swap and reset icons in the corners of the colors under the tools.
/// Chosen: two and a half of them make the colors' square, which then fits
/// a tool button.
pub(crate) const CORNER_ICON: i32 = 12;
