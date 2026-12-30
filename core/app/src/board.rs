// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Versioned state board published by the actor for lock-light UI reads.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use photolith_render::Frame;

use crate::appearance::AppearanceState;
use crate::command::DocumentId;
use crate::layout::LayoutState;
use crate::menu::MenuState;
use crate::toolbox::ToolsState;
use crate::topics::{
    CommandsState, DocumentsState, JobsState, NoticesState, PreferencesState, RejectionsState,
    StatusState, Topic, ViewState, WindowState,
};

/// Change notification delivered through [`Signal`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// A topic snapshot was replaced.
    Topic(Topic),
    /// A document's display frame was updated or removed.
    Frame(DocumentId),
}

/// Callback notified on state updates from the publishing thread.
/// Must return quickly and must not re-enter the core.
pub type Signal = Arc<dyn Fn(Change) + Send + Sync>;

/// Versioned snapshot of a single topic; cloning shares the `Arc`.
#[derive(Debug)]
pub struct Published<T> {
    /// Monotonic revision starting at `0` before the first publish.
    pub version: u64,
    /// Immutable topic payload.
    pub state: Arc<T>,
}

impl<T> Clone for Published<T> {
    fn clone(&self) -> Self {
        Self {
            version: self.version,
            state: Arc::clone(&self.state),
        }
    }
}

impl<T: Default> Default for Published<T> {
    fn default() -> Self {
        Self {
            version: 0,
            state: Arc::default(),
        }
    }
}

/// Writes replace the entire Arc, so recovering a poisoned lock still reads a consistent snapshot.
#[derive(Default)]
struct Slot<T>(RwLock<Published<T>>);

impl<T> Slot<T> {
    fn read(&self) -> Published<T> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn write(&self, state: T) {
        let mut slot = self.0.write().unwrap_or_else(PoisonError::into_inner);
        slot.version += 1;
        let old = std::mem::replace(&mut slot.state, Arc::new(state));
        // freed outside the lock, so readers never wait on it
        drop(slot);
        drop(old);
    }
}

/// Published read-only application state across all topics and document frames.
pub struct Board {
    documents: Slot<DocumentsState>,
    view: Slot<ViewState>,
    jobs: Slot<JobsState>,
    notices: Slot<NoticesState>,
    commands: Slot<CommandsState>,
    preferences: Slot<PreferencesState>,
    layout: Slot<LayoutState>,
    appearance: Slot<AppearanceState>,
    rejections: Slot<RejectionsState>,
    menu: Slot<MenuState>,
    status: Slot<StatusState>,
    tools: Slot<ToolsState>,
    window: Slot<WindowState>,
    frames: RwLock<HashMap<DocumentId, Arc<Frame>>>,
    signal: Signal,
}

impl Board {
    pub(crate) fn new(signal: Signal) -> Self {
        Self {
            documents: Slot::default(),
            view: Slot::default(),
            jobs: Slot::default(),
            notices: Slot::default(),
            commands: Slot::default(),
            preferences: Slot::default(),
            layout: Slot::default(),
            appearance: Slot::default(),
            rejections: Slot::default(),
            menu: Slot::default(),
            status: Slot::default(),
            tools: Slot::default(),
            window: Slot::default(),
            frames: RwLock::default(),
            signal,
        }
    }

    /// The documents, and the one in front.
    #[must_use]
    pub fn documents(&self) -> Published<DocumentsState> {
        self.documents.read()
    }

    /// Per-document viewport state (zoom and scroll spans).
    #[must_use]
    pub fn view(&self) -> Published<ViewState> {
        self.view.read()
    }

    /// Active and recent background jobs.
    #[must_use]
    pub fn jobs(&self) -> Published<JobsState> {
        self.jobs.read()
    }

    /// User-facing notices and errors.
    #[must_use]
    pub fn notices(&self) -> Published<NoticesState> {
        self.notices.read()
    }

    /// Command registry and availability.
    #[must_use]
    pub fn commands(&self) -> Published<CommandsState> {
        self.commands.read()
    }

    /// Current preference values and schema metadata.
    #[must_use]
    pub fn preferences(&self) -> Published<PreferencesState> {
        self.preferences.read()
    }

