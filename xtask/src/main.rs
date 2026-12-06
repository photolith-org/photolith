// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Project commands, run as `cargo xtask <command>`.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line tool: the terminal is its interface"
)]

mod bench;
mod check;
mod command;
mod exact_pixels;
mod golden;
mod hook;
mod icons;
mod layering;
mod literals;
mod logo;
mod names;
mod sample;
mod setup;
mod ui_shot;
mod workspace;

use std::process::ExitCode;

use check::{Names, Scope};
use command::{Failure, Result};

/// Commands that exist, with the line shown by `cargo xtask help`.
const COMMANDS: [(&str, &str); 15] = [
    (
        "setup",
        "check this machine and install the pinned cargo tools",
    ),
    ("check", "everything CI runs, stopping at the first failure"),
    ("test", "unit, integration and scenario tests"),
    (
        "portability",
        "compile-check the core for Windows, Android and the web",
    ),
    ("names", "fail if a file names a product on the banned list"),
    ("layering", "fail if a crate depends on one it must not"),
    (
        "literals",
        "fail if UI code writes out a color, a font or a size",
    ),
    (
        "golden",
        "show, store or discard the pictures that tests left to look at",
    ),
    ("icons", "make each platform's icons from design/icons"),
    ("logo", "make the logo's forms from design/logo/logo.svg"),
    (
        "sample",
        "make a picture that measurements use: sample large-image",
    ),
    ("bench", "measure how quickly the core answers"),
    (
        "ui-shot",
        "take a screenshot of the app without a display, in Podman",
    ),
    (
        "exact-pixels",
        "check the window's pixels at four display scales, in Podman",
    ),
    ("hook", "the checks behind a git hook in .githooks"),
];

/// Options of `check`, with the line shown by `cargo xtask help`.
const CHECK_OPTIONS: [(&str, &str); 2] = [
    (
        "--fast",
        "leave out the full build, the license audit and portability",
    ),
    (
        "--without-names",
        "skip the names step where the list is not available",
    ),
];

/// Options of `golden`, with the line shown by `cargo xtask help`.
const GOLDEN_OPTIONS: [(&str, &str); 2] = [
    (
        "accept --reason <why>",
        "store them as the expected pictures",
    ),
    ("discard", "delete them"),
];

/// Options of `bench`, with the line shown by `cargo xtask help`.
const BENCH_OPTIONS: [(&str, &str); 1] =
    [("--window", "the window's frames, on this machine's display")];

/// Options of `ui-shot`, with the line shown by `cargo xtask help`.
const UI_SHOT_OPTIONS: [(&str, &str); 5] = [
    ("--app <file>", "the app, when it is built already"),
    ("--scale <scale>", "the display's scale: 1, 1.25, 1.5 or 2"),
    ("--open <file>", "a file to open"),
    ("--size <WxH>", "the window's size"),
    (
        "--arrange <steps>",
        "steps of the app's own screenshot option",
    ),
];

/// Commands reserved for work that has not started.
const PLANNED: [&str; 2] = ["fuzz", "corpus"];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("error: {failure}");
            ExitCode::FAILURE
        }
    }
}

fn dispatch(args: &[String]) -> Result<()> {
    let Some((command, options)) = args.split_first() else {
        print_help();
        return Ok(());
    };
    match command.as_str() {
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        "check" => {
            let (scope, names) = check_options(options)?;
            check::run(scope, names)
        }
        "setup" => without_options(command, options).and_then(|()| setup::run()),
        "test" => without_options(command, options).and_then(|()| check::tests()),
        "portability" => without_options(command, options).and_then(|()| check::portability()),
        "names" => without_options(command, options).and_then(|()| names::check()),
        "layering" => without_options(command, options).and_then(|()| layering::check()),
        "literals" => without_options(command, options).and_then(|()| literals::check()),
        "golden" => golden::run(&golden::action(options)?),
        "icons" => without_options(command, options).and_then(|()| icons::run()),
        "logo" => without_options(command, options).and_then(|()| logo::run()),
        "sample" => sample::run(options),
        "bench" => bench::run(options),
        "ui-shot" => ui_shot::run(options),
        "exact-pixels" => exact_pixels::run(options),
        "hook" => hook::run(options),
        planned if PLANNED.contains(&planned) => {
            Err(Failure(format!("`{planned}` is not available yet")))
        }
        unknown => Err(Failure(format!(
            "unknown command `{unknown}`; `cargo xtask help` lists the commands"
        ))),
    }
}

fn check_options(options: &[String]) -> Result<(Scope, Names)> {
    let mut scope = Scope::Full;
    let mut names = Names::Checked;
    for option in options {
        match option.as_str() {
            "--fast" => scope = Scope::Fast,
            "--without-names" => names = Names::Unavailable,
            unknown => {
                return Err(Failure(format!(
                    "`check` has no option `{unknown}`; `cargo xtask help` lists the options"
                )));
            }
        }
    }
    Ok((scope, names))
}

fn without_options(command: &str, options: &[String]) -> Result<()> {
    match options.first() {
        None => Ok(()),
        Some(option) => Err(Failure(format!(
            "`{command}` takes no options, but got `{option}`"
        ))),
    }
}

fn print_help() {
    println!("usage: cargo xtask <command>\n");
    for (name, summary) in COMMANDS {
        println!("  {name:<13}{summary}");
        let options: &[(&str, &str)] = match name {
            "check" => &CHECK_OPTIONS,
            "golden" => &GOLDEN_OPTIONS,
            "bench" => &BENCH_OPTIONS,
            "ui-shot" => &UI_SHOT_OPTIONS,
            "exact-pixels" => &UI_SHOT_OPTIONS[..1],
            _ => &[],
        };
        for (option, meaning) in options {
            println!("      {option:<23}{meaning}");
        }
    }
    println!("\nnot available yet: {}", PLANNED.join(", "));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn check_runs_everything_unless_told_otherwise() {
        assert_eq!(check_options(&[]).unwrap(), (Scope::Full, Names::Checked));
        assert_eq!(
            check_options(&args(&["--fast", "--without-names"])).unwrap(),
            (Scope::Fast, Names::Unavailable)
        );
        assert!(check_options(&args(&["--quick"])).is_err());
    }

    #[test]
    fn a_planned_command_fails_and_says_it_is_not_available() {
        for planned in PLANNED {
            let failure = dispatch(&args(&[planned])).unwrap_err();
            assert!(failure.0.contains("not available yet"), "{failure}");
        }
    }

    #[test]
    fn an_unknown_command_or_a_stray_option_fails() {
        assert!(dispatch(&args(&["frobnicate"])).is_err());
        assert!(dispatch(&args(&["layering", "--fast"])).is_err());
    }
}
