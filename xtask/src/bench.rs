// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs core benchmarks (`tools/bench`) or the window's frame pacing while it pans and zooms (`--window`).

use std::fs;

use crate::command::{self, Failure, Result};
use crate::{sample, workspace};

/// Isolated XDG home under target/ so benchmarks do not touch user config.
const SETTINGS: &str = "target/bench";

pub(crate) fn run(options: &[String]) -> Result<()> {
    match options {
        [] => core(&sample::make("large-image")?),
        [option] if option == "--window" => window(&sample::make("large-image")?),
        _ => Err(Failure("`bench` takes `--window` at most".to_owned())),
    }
}

fn core(image: &str) -> Result<()> {
    let package = ["--package", "photolith-bench", "--", image];
    let args = [&["run", "--release", "--locked"], &package[..]].concat();
    command::run(command::cargo(), &args)
}

fn window(image: &str) -> Result<()> {
    let build = ["build", "--release", "--locked"];
    let package = ["--package", "photolith-gtk", "--features", "devtools"];
    command::run(command::cargo(), &[&build[..], &package].concat())?;

    let root = workspace::root()?;
    let settings = root.join(SETTINGS);
    let copy = format!("{SETTINGS}/another-image.png");
    let cannot = |error| Failure(format!("cannot prepare {}: {error}", settings.display()));
    if settings.exists() {
        fs::remove_dir_all(&settings).map_err(cannot)?;
    }
    fs::create_dir_all(&settings).map_err(cannot)?;
    fs::copy(root.join(image), root.join(&copy)).map_err(cannot)?;
    let own = |name: &str, folder: &str| format!("{name}={}", settings.join(folder).display());
    let (config, state) = (
        own("XDG_CONFIG_HOME", "config"),
        own("XDG_STATE_HOME", "state"),
    );
    println!("leave the window in front and the pointer still until it closes");
    let app = "target/release/photolith-gtk";
    let args = [&config, &state, app, "--measure", image, &copy];
    command::run("env", &args)
}

#[cfg(test)]
mod tests {
    use super::run;

    #[test]
    fn it_takes_the_window_and_nothing_else() {
        for wrong in [&["--fast"][..], &["--window", "--window"]] {
            let options: Vec<String> = wrong.iter().map(ToString::to_string).collect();
            assert!(run(&options).is_err(), "{wrong:?}");
        }
    }
}
