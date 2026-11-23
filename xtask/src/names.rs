// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The check that no file in the repository names a product on the banned
//! list. The list itself is not public, so it arrives through the environment.

use std::io;

use crate::command::{self, Failure, Result};
use crate::workspace;

/// Comma-separated names that must not appear. Required.
const BANNED: &str = "PHOTOLITH_BANNED_TERMS";

/// Comma-separated machine identifiers that contain a banned name and are
/// approved to appear verbatim. Optional.
const ALLOWED: &str = "PHOTOLITH_ALLOWED_IDENTIFIERS";

pub(crate) struct Rules {
    /// Lowercase.
    banned: Vec<String>,
    allowed: Vec<String>,
}

impl Rules {
    /// Builds the rules from two comma-separated lists. `None` when no banned
    /// name is given, because a check against nothing would always pass.
    fn new(banned: &str, allowed: &str) -> Option<Self> {
        let items = |list: &str| -> Vec<String> {
            list.split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let banned: Vec<String> = items(banned)
            .iter()
            .map(|name| name.to_lowercase())
            .collect();
        (!banned.is_empty()).then(|| Self {
            banned,
            allowed: items(allowed),
        })
    }

    /// Whether `text` contains a banned name, in any letter case, outside the
    /// approved identifiers.
    pub(crate) fn names_a_product(&self, text: &str) -> bool {
        let mut rest = text.to_owned();
        for identifier in &self.allowed {
            rest = rest.replace(identifier, "");
        }
        let rest = rest.to_lowercase();
        self.banned.iter().any(|name| rest.contains(name))
    }
}

/// Fails if a tracked file, or a new file git does not ignore, names a product
/// on the banned list in its path or contents. Reports places, never the name.
pub(crate) fn check() -> Result<()> {
    let rules = rules_from_environment()?;
    let listing = command::output(
        "git",
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
    )?;
    let root = workspace::root()?;
    let mut files = 0_usize;
    let mut places = Vec::new();
    for path in listing.split('\0').filter(|path| !path.is_empty()) {
        if rules.names_a_product(path) {
            places.push(format!("{path} (the file name)"));
        }
        match std::fs::read(root.join(path)) {
            Ok(bytes) => {
                files += 1;
                places.extend(places_in(&rules, path, &String::from_utf8_lossy(&bytes)));
            }
            // Still in git's index but deleted from the working tree.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Failure(format!("cannot read {path}: {error}"))),
        }
    }
    if places.is_empty() {
        println!("    {files} files, none names a banned product");
    }
    report(&places)
}

/// The lines of `text` that name a product, as `label:line`.
pub(crate) fn places_in(rules: &Rules, label: &str, text: &str) -> Vec<String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| rules.names_a_product(line))
        .map(|(index, _)| format!("{label}:{}", index + 1))
        .collect()
}

/// Passes when `places` is empty; otherwise lists them, never the name, and
/// fails.
pub(crate) fn report(places: &[String]) -> Result<()> {
    if places.is_empty() {
        return Ok(());
    }
    for place in places {
        println!("    {place}");
    }
    Err(Failure(format!(
        "{} place(s) name a product on the banned list; describe the feature instead",
        places.len()
    )))
}

/// The rules from the environment, or `None` where the list is not set: a
/// hook then leaves the check to CI rather than stopping a contributor who
/// has no list.
pub(crate) fn rules_if_set() -> Option<Rules> {
    let value = |variable: &str| {
        std::env::var_os(variable)
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    Rules::new(&value(BANNED), &value(ALLOWED))
}

fn rules_from_environment() -> Result<Rules> {
    rules_if_set().ok_or_else(|| {
        Failure(format!(
            "{BANNED} is not set, so the check cannot run. The list is not public: \
             maintainers set it on their machines and CI reads it from a secret. \
             Without it, run `cargo xtask check --without-names`"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Rules {
        Rules::new("Zorblat, Quux Suite ,", "image/vnd.zorblat.doc").unwrap()
    }

    #[test]
    fn a_banned_name_is_found_in_any_letter_case() {
        assert!(rules().names_a_product("made with ZORBLAT"));
        assert!(rules().names_a_product("opens quux suite files"));
        assert!(!rules().names_a_product("opens layered documents"));
    }

    #[test]
    fn an_approved_identifier_is_allowed_but_the_name_beside_it_is_not() {
        assert!(!rules().names_a_product("MimeType=image/vnd.zorblat.doc;"));
        assert!(rules().names_a_product("MimeType=image/vnd.zorblat.doc; by Zorblat"));
    }

    #[test]
    fn an_empty_banned_list_gives_no_rules() {
        assert!(Rules::new("", "").is_none());
        assert!(Rules::new(" , ", "image/vnd.zorblat.doc").is_none());
    }
}
