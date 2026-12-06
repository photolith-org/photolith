// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Core lifecycle and entry points ([`App`], [`Setup`], [`Stepper`]).

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};

use crate::actor::{Actor, Mailbox, Refused, Step};
use crate::application::{Application, Input, Wiring};
use crate::board::{Board, Signal};

use crate::command::{Command, DocumentId, Environment, Ticket};
use crate::input::{InputEvent, KeyPress};
use crate::pool::Pool;
use crate::services::{Clock, Files, Store};

/// Queued external inputs before more are refused. Chosen to absorb input bursts;
/// nothing depends on the exact value.
const CAPACITY: usize = 256;

/// Host services and startup parameters required to initialize [`App`].
pub struct Setup {
    /// User document file access.
    pub files: Arc<dyn Files>,
    /// Application config/state/cache storage.
    pub store: Arc<dyn Store>,
    /// Monotonic clock.
    pub clock: Arc<dyn Clock>,
    /// Total system RAM in bytes, scaled by `memory.limit`.
    pub memory: u64,
    /// Initial platform environment; updates arrive via [`Command::EnvironmentChange`].
    pub environment: Environment,
    /// Log file path shown to the user on defect notices.
    pub log: String,
    /// Notification callback invoked on published state changes.
    pub signal: Signal,
}

/// Running core handle; dropping stops the actor and joins its thread.
pub struct App {
    mailbox: Mailbox<Input>,
    tickets: AtomicU64,
    board: Arc<Board>,
    actor: Option<JoinHandle<()>>,
}

/// Cooperative driver for a single-threaded [`App::stepped`] instance.
pub struct Stepper {
    actor: Actor<Application>,
}

impl Stepper {
    /// Processes all pending inputs and, if idle, runs one worker task without blocking.
    pub fn step(&mut self) -> Step {
        self.actor.step()
    }
}

fn build(setup: Setup, threads: usize) -> (App, Actor<Application>) {
    let report = |panic: String| log::error!("a job failed: {panic}");
    let pool = Arc::new(Pool::new(threads, report));
    let board = Arc::new(Board::new(Arc::clone(&setup.signal)));
    let clock = Arc::clone(&setup.clock);

    let shared = Arc::clone(&board);
    let (actor, mailbox) = Actor::new(Arc::clone(&pool), clock, CAPACITY, |mailbox| {
        let wiring = Wiring {
            board: shared,
            pool,
            mailbox,
        };
        Application::new(wiring, setup)
    });
    let app = App {
        mailbox,
        tickets: AtomicU64::new(1),
        board,
        actor: None,
    };
    (app, actor)
}

impl App {
    /// Starts the core with an actor thread and a worker pool (`max(cores - 1, 2)` threads).
    #[must_use]
    pub fn start(setup: Setup) -> Self {
        let cores = thread::available_parallelism().map_or(2, NonZeroUsize::get);
        let (mut app, actor) = build(setup, cores.saturating_sub(1).max(2));
        app.actor = Some(thread::spawn(move || actor.run()));
        app
    }

    /// Creates a threadless core driven deterministically via [`Stepper`].
    #[must_use]
    pub fn stepped(setup: Setup) -> (Self, Stepper) {
        let (app, actor) = build(setup, 0);
        (app, Stepper { actor })
    }

    /// Enqueues `command` without blocking. Rejections publish on the rejections topic by ticket.
    ///
    /// # Errors
    ///
    /// Returns [`Refused::Full`] if the mailbox is saturated, or [`Refused::Stopped`] after shutdown.
    pub fn send(&self, command: Command) -> Result<Ticket, Refused> {
        let ticket = Ticket(self.tickets.fetch_add(1, Ordering::Relaxed));
        self.mailbox.offer(Input::Command { ticket, command })?;
        Ok(ticket)
    }

    /// Enqueues raw viewport input events for `document` without blocking.
    ///
    /// # Errors
    ///
    /// Returns [`Refused::Full`] if the mailbox is saturated, or [`Refused::Stopped`] after shutdown.
    pub fn input(&self, document: DocumentId, events: Vec<InputEvent>) -> Result<(), Refused> {
        self.mailbox.offer(Input::View { document, events })
    }

    /// Enqueues a non-widget key press without blocking.
    ///
    /// # Errors
    ///
    /// Returns [`Refused::Full`] if the mailbox is saturated, or [`Refused::Stopped`] after shutdown.
    pub fn key(&self, pressed: KeyPress) -> Result<(), Refused> {
        self.mailbox.offer(Input::Key(pressed))
    }

    /// Shared read-only view of all published state topics and frames.
    #[must_use]
    pub fn board(&self) -> &Board {
        &self.board
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.mailbox.deliver(Input::Stop);
        if let Some(actor) = self.actor.take() {
            // the actor catches its own panics, so it ends normally
            let _ = actor.join();
        }
    }
}
