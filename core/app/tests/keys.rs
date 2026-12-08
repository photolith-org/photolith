// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Keyboard shortcut and non-Latin layout resolution tests.

#![expect(clippy::unwrap_used, reason = "a panic fails the test")]

use std::sync::Arc;

use photolith_app::KeyLayout::{Beside, Latin, Without};
use photolith_app::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith_app::{App, Environment, KeyLayout, KeyPress, Modifiers, Setup, Step, Stepper, Tool};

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

fn key(typed: char, layout: KeyLayout, place: &str, modifiers: Modifiers) -> KeyPress {
    KeyPress {
        typed: Some(typed),
        layout,
        place: Some(place.to_owned()),
        named: None,
        modifiers,
        repeated: false,
    }
}

fn press(app: &App, stepper: &mut Stepper, key: KeyPress) -> Tool {
    app.key(key).unwrap();
    while stepper.step() == Step::Worked {}
    app.board().tools().state.active.unwrap()
}

fn chosen(key: KeyPress) -> Tool {
    let (app, mut stepper) = start();
    press(&app, &mut stepper, key)
}

const NONE: Modifiers = Modifiers {
    primary: false,
    shift: false,
    alt: false,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..NONE
};
const PRIMARY: Modifiers = Modifiers {
    primary: true,
    ..NONE
};

#[test]
fn tool_keys_put_tools_in_use_and_nothing_else_does() {
    let (app, mut stepper) = start();
    for (typed, place, held, tool) in [
        ('m', "KeyM", NONE, Tool::RectangularMarquee),
        ('M', "KeyM", SHIFT, Tool::EllipticalMarquee),
        ('v', "KeyV", PRIMARY, Tool::EllipticalMarquee),
        ('5', "Digit5", NONE, Tool::EllipticalMarquee),
        ('v', "KeyV", NONE, Tool::Move),
        ('m', "KeyM", NONE, Tool::EllipticalMarquee),
    ] {
        let key = key(typed, Latin, place, held);
        assert_eq!(press(&app, &mut stepper, key), tool);
    }
    assert_eq!(app.board().rejections().version, 0);
}

#[test]
fn in_a_layout_with_latin_letters_only_what_is_typed_counts() {
    for (layout, typed, place, held, tool) in [
        // the letter on the key, not its place
        ("Dvorak", 'm', "KeyM", NONE, Tool::RectangularMarquee),
        ("Dvorak", 'k', "KeyV", NONE, Tool::Frame),
        ("AZERTY", 'm', "Semicolon", NONE, Tool::RectangularMarquee),
        // both of the Turkish letters are an I
        ("Turkish", 'ı', "KeyI", NONE, Tool::Eyedropper),
        ("Turkish", 'I', "KeyI", SHIFT, Tool::Eyedropper),
        ("Turkish", 'i', "Quote", NONE, Tool::Eyedropper),
        ("Turkish", 'İ', "Quote", SHIFT, Tool::Eyedropper),
        // signs and other letters in a tool key's place are no tool's
        ("Dvorak", ',', "KeyW", NONE, Tool::Move),
        ("Bépo", 'é', "KeyW", NONE, Tool::Move),
        ("Turkish F", 'ç', "KeyB", NONE, Tool::Move),
        ("German, with AltGr", 'µ', "KeyM", NONE, Tool::Move),
    ] {
        let chosen = chosen(key(typed, Latin, place, held));
        assert_eq!(chosen, tool, "{layout}: {typed}");
    }
}

#[test]
fn in_any_other_layout_the_users_latin_layout_counts() {
    for (layouts, typed, latin, place, tool) in [
        (
            "Russian, US",
            'ь',
            Some('m'),
            "KeyM",
            Tool::RectangularMarquee,
        ),
        (
            "Russian, AZERTY",
            'ж',
            Some('m'),
            "Semicolon",
            Tool::RectangularMarquee,
        ),
        ("Russian, Dvorak", 'м', Some('k'), "KeyV", Tool::Frame),
        // both of Turkish Q's I keys count as I
        (
            "Russian, Turkish Q",
            'ш',
            Some('ı'),
            "KeyI",
            Tool::Eyedropper,
        ),
        (
            "Russian, Turkish Q",
            'э',
            Some('i'),
            "Quote",
            Tool::Eyedropper,
        ),
        // an interface that reports the Latin layout's shifted letter
        (
            "Russian, Turkish Q",
            'Э',
            Some('İ'),
            "Quote",
            Tool::Eyedropper,
        ),
        // a sign where W is on a US keyboard
        ("Hebrew, US", '\'', Some('w'), "KeyW", Tool::MagicWand),
        // no letter there, so its place does not count either
        ("Russian, Dvorak", 'ц', Some(','), "KeyW", Tool::Move),
        ("Russian, bépo", 'ц', Some('é'), "KeyW", Tool::Move),
        ("Russian, and nothing", 'ц', None, "KeyW", Tool::Move),
    ] {
        let layout = Beside { typed: latin };
        let chosen = chosen(key(typed, layout, place, NONE));
        assert_eq!(chosen, tool, "{layouts}: {typed}");
    }
}

#[test]
fn without_a_latin_layout_the_place_on_a_us_keyboard_counts() {
    for (layout, typed, place, held, tool) in [
        ("Russian", 'ь', "KeyM", NONE, Tool::RectangularMarquee),
        ("Russian", 'Ь', "KeyM", SHIFT, Tool::RectangularMarquee),
        ("Greek", 'μ', "KeyM", NONE, Tool::RectangularMarquee),
        ("Arabic", 'ة', "KeyM", NONE, Tool::RectangularMarquee),
        ("Hebrew", '\'', "KeyW", NONE, Tool::MagicWand),
        ("a vowel sign", '\u{94d}', "KeyK", NONE, Tool::Frame),
        // where no letter is on a US keyboard
        ("Russian", 'х', "BracketLeft", NONE, Tool::Move),
        ("Russian", '5', "Digit5", NONE, Tool::Move),
        ("Russian", 'м', "KeyMM", NONE, Tool::Move),
        ("Russian", 'м', "Key", NONE, Tool::Move),
        ("Russian", 'м', "Key5", NONE, Tool::Move),
    ] {
        let chosen = chosen(key(typed, Without, place, held));
        assert_eq!(chosen, tool, "{layout}: {typed} at {place}");
    }
}
