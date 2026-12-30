// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dock workspace persistence, reset, and recovery tests.

#![expect(clippy::unwrap_used, reason = "a panic fails the test")]

use std::sync::Arc;

use photolith_app::memory::{ManualClock, MemoryFiles, MemoryStore};
use photolith_app::{
    App, ColumnEntry, ColumnId, Command, DockItem, DockPlace, Edge, Environment, Fold, GroupEntry,
    Holds, Lanes, Panel, Place, Setup, Step, Stepper, Store,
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
    [&layout.start, &layout.end, &layout.top, &layout.bottom]
        .map(|side| side.iter().map(column).collect())
        .into()
}

fn open_column(app: &App) -> (ColumnId, GroupEntry) {
    let layout = app.board().layout().state;
    layout
        .end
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
        Command::DockResizeColumn { column, size: 400 },
        Command::DockResizeGroup {
            group: group.id,
            size: 180,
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

#[test]
fn window_geometry_survives_a_restart_and_stays_separate_from_dock_reset() {
    use photolith_app::WindowGeometry;

    let store = Arc::new(MemoryStore::default());
    let (app, mut stepper) = start(&store);
    assert_eq!(
        app.board().window().state.geometry,
        WindowGeometry::default()
    );

    app.send(Command::WindowGeometry {
        width: 1400,
        height: 860,
        maximized: true,
    })
    .unwrap();
    settle(&mut stepper);
    assert_eq!(
        app.board().window().state.geometry,
        WindowGeometry {
            width: 1400,
            height: 860,
            maximized: true,
        }
    );
    app.send(Command::DockReset).unwrap();
    settle(&mut stepper);
    drop(app);

    let (app, _stepper) = start(&store);
    assert_eq!(
        app.board().window().state.geometry,
        WindowGeometry {
            width: 1400,
            height: 860,
            maximized: true,
        }
    );
}
