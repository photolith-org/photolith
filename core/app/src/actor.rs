// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The single writer: one loop that takes inputs in order and is the only
//! code that changes the application's state.
//!
//! The loop does not own a thread. On a system with threads it is given one
//! and blocks there; a host without threads calls [`Actor::step`] whenever
//! it has time.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

use crate::panics::caught;
use crate::pool::Pool;
use crate::services::Clock;

/// The state the actor owns and the inputs that change it.
pub(crate) trait Machine {
    /// What the actor is sent.
    type Input: Send + 'static;

    /// Changes the state for one input. Must return quickly: anything slow
    /// is started here and done on the pool.
    fn handle(&mut self, input: Self::Input) -> Flow;

    /// A short name for `input`, for the log.
    fn label(input: &Self::Input) -> &'static str;

    /// Merges `later` into `earlier` when it supersedes it, as a second pan
    /// adds to the first. Returns `later` when the two must both be handled.
    fn merge(earlier: &mut Self::Input, later: Self::Input) -> Option<Self::Input>;

    /// Called once when [`Machine::handle`] panicked, with the panic's
    /// message. The state may be half changed and is not used again; this
    /// is the chance to tell the user.
    fn crashed(&mut self, panic: &str);
}

/// Whether the actor goes on after an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    /// Take the next input.
    Continue,
    /// The application is closing.
    Stop,
}

/// What one call of a stepped core's `step` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// There was nothing to do.
    Idle,
    /// Inputs were handled or a task was run; there may be more.
    Worked,
    /// The actor has stopped and will do nothing more.
    Stopped,
}

/// Why a command was not accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Too many inputs from outside are waiting already.
    Full,
    /// The actor has stopped.
    Stopped,
}

/// Where an input came from, which decides whether it counts against the
/// limit on waiting inputs.
enum Origin {
    Outside,
    Inside,
}

/// The way to send inputs to an actor.
pub(crate) struct Mailbox<I> {
    sender: Sender<(Origin, I)>,
    /// How many inputs from outside are waiting.
    waiting: Arc<AtomicUsize>,
    capacity: usize,
}

impl<I> Clone for Mailbox<I> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
            waiting: Arc::clone(&self.waiting),
            capacity: self.capacity,
        }
    }
}

impl<I> Mailbox<I> {
    /// Sends an input from outside the core. Never blocks: when the actor
    /// is behind by the mailbox's capacity the input is refused, so that
    /// nothing a user interface does can pile up without bound.
    pub(crate) fn offer(&self, input: I) -> Result<(), Refused> {
        let reserved = self
            .waiting
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |waiting| {
                (waiting < self.capacity).then_some(waiting + 1)
            });
        if reserved.is_err() {
            return Err(Refused::Full);
        }
        self.sender.send((Origin::Outside, input)).map_err(|_| {
            self.waiting.fetch_sub(1, Ordering::AcqRel);
            Refused::Stopped
        })
    }

    /// Sends an input from the core's own work. Always accepted, because a
    /// worker must never wait on the actor; if the actor has stopped the
    /// input has nowhere to go and is dropped.
    pub(crate) fn deliver(&self, input: I) {
        // An actor that has stopped needs no more inputs.
        let _ = self.sender.send((Origin::Inside, input));
    }
}

/// A machine with its inbox and the pool its slow work runs on.
pub(crate) struct Actor<M: Machine> {
    machine: M,
    inbox: Receiver<(Origin, M::Input)>,
    waiting: Arc<AtomicUsize>,
    pool: Arc<Pool>,
    clock: Arc<dyn Clock>,
    /// How many inputs took longer than the budget to handle.
    over_budget: u64,
    stopped: bool,
}

/// How long handling one input may take: well under the time of one display
/// refresh, so that one slow handler cannot hold up the inputs behind it
/// (`ARCHITECTURE.md`, section 13).
const HANDLER_BUDGET: Duration = Duration::from_millis(1);

