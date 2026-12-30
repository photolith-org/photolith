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
    Command, Corner, Direction, DocumentId, Environment, FileToken, JobId, Position, StepSize,
    Ticket, Toward, TypedZoom, ZoomChange,
};
pub use error::Error;
pub use input::{
    InputEvent, KeyLayout, KeyPress, Modifiers, NamedKey, Phase, Pinch, Scroll, ScrollUnit,
};
pub use layout::{
    Bounds, ColumnEntry, ColumnShape, DockShape, DockWords, Flanks, Fold, GroupEntry, GroupShape,
    Holds, Landing, LayoutState, Mark, Panel, PanelEntry, Pointer, TabGap, TabRow, Turn, turns,
};
pub use logging::log_to;
pub use menu::{Ask, Chord, Key, MenuEntry, MenuItem, MenuNode, MenuState};
pub use panics::log_panics;
pub use photolith_pixels::{Point, Rect};
pub use photolith_render::{
    Area, CheckerPattern, Filter, Frame, FrameState, GridId, Layer, LayerTile, Pixels, ScreenTile,
    ScreenTileCoord, TileKey, Viewport,
};
pub use preferences::PreferenceValue;
pub use serialized::{
    AreaData, CheckerData, FilterData, FrameData, FrameStateData, LayerData, RectData, Snapshot,
    TileData, TileHandle, TopicState,
};
pub use services::{Clock, Files, LogSink, Place, Store, SystemClock};
pub use text::{Bytes, Message, Percent, Text};
pub use toolbox::{ControlEntry, SlotEntry, SwatchEntry, Tool, ToolColors, ToolEntry, ToolsState};
pub use topics::{
    AboutInfo, ColorEntry, ColorLook, CommandEntry, CommandsState, DEFAULT_WINDOW_HEIGHT,
    DEFAULT_WINDOW_WIDTH, DocumentEntry, DocumentsState, EmptyState, FilesToOpen, JobEntry,
    JobKind, JobState, JobsState, NoticeEntry, NoticeId, NoticeKind, NoticesState, OpenedType,
    PreferenceCategory, PreferenceEntry, PreferenceRange, PreferencesFound, PreferencesSearch,
    PreferencesState, Rejection, RejectionEntry, RejectionsState, ScrollSpan, StatusState, Topic,
    ViewEntry, ViewState, WindowColors, WindowGeometry, WindowState, WorkEntry, ZoomEntry,
};
pub use workspace::{ColumnId, DockItem, DockPlace, Edge, GroupId, Lanes};
