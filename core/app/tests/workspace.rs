// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dock workspace persistence, reset, and recovery tests.

#![expect(clippy::unwrap_used, reason = "a panic fails the test")]

use std::sync::Arc;

use photolith_app::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith_app::{
    App, ColumnEntry, ColumnId, Command, DockItem, DockPlace, Edge, Environment, Fold, GroupEntry,
    GroupId, Holds, Lanes, Panel, Place, Setup, SizeChange, Step, Stepper, Store, Way,
};

fn start(store: &Arc<MemoryStore>) -> (App, Stepper) {
    let (app, mut stepper) = App::stepped(Setup {
        files: Arc::new(MemoryFiles::default()),
        store: Arc::clone(store) as _,
        clock: Arc::new(ManualClock::default()),
        memory: 8 << 30,
        environment: Environment::default(),
        log: "/logs/photolith.log".to_owned(),
        signal: Arc::new(|_| {}),
    });
    settle(&mut stepper);
    (app, stepper)
}

fn settle(stepper: &mut Stepper) {
    while stepper.step() == Step::Worked {}
}

fn stored(store: &MemoryStore, place: Place, name: &str) -> Option<String> {
    let bytes = store.read(place, name).unwrap()?;
    Some(String::from_utf8(bytes).unwrap())
}

fn shape(app: &App) -> Vec<Vec<String>> {
    let layout = app.board().layout().state;
    let group = |group: &GroupEntry| {
        let panels: Vec<Panel> = group.panels.iter().map(|entry| entry.panel).collect();
        format!(
            "{panels:?} {:?} {} {:?}",
            group.front, group.collapsed, group.size
        )
    };
    let column = |column: &ColumnEntry| match &column.holds {
        Holds::Tools { lanes } => format!("{lanes:?}"),
        Holds::Panels { fold, size, groups } => {
            let groups: Vec<String> = groups.iter().map(group).collect();
            format!("{fold:?} {size:?} {groups:?}")
        }
    };
    [&layout.left, &layout.right, &layout.top, &layout.bottom]
        .map(|side| side.iter().map(column).collect())
        .into()
}

fn open_column(app: &App) -> (ColumnId, GroupEntry) {
    let layout = app.board().layout().state;
    layout
        .right
        .iter()
        .find_map(|column| match &column.holds {
            Holds::Panels {
                fold: Fold::Open,
                groups,
                ..
            } => Some((column.id, groups[0].clone())),
            _ => None,
        })
        .unwrap()
}

fn rearrange(app: &App, stepper: &mut Stepper) {
    let (column, group) = open_column(app);
    for command in [
        Command::DockLanes { lanes: Lanes::Two },
        Command::DockMove {
            item: DockItem::Panel {
                panel: Panel::Layers,
            },
            to: DockPlace::Column {
                edge: Edge::Bottom,
                index: 0,
            },
        },
        Command::DockShow { panel: Panel::Info },
        Command::DockClose {
            panel: Panel::Swatches,
        },
        Command::DockSelect {
            panel: Panel::Patterns,
        },
        Command::DockResizeColumn {
            column,
            change: SizeChange::To { size: 400 },
        },
        Command::DockResizeGroup {
            group: group.id,
            change: SizeChange::To { size: 180 },
        },
    ] {
        app.send(command).unwrap();
    }
    settle(stepper);
    assert_eq!(app.board().rejections().version, 0);
}

#[test]
fn the_dock_is_as_it_was_left_after_a_restart() {
    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    let default = shape(&app);
    rearrange(&app, &mut stepper);
    let left = shape(&app);
    assert_ne!(left, default);
    drop(app);

    let (app, _stepper) = start(&store);
    assert_eq!(shape(&app), left);
    assert_eq!(app.board().notices().version, 0);

    // where things stand is exported; their sizes describe this machine
    let places = stored(&store, Place::Config, "workspace.toml").unwrap();
    assert!(places.contains("\"layers\"") && !places.contains("400"));
    let sizes = stored(&store, Place::State, "state.toml").unwrap();
    assert_eq!(
        sizes,
        "version = 1\n\n[dock.columns]\ncolor = 400\n\n[dock.groups]\ncolor = 180\n"
    );
}

#[test]
fn the_restored_dock_can_be_rearranged() {
    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    rearrange(&app, &mut stepper);
    drop(app);

    let (app, mut stepper) = start(&store);
    let (column, group) = open_column(&app);
    for command in [
        Command::DockCollapse {
            group: group.id,
            collapsed: true,
        },
        Command::DockFold {
            column,
            fold: Fold::Icons,
        },
    ] {
        app.send(command).unwrap();
    }
    settle(&mut stepper);
    assert_eq!(app.board().rejections().version, 0);
    let left = shape(&app);
    drop(app);
    assert_eq!(shape(&start(&store).0), left);
}

/// The sizes the layout publishes for column `id` and for `group` in it.
fn sizes_of(app: &App, id: ColumnId, group: GroupId) -> (u32, u32) {
    let layout = app.board().layout().state;
    let column = [&layout.left, &layout.right, &layout.top, &layout.bottom]
        .into_iter()
        .flatten()
        .find(|column| column.id == id)
        .unwrap();
    let Holds::Panels { size, groups, .. } = &column.holds else {
        panic!("column {id:?} holds no panels");
    };
    let group = groups.iter().find(|entry| entry.id == group).unwrap();
    (*size, group.size)
}

