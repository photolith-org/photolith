// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the published state is kept for anyone to read, each topic with a
//! version that grows with every change.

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
    StatusState, Topic, ViewState,
};

/// What changed on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// A topic has a new version.
    Topic(Topic),
    /// A document's view has a newer frame to draw.
    Frame(DocumentId),
}

/// Told of every change, on whichever thread made it. It must return
/// quickly and must not call back into the core.
pub type Signal = Arc<dyn Fn(Change) + Send + Sync>;

/// One version of a topic's state. Cloning shares the state.
#[derive(Debug)]
pub struct Published<T> {
    /// Grows by one with every change; 0 before the first.
    pub version: u64,
    /// The state.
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

/// A topic's slot. Writers replace the whole state, so a lock poisoned by a
/// panic elsewhere still holds a sound value.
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
        slot.state = Arc::new(state);
    }
}

/// The published state of the app.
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
            frames: RwLock::default(),
            signal,
        }
    }

    /// The open documents.
    #[must_use]
    pub fn documents(&self) -> Published<DocumentsState> {
        self.documents.read()
    }

    /// How each document is viewed.
    #[must_use]
    pub fn view(&self) -> Published<ViewState> {
        self.view.read()
    }

    /// The work in progress.
    #[must_use]
    pub fn jobs(&self) -> Published<JobsState> {
        self.jobs.read()
    }

    /// What the user must be told.
    #[must_use]
    pub fn notices(&self) -> Published<NoticesState> {
        self.notices.read()
    }

    /// The commands.
    #[must_use]
    pub fn commands(&self) -> Published<CommandsState> {
        self.commands.read()
    }

    /// The preferences.
    #[must_use]
    pub fn preferences(&self) -> Published<PreferencesState> {
        self.preferences.read()
    }

    /// Where everything is in the window.
    #[must_use]
    pub fn layout(&self) -> Published<LayoutState> {
        self.layout.read()
    }

    /// The look of the app.
    #[must_use]
    pub fn appearance(&self) -> Published<AppearanceState> {
        self.appearance.read()
    }

    /// The commands turned down most recently.
    #[must_use]
    pub fn rejections(&self) -> Published<RejectionsState> {
        self.rejections.read()
    }

    /// The menu and its shortcuts.
    #[must_use]
    pub fn menu(&self) -> Published<MenuState> {
        self.menu.read()
    }

    /// The status bar's texts.
    #[must_use]
    pub fn status(&self) -> Published<StatusState> {
        self.status.read()
    }

    /// The tool strip.
    #[must_use]
    pub fn tools(&self) -> Published<ToolsState> {
        self.tools.read()
    }

    /// The latest frame of a document's view, when one has been made.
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

    /// Replaces a document's frame, or removes it when there is none.
    pub(crate) fn publish_frame(&self, document: DocumentId, frame: Option<Frame>) {
        let mut frames = self.frames.write().unwrap_or_else(PoisonError::into_inner);
        match frame {
            Some(frame) => frames.insert(document, Arc::new(frame)),
            None => frames.remove(&document),
        };
        drop(frames);
        (self.signal)(Change::Frame(document));
    }
}
