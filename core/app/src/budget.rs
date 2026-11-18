// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The memory the app may use for documents, shared by the actor and the
//! jobs. Work reserves before it allocates, so a too-large image is refused
//! up front instead of running the system out of memory.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug)]
pub(crate) struct Budget {
    limit: AtomicU64,
    used: AtomicU64,
}

/// Memory held against the budget; given back on drop.
#[derive(Debug)]
pub(crate) struct Reservation {
    budget: Arc<Budget>,
    bytes: u64,
}

/// `percent` of `total` bytes.
pub(crate) fn share(total: u64, percent: u32) -> u64 {
    let share = u128::from(total) * u128::from(percent) / 100;
    u64::try_from(share).unwrap_or(u64::MAX)
}

impl Budget {
    pub(crate) fn new(limit: u64) -> Arc<Self> {
        Arc::new(Self {
            limit: AtomicU64::new(limit),
            used: AtomicU64::new(0),
        })
    }

    /// A lower limit refuses new work only; what's reserved stays.
    pub(crate) fn set_limit(&self, limit: u64) {
        self.limit.store(limit, Ordering::Release);
    }

    /// Bytes still free.
    #[cfg(test)]
    fn available(&self) -> u64 {
        let limit = self.limit.load(Ordering::Acquire);
        limit.saturating_sub(self.used.load(Ordering::Acquire))
    }

    /// Reserves `bytes`, or fails with what's available.
    pub(crate) fn reserve(self: &Arc<Self>, bytes: u64) -> Result<Reservation, u64> {
        let limit = self.limit.load(Ordering::Acquire);
        self.used
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |used| {
                used.checked_add(bytes).filter(|total| *total <= limit)
            })
            .map_err(|used| limit.saturating_sub(used))?;
        Ok(Reservation {
            budget: Arc::clone(self),
            bytes,
        })
    }
}

impl Reservation {
    /// Gives back all but `bytes`, once the peak has passed.
    pub(crate) fn shrink_to(&mut self, bytes: u64) {
        let freed = self.bytes.saturating_sub(bytes);
        self.budget.used.fetch_sub(freed, Ordering::AcqRel);
        self.bytes -= freed;
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.budget.used.fetch_sub(self.bytes, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::{Budget, share};

    #[test]
    fn a_reservation_counts_until_it_is_dropped() {
        let budget = Budget::new(100);
        let first = budget.reserve(60).unwrap();
        assert_eq!(budget.available(), 40);
        assert_eq!(budget.reserve(50).unwrap_err(), 40);
        drop(first);
        assert_eq!(budget.available(), 100);
        assert!(budget.reserve(100).is_ok());
    }

    #[test]
    fn shrinking_gives_back_the_rest() {
        let budget = Budget::new(100);
        let mut held = budget.reserve(80).unwrap();
        held.shrink_to(30);
        assert_eq!(budget.available(), 70);
        held.shrink_to(90);
        assert_eq!(budget.available(), 70);
        drop(held);
        assert_eq!(budget.available(), 100);
    }

    #[test]
    fn a_lower_limit_keeps_what_is_held() {
        let budget = Budget::new(100);
        let _held = budget.reserve(80).unwrap();
        budget.set_limit(50);
        assert_eq!(budget.available(), 0);
        assert_eq!(budget.reserve(1).unwrap_err(), 0);
    }

    #[test]
    fn a_share_is_rounded_down_and_never_overflows() {
        assert_eq!(share(1000, 75), 750);
        assert_eq!(share(999, 10), 99);
        assert_eq!(share(u64::MAX, 100), u64::MAX);
    }

    #[test]
    fn an_impossible_size_is_refused() {
        let budget = Budget::new(u64::MAX);
        let _held = budget.reserve(10).unwrap();
        assert_eq!(budget.reserve(u64::MAX).unwrap_err(), u64::MAX - 10);
    }
}
