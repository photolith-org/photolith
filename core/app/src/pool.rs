// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Two-priority worker pool (`Interactive` before `Background`), supporting zero-thread stepping.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use crate::panics::caught;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Urgency {
    Interactive,
    Background,
}

type Task = Box<dyn FnOnce() + Send + 'static>;
type Report = Box<dyn Fn(String) + Send + Sync + 'static>;

#[derive(Default)]
struct Queues {
    interactive: VecDeque<Task>,
    background: VecDeque<Task>,
    background_running: usize,
    /// Leaves at least one worker free for interactive tasks when `threads >= 2`.
    background_limit: usize,
    closed: bool,
}

impl Queues {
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
    /// Tasks execute outside this lock, so a poisoned mutex still holds intact queues.
    fn queues(&self) -> MutexGuard<'_, Queues> {
        self.queues.lock().unwrap_or_else(PoisonError::into_inner)
    }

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
            // Wake another worker if a queued background task was throttled by `background_limit`.
            self.wake.notify_one();
        }
    }
}

/// Priority worker pool (`Interactive` before `Background`); `threads == 0` runs
/// synchronously via `run_next` for single-threaded hosts and stepped tests.
pub(crate) struct Pool {
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

impl Pool {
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

    pub(crate) fn submit(&self, urgency: Urgency, task: impl FnOnce() + Send + 'static) {
        let mut queues = self.shared.queues();
        match urgency {
            Urgency::Interactive => queues.interactive.push_back(Box::new(task)),
            Urgency::Background => queues.background.push_back(Box::new(task)),
        }
        drop(queues);
        self.shared.wake.notify_one();
    }

    pub(crate) fn has_threads(&self) -> bool {
        !self.workers.is_empty()
    }

    pub(crate) fn run_next(&self) -> bool {
        let Some((task, urgency)) = self.shared.queues().next() else {
            return false;
        };
        self.shared.run(task);
        self.shared.queues().finished(urgency);
        true
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.shared.queues().closed = true;
        self.shared.wake.notify_all();
        // Workers finish queued tasks and cannot panic because every task runs inside `caught`.
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};

    use super::{Pool, Urgency};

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
