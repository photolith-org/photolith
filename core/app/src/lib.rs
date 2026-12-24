// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Commands, view state, actor, jobs, settings and translations.

mod actor;
mod app;
mod appearance;
mod application;
mod board;
mod budget;
mod catalog;
mod command;
mod error;
mod input;
mod keymap;
mod layout;
mod logging;
pub mod memory;
mod menu;
mod open;
mod panics;
mod pool;
mod preferences;
mod serialized;
mod services;
mod settings;
mod text;
mod toolbox;
mod topics;
mod workspace;

pub use actor::{Refused, Step};
pub use app::{App, Setup, Stepper};
pub use appearance::{AppearanceState, Mode, TokenEntry, TokenValue};
pub use board::{Board, Change, Published, Signal};
pub use catalog::Catalog;
pub use command::{
    Command, Corner, Covered, Direction, DocumentId, Environment, FileToken, JobId, Position,
    StepSize, Ticket, Toward, TypedZoom, ZoomChange,
};
pub use error::Error;
pub use input::{
    InputEvent, KeyLayout, KeyPress, Modifiers, NamedKey, Phase, Pinch, Scroll, ScrollUnit,
};
pub use layout::{
    Around, Bounds, Chip, ColumnBounds, ColumnEntry, ColumnShape, Course, Design, DockSizes,
    DockWords, Flanks, Fold, GroupEntry, GroupShape, Holds, Landing, LayoutState, Mark, Panel,
    PanelEntry, Pointer, Region, RegionEntry, Resizable, Side, SizeChange, SizeRange, StageShape,
    TabGap, TabRow, Toggle, Want, Way, fit_tabs, share_length, tabs_width,
};
pub use logging::log_to;
pub use menu::{Ask, Chord, MenuEntry, MenuItem, MenuNode, MenuState};
pub use panics::log_panics;
pub use photolith_pixels::{Point, Rect};
pub use photolith_render::{
    Area, CheckerPattern, Filter, Frame, FrameState, GlassTile, GridId, Layer, LayerTile, Pixels,
    ScreenTile, ScreenTileCoord, TileKey, Viewport,
};
pub use preferences::PreferenceValue;
pub use serialized::{
    AreaData, CheckerData, FilterData, FrameData, FrameStateData, GlassData, LayerData, RectData,
    Snapshot, TileData, TileHandle, TopicState,
};
pub use services::{Clock, Files, LogSink, Place, Store, SystemClock};
pub use text::{Bytes, Message, Percent, Text};
pub use toolbox::{ControlEntry, Foot, SlotEntry, SwatchEntry, Tool, ToolEntry, ToolsState};
pub use topics::{
    ColorEntry, ColorLook, CommandEntry, CommandsState, DocumentEntry, DocumentsState, EmptyState,
    JobEntry, JobKind, JobState, JobsState, NoticeEntry, NoticeId, NoticesState,
    PreferenceCategory, PreferenceEntry, PreferenceRange, PreferencesState, Rejection,
    RejectionEntry, RejectionsState, ScrollSpan, StatusState, Topic, ViewEntry, ViewState,
    WorkEntry, ZoomEntry,
};
pub use workspace::{ColumnId, DockItem, DockPlace, Edge, GroupId, Lanes};
