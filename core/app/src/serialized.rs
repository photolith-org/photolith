// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The board in serialized form. Pixels stay out: a frame names its tiles
//! by handle, and the pixels are fetched by handle.

use std::sync::Arc;

use photolith_render::{Frame, ScreenTileCoord, StaleTile};
use serde::{Deserialize, Serialize};

use crate::appearance::AppearanceState;
use crate::board::Board;
use crate::command::DocumentId;
use crate::layout::LayoutState;
use crate::menu::MenuState;
use crate::toolbox::ToolsState;
use crate::topics::{
    CommandsState, DocumentsState, JobsState, NoticesState, PreferencesState, RejectionsState,
    StatusState, Topic, ViewState,
};

/// One topic's state with its version.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Grows with every change to the topic.
    pub version: u64,
    /// The state, tagged with its topic.
    pub state: TopicState,
}

/// A topic's state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "topic", content = "state", rename_all = "kebab-case")]
pub enum TopicState {
    /// See [`Topic::Documents`].
    Documents(DocumentsState),
    /// See [`Topic::View`].
    View(ViewState),
    /// See [`Topic::Jobs`].
    Jobs(JobsState),
    /// See [`Topic::Notices`].
    Notices(NoticesState),
    /// See [`Topic::Commands`].
    Commands(CommandsState),
    /// See [`Topic::Preferences`].
    Preferences(PreferencesState),
    /// See [`Topic::Layout`].
    Layout(Box<LayoutState>),
    /// See [`Topic::Appearance`].
    Appearance(AppearanceState),
    /// See [`Topic::Rejections`].
    Rejections(RejectionsState),
    /// See [`Topic::Menu`].
    Menu(MenuState),
    /// See [`Topic::Status`].
    Status(StatusState),
    /// See [`Topic::Tools`].
    Tools(Box<ToolsState>),
}

/// Names the pixels of one screen tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TileHandle {
    /// The document whose view holds the tile.
    pub document: DocumentId,
    /// The tile's grid.
    pub grid: u64,
    /// Tiles from the left of the grid.
    pub x: u32,
    /// Tiles from the top of the grid.
    pub y: u32,
    /// Counts changes to these pixels.
    pub version: u64,
}

/// A frame without its pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameData {
    /// The grid the tiles belong to.
    pub grid: u64,
    /// Tiles of the grid, drawn unscaled.
    pub tiles: Vec<TileData>,
    /// The whole canvas at a low resolution, drawn stretched first.
    pub base: Vec<StaleData>,
    /// Tiles of earlier grids, the oldest first, drawn stretched over the
    /// base.
    pub stale: Vec<StaleData>,
    /// Where the canvas is; the base and stale tiles are drawn within it.
    pub canvas: AreaData,
    /// The whole canvas very small and blurred, for transparency effects
    /// to show through the chrome; never drawn on the canvas.
    pub glass: Option<StaleData>,
    /// Whether every tile the view shows is in `tiles`.
    pub complete: bool,
}

/// A tile drawn unscaled. Pixels are 8-bit RGBA, premultiplied, rows from
/// the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileData {
    /// Fetches the pixels.
    pub tile: TileHandle,
    /// Device pixel of the viewport for the tile's left edge.
    pub x: i32,
    /// Device pixel of the viewport for the tile's top edge.
    pub y: i32,
    /// Columns of pixels.
    pub width: u32,
    /// Rows of pixels.
    pub height: u32,
}

/// Part of the viewport, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AreaData {
    /// Left edge.
    pub left: f64,
    /// Top edge.
    pub top: f64,
    /// Width.
    pub across: f64,
    /// Height.
    pub down: f64,
}

