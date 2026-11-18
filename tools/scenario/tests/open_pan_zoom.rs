// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The first-light flow, headless and through the serialized form: open an
//! image, fit it, zoom in at a point, pan.

use photolith::Topic;
use photolith_golden::assert_golden;
use photolith_scenario::{Scenario, test_image};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

#[test]
fn open_fit_zoom_and_pan() {
    let mut scenario = Scenario::new();
    scenario.add_file("/pictures/ramp.png", test_image(600, 400).unwrap());

    scenario
        .send(r#"{"command":"document.open","file":"/pictures/ramp.png"}"#)
        .unwrap();
    scenario.settle();
    let document = scenario.active().unwrap();
    let id = document.0;
    scenario
        .send(&format!(
            r#"{{"command":"view.resize","document":{id},"width":{WIDTH},"height":{HEIGHT}}}"#
        ))
        .unwrap();
    scenario.settle();
    assert_golden!(
        "fitted",
        &scenario.picture(document, WIDTH, HEIGHT).unwrap()
    );

    let zoom = format!(
        r#"{{"command":"view.zoom","document":{id},"change":{{"by":"step-in"}},"anchor":{{"x":80.0,"y":60.0}}}}"#
    );
    scenario.send(&zoom).unwrap();
    scenario.settle();
    assert_golden!(
        "zoomed",
        &scenario.picture(document, WIDTH, HEIGHT).unwrap()
    );

    for _ in 0..3 {
        scenario
            .send(&format!(
                r#"{{"command":"view.pan","document":{id},"right":-20.0,"down":-15.0}}"#
            ))
            .unwrap();
    }
    scenario.settle();
    assert_golden!(
        "panned",
        &scenario.picture(document, WIDTH, HEIGHT).unwrap()
    );

    let view = scenario.topic(Topic::View).unwrap();
    let zoom = view["state"]["state"]["views"][0]["zoom"].as_f64().unwrap();
    assert!((zoom - 2.0 / 3.0).abs() < 1e-9, "{view}");
    let rejections = scenario.topic(Topic::Rejections).unwrap();
    assert_eq!(rejections["version"], 0, "{rejections}");
}
