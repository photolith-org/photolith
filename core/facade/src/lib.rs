// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Facade crate: the sole core dependency of platform UIs.
//!
//! Entry points: [`App::start`], [`Setup`], [`App::send`], [`App::input`], [`App::key`],
//! [`Board::snapshot`], [`Board::frame`], [`Board::frame_data`], and [`Board::pixels`], plus pure
//! layout query methods such as [`LayoutState::landing_in_column`]. All values crossing the
//! boundary are plain serializable data; serialized tiles reference pixels by [`TileHandle`].

pub use photolith_app::*;

/// Wire protocol version for facade payloads; bumped on incompatible changes.
pub const PROTOCOL_VERSION: u32 = 1;
