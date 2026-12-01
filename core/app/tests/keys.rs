// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Keys pressed in the window, as a user interface hands them over.

#![expect(
    clippy::unwrap_used,
    reason = "the lint guards code that handles input; a test that panics has simply failed"
)]

use std::sync::Arc;

use photolith_app::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith_app::{App, Chord, Environment, Setup, Step, Stepper, Tool};

fn start() -> (App, Stepper) {
    App::stepped(Setup {
        files: Arc::new(MemoryFiles::default()),
        store: Arc::new(MemoryStore::default()),
        clock: Arc::new(ManualClock::default()),
        memory: 8 << 30,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(|_| {}),
    })
}

/// Presses `key` and gives the tool in use after it.
fn press(app: &App, stepper: &mut Stepper, key: &str, shift: bool, primary: bool) -> Option<Tool> {
    app.key(Chord {
        primary,
        shift,
        alt: false,
        key: key.to_owned(),
    })
    .unwrap();
    while stepper.step() == Step::Worked {}
    app.board().tools().state.active
}

#[test]
fn tool_keys_put_tools_in_use_and_nothing_else_does() {
    let (app, mut stepper) = start();
    let mut press = |key, shift, primary| press(&app, &mut stepper, key, shift, primary);
    assert_eq!(press("m", false, false), Some(Tool::RectangularMarquee));
    assert_eq!(press("M", true, false), Some(Tool::EllipticalMarquee));
    assert_eq!(press("v", false, true), Some(Tool::EllipticalMarquee));
    assert_eq!(press("F5", false, false), Some(Tool::EllipticalMarquee));
    assert_eq!(press("v", false, false), Some(Tool::Move));
    assert_eq!(press("m", false, false), Some(Tool::EllipticalMarquee));
    assert_eq!(app.board().rejections().version, 0);
}