impl<M: Machine> Actor<M> {
    /// An actor for the machine that `build` makes and the mailbox that
    /// reaches it. `build` gets a mailbox of its own, through which the
    /// machine's slow work reports back. At most `capacity` inputs from
    /// outside wait at a time. `clock` times the handling of each input in
    /// development builds.
    pub(crate) fn new(
        pool: Arc<Pool>,
        clock: Arc<dyn Clock>,
        capacity: usize,
        build: impl FnOnce(Mailbox<M::Input>) -> M,
    ) -> (Self, Mailbox<M::Input>) {
        let (sender, inbox) = mpsc::channel();
        let waiting = Arc::new(AtomicUsize::new(0));
        let mailbox = Mailbox {
            sender,
            waiting: Arc::clone(&waiting),
            capacity,
        };
        let machine = build(mailbox.clone());
        let actor = Self {
            machine,
            inbox,
            waiting,
            pool,
            clock,
            over_budget: 0,
            stopped: false,
        };
        (actor, mailbox)
    }

    /// Handles one input. A panic stops the actor for good.
    fn take(&mut self, input: M::Input) {
        let timed = cfg!(debug_assertions).then(|| (M::label(&input), self.clock.now()));
        let machine = &mut self.machine;
        match caught(|| machine.handle(input)) {
            Ok(Flow::Continue) => {}
            Ok(Flow::Stop) => self.stopped = true,
            Err(panic) => {
                self.stopped = true;
                if let Err(second) = caught(|| self.machine.crashed(&panic)) {
                    log::error!("reporting the panic `{panic}` panicked in turn: {second}");
                }
            }
        }
        if let Some((label, started)) = timed {
            let spent = self.clock.now().saturating_sub(started);
            if spent > HANDLER_BUDGET {
                self.over_budget += 1;
                log::warn!(
                    "handling `{label}` took {} µs, over the budget of {} µs",
                    spent.as_micros(),
                    HANDLER_BUDGET.as_micros()
                );
            }
        }
    }