#[test]
fn every_step_of_a_held_key_lands_however_late_the_window_lays_out() {
    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    let (column, group) = open_column(&app);
    let group = group.id;
    let limits = app.board().layout().state.sizes;
    let (width, height) = sizes_of(&app, column, group);
    let widen = |most| {
        let change = SizeChange::Step {
            way: Way::Larger,
            most,
        };
        app.send(Command::DockResizeColumn { column, change })
            .unwrap();
    };
    let shorten = || {
        let change = SizeChange::Step {
            way: Way::Smaller,
            most: 1000,
        };
        app.send(Command::DockResizeGroup { group, change })
            .unwrap();
    };

    // A held key's repeats wait in line while the window is busy, and each carries the room
    // the window last measured.
    for _ in 0..5 {
        widen(1000);
        shorten();
    }
    settle(&mut stepper);
    let five = 5 * limits.step;
    assert_eq!(sizes_of(&app, column, group), (width + five, height - five));

    // steps stop at the room measured, and at the least size
    let most = width + five + 20;
    for _ in 0..3 {
        widen(most);
    }
    for _ in 0..40 {
        shorten();
    }
    settle(&mut stepper);
    assert_eq!(sizes_of(&app, column, group), (most, limits.group.least));
    assert_eq!(app.board().rejections().version, 0);
}

#[test]
fn a_column_below_the_documents_steps_from_the_height_it_shows() {
    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    app.send(Command::DockMove {
        item: DockItem::Panel {
            panel: Panel::Layers,
        },
        to: DockPlace::Column {
            edge: Edge::Bottom,
            index: 0,
        },
    })
    .unwrap();
    settle(&mut stepper);
    let layout = app.board().layout().state;
    let below = &layout.bottom[0];
    let Holds::Panels { size, groups, .. } = &below.holds else {
        panic!("the column below holds no panels");
    };
    let (column, group, shown) = (below.id, groups[0].id, *size);
    let step = |way| {
        let change = SizeChange::Step { way, most: 1000 };
        app.send(Command::DockResizeColumn { column, change })
            .unwrap();
    };

    step(Way::Smaller);
    settle(&mut stepper);
    assert_eq!(sizes_of(&app, column, group).0, shown - layout.sizes.step);
    step(Way::Larger);
    step(Way::Larger);
    settle(&mut stepper);
    assert_eq!(sizes_of(&app, column, group).0, shown + layout.sizes.step);
}

#[test]
fn nothing_is_written_until_something_changes_and_a_reset_leaves_nothing() {
    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    let default = shape(&app);
    // in front already
    app.send(Command::DockSelect {
        panel: Panel::Color,
    })
    .unwrap();
    settle(&mut stepper);
    assert_eq!(stored(&store, Place::Config, "workspace.toml"), None);
    assert_eq!(stored(&store, Place::State, "state.toml"), None);

    rearrange(&app, &mut stepper);
    app.send(Command::DockReset).unwrap();
    settle(&mut stepper);
    assert_eq!(shape(&app), default);
    for (place, name) in [
        (Place::Config, "workspace.toml"),
        (Place::State, "state.toml"),
    ] {
        assert_eq!(stored(&store, place, name).unwrap(), "version = 1\n");
    }
}

#[test]
fn an_arrangement_that_cannot_be_used_is_kept_aside_and_the_user_is_told() {
    let store = Arc::new(MemoryStore::default());
    let (app, _stepper) = start(&store);
    let default = shape(&app);
    drop(app);
    // no column holds the tools
    let broken = "version = 1\ncolumns = []\n";
    store
        .replace(Place::Config, "workspace.toml", broken.as_bytes())
        .unwrap();

    let (app, mut stepper) = start(&store);
    assert_eq!(shape(&app), default);
    let notices = app.board().notices().state;
    assert_eq!(notices.notices.len(), 1);
    let told = &notices.notices[0].text;
    assert_eq!(told.id(), "error-settings-damaged");
    assert!(told.as_str().contains("workspace.toml.damaged"));
    rearrange(&app, &mut stepper);
    assert_eq!(
        stored(&store, Place::Config, "workspace.toml.damaged").unwrap(),
        broken
    );
    let left = shape(&app);
    drop(app);
    assert_eq!(shape(&start(&store).0), left);
}

#[test]
fn an_arrangement_from_a_newer_build_is_never_written() {
    let store = Arc::new(MemoryStore::default());
    let newer = "version = 9\n\n[[columns]]\nholds = \"stars\"\n";
    store
        .replace(Place::Config, "workspace.toml", newer.as_bytes())
        .unwrap();
    let (app, mut stepper) = start(&store);
    assert_eq!(app.board().notices().version, 0);
    rearrange(&app, &mut stepper);
    assert_eq!(
        stored(&store, Place::Config, "workspace.toml").unwrap(),
        newer
    );
    // the sizes are a file of their own
    assert!(stored(&store, Place::State, "state.toml").is_some());
}
