// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Preference command, publishing, and persistence tests.

#![expect(clippy::unwrap_used, reason = "a panic fails the test")]

use std::sync::Arc;

use photolith_app::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith_app::{
    App, ColorLook, Command, Environment, Place, PreferenceRange, PreferenceValue, Setup, Step,
    Stepper, Store,
};

fn start(store: &Arc<MemoryStore>) -> (App, Stepper) {
    App::stepped(Setup {
        files: Arc::new(MemoryFiles::default()),
        store: Arc::clone(store) as _,
        clock: Arc::new(ManualClock::default()),
        memory: 8 << 30,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(|_| {}),
    })
}

fn settle(stepper: &mut Stepper) {
    while stepper.step() == Step::Worked {}
}

fn set(app: &App, key: &str, value: PreferenceValue) {
    app.send(Command::PreferenceSet {
        key: key.to_owned(),
        value,
    })
    .unwrap();
}

fn stored(store: &MemoryStore) -> Option<String> {
    let bytes = store.read(Place::Config, "settings.toml").unwrap()?;
    Some(String::from_utf8(bytes).unwrap())
}

fn value(app: &App, key: &str) -> PreferenceValue {
    let state = app.board().preferences().state;
    let entry = state.entries().find(|entry| entry.key == key);
    entry.unwrap().value.clone()
}

fn accent(app: &App, id: &str) -> ColorLook {
    let state = app.board().preferences().state;
    let entry = state
        .entries()
        .find(|entry| entry.key == "appearance.accent");
    let PreferenceRange::Color { colors } = &entry.unwrap().range else {
        panic!("the accent is one of several colors");
    };
    let color = colors.iter().find(|color| color.id == id);
    color.unwrap().look.clone()
}

#[test]
fn a_changed_preference_is_published_and_written() {
    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    settle(&mut stepper);
    assert_eq!(value(&app, "memory.limit"), PreferenceValue::Number(75));
    assert_eq!(stored(&store), None);

    set(&app, "memory.limit", PreferenceValue::Number(60));
    settle(&mut stepper);
    assert_eq!(value(&app, "memory.limit"), PreferenceValue::Number(60));
    assert_eq!(
        stored(&store).unwrap(),
        "version = 1\n\n[memory]\nlimit = 60\n"
    );

    let state = app.board().preferences().state;
    let entry = state.entries().find(|entry| entry.key == "memory.limit");
    assert_eq!(entry.unwrap().label.as_str(), "Memory Limit");
}

#[test]
fn the_accents_offered_are_in_the_shades_for_the_mode_in_use() {
    let (white, black) = (ColorLook::Swatch([255; 3]), ColorLook::Swatch([0; 3]));
    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    let theme = |id: &str| PreferenceValue::Choice(id.to_owned());
    settle(&mut stepper);
    assert_eq!(accent(&app, "white"), white);
    set(&app, "appearance.theme", theme("light"));
    settle(&mut stepper);
    assert_eq!(accent(&app, "white"), black);

    // under the system theme the desktop's own mode decides
    set(&app, "appearance.theme", theme("system"));
    for (dark, look) in [(true, white), (false, black)] {
        app.send(Command::EnvironmentChange {
            environment: Environment {
                dark,
                ..Environment::default()
            },
        })
        .unwrap();
        settle(&mut stepper);
        assert_eq!(accent(&app, "white"), look, "dark: {dark}");
    }
}

#[test]
fn text_is_dimmed_less_while_the_desktop_asks_for_more_contrast() {
    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    settle(&mut stepper);
    let dim = |app: &App| {
        let state = app.board().appearance().state;
        let token = state.tokens.iter().find(|token| token.key == "surface.dim");
        token.unwrap().value
    };
    let (usual, listed) = (dim(&app), app.board().preferences().version);
    for (high_contrast, less) in [(true, true), (false, false)] {
        app.send(Command::EnvironmentChange {
            environment: Environment {
                high_contrast,
                ..Environment::default()
            },
        })
        .unwrap();
        settle(&mut stepper);
        assert_eq!(dim(&app) != usual, less, "{high_contrast}");
    }
    assert_eq!(app.board().preferences().version, listed);
}

#[test]
fn a_value_the_preference_does_not_take_changes_nothing() {
    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    settle(&mut stepper);
    let before = app.board().preferences().version;
    set(&app, "memory.limit", PreferenceValue::Number(5));
    set(
        &app,
        "appearance.theme",
        PreferenceValue::Choice("neon".to_owned()),
    );
    set(&app, "nothing.here", PreferenceValue::Number(1));
    settle(&mut stepper);
    assert_eq!(app.board().preferences().version, before);
    assert_eq!(stored(&store), None);
}

#[test]
fn the_last_of_several_changes_is_what_stays_written() {
    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    for limit in [20, 30, 40, 50] {
        set(&app, "memory.limit", PreferenceValue::Number(limit));
    }
    settle(&mut stepper);
    assert_eq!(
        stored(&store).unwrap(),
        "version = 1\n\n[memory]\nlimit = 50\n"
    );
}

#[test]
fn stored_preferences_are_read_at_start_with_unknown_keys_kept() {
    let store = Arc::new(MemoryStore::default());
    let earlier = "version = 1\n\n[memory]\nlimit = 30\n\n[someday]\nfeature = true\n";
    store
        .replace(Place::Config, "settings.toml", earlier.as_bytes())
        .unwrap();
    let (app, mut stepper) = start(&store);
    settle(&mut stepper);
    assert_eq!(value(&app, "memory.limit"), PreferenceValue::Number(30));

    set(&app, "memory.limit", PreferenceValue::Number(35));
    settle(&mut stepper);
    assert_eq!(
        stored(&store).unwrap(),
        "version = 1\n\n[memory]\nlimit = 35\n\n[someday]\nfeature = true\n"
    );
}

#[test]
fn a_damaged_file_is_kept_aside_and_the_user_is_told() {
    let store = Arc::new(MemoryStore::default());
    store
        .replace(Place::Config, "settings.toml", b"version = 1\n[memory\n")
        .unwrap();
    let (app, mut stepper) = start(&store);
    settle(&mut stepper);
    let notices = app.board().notices().state;
    assert_eq!(notices.notices[0].text.id(), "error-settings-damaged");
    assert!(
        notices.notices[0]
            .text
            .as_str()
            .contains("settings.toml.damaged")
    );
    let kept = store.read(Place::Config, "settings.toml.damaged").unwrap();
    assert_eq!(kept.unwrap(), b"version = 1\n[memory\n");
}

#[test]
fn a_file_from_a_newer_build_is_never_written() {
    let store = Arc::new(MemoryStore::default());
    let newer = "version = 9\n\n[memory]\nlimit = 40\nunknown = \"meaning\"\n";
    store
        .replace(Place::Config, "settings.toml", newer.as_bytes())
        .unwrap();
    let (app, mut stepper) = start(&store);
    set(&app, "memory.limit", PreferenceValue::Number(20));
    settle(&mut stepper);
    assert_eq!(value(&app, "memory.limit"), PreferenceValue::Number(20));
    assert_eq!(stored(&store).unwrap(), newer);
}