    /// Workspace layout, docks, columns, and panels.
    #[must_use]
    pub fn layout(&self) -> Published<LayoutState> {
        self.layout.read()
    }

    /// Active theme, mode, and resolved design tokens.
    #[must_use]
    pub fn appearance(&self) -> Published<AppearanceState> {
        self.appearance.read()
    }

    /// Recent rejected commands by ticket.
    #[must_use]
    pub fn rejections(&self) -> Published<RejectionsState> {
        self.rejections.read()
    }

    /// Application menu tree and keyboard shortcuts.
    #[must_use]
    pub fn menu(&self) -> Published<MenuState> {
        self.menu.read()
    }

    /// The zoom and the size of the document in front.
    #[must_use]
    pub fn status(&self) -> Published<StatusState> {
        self.status.read()
    }

    /// Toolbox slots, active tool, and color swatches.
    #[must_use]
    pub fn tools(&self) -> Published<ToolsState> {
        self.tools.read()
    }

    /// The window's size, and what the page about the app says.
    #[must_use]
    pub fn window(&self) -> Published<WindowState> {
        self.window.read()
    }

    /// Latest rendered [`Frame`] for `document`, if available.
    #[must_use]
    pub fn frame(&self, document: DocumentId) -> Option<Arc<Frame>> {
        let frames = self.frames.read().unwrap_or_else(PoisonError::into_inner);
        frames.get(&document).cloned()
    }

    pub(crate) fn publish_documents(&self, state: DocumentsState) {
        self.documents.write(state);
        (self.signal)(Change::Topic(Topic::Documents));
    }

    pub(crate) fn publish_view(&self, state: ViewState) {
        self.view.write(state);
        (self.signal)(Change::Topic(Topic::View));
    }

    pub(crate) fn publish_jobs(&self, state: JobsState) {
        self.jobs.write(state);
        (self.signal)(Change::Topic(Topic::Jobs));
    }

    pub(crate) fn publish_notices(&self, state: NoticesState) {
        self.notices.write(state);
        (self.signal)(Change::Topic(Topic::Notices));
    }

    pub(crate) fn publish_commands(&self, state: CommandsState) {
        self.commands.write(state);
        (self.signal)(Change::Topic(Topic::Commands));
    }

    pub(crate) fn publish_preferences(&self, state: PreferencesState) {
        self.preferences.write(state);
        (self.signal)(Change::Topic(Topic::Preferences));
    }

    pub(crate) fn publish_layout(&self, state: LayoutState) {
        self.layout.write(state);
        (self.signal)(Change::Topic(Topic::Layout));
    }

    pub(crate) fn publish_appearance(&self, state: AppearanceState) {
        self.appearance.write(state);
        (self.signal)(Change::Topic(Topic::Appearance));
    }

    pub(crate) fn publish_rejections(&self, state: RejectionsState) {
        self.rejections.write(state);
        (self.signal)(Change::Topic(Topic::Rejections));
    }

    pub(crate) fn publish_menu(&self, state: MenuState) {
        self.menu.write(state);
        (self.signal)(Change::Topic(Topic::Menu));
    }

    pub(crate) fn publish_status(&self, state: StatusState) {
        self.status.write(state);
        (self.signal)(Change::Topic(Topic::Status));
    }

    pub(crate) fn publish_tools(&self, state: ToolsState) {
        self.tools.write(state);
        (self.signal)(Change::Topic(Topic::Tools));
    }

    pub(crate) fn publish_window(&self, state: WindowState) {
        self.window.write(state);
        (self.signal)(Change::Topic(Topic::Window));
    }

    pub(crate) fn publish_frame(&self, document: DocumentId, frame: Option<Frame>) {
        let mut frames = self.frames.write().unwrap_or_else(PoisonError::into_inner);
        let old = match frame {
            Some(frame) => frames.insert(document, Arc::new(frame)),
            None => frames.remove(&document),
        };
        // freed outside the lock, so readers never wait on it
        drop(frames);
        drop(old);
        (self.signal)(Change::Frame(document));
    }
}
