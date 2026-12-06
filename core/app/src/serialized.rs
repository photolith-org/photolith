// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Serializable facade snapshots and handle-based frame descriptors.
//!
//! Pixel buffers are omitted from serialized frames; callers fetch them via [`Board::pixels`] using
//! [`TileHandle`].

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

/// Versioned serialized snapshot of a single board topic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Monotonic topic revision.
    pub version: u64,
    /// Tagged topic state payload.
    pub state: TopicState,
}

/// Tagged union of all topic state payloads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "topic", content = "state", rename_all = "kebab-case")]
pub enum TopicState {
    /// [`Topic::Documents`] payload.
    Documents(DocumentsState),
    /// [`Topic::View`] payload.
    View(ViewState),
    /// [`Topic::Jobs`] payload.
    Jobs(JobsState),
    /// [`Topic::Notices`] payload.
    Notices(NoticesState),
    /// [`Topic::Commands`] payload.
    Commands(CommandsState),
    /// [`Topic::Preferences`] payload.
    Preferences(PreferencesState),
    /// [`Topic::Layout`] payload.
    Layout(Box<LayoutState>),
    /// [`Topic::Appearance`] payload.
    Appearance(AppearanceState),
    /// [`Topic::Rejections`] payload.
    Rejections(RejectionsState),
    /// [`Topic::Menu`] payload.
    Menu(MenuState),
    /// [`Topic::Status`] payload.
    Status(StatusState),
    /// [`Topic::Tools`] payload.
    Tools(Box<ToolsState>),
}

/// Opaque reference to a cached screen tile's pixel buffer on [`Board`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TileHandle {
    /// Owning document ID.
    pub document: DocumentId,
    /// Grid ID.
    pub grid: u64,
    /// Tile column index.
    pub x: u32,
    /// Tile row index.
    pub y: u32,
    /// Tile pixel revision within `grid`.
    pub version: u64,
}

/// Serializable frame descriptor referencing pixel buffers by [`TileHandle`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameData {
    /// Current grid ID.
    pub grid: u64,
    /// Current-grid tiles drawn 1:1.
    pub tiles: Vec<TileData>,
    /// Low-resolution base fallback tiles stretched under `stale`.
    pub base: Vec<StaleData>,
    /// Previous-grid fallback tiles stretched oldest-first over `base`.
    pub stale: Vec<StaleData>,
    /// Canvas clipping bounds in viewport device pixels.
    pub canvas: AreaData,
    /// Optional blurred glass texture for translucent chrome backdrops.
    pub glass: Option<StaleData>,
    /// `true` when all visible tiles of `grid` are present.
    pub complete: bool,
}

/// Current-grid tile placement (pixels are row-major premultiplied RGBA8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileData {
    /// Pixel buffer handle.
    pub tile: TileHandle,
    /// Left edge in viewport device pixels.
    pub x: i32,
    /// Top edge in viewport device pixels.
    pub y: i32,
    /// Width in device pixels.
    pub width: u32,
    /// Height in device pixels.
    pub height: u32,
}

/// Viewport rectangle in device pixels.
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

/// Stretched fallback tile placement in viewport device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StaleData {
    /// Pixel buffer handle.
    pub tile: TileHandle,
    /// Source tile width in pixels.
    pub width: u32,
    /// Source tile height in pixels.
    pub height: u32,
    /// Target left edge in viewport device pixels.
    pub left: f64,
    /// Target top edge in viewport device pixels.
    pub top: f64,
    /// Target width in viewport device pixels.
    pub across: f64,
    /// Target height in viewport device pixels.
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
    /// Returns a cloned serializable [`Snapshot`] of `topic`.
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

    /// Returns the latest frame descriptor for `document` with tiles represented as handles.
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

    /// Resolves shared pixel bytes for `tile` if it is still referenced by the latest frame.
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
