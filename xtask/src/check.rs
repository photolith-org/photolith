// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! CI verification pipeline (`cargo xtask check`), failing fast on the first error.

use crate::command::{self, Failure, Result};
use crate::workspace::{self, PORTABILITY_TARGETS};
use crate::{icons, layering, literals, logo, names};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Full,
    /// Skips full build, license audit, and cross-target portability checks.
    Fast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Names {
    Checked,
    /// Skipped when the private banned-terms list is absent (e.g. fork PRs).
    Unavailable,
}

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

pub(crate) fn tests() -> Result<()> {
    command::run(
        command::cargo(),
        &["test", "--workspace", "--all-features", "--locked"],
    )
}

fn license_audit() -> Result<()> {
    command::run(command::cargo(), &["deny", "--locked", "check"])
}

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
