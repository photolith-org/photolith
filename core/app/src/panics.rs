// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Panic catching at thread boundaries and panic hook installation.

use std::any::Any;
use std::backtrace::Backtrace;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Once;

pub(crate) fn caught<T>(work: impl FnOnce() -> T) -> Result<T, String> {
    panic::catch_unwind(AssertUnwindSafe(work)).map_err(|payload| message(payload.as_ref()))
}

fn message(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "a panic without a message".to_owned()
    }
}

/// Installs a one-time panic hook that logs panics with a forced backtrace before chaining the
/// previous hook.
pub fn log_panics() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let earlier = panic::take_hook();
        panic::set_hook(Box::new(move |panic| {
            log::error!("{panic}\n{}", Backtrace::force_capture());
            earlier(panic);
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::caught;

    #[test]
    fn work_that_finishes_returns_its_value() {
        assert_eq!(caught(|| 7), Ok(7));
    }

    #[test]
    fn a_panic_becomes_its_message() {
        let literal: Result<(), String> = caught(|| panic!("the tile vanished"));
        assert_eq!(literal, Err("the tile vanished".to_owned()));

        let tile = 3;
        let formatted: Result<(), String> = caught(|| panic!("tile {tile} vanished"));
        assert_eq!(formatted, Err("tile 3 vanished".to_owned()));

        let other: Result<(), String> = caught(|| std::panic::panic_any(42));
        assert_eq!(other, Err("a panic without a message".to_owned()));
    }
}
