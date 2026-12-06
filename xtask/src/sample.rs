// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Generates benchmark/test sample images and validates screenshots via `tools/sample`.

use std::path::Path;

use crate::command::{self, Failure, Result};

const FOLDER: &str = "target/samples";

pub(crate) fn run(options: &[String]) -> Result<()> {
    let [name] = options else {
        return Err(Failure(
            "`sample` takes the name of one sample, such as `large-image`".to_owned(),
        ));
    };
    make(name).map(drop)
}

pub(crate) fn make(name: &str) -> Result<String> {
    tool(&[name, FOLDER])?;
    Ok(format!("{FOLDER}/{name}.png"))
}

pub(crate) fn check_places(picture: &Path, area: [u32; 4]) -> Result<()> {
    let picture = picture.display().to_string();
    let area = area.map(|side| side.to_string());
    let area = area.iter().map(String::as_str);
    let args: Vec<&str> = ["check", &picture].into_iter().chain(area).collect();
    tool(&args)
}

fn tool(args: &[&str]) -> Result<()> {
    // Release profile avoids slow debug PNG encoding on large samples.
    let tool = [
        "run",
        "--release",
        "--locked",
        "--package",
        "photolith-sample",
        "--",
    ];
    command::run(command::cargo(), &[&tool[..], args].concat())
}

#[cfg(test)]
mod tests {
    use super::run;

    #[test]
    fn it_takes_one_name() {
        assert!(run(&[]).is_err());
        assert!(run(&["large-image".to_owned(), "more".to_owned()]).is_err());
    }
}
