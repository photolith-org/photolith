// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Starting the core and talking to it.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};

use crate::actor::{Actor, Mailbox, Refused, Step};
use crate::application::{Application, Input, Wiring};
use crate::board::{Board, Signal};

use crate::command::{Command, DocumentId, Environment, Ticket};
use crate::input::InputEvent;
use crate::menu::Chord;
use crate::pool::Pool;
use crate::services::{Clock, Files, Store};

/// How many commands may wait for the core before more are refused. Chosen
/// to absorb a burst of input events; nothing depends on the exact value.
const CAPACITY: usize = 256;

/// What the core needs from its host to start.
pub struct Setup {
    /// Access to the files the user chooses.
    pub files: Arc<dyn Files>,
    /// The app's own files: preferences, state.
    pub store: Arc<dyn Store>,
    /// A monotonic clock.
    pub clock: Arc<dyn Clock>,
    /// The machine's memory in bytes; the `memory.limit` preference takes
    /// its share of this.
    pub memory: u64,
    /// The user's settings at start; `environment.change` reports later
    /// changes.
    pub environment: Environment,
    /// Where the log is written, to tell the user after a failure.
    pub log: String,
    /// Told of every change to the published state.
    pub signal: Signal,
}

/// The running core. Dropping it stops the core.
pub struct App {
    mailbox: Mailbox<Input>,
    tickets: AtomicU64,
    board: Arc<Board>,
    actor: Option<JoinHandle<()>>,
}

/// Runs a core that has no threads of its own, a slice at a time.
pub struct Stepper {
    actor: Actor<Application>,
}

impl Stepper {
    /// Handles every command that is waiting and runs one piece of slow
    /// work. Never blocks.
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
    /// Starts the core on threads of its own: one for the actor and one
    /// fewer than the processor has for the workers, but at least two, so
    /// that one worker is always free for interactive work.
    #[must_use]
    pub fn start(setup: Setup) -> Self {
        let cores = thread::available_parallelism().map_or(2, NonZeroUsize::get);
        let (mut app, actor) = build(setup, cores.saturating_sub(1).max(2));
        app.actor = Some(thread::spawn(move || actor.run()));
        app
    }

    /// A core that runs only when its [`Stepper`] is stepped, for a host
    /// without threads and for tests that must be repeatable.
    #[must_use]
    pub fn stepped(setup: Setup) -> (Self, Stepper) {
        let (app, actor) = build(setup, 0);
        (app, Stepper { actor })
    }

    /// Hands `command` to the core. Never blocks. If the core turns it
    /// down, the rejection appears on the board under the returned ticket.
    ///
    /// # Errors
    ///
    /// Refused when the core is behind by many commands or has stopped.
    pub fn send(&self, command: Command) -> Result<Ticket, Refused> {
        let ticket = Ticket(self.tickets.fetch_add(1, Ordering::Relaxed));
        self.mailbox.offer(Input::Command { ticket, command })?;
        Ok(ticket)
    }

    /// Hands raw input on `document`'s view to the core, which decides what
    /// it means. Never blocks.
    ///
    /// # Errors
    ///
    /// Refused when the core is behind by many inputs or has stopped.
    pub fn input(&self, document: DocumentId, events: Vec<InputEvent>) -> Result<(), Refused> {
        self.mailbox.offer(Input::View { document, events })
    }

    /// Hands a key press to the core, which decides what it means. Not for
    /// keys typed into a text field, a menu or a dialog. Never blocks.
    ///
    /// # Errors
    ///
    /// Refused when the core is behind by many inputs or has stopped.
    pub fn key(&self, pressed: Chord) -> Result<(), Refused> {
        self.mailbox.offer(Input::Key(pressed))
    }

    /// The published state.
    #[must_use]
    pub fn board(&self) -> &Board {
        &self.board
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.mailbox.deliver(Input::Stop);
        if let Some(actor) = self.actor.take() {
            // The actor catches its own panics, so it ends normally.
            let _ = actor.join();
        }
    }
}
