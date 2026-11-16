// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The workers that do everything slow, away from the actor and the user
//! interface.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use crate::panics::caught;

/// How soon a task is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Urgency {
    /// The user is waiting for it: what is on screen, the gesture in
    /// progress.
    Interactive,
    /// It can wait for everything interactive: opening, saving, reduced
    /// copies, thumbnails.
    Background,
}

type Task = Box<dyn FnOnce() + Send + 'static>;

/// Called with the message of a task's panic.
type Report = Box<dyn Fn(String) + Send + Sync + 'static>;

#[derive(Default)]
struct Queues {
    interactive: VecDeque<Task>,
    background: VecDeque<Task>,
    /// Background tasks running now.
    background_running: usize,
    /// How many background tasks may run at once. One worker less than the
    /// pool has, when it has two or more, so that interactive work never
    /// waits for a long background task to end.
    background_limit: usize,
    closed: bool,
}

impl Queues {
    /// The most urgent task that may start now, and whether it is
    /// background work.
    fn next(&mut self) -> Option<(Task, Urgency)> {
        if let Some(task) = self.interactive.pop_front() {
            return Some((task, Urgency::Interactive));
        }
        if self.background_running >= self.background_limit {
            return None;
        }
        let task = self.background.pop_front()?;
        self.background_running += 1;
        Some((task, Urgency::Background))
    }

    fn finished(&mut self, urgency: Urgency) {
        if urgency == Urgency::Background {
            self.background_running -= 1;
        }
    }
}

struct Shared {
    queues: Mutex<Queues>,
    wake: Condvar,
    report: Report,
}

impl Shared {
    /// The queues. A task never runs while they are locked, so a panic
    /// cannot leave them half changed, and a poisoned lock is still sound.
    fn queues(&self) -> MutexGuard<'_, Queues> {
        self.queues.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `task`. A panic fails that task alone: it is reported and the
    /// worker goes on.
    fn run(&self, task: Task) {
        if let Err(panic) = caught(task) {
            (self.report)(panic);
        }
    }

    fn work(&self) {
        loop {
            let mut queues = self.queues();
            let (task, urgency) = loop {
                if let Some(next) = queues.next() {
                    break next;
                }
                if queues.closed {
                    return;
                }
                queues = self
                    .wake
                    .wait(queues)
                    .unwrap_or_else(PoisonError::into_inner);
            };
            drop(queues);
            self.run(task);
            self.queues().finished(urgency);
            // A background task may wait for the place this one held.
            self.wake.notify_one();
        }
    }
}

/// A fixed set of worker threads with two queues. Interactive tasks are
/// always taken before background ones.
///
/// A pool may have no threads at all, for a host without them: its tasks
/// then run one at a time when the host calls [`Pool::run_next`].
pub(crate) struct Pool {
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

impl Pool {
    /// A pool of `threads` workers. `report` is called, on the worker's
    /// thread, with the message of any panic in a task.
    pub(crate) fn new(threads: usize, report: impl Fn(String) + Send + Sync + 'static) -> Self {
        let queues = Queues {
            background_limit: threads.saturating_sub(1).max(1),
            ..Queues::default()
        };
        let shared = Arc::new(Shared {
            queues: Mutex::new(queues),
            wake: Condvar::new(),
            report: Box::new(report),
        });
        let workers = (0..threads)
            .map(|_| {
                let shared = Arc::clone(&shared);
                thread::spawn(move || shared.work())
            })
            .collect();
        Self { shared, workers }
    }

    /// Queues `task`. It runs on a worker as soon as one is free and nothing
    /// more urgent waits.
    pub(crate) fn submit(&self, urgency: Urgency, task: impl FnOnce() + Send + 'static) {
        let mut queues = self.shared.queues();
        match urgency {
            Urgency::Interactive => queues.interactive.push_back(Box::new(task)),
            Urgency::Background => queues.background.push_back(Box::new(task)),
        }
        drop(queues);
        self.shared.wake.notify_one();
    }

    /// Whether the pool has threads of its own.
    pub(crate) fn has_threads(&self) -> bool {
        !self.workers.is_empty()
    }

