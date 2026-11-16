// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The workspace as cargo sees it: its root, its crates and how they depend
//! on each other.

use std::path::{Path, PathBuf};

use crate::command::{self, Failure, Result};

/// Targets the core is compile-checked for besides the host. They must also be
/// listed in `rust-toolchain.toml` so `rustup` installs them.
pub(crate) const PORTABILITY_TARGETS: [&str; 3] = [
    "aarch64-linux-android",
    "wasm32-unknown-unknown",
    "x86_64-pc-windows-msvc",
];

/// The pinned toolchain description, compiled in so no command has to find it.
pub(crate) const TOOLCHAIN_FILE: &str = include_str!("../../rust-toolchain.toml");

/// One crate of the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Member {
    pub(crate) name: String,
    /// Directory relative to the workspace root, with forward slashes.
    pub(crate) dir: String,
    /// Names of the workspace crates this one depends on directly, for any
    /// target and any kind of dependency.
    pub(crate) uses: Vec<String>,
}

impl Member {
    /// Whether this crate is part of the platform-independent core.
    pub(crate) fn is_core(&self) -> bool {
        self.dir.starts_with("core/")
    }

    /// Whether this crate is a user interface.
    pub(crate) fn is_interface(&self) -> bool {
        self.dir.starts_with("apps/")
    }
}

/// The absolute path of the workspace root.
pub(crate) fn root() -> Result<PathBuf> {
    let xtask = Path::new(env!("CARGO_MANIFEST_DIR"));
    xtask
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| Failure(format!("{} has no parent directory", xtask.display())))
}

/// Every crate of the workspace with its direct dependencies on other
/// workspace crates.
pub(crate) fn members() -> Result<Vec<Member>> {
    let listing = command::output(
        command::cargo(),
        &[
            "tree",
            "--workspace",
            "--depth",
            "1",
            "--prefix",
            "depth",
            "--format",
            "{p}",
            "--target",
            "all",
            "--no-dedupe",
        ],
    )?;
    parse_tree(&listing, &root()?)
}

/// Reads `cargo tree --prefix depth --format {p}` output: a line starting with
/// `0` names a workspace crate, the `1` lines after it its direct dependencies.
fn parse_tree(listing: &str, root: &Path) -> Result<Vec<Member>> {
    let mut members: Vec<Member> = Vec::new();
    let mut uses: Vec<Vec<String>> = Vec::new();
    for line in listing.lines() {
        if let Some(package) = line.strip_prefix('0') {
            members.push(Member {
                name: name(package).to_owned(),
                dir: relative_dir(package, root)?,
                uses: Vec::new(),
            });
            uses.push(Vec::new());
        } else if let Some(package) = line.strip_prefix('1')
            && let Some(current) = uses.last_mut()
        {
            current.push(name(package).to_owned());
        }
    }
    let names: Vec<String> = members.iter().map(|member| member.name.clone()).collect();
    for (member, mut used) in members.iter_mut().zip(uses) {
        used.retain(|dependency| names.contains(dependency));
        used.sort();
        used.dedup();
        member.uses = used;
    }
    Ok(members)
}

fn name(package: &str) -> &str {
    package.split(' ').next().unwrap_or(package)
}

/// The directory in `name v0.0.0 (/absolute/dir)`, relative to the root.
fn relative_dir(package: &str, root: &Path) -> Result<String> {
    let unreadable = || Failure(format!("cannot read a crate directory from `{package}`"));
    let (_, rest) = package.split_once(" (").ok_or_else(unreadable)?;
    let (dir, _) = rest.split_once(')').ok_or_else(unreadable)?;
    let relative = Path::new(dir)
        .strip_prefix(root)
        .map_err(|_| unreadable())?;
    Ok(relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_listing_gives_crates_and_their_workspace_dependencies() {
        let listing = "\
0alpha v0.0.0 (/work/core/alpha)

0beta v0.0.0 (/work/apps/beta)
1alpha v0.0.0 (/work/core/alpha)
1serde v1.0.0
[dev-dependencies]
1alpha v0.0.0 (/work/core/alpha)
";
        let members = parse_tree(listing, Path::new("/work")).unwrap();
        assert_eq!(
            members,
            [
                Member {
                    name: "alpha".into(),
                    dir: "core/alpha".into(),
                    uses: vec![]
                },
                Member {
                    name: "beta".into(),
                    dir: "apps/beta".into(),
                    uses: vec!["alpha".into()]
                },
            ]
        );
    }

    #[test]
    fn a_crate_outside_the_root_is_an_error() {
        let listing = "0alpha v0.0.0 (/elsewhere/alpha)\n";
        assert!(parse_tree(listing, Path::new("/work")).is_err());
    }

    #[test]
    fn toolchain_file_installs_every_portability_target() {
        for target in PORTABILITY_TARGETS {
            assert!(
                TOOLCHAIN_FILE.contains(&format!("\"{target}\"")),
                "rust-toolchain.toml does not list {target}"
            );
        }
    }
}
