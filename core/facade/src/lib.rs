// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The only crate a user interface depends on.
//!
//! Six entry points: start the core with its services ([`App::start`],
//! [`Setup`]), [`App::send`] a command, forward a view's raw input
//! ([`App::input`]), hear of changes through [`Setup::signal`], read a
//! topic ([`Board::snapshot`]), and read a view's [`Board::frame`]. Beside
//! them, rules: functions of published state and what the interface
//! measured, which say what follows without changing anything, such as
//! where a dragged panel lands ([`LayoutState::landing_in_column`]). An
//! interface measures and asks; it never decides.
//! Everything that crosses is plain data; in serialized form a tile is a
//! [`TileHandle`] and its pixels come from [`Board::pixels`].

pub use photolith_app::*;

/// The version of everything that crosses the facade. Raised whenever a UI
/// built against the old one would misread the new one.
pub const PROTOCOL_VERSION: u32 = 1;