    /// Runs the most urgent waiting task on the calling thread. Returns
    /// whether there was one.
    pub(crate) fn run_next(&self) -> bool {
        let Some((task, urgency)) = self.shared.queues().next() else {
            return false;
        };
        self.shared.run(task);
        self.shared.queues().finished(urgency);
        true
    }
}

/// Dropping the pool lets the workers finish what is queued and waits for
/// them.
impl Drop for Pool {
    fn drop(&mut self) {
        self.shared.queues().closed = true;
        self.shared.wake.notify_all();
        for worker in self.workers.drain(..) {
            // A worker cannot panic: every task runs inside `caught`.
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};

    use super::{Pool, Urgency};

    /// A pool without threads that records what its tasks and its panics
    /// say.
    fn stepped() -> (Pool, Arc<Mutex<Vec<String>>>) {
        let said = Arc::new(Mutex::new(Vec::new()));
        let reports = Arc::clone(&said);
        let pool = Pool::new(0, move |panic| {
            reports.lock().unwrap().push(format!("panic: {panic}"));
        });
        (pool, said)
    }

    fn say(said: &Arc<Mutex<Vec<String>>>, word: &'static str) -> impl FnOnce() + Send + 'static {
        let said = Arc::clone(said);
        move || said.lock().unwrap().push(word.to_owned())
    }

    #[test]
    fn interactive_tasks_run_before_background_ones_each_in_order() {
        let (pool, said) = stepped();
        pool.submit(Urgency::Background, say(&said, "save"));
        pool.submit(Urgency::Interactive, say(&said, "tile 1"));
        pool.submit(Urgency::Background, say(&said, "thumbnail"));
        pool.submit(Urgency::Interactive, say(&said, "tile 2"));

        while pool.run_next() {}
        assert_eq!(
            *said.lock().unwrap(),
            ["tile 1", "tile 2", "save", "thumbnail"]
        );
        assert!(!pool.run_next());
    }

    #[test]
    fn a_panic_fails_its_task_alone_and_is_reported() {
        let (pool, said) = stepped();
        pool.submit(Urgency::Interactive, || panic!("bad tile"));
        pool.submit(Urgency::Interactive, say(&said, "next tile"));

        while pool.run_next() {}
        assert_eq!(*said.lock().unwrap(), ["panic: bad tile", "next tile"]);
    }

    #[test]
    fn threads_run_what_is_submitted_and_survive_a_panic() {
        let (reports, reported) = mpsc::channel();
        let pool = Pool::new(2, move |panic| reports.send(panic).unwrap());
        assert!(pool.has_threads());

        let (results, finished) = mpsc::channel();
        pool.submit(Urgency::Background, || panic!("bad save"));
        for number in 0..20 {
            let results = results.clone();
            pool.submit(Urgency::Interactive, move || results.send(number).unwrap());
        }
        let mut numbers: Vec<i32> = (0..20).map(|_| finished.recv().unwrap()).collect();
        numbers.sort_unstable();
        assert_eq!(numbers, (0..20).collect::<Vec<_>>());
        assert_eq!(reported.recv().unwrap(), "bad save");
    }

    #[test]
    fn one_worker_stays_free_for_interactive_work() {
        let (release, released) = mpsc::channel::<()>();
        let released = Arc::new(Mutex::new(released));
        let pool = Pool::new(2, |_| {});
        // Two long background tasks: only one may run, the other waits.
        for _ in 0..2 {
            let released = Arc::clone(&released);
            pool.submit(Urgency::Background, move || {
                released.lock().unwrap().recv().unwrap();
            });
        }
        let (results, finished) = mpsc::channel();
        pool.submit(Urgency::Interactive, move || results.send("tile").unwrap());
        let waited = finished.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(waited, Ok("tile"));
        release.send(()).unwrap();
        release.send(()).unwrap();
    }

    #[test]
    fn dropping_the_pool_finishes_what_is_queued() {
        let (results, finished) = mpsc::channel();
        let pool = Pool::new(1, |_| {});
        for number in 0..50 {
            let results = results.clone();
            pool.submit(Urgency::Background, move || results.send(number).unwrap());
        }
        drop(pool);
        assert_eq!(finished.try_iter().count(), 50);
    }
}
