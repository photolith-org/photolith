// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Serializable facade snapshots and handle-based frame descriptors.
//!
//! Pixel buffers are omitted from serialized frames; callers fetch them via [`Board::pixels`] using
//! [`TileHandle`].

use std::num::NonZeroU32;

use photolith_pixels::Rect;
use photolith_render::{Area, Filter, Pixels, TileKey, Viewport};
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

/// [`Frame`](photolith_render::Frame) in serializable form, pixels by [`TileHandle`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameData {
    /// Layers, drawn back to front.
    pub layers: Vec<LayerData>,
    /// The device pixels whose centers fall on the canvas.
    pub canvas: RectData,
    /// The checkerboard under transparent tiles.
    pub checker: CheckerData,
    /// Tiles not listed now whose textures are kept.
    pub keep: Vec<TileHandle>,
    /// Tiles not in view whose textures are made ahead.
    pub ahead: Vec<AheadData>,
    /// Optional blurred glass texture for translucent chrome backdrops.
    pub glass: Option<GlassData>,
    /// The view is still.
    pub still: bool,
    /// Still, and every visible tile of the wanted grid is made.
    pub complete: bool,
}

/// A tile ahead of need (pixels are row-major RGBA8, premultiplied).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AheadData {
    /// Pixel buffer handle.
    pub tile: TileHandle,
    /// Texture width in pixels, gutter included.
    pub width: u32,
    /// Texture height in pixels, gutter included.
    pub height: u32,
    /// Every pixel is fully opaque.
    pub opaque: bool,
}

/// One grid's tiles, drawn with one filter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayerData {
    /// Grid ID.
    pub grid: u64,
    /// How the tiles are sampled.
    pub filter: FilterData,
    /// The tiles, nearest where the eye is first.
    pub tiles: Vec<TileData>,
}

/// How a layer's tiles are sampled (see [`photolith_render::Filter`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FilterData {
    /// 1:1 at whole device pixels.
    Exact,
    /// The tile pixel nearest each device pixel's center.
    Nearest,
    /// Linear between tile pixels.
    Linear,
    /// Linear within and between mipmap levels.
    Trilinear,
}

impl From<Filter> for FilterData {
    fn from(filter: Filter) -> Self {
        match filter {
            Filter::Exact => Self::Exact,
            Filter::Nearest => Self::Nearest,
            Filter::Linear => Self::Linear,
            Filter::Trilinear => Self::Trilinear,
        }
    }
}

/// A tile of a layer (pixels are row-major RGBA8, premultiplied).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TileData {
    /// Pixel buffer handle.
    pub tile: TileHandle,
    /// Texture width in pixels, gutter included.
    pub width: u32,
    /// Texture height in pixels, gutter included.
    pub height: u32,
    /// Every pixel is fully opaque.
    pub opaque: bool,
    /// The device pixels the tile alone covers.
    pub clip: RectData,
    /// Where the whole texture lies, in device pixels.
    pub dest: AreaData,
}

/// Whole-pixel rectangle `[left, right) x [top, bottom)` in viewport device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RectData {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Right edge, past the last pixel.
    pub right: i32,
    /// Bottom edge, past the last pixel.
    pub bottom: i32,
}

impl From<Rect<Viewport>> for RectData {
    fn from(rect: Rect<Viewport>) -> Self {
        Self {
            left: rect.left(),
            top: rect.top(),
            right: rect.right(),
            bottom: rect.bottom(),
        }
    }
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

impl From<Area> for AreaData {
    fn from(area: Area) -> Self {
        Self {
            left: area.x,
            top: area.y,
            across: area.width,
            down: area.height,
        }
    }
}

/// The transparency checkerboard (see [`photolith_render::CheckerPattern`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckerData {
    /// Light square sRGB color.
    pub light: [u8; 3],
    /// Dark square sRGB color.
    pub dark: [u8; 3],
    /// Square edge length in device pixels.
    pub square: NonZeroU32,
    /// Left edge of a light square, in viewport device pixels.
    pub left: i32,
    /// Top edge of a light square, in viewport device pixels.
    pub top: i32,
}

/// The stretched glass texture behind translucent chrome.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlassData {
    /// Pixel buffer handle.
    pub tile: TileHandle,
    /// Texture width in pixels.
    pub width: u32,
    /// Texture height in pixels.
    pub height: u32,
    /// Where it lies, its blur margin included.
    pub area: AreaData,
}

/// The handle of `document`'s tile `key`.
fn handle(document: DocumentId, key: TileKey) -> TileHandle {
    TileHandle {
        document,
        grid: key.grid.0,
        x: key.coord.x,
        y: key.coord.y,
        version: key.version,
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
        let named = |key: TileKey| handle(document, key);
        let layers = frame
            .layers
            .iter()
            .map(|layer| LayerData {
                grid: layer.grid.0,
                filter: layer.filter.into(),
                tiles: layer
                    .tiles
                    .iter()
                    .map(|tile| TileData {
                        tile: named(tile.key),
                        width: tile.tile.width,
                        height: tile.tile.height,
                        opaque: tile.tile.opaque,
                        clip: tile.clip.into(),
                        dest: tile.dest.into(),
                    })
                    .collect(),
            })
            .collect();
        let checker = frame.checker;
        Some(FrameData {
            layers,
            canvas: frame.canvas.into(),
            checker: CheckerData {
                light: checker.light,
                dark: checker.dark,
                square: checker.square,
                left: checker.origin.x,
                top: checker.origin.y,
            },
            keep: frame.keep.iter().copied().map(named).collect(),
            ahead: frame
                .ahead
                .iter()
                .map(|ahead| AheadData {
                    tile: named(ahead.key),
                    width: ahead.tile.width,
                    height: ahead.tile.height,
                    opaque: ahead.tile.opaque,
                })
                .collect(),
            glass: frame.glass.as_ref().map(|glass| GlassData {
                tile: named(glass.key),
                width: glass.tile.width,
                height: glass.tile.height,
                area: glass.area.into(),
            }),
            still: frame.still,
            complete: frame.complete,
        })
    }

    /// Resolves shared pixel bytes for `tile` if it is still referenced by the latest frame.
    #[must_use]
    pub fn pixels(&self, tile: &TileHandle) -> Option<Pixels> {
        let frame = self.frame(tile.document)?;
        let listed = frame
            .layers
            .iter()
            .flat_map(|layer| layer.tiles.iter().map(|listed| (listed.key, &listed.tile)));
        let ahead = frame.ahead.iter().map(|ahead| (ahead.key, &ahead.tile));
        let glass = frame.glass.iter().map(|glass| (glass.key, &glass.tile));
        listed
            .chain(ahead)
            .chain(glass)
            .find(|&(key, _)| handle(tile.document, key) == *tile)
            .map(|(_, found)| found.pixels.clone())
    }
}