    /// Takes `first` and everything else waiting from the inbox, merges what
    /// the machine says supersedes what came before, and handles the rest
    /// in order.
    fn take_waiting(&mut self, first: (Origin, M::Input)) {
        let mut batch = vec![first];
        // Every mailbox may be gone already; what was sent before still
        // counts, so the actor stops only after handling it.
        let mut disconnected = false;
        loop {
            match self.inbox.try_recv() {
                Ok(input) => batch.push(input),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        let mut merged: Vec<M::Input> = Vec::with_capacity(batch.len());
        for (origin, input) in batch {
            if matches!(origin, Origin::Outside) {
                self.waiting.fetch_sub(1, Ordering::AcqRel);
            }
            let rest = match merged.last_mut() {
                Some(earlier) => M::merge(earlier, input),
                None => Some(input),
            };
            merged.extend(rest);
        }
        for input in merged {
            if self.stopped {
                break;
            }
            self.take(input);
        }
        self.stopped |= disconnected;
    }

    /// Handles every input that is waiting, without blocking. When there was
    /// none and the pool has no threads, it runs one of the pool's tasks
    /// instead, so that a host that only ever calls this still gets the slow
    /// work done, in slices, and inputs always come first.
    pub(crate) fn step(&mut self) -> Step {
        if self.stopped {
            return Step::Stopped;
        }
        let mut worked = false;
        match self.inbox.try_recv() {
            Ok(first) => {
                self.take_waiting(first);
                worked = true;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.stopped = true,
        }
        if self.stopped {
            return Step::Stopped;
        }
        if !worked && !self.pool.has_threads() && self.pool.run_next() {
            worked = true;
        }
        if worked { Step::Worked } else { Step::Idle }
    }

    /// Handles inputs as they arrive until the machine stops or every
    /// mailbox is gone. Blocks the calling thread; for a pool with threads.
    pub(crate) fn run(mut self) {
        while !self.stopped {
            match self.inbox.recv() {
                Ok(first) => self.take_waiting(first),
                Err(_) => self.stopped = true,
            }
        }
    }

    /// How many inputs took longer than the budget to handle. Counted in
    /// development builds only.
    #[cfg(test)]
    pub(crate) const fn over_budget(&self) -> u64 {
        self.over_budget
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Arc, Mutex};
    use std::thread;

    use std::time::Duration;

    use super::{Actor, Flow, Machine, Mailbox, Refused, Step};
    use crate::pool::{Pool, Urgency};
    use crate::services::Clock;

    /// A machine that records its inputs and obeys three of them.
    struct Recorder {
        seen: Arc<Mutex<Vec<String>>>,
    }

    impl Machine for Recorder {
        type Input = &'static str;

        fn handle(&mut self, input: &'static str) -> Flow {
            self.seen.lock().unwrap().push(input.to_owned());
            match input {
                "quit" => Flow::Stop,
                "explode" => panic!("the state is gone"),
                _ => Flow::Continue,
            }
        }

        fn label(input: &&'static str) -> &'static str {
            input
        }

        /// A pan supersedes a pan right before it.
        fn merge(earlier: &mut &'static str, later: &'static str) -> Option<&'static str> {
            (*earlier != "pan" || later != "pan").then_some(later)
        }

        fn crashed(&mut self, panic: &str) {
            self.seen.lock().unwrap().push(format!("crashed: {panic}"));
        }
    }

    type Seen = Arc<Mutex<Vec<String>>>;

    /// A clock that moves on by a tenth of a millisecond each time it is
    /// read: every handler is well within its budget.
    #[derive(Default)]
    struct Ticking(Mutex<Duration>);

    impl Clock for Ticking {
        fn now(&self) -> Duration {
            let mut now = self.0.lock().unwrap();
            *now += Duration::from_micros(100);
            *now
        }
    }

    /// A clock that jumps two milliseconds every time it is read.
    struct Jumping(Mutex<Duration>);

    impl Clock for Jumping {
        fn now(&self) -> Duration {
            let mut now = self.0.lock().unwrap();
            *now += Duration::from_millis(2);
            *now
        }
    }

    fn recorder(
        threads: usize,
        capacity: usize,
    ) -> (Actor<Recorder>, Mailbox<&'static str>, Seen, Arc<Pool>) {
        let seen = Seen::default();
        let pool = Arc::new(Pool::new(threads, |_| {}));
        let machine = Recorder {
            seen: Arc::clone(&seen),
        };
        let (actor, mailbox) = Actor::new(
            Arc::clone(&pool),
            Arc::new(Ticking::default()),
            capacity,
            |_| machine,
        );
        (actor, mailbox, seen, pool)
    }

    fn seen(seen: &Seen) -> Vec<String> {
        seen.lock().unwrap().clone()
    }

    #[test]
    fn a_step_handles_everything_waiting_in_order() {
        let (mut actor, mailbox, record, _pool) = recorder(0, 8);
        assert_eq!(actor.step(), Step::Idle);

        mailbox.offer("open").unwrap();
        mailbox.deliver("decoded");
        mailbox.offer("zoom").unwrap();
        assert_eq!(actor.step(), Step::Worked);
        assert_eq!(seen(&record), ["open", "decoded", "zoom"]);
        assert_eq!(actor.step(), Step::Idle);
    }

    #[test]
    fn inputs_from_outside_are_refused_while_the_actor_is_behind() {
        let (mut actor, mailbox, record, _pool) = recorder(0, 2);
        assert_eq!(mailbox.offer("pan 1"), Ok(()));
        assert_eq!(mailbox.offer("pan 2"), Ok(()));
        assert_eq!(mailbox.offer("pan 3"), Err(Refused::Full));
        // The core's own inputs are never refused.
        mailbox.deliver("tile ready");

        actor.step();
        assert_eq!(seen(&record), ["pan 1", "pan 2", "tile ready"]);
        assert_eq!(mailbox.clone().offer("pan 4"), Ok(()));
    }

    #[test]
    fn a_pan_that_waits_behind_a_pan_is_merged_into_it() {
        let (mut actor, mailbox, record, _pool) = recorder(0, 8);
        for input in ["pan", "pan", "pan", "zoom", "pan", "pan"] {
            mailbox.offer(input).unwrap();
        }
        actor.step();
        assert_eq!(seen(&record), ["pan", "zoom", "pan"]);
        // The merged inputs no longer count against the capacity.
        for _ in 0..8 {
            mailbox.offer("zoom").unwrap();
        }
    }

    #[test]
    fn a_handler_over_its_budget_is_counted_in_development_builds() {
        let seen = Seen::default();
        let machine = Recorder {
            seen: Arc::clone(&seen),
        };
        let pool = Arc::new(Pool::new(0, |_| {}));
        let clock = Arc::new(Jumping(Mutex::new(Duration::ZERO)));
        let (mut actor, mailbox) = Actor::new(pool, clock, 8, |_| machine);
        mailbox.offer("zoom").unwrap();
        actor.step();
        assert_eq!(actor.over_budget(), u64::from(cfg!(debug_assertions)));

        let (mut quick, mailbox, _, _) = recorder(0, 8);
        mailbox.offer("zoom").unwrap();
        quick.step();
        assert_eq!(quick.over_budget(), 0);
    }

    #[test]
    fn the_actor_stops_when_its_machine_says_so() {
        let (mut actor, mailbox, record, _pool) = recorder(0, 8);
        mailbox.offer("quit").unwrap();
        mailbox.offer("too late").unwrap();
        assert_eq!(actor.step(), Step::Stopped);
        assert_eq!(seen(&record), ["quit"]);
        assert_eq!(actor.step(), Step::Stopped);

        drop(actor);
        assert_eq!(mailbox.offer("after the end"), Err(Refused::Stopped));
        mailbox.deliver("ignored");
    }

    #[test]
    fn a_panic_in_the_machine_is_reported_and_stops_the_actor() {
        let (mut actor, mailbox, record, _pool) = recorder(0, 8);
        mailbox.offer("explode").unwrap();
        mailbox.offer("never handled").unwrap();
        assert_eq!(actor.step(), Step::Stopped);
        assert_eq!(seen(&record), ["explode", "crashed: the state is gone"]);
    }

    #[test]
    fn a_stepped_actor_runs_the_pool_one_task_a_step_when_no_input_waits() {
        let (mut actor, mailbox, record, pool) = recorder(0, 8);
        for word in ["tile 1", "tile 2"] {
            let mailbox = mailbox.clone();
            pool.submit(Urgency::Interactive, move || mailbox.deliver(word));
        }
        // A step runs a task only when no input waits.
        assert_eq!(actor.step(), Step::Worked);
        assert_eq!(seen(&record), Vec::<String>::new());
        assert_eq!(actor.step(), Step::Worked);
        assert_eq!(seen(&record), ["tile 1"]);
        assert_eq!(actor.step(), Step::Worked);
        assert_eq!(seen(&record), ["tile 1"]);
        assert_eq!(actor.step(), Step::Worked);
        assert_eq!(seen(&record), ["tile 1", "tile 2"]);
        assert_eq!(actor.step(), Step::Idle);
    }

    #[test]
    fn on_its_own_thread_the_actor_runs_until_it_is_told_to_stop() {
        let (actor, mailbox, record, pool) = recorder(2, 8);
        let running = thread::spawn(move || actor.run());

        let (results, finished): (Sender<()>, _) = mpsc::channel();
        let from_worker = mailbox.clone();
        pool.submit(Urgency::Background, move || {
            from_worker.deliver("decoded");
            results.send(()).unwrap();
        });
        finished.recv().unwrap();
        mailbox.offer("quit").unwrap();
        running.join().unwrap();
        assert_eq!(seen(&record), ["decoded", "quit"]);
    }

    #[test]
    fn the_actor_ends_when_every_mailbox_is_gone() {
        let (actor, mailbox, record, _pool) = recorder(1, 8);
        let running = thread::spawn(move || actor.run());
        mailbox.offer("last").unwrap();
        drop(mailbox);
        running.join().unwrap();
        assert_eq!(seen(&record), ["last"]);
    }
}
