// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checks that this machine can build and check the project, installs the
//! pinned cargo tools, turns on the project's git hooks, runs the
//! contributor's own setup when there is one, and names the exact command
//! for anything else.

use std::path::Path;

use crate::command::{self, Failure, Result};
use crate::workspace::{self, PORTABILITY_TARGETS, TOOLCHAIN_FILE};

/// How a tool reaches a machine.
enum Source {
    /// Built from crates.io with `cargo install`. Setup installs it.
    Cargo { package: &'static str },
    /// Published on the Python package index. The developer installs it;
    /// setup says how.
    Pip { package: &'static str },
}

/// A program the project check calls.
struct Tool {
    name: &'static str,
    /// The exact version the CI image installs.
    version: &'static str,
    /// Command that prints the installed version.
    probe: &'static [&'static str],
    source: Source,
}

const TOOLS: [Tool; 3] = [
    Tool {
        name: "cargo-deny",
        version: "0.20.2",
        probe: &["cargo", "deny", "--version"],
        source: Source::Cargo {
            package: "cargo-deny",
        },
    },
    Tool {
        name: "typos",
        version: "1.52.2",
        probe: &["typos", "--version"],
        source: Source::Cargo {
            package: "typos-cli",
        },
    },
    Tool {
        name: "reuse",
        version: "6.3.0",
        probe: &["reuse", "--version"],
        source: Source::Pip { package: "reuse" },
    },
];

/// Toolchain components the check and the editor need, each with a command
/// that only works when the component is installed.
const COMPONENTS: [(&str, &[&str]); 3] = [
    ("rustfmt", &["cargo", "fmt", "--version"]),
    ("clippy", &["cargo", "clippy", "--version"]),
    ("rust-analyzer", &["rust-analyzer", "--version"]),
];

/// A system library the Linux interface builds against.
struct Library {
    /// Name known to `pkg-config`.
    module: &'static str,
    /// The oldest version the bindings' version features allow: the GNOME
    /// runtime's.
    minimum: &'static str,
    /// Fedora package that provides the development files.
    fedora: &'static str,
}

const LIBRARIES: [Library; 2] = [
    Library {
        module: "gtk4",
        minimum: "4.24",
        fedora: "gtk4-devel",
    },
    Library {
        module: "libadwaita-1",
        minimum: "1.10",
        fedora: "libadwaita-devel",
    },
];

/// What was found, or what is wrong together with the command that fixes it.
type Finding = std::result::Result<String, String>;

/// Checks the machine and installs the cargo tools. Fails if anything is
/// still missing afterwards.
pub(crate) fn run() -> Result<()> {
    let mut missing = 0_usize;
    let mut report = |finding: Finding| match finding {
        Ok(found) => println!("  ok       {found}"),
        Err(problem) => {
            println!("  missing  {problem}");
            missing += 1;
        }
    };

    println!("toolchain");
    report(toolchain());
    for (component, probe) in COMPONENTS {
        report(component_runs(component, probe));
    }
    for target in PORTABILITY_TARGETS {
        report(target_installed(target));
    }

    if cfg!(target_os = "linux") {
        println!("system libraries");
        for library in &LIBRARIES {
            report(library_found(library));
        }
        report(resource_compiler_found());
    }

    println!("tools");
    report(git_found());
    report(hooks_enabled());
    report(local_setup());
    for tool in &TOOLS {
        report(tool_ready(tool));
    }

    if missing == 0 {
        println!("this machine is ready");
        Ok(())
    } else {
        Err(Failure(format!(
            "{missing} thing(s) missing; fix them and run `cargo xtask setup` again"
        )))
    }
}

/// The Rust version `rust-toolchain.toml` pins.
fn pinned_channel() -> Option<&'static str> {
    TOOLCHAIN_FILE
        .lines()
        .find_map(|line| line.strip_prefix("channel = \"")?.strip_suffix('"'))
}

fn toolchain() -> Finding {
    let pinned = pinned_channel().ok_or("rust-toolchain.toml names no channel")?;
    let reported = command::output("rustc", &["--version"]).map_err(|failure| failure.0)?;
    if reported.split(' ').nth(1) == Some(pinned) {
        Ok(format!("rustc {pinned}"))
    } else {
        Err(format!(
            "rustc is `{}` but the project pins {pinned}. Install rustup: it reads rust-toolchain.toml and installs that version",
            reported.trim()
        ))
    }
}

fn component_runs(component: &str, probe: &[&str]) -> Finding {
    match probe_output(probe) {
        Some(_) => Ok(component.to_owned()),
        None => Err(format!(
            "{component} does not run: `rustup component add {component}`"
        )),
    }
}

fn target_installed(target: &str) -> Finding {
    let libdir = command::output("rustc", &["--print", "target-libdir", "--target", target])
        .map_err(|failure| failure.0)?;
    if Path::new(libdir.trim()).is_dir() {
        Ok(format!("target {target}"))
    } else {
        Err(format!(
            "target {target} is not installed: `rustup target add {target}`"
        ))
    }
}

