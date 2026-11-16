// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Storing or discarding the pictures that picture-comparing tests left to
//! be looked at.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::command::{Failure, Result};
use crate::workspace;

/// What follows the name of a picture a test left. The comparison in
/// `tools/golden` writes files with this ending; a test here keeps the two
/// in step.
const ACTUAL: &str = ".actual.png";

/// The file beside the stored pictures that says why each was stored.
const REASONS: &str = "REASONS.md";

const REASONS_HEADING: &str = "# Why each stored picture is what it is\n\n";

/// What `cargo xtask golden` was asked to do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// Show the pictures that tests left.
    List,
    /// Store them as the expected pictures, for the given reason.
    Accept(String),
    /// Delete them.
    Discard,
}

/// Reads the options that follow `golden`.
pub(crate) fn action(options: &[String]) -> Result<Action> {
    let words: Vec<&str> = options.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => Ok(Action::List),
        ["discard"] => Ok(Action::Discard),
        ["accept", "--reason", reason] if !reason.trim().is_empty() => {
            Ok(Action::Accept(reason.trim().to_owned()))
        }
        _ => Err(Failure(
            "usage: cargo xtask golden [accept --reason <why> | discard]".to_owned(),
        )),
    }
}

pub(crate) fn run(action: &Action) -> Result<()> {
    let root = workspace::root()?;
    let directories: Vec<PathBuf> = workspace::members()?
        .iter()
        .map(|member| root.join(&member.dir).join("tests").join("golden"))
        .collect();
    let left = pending(&directories)?;
    if left.is_empty() {
        println!("no test left a picture to look at");
        return Ok(());
    }
    match action {
        Action::List => {
            for picture in &left {
                println!(
                    "{}",
                    picture.strip_prefix(&root).unwrap_or(picture).display()
                );
            }
            println!(
                "\n{} picture(s) to look at; then `cargo xtask golden accept --reason <why>` or `cargo xtask golden discard`",
                left.len()
            );
        }
        Action::Accept(reason) => {
            for picture in &left {
                accept(picture, reason)?;
            }
            println!("stored {} picture(s)", left.len());
        }
        Action::Discard => {
            for picture in &left {
                fs::remove_file(picture).map_err(|error| failure(picture, &error))?;
            }
            println!("discarded {} picture(s)", left.len());
        }
    }
    Ok(())
}

fn failure(path: &Path, error: &dyn std::fmt::Display) -> Failure {
    Failure(format!("{}: {error}", path.display()))
}

/// The name a picture is stored under, when `path` is one that a test left.
fn name_of(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()?.strip_suffix(ACTUAL)
}

/// The pictures that tests left in `directories`, in a repeatable order.
/// A directory that does not exist holds none.
fn pending(directories: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut left = Vec::new();
    for directory in directories.iter().filter(|directory| directory.is_dir()) {
        for entry in fs::read_dir(directory).map_err(|error| failure(directory, &error))? {
            let path = entry.map_err(|error| failure(directory, &error))?.path();
            if name_of(&path).is_some() {
                left.push(path);
            }
        }
    }
    left.sort();
    Ok(left)
}

/// Makes the picture a test left the stored one and records why.
fn accept(picture: &Path, reason: &str) -> Result<()> {
    let (Some(name), Some(directory)) = (name_of(picture), picture.parent()) else {
        return Err(Failure(format!(
            "{} is not a picture a test left",
            picture.display()
        )));
    };
    let stored = directory.join(format!("{name}.png"));
    fs::rename(picture, &stored).map_err(|error| failure(picture, &error))?;

    let reasons = directory.join(REASONS);
    let heading = if reasons.exists() {
        ""
    } else {
        REASONS_HEADING
    };
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&reasons)
        .map_err(|error| failure(&reasons, &error))?;
    writeln!(file, "{heading}- `{name}`: {reason}").map_err(|error| failure(&reasons, &error))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::{ACTUAL, Action, REASONS, accept, action, pending};

    fn options(words: &[&str]) -> Vec<String> {
        words.iter().map(ToString::to_string).collect()
    }

    /// An empty directory of this test's own.
    fn directory(test: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("photolith-xtask-{}-{test}", std::process::id()));
        if directory.exists() {
            fs::remove_dir_all(&directory).unwrap();
        }
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn the_ending_is_the_one_the_comparison_writes() {
        let comparison = include_str!("../../tools/golden/src/lib.rs");
        assert!(comparison.contains(&format!("const ACTUAL: &str = \"{ACTUAL}\";")));
    }

    #[test]
    fn accepting_needs_a_reason() {
        assert_eq!(action(&[]).unwrap(), Action::List);
        assert_eq!(action(&options(&["discard"])).unwrap(), Action::Discard);
        assert_eq!(
            action(&options(&["accept", "--reason", " first version "])).unwrap(),
            Action::Accept("first version".to_owned())
        );
        assert!(action(&options(&["accept"])).is_err());
        assert!(action(&options(&["accept", "--reason", "  "])).is_err());
        assert!(action(&options(&["store"])).is_err());
    }

    #[test]
    fn only_pictures_that_tests_left_are_pending() {
        let directory = directory("pending");
        for file in ["b.actual.png", "a.actual.png", "a.png", "notes.txt"] {
            fs::write(directory.join(file), "x").unwrap();
        }
        let missing = directory.join("not-there");
        let left = pending(&[missing, directory.clone()]).unwrap();
        assert_eq!(
            left,
            [
                directory.join("a.actual.png"),
                directory.join("b.actual.png")
            ]
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn accepting_replaces_the_stored_picture_and_records_each_reason() {
        let directory = directory("accept");
        fs::write(directory.join("view.png"), "old").unwrap();
        fs::write(directory.join("view.actual.png"), "new").unwrap();
        accept(&directory.join("view.actual.png"), "first version").unwrap();
        fs::write(directory.join("view.actual.png"), "newer").unwrap();
        accept(
            &directory.join("view.actual.png"),
            "the checkerboard got finer",
        )
        .unwrap();

        assert_eq!(
            fs::read_to_string(directory.join("view.png")).unwrap(),
            "newer"
        );
        assert!(!directory.join("view.actual.png").exists());
        assert_eq!(
            fs::read_to_string(directory.join(REASONS)).unwrap(),
            "# Why each stored picture is what it is\n\n\
             - `view`: first version\n\
             - `view`: the checkerboard got finer\n"
        );
        fs::remove_dir_all(directory).unwrap();
    }
}
