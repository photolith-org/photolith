// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! End-to-end serialized scenario: dock parts resized to an exact size and by queued steps.

use photolith::Topic;
use photolith_scenario::Scenario;
use serde_json::Value;

/// The open panel column at the window's right: its id, its width, and its first group's id
/// and height.
fn open_column(layout: &Value) -> Option<(u64, u64, u64, u64)> {
    layout["state"]["state"]["right"]
        .as_array()?
        .iter()
        .find(|column| column["holds"]["fold"] == "open")
        .and_then(|column| {
            let group = &column["holds"]["groups"][0];
            Some((
                column["id"].as_u64()?,
                column["holds"]["size"].as_u64()?,
                group["id"].as_u64()?,
                group["size"].as_u64()?,
            ))
        })
}

#[test]
fn dock_parts_take_an_exact_size_and_every_queued_step() {
    let mut scenario = Scenario::new();
    scenario.settle();
    let layout = scenario.topic(Topic::Layout).unwrap();
    let (column, _, group, height) = open_column(&layout).unwrap();
    let step = layout["state"]["state"]["sizes"]["step"].as_u64().unwrap();

    scenario
        .send(&format!(
            r#"{{"command":"dock.resize-column","column":{column},"change":{{"by":"to","size":400}}}}"#
        ))
        .unwrap();
    // repeats of a held key, sent before any of them is carried out
    let widen = format!(
        r#"{{"command":"dock.resize-column","column":{column},"change":{{"by":"step","way":"larger","most":1000}}}}"#
    );
    let shorten = format!(
        r#"{{"command":"dock.resize-group","group":{group},"change":{{"by":"step","way":"smaller","most":1000}}}}"#
    );
    for _ in 0..3 {
        scenario.send(&widen).unwrap();
        scenario.send(&shorten).unwrap();
    }
    scenario.settle();

    let layout = scenario.topic(Topic::Layout).unwrap();
    let sizes = open_column(&layout).map(|(_, width, _, height)| (width, height));
    assert_eq!(sizes, Some((400 + 3 * step, height - 3 * step)), "{layout}");
    let rejections = scenario.topic(Topic::Rejections).unwrap();
    assert_eq!(rejections["version"], 0, "{rejections}");
}