/// A tile stretched over part of the viewport, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StaleData {
    /// Fetches the pixels.
    pub tile: TileHandle,
    /// Columns of pixels.
    pub width: u32,
    /// Rows of pixels.
    pub height: u32,
    /// Left edge of the area to cover.
    pub left: f64,
    /// Top edge of the area to cover.
    pub top: f64,
    /// Width of the area to cover.
    pub across: f64,
    /// Height of the area to cover.
    pub down: f64,
}

fn handle(document: DocumentId, grid: u64, coord: ScreenTileCoord, version: u64) -> TileHandle {
    TileHandle {
        document,
        grid,
        x: coord.x,
        y: coord.y,
        version,
    }
}

impl Board {
    /// The state of `topic` in serialized form.
    #[must_use]
    pub fn snapshot(&self, topic: Topic) -> Snapshot {
        macro_rules! snapshot {
            ($variant:ident, $read:ident) => {{
                let published = self.$read();
                Snapshot {
                    version: published.version,
                    state: TopicState::$variant((*published.state).clone().into()),
                }
            }};
        }
        match topic {
            Topic::Documents => snapshot!(Documents, documents),
            Topic::View => snapshot!(View, view),
            Topic::Jobs => snapshot!(Jobs, jobs),
            Topic::Notices => snapshot!(Notices, notices),
            Topic::Commands => snapshot!(Commands, commands),
            Topic::Preferences => snapshot!(Preferences, preferences),
            Topic::Layout => snapshot!(Layout, layout),
            Topic::Appearance => snapshot!(Appearance, appearance),
            Topic::Rejections => snapshot!(Rejections, rejections),
            Topic::Menu => snapshot!(Menu, menu),
            Topic::Status => snapshot!(Status, status),
            Topic::Tools => snapshot!(Tools, tools),
        }
    }

    /// The latest frame of `document`'s view, its tiles as handles.
    #[must_use]
    pub fn frame_data(&self, document: DocumentId) -> Option<FrameData> {
        let frame = self.frame(document)?;
        let tiles = frame
            .tiles
            .iter()
            .map(|tile| TileData {
                tile: handle(document, frame.grid.0, tile.coord, tile.version),
                x: tile.position.x,
                y: tile.position.y,
                width: tile.tile.width,
                height: tile.tile.height,
            })
            .collect();
        let stretched_one = |tile: &StaleTile| StaleData {
            tile: handle(document, tile.grid.0, tile.coord, tile.version),
            width: tile.tile.width,
            height: tile.tile.height,
            left: tile.area.x,
            top: tile.area.y,
            across: tile.area.width,
            down: tile.area.height,
        };
        let stretched =
            |tiles: &[StaleTile]| -> Vec<StaleData> { tiles.iter().map(stretched_one).collect() };
        Some(FrameData {
            grid: frame.grid.0,
            tiles,
            base: stretched(&frame.base),
            stale: stretched(&frame.stale),
            canvas: AreaData {
                left: frame.canvas.x,
                top: frame.canvas.y,
                across: frame.canvas.width,
                down: frame.canvas.height,
            },
            glass: frame.glass.as_ref().map(stretched_one),
            complete: frame.complete,
        })
    }

    /// The pixels `tile` names, shared, while its frame is the latest.
    #[must_use]
    pub fn pixels(&self, tile: &TileHandle) -> Option<Arc<[u8]>> {
        let frame: Arc<Frame> = self.frame(tile.document)?;
        let named = |grid: u64, coord: ScreenTileCoord, version: u64| {
            handle(tile.document, grid, coord, version) == *tile
        };
        let current = frame
            .tiles
            .iter()
            .find(|candidate| named(frame.grid.0, candidate.coord, candidate.version))
            .map(|found| &found.tile);
        let stale = || {
            frame
                .stale
                .iter()
                .chain(&frame.base)
                .chain(&frame.glass)
                .find(|candidate| named(candidate.grid.0, candidate.coord, candidate.version))
                .map(|found| &found.tile)
        };
        current
            .or_else(stale)
            .map(|found| Arc::clone(&found.pixels))
    }
}