fn library_found(library: &Library) -> Finding {
    let Library {
        module,
        minimum,
        fedora,
    } = library;
    let Ok(version) = command::output("pkg-config", &["--modversion", module]) else {
        return Err(format!(
            "{module} development files not found. Fedora: `sudo dnf install {fedora}`"
        ));
    };
    let version = version.trim();
    let at_least = format!("--atleast-version={minimum}");
    match command::output("pkg-config", &[&at_least, module]) {
        Ok(_) => Ok(format!("{module} {version}")),
        Err(_) => Err(format!(
            "{module} is {version}; {minimum} or newer is needed, as in the GNOME runtime"
        )),
    }
}

/// The program the GTK app's build runs to bundle its icons.
fn resource_compiler_found() -> Finding {
    match command::output("glib-compile-resources", &["--version"]) {
        Ok(version) => Ok(format!("glib-compile-resources {}", version.trim())),
        Err(_) => Err(
            "glib-compile-resources not found. Fedora: `sudo dnf install glib2-devel`".to_owned(),
        ),
    }
}

fn git_found() -> Finding {
    match command::output("git", &["--version"]) {
        Ok(version) => Ok(version.trim().to_owned()),
        Err(_) => Err("git not found; install it with the system package manager".to_owned()),
    }
}

/// Points git at the hooks in `.githooks`. Every worktree of the clone
/// shares the setting, so every commit and push runs their checks, whoever
/// makes it.
fn hooks_enabled() -> Finding {
    match command::output("git", &["config", "core.hooksPath", ".githooks"]) {
        Ok(_) => Ok("git hooks from .githooks".to_owned()),
        Err(failure) => Err(format!("cannot turn on the git hooks: {failure}")),
    }
}

/// Runs the contributor's own setup, `.agents/local/setup.sh`, when there is
/// one (`AGENTS.md`, "Local notes"): it writes the settings their agents need
/// in this checkout.
fn local_setup() -> Finding {
    let script = workspace::root()
        .map_err(|failure| failure.0)?
        .join(".agents/local/setup.sh");
    if !script.is_file() {
        return Ok("no local setup in .agents/local".to_owned());
    }
    let shown = script.display().to_string();
    match command::run("bash", &[&shown]) {
        Ok(()) => Ok(format!("local setup from {shown}")),
        Err(failure) => Err(format!("the local setup failed: {failure}")),
    }
}

fn tool_ready(tool: &Tool) -> Finding {
    let Tool { name, version, .. } = tool;
    if installed(tool) {
        return Ok(format!("{name} {version}"));
    }
    match tool.source {
        Source::Cargo { package } => {
            let spec = format!("{package}@{version}");
            println!("  install  {spec}");
            command::run(command::cargo(), &["install", "--locked", &spec])
                .map_err(|failure| failure.0)?;
            if installed(tool) {
                Ok(format!("{name} {version}, installed now"))
            } else {
                Err(format!(
                    "{spec} was installed but `{}` does not report that version; check that cargo's bin directory is on the path",
                    tool.probe.join(" ")
                ))
            }
        }
        Source::Pip { package } => Err(format!(
            "{name} {version} not found: `pipx install {package}=={version}`"
        )),
    }
}

/// Whether the tool's probe reports exactly the pinned version.
fn installed(tool: &Tool) -> bool {
    probe_output(tool.probe)
        .is_some_and(|text| text.split_whitespace().any(|word| word == tool.version))
}

fn probe_output(probe: &[&str]) -> Option<String> {
    let (program, args) = probe.split_first()?;
    command::output(*program, args).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimum_rust_version_is_the_pinned_toolchain() {
        let manifest = include_str!("../../Cargo.toml");
        let minimum = manifest
            .lines()
            .find_map(|line| line.strip_prefix("rust-version = \"")?.strip_suffix('"'))
            .unwrap();
        let pinned = pinned_channel().unwrap();
        assert!(
            pinned.starts_with(&format!("{minimum}.")),
            "rust-version {minimum} and toolchain {pinned} differ"
        );
    }

    #[test]
    fn library_minimums_match_the_bindings_version_features() {
        let manifest = include_str!("../../Cargo.toml");
        for (library, crate_name) in LIBRARIES.iter().zip(["gtk4", "libadwaita"]) {
            let line = manifest
                .lines()
                .find(|line| line.contains(&format!("package = \"{crate_name}\"")))
                .unwrap();
            let feature = format!("\"v{}\"", library.minimum.replace('.', "_"));
            assert!(line.contains(&feature), "{line} lacks {feature}");
        }
    }

    #[test]
    fn ci_image_installs_each_library() {
        let image = include_str!("../../tools/ci/Containerfile");
        for library in &LIBRARIES {
            assert!(
                image.contains(library.fedora),
                "the CI image does not install {}",
                library.fedora
            );
        }
    }

    #[test]
    fn ci_image_installs_each_tool_at_the_pinned_version() {
        let image = include_str!("../../tools/ci/Containerfile");
        for tool in &TOOLS {
            let spec = match tool.source {
                Source::Cargo { package } => format!("{package}@{}", tool.version),
                Source::Pip { package } => format!("{package}=={}", tool.version),
            };
            assert!(
                image.contains(&spec),
                "the CI image does not install {spec}"
            );
        }
    }
}
