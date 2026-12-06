// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Git hook checks invoked by `.githooks/{pre-commit,commit-msg,pre-push}`.

use crate::check::{self, Names, Scope};
use crate::command::{self, Failure, Result};
use crate::names;

/// Commit message limits from AGENTS.md.
const SUBJECT_LIMIT: usize = 69;
const SIGN_OFF: &str = "Signed-off-by";
/// Git verbose-commit scissors marker.
const SCISSORS: &str = "# ------------------------ >8 ------------------------";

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

fn pre_commit() -> Result<()> {
    // rustfmt reads working-tree files on disk, even for partially staged commits.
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

fn kept(written: &str) -> Vec<&str> {
    written
        .lines()
        .take_while(|line| *line != SCISSORS)
        .filter(|line| !line.starts_with('#'))
        .collect()
}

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

/// Extracts trailer keys when the final paragraph consists exclusively of `Token: value` lines.
fn trailers<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |last| last + 1);
    let written = lines.get(..end).unwrap_or_default();
    // Single-paragraph messages contain only a subject, no trailer block.
    let Some(blank) = written.iter().rposition(|line| line.trim().is_empty()) else {
        return Vec::new();
    };
    let last = written.get(blank + 1..).unwrap_or_default();
    let tokens: Option<Vec<&str>> = last.iter().map(|line| token(line)).collect();
    tokens.unwrap_or_default()
}

fn token(line: &str) -> Option<&str> {
    let (token, value) = line.split_once(": ")?;
    let shaped = !token.is_empty()
        && token
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-');
    (shaped && !value.trim().is_empty()).then_some(token)
}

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
        assert!(problems("Subject\n\nBody.\n\nSee the format specification.\n").is_empty());
    }

    #[test]
    fn comments_and_what_follows_the_scissors_are_not_the_message() {
        let message =
            format!("Subject\n# a comment\n\n{SCISSORS}\ndiff --git a/x b/x\nCo-authored-by: x\n");
        assert!(problems(&message).is_empty(), "{:?}", problems(&message));
    }
}
