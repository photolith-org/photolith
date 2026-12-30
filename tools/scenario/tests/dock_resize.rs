// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! End-to-end serialized scenario: a dock column and a group take the sizes the user gives them.

use photolith::Topic;
use photolith_scenario::Scenario;
use serde_json::Value;

/// The open panel column at the documents' end.
fn open_column(layout: &Value) -> Option<&Value> {
    layout["state"]["state"]["end"]
        .as_array()?
        .iter()
        .find(|column| column["holds"]["fold"] == "open")
}

#[test]
fn dock_parts_have_no_size_until_the_user_gives_them_one() {
    let mut scenario = Scenario::new();
    scenario.settle();
    let layout = scenario.topic(Topic::Layout).unwrap();
    let open = open_column(&layout).unwrap();
    let group = &open["holds"]["groups"][0];
    assert!(open["holds"]["size"].is_null() && group["size"].is_null());
    let (column, group) = (&open["id"], &group["id"]);

    for command in [
        format!(r#"{{"command":"dock.resize-column","column":{column},"size":400}}"#),
        format!(r#"{{"command":"dock.resize-group","group":{group},"size":180}}"#),
    ] {
        scenario.send(&command).unwrap();
    }
    scenario.settle();

    let layout = scenario.topic(Topic::Layout).unwrap();
    let open = open_column(&layout).unwrap();
    assert_eq!(open["holds"]["size"], 400);
    assert_eq!(open["holds"]["groups"][0]["size"], 180);
    let rejections = scenario.topic(Topic::Rejections).unwrap();
    assert_eq!(rejections["version"], 0, "{rejections}");
}
