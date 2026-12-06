// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Platform metrics matching libadwaita 1.10 stylesheet values. Lines, shadows, corners
//! and spacing stay the platform's; core tokens hold only colors and what the app draws.

/// `.toolbar` border-spacing (6px); keeps 9px-radius controls concentric with 15px window corners.
pub(crate) const GAP: i32 = 6;

/// `.collapse-spacing` vertical padding (3px) around compact bar controls.
pub(crate) const PADDING: i32 = 3;

/// Default button height (`min-height: 24px` + `padding: 5px`); matches compact header bar with PADDING.
pub(crate) const CONTROL: i32 = 34;

/// `.card` border-radius (12px), concentric with 9px buttons inset by PADDING.
pub(crate) const CARD_RADIUS: i32 = 12;

/// `colorswatch` border-radius (4px).
pub(crate) const SWATCH_RADIUS: i32 = 4;

/// Default focus outline width (`outline: 2px solid`).
pub(crate) const FOCUS_RING: i32 = 2;

/// `SPACING` constant from libadwaita's `adw-tab-box.c`.
pub(crate) const TAB_BOX_SPACING: i32 = 5;

/// Preferences window: `AdwPreferencesDialog` (640x576) beside the least sidebar width, 180.
pub(crate) const PREFERENCES: (i32, i32) = (820, 576);

/// Least panel tab width before the tab moves to the drop-down. Chosen: about five
/// characters at the default text size, enough to tell panels apart.
pub(crate) const TAB_LEAST: i32 = 64;

/// Swap and reset icon size in the colors' corners. Chosen: 2.5 of them make the
/// colors' square, which then fits a tool button.
pub(crate) const CORNER_ICON: i32 = 12;
