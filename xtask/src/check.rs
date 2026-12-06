// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The project check: every step CI runs, in order, stopping at the first
//! failure.

use crate::command::{self, Failure, Result};
use crate::workspace::{self, PORTABILITY_TARGETS};
use crate::{icons, layering, literals, logo, names};

/// How much of the check to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Everything. This is what CI runs.
    Full,
    /// The steps quick enough to run after every change. Leaves out the full
    /// build, the license audit and the portability check.
    Fast,
}

/// Whether the banned-names step can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Names {
    Checked,
    /// The list is not available here: a pull request from a fork, or a
    /// contributor's machine. The step runs when the change is merged.
    Unavailable,
}

/// Runs the check. Fails at the first step that fails.
pub(crate) fn run(scope: Scope, names: Names) -> Result<()> {
    step("format", format)?;
    match names {
        Names::Checked => step("names", names::check)?,
        Names::Unavailable => println!("==> names: skipped; runs on merge"),
    }
    step("spelling", spelling)?;
    step("license headers", license_headers)?;
    step("layering", layering::check)?;
    step("literals", literals::check)?;
    step("icons", icons::check)?;
    step("logo", logo::check)?;
    step("lint", lint)?;
    if scope == Scope::Full {
        step("build", build)?;
    }
    step("tests", tests)?;
    match scope {
        Scope::Full => {
            step("license audit", license_audit)?;
            step("portability", portability)?;
            println!("check passed");
        }
        Scope::Fast => {
            println!("fast check passed; build, license audit and portability were left out");
        }
    }
    Ok(())
}

fn step(title: &str, run: fn() -> Result<()>) -> Result<()> {
    println!("==> {title}");
    run().map_err(|failure| Failure(format!("{title}: {failure}")))
}

fn format() -> Result<()> {
    command::run(command::cargo(), &["fmt", "--all", "--check"])
}

fn spelling() -> Result<()> {
    command::run("typos", &[])
}

fn license_headers() -> Result<()> {
    command::run("reuse", &["lint"])
}

fn lint() -> Result<()> {
    command::run(
        command::cargo(),
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--locked",
            "--",
            "--deny",
            "warnings",
        ],
    )
}

fn build() -> Result<()> {
    command::run(
        command::cargo(),
        &[
            "build",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--locked",
        ],
    )
}

/// Unit, integration and scenario tests of every crate.
pub(crate) fn tests() -> Result<()> {
    command::run(
        command::cargo(),
        &["test", "--workspace", "--all-features", "--locked"],
    )
}

fn license_audit() -> Result<()> {
    command::run(command::cargo(), &["deny", "--locked", "check"])
}

/// Compile-checks the core crates for each target in [`PORTABILITY_TARGETS`].
pub(crate) fn portability() -> Result<()> {
    let members = workspace::members()?;
    let mut base = vec!["check", "--locked"];
    for member in members.iter().filter(|member| member.is_core()) {
        base.extend(["--package", &member.name]);
    }
    for target in PORTABILITY_TARGETS {
        let mut args = base.clone();
        args.extend(["--target", target]);
        command::run(command::cargo(), &args)?;
    }
    Ok(())
}
