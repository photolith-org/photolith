// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! End-to-end serialized scenario: document tab reordering, notice urgency, and window state.

use photolith::Topic;
use photolith_scenario::{Scenario, test_image};

#[test]
fn document_tabs_reorder_through_serialized_commands() {
    let mut scenario = Scenario::new();
    let image = test_image(16, 16).unwrap();
    for path in ["/a.png", "/b.png", "/c.png"] {
        scenario.add_file(path, image.clone());
        scenario
            .send(&format!(r#"{{"command":"document.open","file":"{path}"}}"#))
            .unwrap();
    }
    scenario.settle();

    let docs = scenario.topic(Topic::Documents).unwrap();
    let list = docs["state"]["state"]["documents"].as_array().unwrap();
    let names: Vec<&str> = list.iter().map(|d| d["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["a.png", "b.png", "c.png"]);
    let third = list[2]["id"].as_u64().unwrap();

    scenario
        .send(&format!(
            r#"{{"command":"document.move","document":{third},"index":0}}"#
        ))
        .unwrap();
    scenario.settle();

    let docs = scenario.topic(Topic::Documents).unwrap();
    let names: Vec<&str> = docs["state"]["state"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["c.png", "a.png", "b.png"]);

    // past the end is the end
    scenario
        .send(&format!(
            r#"{{"command":"document.move","document":{third},"index":9}}"#
        ))
        .unwrap();
    scenario.settle();
    let docs = scenario.topic(Topic::Documents).unwrap();
    assert_eq!(docs["state"]["state"]["documents"][2]["name"], "c.png");
}

#[test]
fn window_geometry_and_about_metadata_publish_through_the_window_topic() {
    let mut scenario = Scenario::new();
    scenario.settle();

    let window = scenario.topic(Topic::Window).unwrap();
    let state = &window["state"]["state"];
    assert_eq!(state["geometry"]["width"], 1280);
    assert_eq!(state["geometry"]["height"], 800);
    assert_eq!(state["geometry"]["maximized"], false);
    assert_eq!(state["about"]["version"], env!("CARGO_PKG_VERSION"));
    let types = &state["opening"]["types"];
    assert_eq!(types[0]["media"], "image/png");
    assert_eq!(types[0]["extensions"][0], "png");

    scenario
        .send(r#"{"command":"window.geometry","width":1100,"height":720,"maximized":true}"#)
        .unwrap();
    scenario.settle();

    let window = scenario.topic(Topic::Window).unwrap();
    let geometry = &window["state"]["state"]["geometry"];
    assert_eq!(geometry["width"], 1100);
    assert_eq!(geometry["height"], 720);
    assert_eq!(geometry["maximized"], true);
}

#[test]
fn opening_an_unrecognized_file_publishes_a_brief_notice() {
    let mut scenario = Scenario::new();
    scenario.add_file("/notes.txt", b"hello".to_vec());
    scenario
        .send(r#"{"command":"document.open","file":"/notes.txt"}"#)
        .unwrap();
    scenario.settle();

    let notices = scenario.topic(Topic::Notices).unwrap();
    let entry = &notices["state"]["state"]["notices"][0];
    assert_eq!(entry["kind"], "brief");
}
