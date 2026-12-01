// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checks in the real window that at 100% each pixel of the display is one
//! of the image's, unchanged, whatever the display's scale.

use crate::command::{Failure, Result};
use crate::{sample, ui_shot, workspace};

/// The display scales checked, in quarters: 1, 1.25, 1.5 and 2.
const SCALES: [u32; 4] = [4, 5, 6, 8];

/// The window's size, in its own measure.
const WINDOW: &str = "1000x700";

/// The part of the window checked, in its own measure: x, y, width and
/// height. It is inside the canvas as the panels stand at first, clear of
/// its rounded corners and scroll bars. Quarters of each are whole, so it
/// is whole pixels at every scale.
const AREA: [u32; 4] = [88, 168, 480, 440];

/// Takes a screenshot at each scale and checks its pixels. `options` may
/// name the app to show, as `ui-shot`'s `--app` does.
pub(crate) fn run(options: &[String]) -> Result<()> {
    let app = match options {
        [] => &[],
        [option, _] if option == "--app" => options,
        _ => {
            return Err(Failure(
                "`exact-pixels` takes `--app <file>` at most".to_owned(),
            ));
        }
    };
    let image = workspace::root()?.join(sample::make("pixel-places")?);
    for quarters in SCALES {
        let scale = (f64::from(quarters) / 4.0).to_string();
        println!("==> display scale {scale}");
        let image = image.display().to_string();
        let options = [
            ["--scale", &scale],
            ["--open", &image],
            ["--size", WINDOW],
            ["--arrange", "actual-size"],
        ];
        let options = options.concat().into_iter().map(str::to_owned);
        let options: Vec<String> = options.chain(app.iter().cloned()).collect();
        let picture = ui_shot::take(&options)?;
        sample::check_places(&picture, at_scale(quarters))?;
    }
    println!("at every scale, each pixel is the image's own");
    Ok(())
}

/// [`AREA`] in the display's pixels, at a scale in quarters.
fn at_scale(quarters: u32) -> [u32; 4] {
    AREA.map(|side| side / 4 * quarters)
}

#[cfg(test)]
mod tests {
    use super::{AREA, SCALES, at_scale, run};

    #[test]
    fn it_takes_the_app_and_nothing_else() {
        for wrong in [&["--app"][..], &["--scale", "2"], &["--app", "a", "b"]] {
            let options: Vec<String> = wrong.iter().map(ToString::to_string).collect();
            assert!(run(&options).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn the_area_is_whole_pixels_at_every_scale() {
        assert!(AREA.iter().all(|side| side % 4 == 0));
        let areas = SCALES.map(at_scale);
        assert_eq!(areas[0], AREA);
        assert_eq!(areas[1], [110, 210, 600, 550]);
        assert_eq!(areas[3], [176, 336, 960, 880]);
    }
}
