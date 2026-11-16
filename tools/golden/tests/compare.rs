// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The comparison, run against a directory that stands in for a crate.

#![expect(
    clippy::unwrap_used,
    reason = "the lint guards code that handles input; a test that panics has simply failed"
)]

use std::fs;
use std::path::PathBuf;

use photolith_golden::{Picture, compare};

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

/// An empty directory of this test's own.
fn crate_directory(test: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    if directory.exists() {
        fs::remove_dir_all(&directory).unwrap();
    }
    directory
}

fn golden(directory: &std::path::Path, file: &str) -> PathBuf {
    directory.join("tests").join("golden").join(file)
}

#[test]
fn a_picture_with_nothing_stored_fails_and_is_left_to_look_at() {
    let directory = crate_directory("nothing-stored");
    let picture = Picture::filled(3, 2, RED);

    let failure = compare(&directory, "first", &picture).unwrap_err();
    assert!(failure.contains("no picture is stored"), "{failure}");
    assert!(failure.contains("cargo xtask golden accept"), "{failure}");
    assert!(golden(&directory, "first.actual.png").exists());
    assert!(!golden(&directory, "first.png").exists());
}

#[test]
fn an_accepted_picture_passes_and_the_leftover_is_removed() {
    let directory = crate_directory("accepted");
    let picture = Picture::filled(3, 2, RED);
    compare(&directory, "first", &picture).unwrap_err();
    fs::copy(
        golden(&directory, "first.actual.png"),
        golden(&directory, "first.png"),
    )
    .unwrap();

    assert_eq!(compare(&directory, "first", &picture), Ok(()));
    assert!(!golden(&directory, "first.actual.png").exists());
}

#[test]
fn a_changed_pixel_is_counted_and_located() {
    let directory = crate_directory("changed-pixel");
    let stored = Picture::filled(4, 3, RED);
    compare(&directory, "shape", &stored).unwrap_err();
    fs::rename(
        golden(&directory, "shape.actual.png"),
        golden(&directory, "shape.png"),
    )
    .unwrap();

    let mut changed = stored.clone();
    changed.place(2, 1, 1, &[255, 9, 0, 255]);
    let failure = compare(&directory, "shape", &changed).unwrap_err();
    assert!(failure.contains("1 of 12 pixels differ"), "{failure}");
    assert!(failure.contains("column 2 of row 1"), "{failure}");
    assert!(failure.contains("one channel is 9"), "{failure}");
    assert!(golden(&directory, "shape.actual.png").exists());
}

#[test]
fn a_picture_of_another_size_fails() {
    let directory = crate_directory("another-size");
    compare(&directory, "shape", &Picture::filled(4, 3, RED)).unwrap_err();
    fs::rename(
        golden(&directory, "shape.actual.png"),
        golden(&directory, "shape.png"),
    )
    .unwrap();

    let failure = compare(&directory, "shape", &Picture::filled(3, 4, RED)).unwrap_err();
    assert!(
        failure.contains("3x4 pixels and the stored picture is 4x3"),
        "{failure}"
    );
}

#[test]
fn a_placed_block_is_cut_at_the_edges_of_the_picture() {
    let block = [BLUE; 6].concat();
    let mut cut = Picture::filled(3, 3, RED);
    // Three columns by two rows, hanging over the left and the top edges,
    // then over the right and the bottom.
    cut.place(-2, -1, 3, &block);
    cut.place(2, 2, 3, &block);
    cut.place(40, 0, 3, &block);
    cut.place(0, -40, 3, &block);

    let mut expected = Picture::filled(3, 3, RED);
    expected.place(0, 0, 1, &BLUE);
    expected.place(2, 2, 1, &BLUE);
    assert_eq!(cut, expected);
}
