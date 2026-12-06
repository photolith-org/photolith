// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checks repository paths and contents against the environment-supplied banned-terms list.

use std::io;
use std::path::Path;

use crate::command::{self, Failure, Result};
use crate::workspace;

/// Comma-separated environment variables: required banned terms, optional exact allowlist.
const BANNED: &str = "PHOTOLITH_BANNED_TERMS";
const ALLOWED: &str = "PHOTOLITH_ALLOWED_IDENTIFIERS";

pub(crate) struct Rules {
    /// Stored lowercased for case-insensitive matching.
    banned: Vec<String>,
    allowed: Vec<String>,
}

impl Rules {
    /// Returns `None` when `banned` is empty to avoid a vacuous pass.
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

    /// `text` with every banned name replaced by asterisks, so a report never repeats one;
    /// fully redacted if a name would still show.
    pub(crate) fn masked(&self, text: &str) -> String {
        // ASCII lowering keeps byte offsets aligned with `text`.
        let lower = text.to_ascii_lowercase();
        let mut hidden = vec![false; text.len()];
        for name in &self.banned {
            let mut from = 0;
            while let Some(at) = lower[from..].find(name.as_str()) {
                let start = from + at;
                hidden[start..start + name.len()].fill(true);
                from = start + 1;
                while !lower.is_char_boundary(from) {
                    from += 1;
                }
            }
        }
        let masked: String = text
            .char_indices()
            .map(|(at, character)| if hidden[at] { '*' } else { character })
            .collect();
        if self.names_a_product(&masked) {
            "(a place whose own name is on the list)".to_owned()
        } else {
            masked
        }
    }

    pub(crate) fn names_a_product(&self, text: &str) -> bool {
        let mut rest = text.to_owned();
        for identifier in &self.allowed {
            rest = rest.replace(identifier, "");
        }
        let rest = rest.to_lowercase();
        self.banned.iter().any(|name| rest.contains(name))
    }
}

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
        match stored(&root.join(path)) {
            Ok(bytes) => {
                files += 1;
                places.extend(places_in(&rules, path, &String::from_utf8_lossy(&bytes)));
            }
            // Indexed file deleted from working tree.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Failure(format!("cannot read {path}: {error}"))),
        }
    }
    if places.is_empty() {
        println!("    {files} files, none names a banned product");
    }
    report(&rules, &places)
}

/// What git stores for `file`: for a link, the path it points to; the target is checked on its own.
fn stored(file: &Path) -> io::Result<Vec<u8>> {
    if file.is_symlink() {
        std::fs::read_link(file).map(|target| target.into_os_string().into_encoded_bytes())
    } else {
        std::fs::read(file)
    }
}

/// Checks the repository's files, or only `files` when any are given.
pub(crate) fn run(files: &[String]) -> Result<()> {
    if files.is_empty() {
        return check();
    }
    let rules = rules_from_environment()?;
    let mut places = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(path)
            .map_err(|error| Failure(format!("cannot read {path}: {error}")))?;
        places.extend(places_in(&rules, path, &text));
    }
    if places.is_empty() {
        println!("    {} files, none names a banned product", files.len());
    }
    report(&rules, &places)
}

pub(crate) fn places_in(rules: &Rules, label: &str, text: &str) -> Vec<String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| rules.names_a_product(line))
        .map(|(index, _)| format!("{label}:{}", index + 1))
        .collect()
}

/// Reports locations, masked so no banned name is ever echoed.
pub(crate) fn report(rules: &Rules, places: &[String]) -> Result<()> {
    if places.is_empty() {
        return Ok(());
    }
    for place in places {
        println!("    {}", rules.masked(place));
    }
    Err(Failure(format!(
        "{} place(s) name a product on the banned list; describe the feature instead",
        places.len()
    )))
}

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

    #[cfg(unix)]
    #[test]
    fn a_link_is_read_as_the_path_it_points_to() {
        let folder =
            std::env::temp_dir().join(format!("photolith-xtask-{}-link", std::process::id()));
        if folder.exists() {
            std::fs::remove_dir_all(&folder).unwrap();
        }
        std::fs::create_dir_all(folder.join("guides")).unwrap();
        std::os::unix::fs::symlink("guides", folder.join("skills")).unwrap();
        assert_eq!(stored(&folder.join("skills")).unwrap(), b"guides");
        std::fs::remove_dir_all(&folder).unwrap();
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
    fn a_place_is_the_label_and_the_line_never_the_name() {
        let places = places_in(&rules(), "issue.md", "Title\nmade with Zorblat\nfine");
        assert_eq!(places, ["issue.md:2"]);
    }

    #[test]
    fn a_report_never_repeats_a_banned_name() {
        let rules = rules();
        assert_eq!(
            rules.masked("art/ZorBlat-logo.svg:3"),
            "art/*******-logo.svg:3"
        );
        assert_eq!(rules.masked("quux suite.psd"), "**********.psd");
        assert!(!rules.names_a_product(&rules.masked("zorblatzorblat")));
        assert_eq!(rules.masked("notes.md:4"), "notes.md:4");
    }

    #[test]
    fn an_empty_banned_list_gives_no_rules() {
        assert!(Rules::new("", "").is_none());
        assert!(Rules::new(" , ", "image/vnd.zorblat.doc").is_none());
    }
}
