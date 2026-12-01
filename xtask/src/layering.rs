// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The check that crates depend on each other in one direction only.

use crate::command::{Failure, Result};
use crate::workspace::{self, Member};

/// Each crate outside the user interfaces, with the crates it sits directly on
/// top of. A crate may depend on anything reachable from its row and on no
/// other project crate. Adding a crate means adding a row.
const LAYERS: [(&str, &[&str]); 15] = [
    ("photolith-pixels", &[]),
    ("photolith-color", &["photolith-pixels"]),
    ("photolith-document", &["photolith-color"]),
    (
        "photolith-render",
        &["photolith-document", "photolith-golden"],
    ),
    ("photolith-psd", &["photolith-pixels"]),
    (
        "photolith-psd-map",
        &["photolith-document", "photolith-psd"],
    ),
    ("photolith-codecs", &["photolith-pixels"]),
    ("photolith-tools", &["photolith-render"]),
    (
        "photolith-app",
        &["photolith-codecs", "photolith-psd-map", "photolith-tools"],
    ),
    (FACADE, &["photolith-app"]),
    // Test support, used by the tests of the crates above it.
    ("photolith-golden", &[]),
    // Pictures for measurements.
    ("photolith-sample", &[]),
    // Headless scenarios through the facade, as another language would.
    ("photolith-scenario", &[FACADE, "photolith-golden"]),
    // Measurements through the facade; its tests take their image from the
    // scenarios.
    ("photolith-bench", &[FACADE, "photolith-scenario"]),
    ("xtask", &[]),
];

/// The only project crate a user interface may depend on.
const FACADE: &str = "photolith";

/// Fails if any workspace crate depends on a project crate it must not.
pub(crate) fn check() -> Result<()> {
    let members = workspace::members()?;
    let broken = violations(&members);
    if broken.is_empty() {
        println!("    {} crates, every dependency points down", members.len());
        return Ok(());
    }
    for rule in &broken {
        println!("    {rule}");
    }
    Err(Failure(format!(
        "{} dependency rule(s) broken",
        broken.len()
    )))
}

fn violations(members: &[Member]) -> Vec<String> {
    let mut broken = Vec::new();
    for member in members {
        let name = &member.name;
        if member.is_interface() {
            for used in member.uses.iter().filter(|used| *used != FACADE) {
                broken.push(format!(
                    "{name} depends on {used}: a user interface may depend on `{FACADE}` only"
                ));
            }
        } else if let Some(below) = below(name) {
            for used in member
                .uses
                .iter()
                .filter(|used| !below.contains(&used.as_str()))
            {
                broken.push(format!("{name} depends on {used}, which is not below it"));
            }
        } else {
            broken.push(format!(
                "{name} has no row in the layer table in xtask/src/layering.rs"
            ));
        }
    }
    broken
}

/// Every crate reachable from `name`'s row, or `None` if it has no row.
fn below(name: &str) -> Option<Vec<&'static str>> {
    let mut reached = Vec::new();
    let mut pending = row(name)?.to_vec();
    while let Some(next) = pending.pop() {
        if !reached.contains(&next) {
            reached.push(next);
            pending.extend_from_slice(row(next).unwrap_or_default());
        }
    }
    Some(reached)
}

fn row(name: &str) -> Option<&'static [&'static str]> {
    LAYERS
        .iter()
        .find(|(layer, _)| *layer == name)
        .map(|(_, lower)| *lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(name: &str, dir: &str, uses: &[&str]) -> Member {
        Member {
            name: name.into(),
            dir: dir.into(),
            uses: uses.iter().map(ToString::to_string).collect(),
        }
    }

    #[test]
    fn every_crate_named_in_the_table_has_a_row_and_none_is_below_itself() {
        for (name, lower) in LAYERS {
            for used in lower {
                assert!(row(used).is_some(), "{used} has no row");
            }
            assert!(
                !below(name).unwrap().contains(&name),
                "{name} is below itself"
            );
        }
    }

    #[test]
    fn an_interface_may_use_the_facade_and_nothing_else() {
        let fine = member("photolith-gtk", "apps/linux", &["photolith"]);
        let reaching_in = member(
            "photolith-gtk",
            "apps/linux",
            &["photolith", "photolith-app"],
        );
        assert!(violations(&[fine]).is_empty());
        assert_eq!(violations(&[reaching_in]).len(), 1);
    }

    #[test]
    fn a_core_crate_may_use_anything_below_it_directly_or_not() {
        let direct = member("photolith-document", "core/document", &["photolith-color"]);
        let indirect = member("photolith-document", "core/document", &["photolith-pixels"]);
        assert!(violations(&[direct, indirect]).is_empty());
    }

    #[test]
    fn a_core_crate_may_not_use_one_beside_or_above_it() {
        let sideways = member("photolith-psd", "core/psd", &["photolith-document"]);
        let upward = member("photolith-pixels", "core/pixels", &["photolith-render"]);
        assert_eq!(violations(&[sideways, upward]).len(), 2);
    }

    #[test]
    fn a_crate_without_a_row_is_reported() {
        let unknown = member("photolith-new", "core/new", &[]);
        assert_eq!(violations(&[unknown]).len(), 1);
    }
}
