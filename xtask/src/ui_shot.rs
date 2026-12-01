// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Takes a screenshot of the app without a display: the app runs under a
//! headless display server in a container, which reaches nothing of the
//! desktop. `tools/ui-shot` has the container's recipe and what runs in it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::command::{self, Failure, Result};
use crate::workspace;

/// The container's recipe, and the folder it is built from.
const RECIPE: &str = "tools/ui-shot/Containerfile";
const CONTEXT: &str = "tools/ui-shot";

/// What runs in the container.
const SCRIPT: &str = "tools/ui-shot/shoot.sh";

/// The image's name, on this machine only.
const IMAGE: &str = "localhost/photolith-ui-shot";

/// What goes into the container and what comes out of it, under the
/// workspace root.
const FOLDER: &str = "target/ui-shot";

/// The app's name in the container.
const APP: &str = "photolith-gtk";

/// The screenshot's name.
const PICTURE: &str = "screenshot.png";

/// What the container may do: nothing on the network, nothing to its own
/// files, and none of what a container is otherwise allowed. It ends after
/// two minutes, whatever it does.
const LIMITS: [&str; 10] = [
    "--rm",
    "--pull=never",
    "--network=none",
    "--cap-drop=all",
    "--security-opt=no-new-privileges",
    "--read-only",
    "--tmpfs=/tmp:rw,mode=1777",
    "--userns=keep-id",
    "--pids-limit=512",
    "--timeout=120",
];

/// The screenshot asked for.
#[derive(Debug, PartialEq)]
struct Shot {
    /// The app to show; without one, it is built first.
    app: Option<PathBuf>,
    /// Display pixels for each pixel of the app's own measure.
    scale: f64,
    /// The file to open.
    open: Option<PathBuf>,
    /// Options for the app, as they are.
    passed: Vec<String>,
}

impl Shot {
    fn from_options(options: &[String]) -> Result<Self> {
        let mut shot = Self {
            app: None,
            scale: 1.0,
            open: None,
            passed: Vec::new(),
        };
        let mut words = options.iter();
        while let Some(option) = words.next() {
            let value = words
                .next()
                .ok_or_else(|| Failure(format!("`{option}` needs a value")))?;
            match option.as_str() {
                "--scale" => {
                    let scale = value.parse().ok();
                    shot.scale = scale
                        .filter(|scale: &f64| scale.is_finite() && *scale > 0.0)
                        .ok_or_else(|| Failure(format!("`{value}` is not a display scale")))?;
                }
                "--app" => shot.app = Some(PathBuf::from(value)),
                "--open" => shot.open = Some(PathBuf::from(value)),
                "--size" | "--arrange" => shot.passed.extend([option.clone(), value.clone()]),
                unknown => {
                    return Err(Failure(format!(
                        "`ui-shot` has no option `{unknown}`; `cargo xtask help` lists the options"
                    )));
                }
            }
        }
        Ok(shot)
    }

    /// Where the file to open is in the container, if there is one.
    fn opened(&self) -> Result<Option<String>> {
        let Some(open) = &self.open else {
            return Ok(None);
        };
        let name = open.file_name().and_then(|name| name.to_str());
        let name = name.ok_or_else(|| Failure(format!("{} names no file", open.display())))?;
        Ok(Some(format!("/in/open/{name}")))
    }

    /// Podman's arguments: the app may read `inside` and write to `out`,
    /// and reaches no other folder of this machine.
    fn arguments(&self, inside: &Path, out: &Path) -> Result<Vec<String>> {
        let mut arguments = vec!["run".to_owned()];
        arguments.extend(LIMITS.map(str::to_owned));
        arguments.extend([
            format!("--volume={}:/in:ro,Z", inside.display()),
            format!("--volume={}:/out:rw,Z", out.display()),
            IMAGE.to_owned(),
            "/in/shoot.sh".to_owned(),
            self.scale.to_string(),
            "--screenshot".to_owned(),
            format!("/out/{PICTURE}"),
        ]);
        if let Some(opened) = self.opened()? {
            arguments.extend(["--open".to_owned(), opened]);
        }
        arguments.extend(self.passed.iter().cloned());
        Ok(arguments)
    }
}

/// Takes the screenshot `options` ask for and says where it is.
pub(crate) fn run(options: &[String]) -> Result<()> {
    println!("{}", take(options)?.display());
    Ok(())
}

/// Takes the screenshot `options` ask for and gives its path.
pub(crate) fn take(options: &[String]) -> Result<PathBuf> {
    let shot = Shot::from_options(options)?;
    let opened = shot.opened()?;
    require_podman()?;
    let root = workspace::root()?;
    let app = match &shot.app {
        Some(app) => app.clone(),
        None => build(&root)?,
    };
    let folder = root.join(FOLDER);
    let (inside, out) = (folder.join("in"), folder.join("out"));
    for fresh in [&inside, &out] {
        clear(fresh).map_err(|error| cannot("make", fresh, &error))?;
    }
    fs::copy(&app, inside.join(APP)).map_err(|error| cannot("copy", &app, &error))?;
    copy(&root.join(SCRIPT), &inside)?;
    if let (Some(open), Some(_)) = (&shot.open, opened) {
        let folder = inside.join("open");
        clear(&folder).map_err(|error| cannot("make", &folder, &error))?;
        copy(open, &folder)?;
    }

    // only a change to the recipe, or a first run, uses the network
    command::run(
        "podman",
        &[
            "build", "--quiet", "--tag", IMAGE, "--file", RECIPE, CONTEXT,
        ],
    )?;
    let arguments = shot.arguments(&inside, &out)?;
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    command::run("podman", &arguments)
        .map_err(|_| Failure("no screenshot was taken; the reason is above".to_owned()))?;
    let picture = out.join(PICTURE);
    if !picture.is_file() {
        return Err(Failure("the app ended without a screenshot".to_owned()));
    }
    Ok(picture)
}

