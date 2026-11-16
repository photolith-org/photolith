// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Running other programs from the workspace root.

use std::ffi::OsString;
use std::fmt;
use std::io;
use std::process::Command;

use crate::workspace;

/// Why a project command did not succeed, worded for the developer who ran it.
#[derive(Debug)]
pub(crate) struct Failure(pub(crate) String);

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub(crate) type Result<T> = std::result::Result<T, Failure>;

/// The cargo that started this program, so nested calls use the same toolchain.
pub(crate) fn cargo() -> OsString {
    std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"))
}

/// Runs `program` in the workspace root with its output shown as it comes.
/// Fails unless the program exits successfully.
pub(crate) fn run(program: impl Into<OsString>, args: &[&str]) -> Result<()> {
    let program = program.into();
    let shown = shown(&program, args);
    println!("    $ {shown}");
    let status = Command::new(&program)
        .args(args)
        .current_dir(workspace::root()?)
        .status()
        .map_err(|error| not_started(&shown, &error))?;
    if status.success() {
        Ok(())
    } else {
        Err(Failure(format!("`{shown}` ended with {status}")))
    }
}

/// Runs `program` in the workspace root and returns what it wrote to standard
/// output. Fails unless the program exits successfully.
pub(crate) fn output(program: impl Into<OsString>, args: &[&str]) -> Result<String> {
    let program = program.into();
    let shown = shown(&program, args);
    let output = Command::new(&program)
        .args(args)
        .current_dir(workspace::root()?)
        .output()
        .map_err(|error| not_started(&shown, &error))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(Failure(format!(
            "`{shown}` ended with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

fn shown(program: &OsString, args: &[&str]) -> String {
    let name = std::path::Path::new(program)
        .file_stem()
        .unwrap_or(program)
        .to_string_lossy();
    std::iter::once(name.as_ref())
        .chain(args.iter().copied())
        .collect::<Vec<_>>()
        .join(" ")
}

fn not_started(shown: &str, error: &io::Error) -> Failure {
    if error.kind() == io::ErrorKind::NotFound {
        Failure(format!(
            "`{shown}` could not start: the program is not installed. `cargo xtask setup` lists what this machine is missing"
        ))
    } else {
        Failure(format!("`{shown}` could not start: {error}"))
    }
}
