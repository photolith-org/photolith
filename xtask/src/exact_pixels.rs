// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Verifies 1:1 device-pixel rendering at 100% zoom across four display scales.

use crate::command::{Failure, Result};
use crate::{sample, ui_shot, workspace};

/// Display scales in quarter steps: 1, 1.25, 1.5, and 2.
const SCALES: [u32; 4] = [4, 5, 6, 8];

const WINDOW: &str = "1000x700";

/// `[x, y, width, height]` inside the initial clear canvas, clear of rounded corners and scrollbars.
/// Multiples of 4 so every scale in `SCALES` yields integer device coordinates.
const AREA: [u32; 4] = [88, 168, 480, 440];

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
