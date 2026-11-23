// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The checks behind the commit and push hooks in `.githooks`, the same on
//! every platform and for everyone who commits or pushes, by hand or through
//! an agent. Each of those hooks is one line that runs one of these. What may
//! reach the server's branches is the server's rules to decide.

use crate::check::{self, Names, Scope};
use crate::command::{self, Failure, Result};
use crate::names;

/// The longest subject a commit message may have: under 70 characters, as
/// `AGENTS.md` asks.
const SUBJECT_LIMIT: usize = 69;

/// The one trailer a commit message may carry, as `AGENTS.md` asks.
const SIGN_OFF: &str = "Signed-off-by";

/// The line below which git drops the rest of a message: what
/// `git commit --verbose` shows under it.
const SCISSORS: &str = "# ------------------------ >8 ------------------------";

/// Runs the checks of the hook named first in `args`, with the arguments git
/// gave that hook.
pub(crate) fn run(args: &[String]) -> Result<()> {
    let Some((hook, rest)) = args.split_first() else {
        return Err(Failure(
            "`hook` takes the name of a hook in `.githooks`".to_owned(),
        ));
    };
    match (hook.as_str(), rest) {
        ("pre-commit", []) => pre_commit(),
        ("commit-msg", [file]) => commit_msg(file),
        ("pre-push", [_remote, _url]) => pre_push(),
        _ => Err(Failure(format!(
            "no hook `{hook}` takes these arguments; `.githooks` says how each is called"
        ))),
    }
}

/// Before a commit: the formatting, and the names check on the files as they
/// are staged.
fn pre_commit() -> Result<()> {
    // rustfmt reads the files on disk, so a partly staged file is checked as
    // it stands
    command::run(command::cargo(), &["fmt", "--all", "--check"])?;
    let Some(rules) = names::rules_if_set() else {
        println!("    names: the list is not set here; CI checks it");
        return Ok(());
    };
    let staged = command::output(
        "git",
        &[
            "diff",
            "--cached",
            "--name-only",
            "--diff-filter=ACMR",
            "-z",
        ],
    )?;
    let mut places = Vec::new();
    for path in staged.split('\0').filter(|path| !path.is_empty()) {
        if rules.names_a_product(path) {
            places.push(format!("{path} (the file name)"));
        }
        let text = command::output("git", &["show", &format!(":{path}")])?;
        places.extend(names::places_in(&rules, path, &text));
    }
    names::report(&places)
}

/// On the message: a subject under 70 characters with a blank line after it,
/// no trailer but a sign-off, and the names check.
fn commit_msg(file: &str) -> Result<()> {
    let written = std::fs::read_to_string(file)
        .map_err(|error| Failure(format!("cannot read the message in {file}: {error}")))?;
    let lines = kept(&written);
    let problems = message_problems(&lines);
    if !problems.is_empty() {
        for problem in &problems {
            println!("    {problem}");
        }
        return Err(Failure(
            "the commit message does not follow AGENTS.md, \"Contributing changes\"".to_owned(),
        ));
    }
    match names::rules_if_set() {
        Some(rules) => names::report(&names::places_in(&rules, "the message", &lines.join("\n"))),
        None => Ok(()),
    }
}

/// The lines of a message that git keeps: none of its comments, nothing
/// below the scissors line.
fn kept(written: &str) -> Vec<&str> {
    written
        .lines()
        .take_while(|line| *line != SCISSORS)
        .filter(|line| !line.starts_with('#'))
        .collect()
}

/// What in a message's `lines` breaks the commit rules, worded for whoever
/// wrote it.
fn message_problems(lines: &[&str]) -> Vec<String> {
    let mut problems = Vec::new();
    let subject = lines.first().copied().unwrap_or_default();
    if subject.trim().is_empty() {
        problems.push("the subject line is empty".to_owned());
    }
    let length = subject.chars().count();
    if length > SUBJECT_LIMIT {
        problems.push(format!(
            "the subject has {length} characters; keep it under 70"
        ));
    }
    if lines.get(1).is_some_and(|line| !line.trim().is_empty()) {
        problems.push("leave a blank line after the subject".to_owned());
    }
    for token in trailers(lines) {
        if !token.eq_ignore_ascii_case(SIGN_OFF) {
            problems.push(format!(
                "only a sign-off may close the message, not `{token}:`"
            ));
        }
    }
    problems
}

/// The tokens of the trailers that close a message: its last paragraph,
/// after the subject's, when every line there reads `Token: value`.
fn trailers<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |last| last + 1);
    let written = lines.get(..end).unwrap_or_default();
    // a message of one paragraph is its subject, with no trailers
    let Some(blank) = written.iter().rposition(|line| line.trim().is_empty()) else {
        return Vec::new();
    };
    let last = written.get(blank + 1..).unwrap_or_default();
    let tokens: Option<Vec<&str>> = last.iter().map(|line| token(line)).collect();
    tokens.unwrap_or_default()
}

/// The token of a trailer line, `Token: value`.
fn token(line: &str) -> Option<&str> {
    let (token, value) = line.split_once(": ")?;
    let shaped = !token.is_empty()
        && token
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-');
    (shaped && !value.trim().is_empty()).then_some(token)
}

/// Before a push: the fast check, so nothing that fails it leaves this
/// machine.
fn pre_push() -> Result<()> {
    let names = if names::rules_if_set().is_some() {
        Names::Checked
    } else {
        Names::Unavailable
    };
    check::run(Scope::Fast, names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(message: &str) -> Vec<String> {
        message_problems(&kept(message))
    }

    #[test]
    fn a_short_subject_a_body_and_a_sign_off_pass() {
        let message = "Run the status bar across the window\n\nWhy, briefly.\n\n\
                       Signed-off-by: A Person <a@example.org>\n";
        assert!(problems(message).is_empty(), "{:?}", problems(message));
    }

    #[test]
    fn a_long_subject_or_a_missing_blank_line_is_refused() {
        let long = "A".repeat(70);
        assert_eq!(problems(&long).len(), 1);
        assert_eq!(problems("Subject\nbody right under it").len(), 1);
        assert_eq!(problems("\n\nbody without a subject").len(), 1);
    }

    #[test]
    fn a_trailer_other_than_a_sign_off_is_refused() {
        let message = "Subject\n\nBody.\n\nCo-authored-by: Someone <s@example.org>\n";
        assert_eq!(problems(message).len(), 1, "{:?}", problems(message));
        // a closing paragraph of prose is no trailer block
        assert!(problems("Subject\n\nBody.\n\nSee the format specification.\n").is_empty());
    }

    #[test]
    fn comments_and_what_follows_the_scissors_are_not_the_message() {
        let message =
            format!("Subject\n# a comment\n\n{SCISSORS}\ndiff --git a/x b/x\nCo-authored-by: x\n");
        assert!(problems(&message).is_empty(), "{:?}", problems(&message));
    }
}