/// Builds the app with its screenshot option, and gives its path.
fn build(root: &Path) -> Result<PathBuf> {
    let package = ["build", "--locked", "--package", "photolith-gtk"];
    let features = ["--features", "devtools"];
    command::run(command::cargo(), &[&package[..], &features].concat())?;
    Ok(root.join("target/debug/photolith-gtk"))
}

/// Fails unless Podman is here and runs without administrator rights.
fn require_podman() -> Result<()> {
    let rootless = command::output(
        "podman",
        &["info", "--format", "{{.Host.Security.Rootless}}"],
    )
    .map_err(|failure| Failure(format!("`ui-shot` needs Podman: {failure}")))?;
    if rootless.trim() == "true" {
        Ok(())
    } else {
        Err(Failure(
            "`ui-shot` runs Podman only as a normal user, never as an administrator".to_owned(),
        ))
    }
}

/// Leaves `folder` there and empty.
fn clear(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::create_dir_all(folder)
}

/// Copies `file` into `folder` under its own name.
fn copy(file: &Path, folder: &Path) -> Result<()> {
    let name = file.file_name().unwrap_or_default();
    fs::copy(file, folder.join(name))
        .map(drop)
        .map_err(|error| cannot("copy", file, &error))
}

fn cannot(act: &str, path: &Path, error: &io::Error) -> Failure {
    Failure(format!("cannot {act} {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::Shot;

    fn shot(words: &[&str]) -> crate::command::Result<Shot> {
        let options: Vec<String> = words.iter().map(ToString::to_string).collect();
        Shot::from_options(&options)
    }

    #[test]
    fn the_options_are_taken_or_passed_on() {
        let taken = shot(&[
            "--size",
            "800x600",
            "--app",
            "c/app",
            "--scale",
            "1.25",
            "--open",
            "a/b.png",
            "--arrange",
            "zoom-in",
        ])
        .unwrap();
        assert_eq!(
            taken,
            Shot {
                app: Some(PathBuf::from("c/app")),
                scale: 1.25,
                open: Some(PathBuf::from("a/b.png")),
                passed: ["--size", "800x600", "--arrange", "zoom-in"]
                    .map(str::to_owned)
                    .into(),
            }
        );
        for wrong in [
            &["--scale"][..],
            &["--scale", "0"],
            &["--scale", "NaN"],
            &["--scale", "1, 0"],
            &["--screenshot", "/out/a.png"],
            &["a.png"],
        ] {
            assert!(shot(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn the_container_reaches_two_folders_and_no_network() {
        let shot = shot(&["--open", "/home/someone/a.png"]).unwrap();
        let arguments = shot.arguments(Path::new("/w/in"), Path::new("/w/out"));
        let arguments = arguments.unwrap();
        let image = arguments.iter().position(|word| word == super::IMAGE);
        let (podman, app) = arguments.split_at(image.unwrap());
        let shared: Vec<&String> = podman
            .iter()
            .filter(|word| word.contains("/w/") || word.contains("--mount"))
            .collect();
        assert_eq!(
            shared,
            ["--volume=/w/in:/in:ro,Z", "--volume=/w/out:/out:rw,Z"]
        );
        for limit in [
            "--network=none",
            "--cap-drop=all",
            "--read-only",
            "--security-opt=no-new-privileges",
        ] {
            assert!(podman.iter().any(|word| word == limit), "{limit}");
        }
        for word in podman {
            let opens_up = ["--env", "--privileged", "--device", "--ipc", "--pid="];
            assert!(
                !opens_up.iter().any(|option| word.starts_with(option)),
                "{word}"
            );
        }
        assert!(!arguments.iter().any(|word| word.contains("/home/")));
        assert_eq!(app[5..], ["--open", "/in/open/a.png"]);
    }

    #[test]
    fn the_script_checks_for_the_container_before_it_starts_a_bus() {
        // read, never run: without the check it would start one right here
        let script = include_str!("../../tools/ui-shot/shoot.sh");
        assert_eq!(script.matches("dbus-run-session").count(), 1);
        let main = script.split_once("\nmain() {\n").unwrap().1;
        assert!(main.starts_with("  require_container\n"));
        assert!(main.contains("dbus-run-session"));
        let check = script.split_once("\nrequire_container() {\n").unwrap().1;
        let check = check.split_once("\n}\n").unwrap().0;
        assert!(check.contains("[[ ! -e /run/.containerenv ]]") && check.contains("fail "));
        let fail = script.split_once("\nfail() {\n").unwrap().1;
        assert!(fail.split_once("\n}\n").unwrap().0.ends_with("  exit 1"));
    }

    #[test]
    fn the_base_image_is_the_ci_images() {
        let base = |recipe: &'static str| recipe.lines().find(|line| line.starts_with("FROM "));
        let ours = base(include_str!("../../tools/ui-shot/Containerfile"));
        assert!(ours.is_some_and(|line| line.contains("@sha256:")));
        assert_eq!(ours, base(include_str!("../../tools/ci/Containerfile")));
    }
}
