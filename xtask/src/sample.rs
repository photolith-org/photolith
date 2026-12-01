// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Makes a picture that measurements use, with `tools/sample`.

use crate::command::{self, Failure, Result};

/// Where the pictures go, under the workspace root.
const FOLDER: &str = "target/samples";

/// Makes the sample the one option names.
pub(crate) fn run(options: &[String]) -> Result<()> {
    let [name] = options else {
        return Err(Failure(
            "`sample` takes the name of one sample, such as `large-image`".to_owned(),
        ));
    };
    make(name).map(drop)
}

/// Makes the sample `name` and gives its path under the workspace root.
pub(crate) fn make(name: &str) -> Result<String> {
    // an unoptimized build takes many times as long
    let args = ["run", "--release", "--locked", "--package"];
    let program = ["photolith-sample", "--", name, FOLDER];
    command::run(command::cargo(), &[args, program].concat())?;
    Ok(format!("{FOLDER}/{name}.png"))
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
