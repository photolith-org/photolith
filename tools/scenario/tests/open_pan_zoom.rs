// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! End-to-end serialized scenario: open, fit, zoom at point, and pan.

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
            r#"{{"command":"view.resize","document":{id},"width":{WIDTH},"height":{HEIGHT},"scale":1.0}}"#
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

#[test]
fn a_corner_and_a_step_scroll_the_view() {
    let mut scenario = Scenario::new();
    scenario.add_file("/pictures/ramp.png", test_image(600, 400).unwrap());
    scenario
        .send(r#"{"command":"document.open","file":"/pictures/ramp.png"}"#)
        .unwrap();
    scenario.settle();
    let document = scenario.active().unwrap();
    let id = document.0;
    for command in [
        format!(
            r#"{{"command":"view.resize","document":{id},"width":{WIDTH},"height":{HEIGHT},"scale":1.0}}"#
        ),
        format!(r#"{{"command":"view.actual-size","document":{id}}}"#),
        format!(r#"{{"command":"view.corner","document":{id},"corner":"bottom-right"}}"#),
        format!(r#"{{"command":"view.step","document":{id},"toward":"up","size":"small"}}"#),
    ] {
        scenario.send(&command).unwrap();
        scenario.settle();
    }
    assert_golden!(
        "stepped-up-from-the-corner",
        &scenario.picture(document, WIDTH, HEIGHT).unwrap()
    );

    // the canvas's bottom-right corner in the view's, then ten pixels up at 100%
    let view = scenario.topic(Topic::View).unwrap();
    let spans = &view["state"]["state"]["views"][0];
    let across = spans["across"]["position"].as_f64().unwrap();
    let down = spans["down"]["position"].as_f64().unwrap();
    assert_eq!(
        (across, down),
        (600.0 - 320.0, 400.0 - 240.0 - 10.0),
        "{view}"
    );
    let rejections = scenario.topic(Topic::Rejections).unwrap();
    assert_eq!(rejections["version"], 0, "{rejections}");
}
