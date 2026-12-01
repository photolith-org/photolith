// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dock's arrangement in the settings files. Where everything stands is
//! in one, which an export carries; the sizes the user gave the dock's parts
//! are in another, which describes this machine.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use super::{COLUMN_SIZES, Column, ColumnId, Edge, GROUP_SIZES, Group, Holding, Lanes, Workspace};
use crate::layout::{self, Fold, Panel};

/// The key of the columns in the workspace file.
const COLUMNS: &str = "columns";

/// The key of the sizes in the state file, and in there the keys of the
/// columns' sizes across and the groups' along their columns. Ids last only
/// while the app runs, so each size stands under the first panel of its
/// part.
const DOCK: &str = "dock";
const COLUMN_SIZE: &str = "columns";
const GROUP_SIZE: &str = "groups";

/// The edges, in the order the file lists their columns.
const EDGES: [Edge; 4] = [Edge::Start, Edge::End, Edge::Top, Edge::Bottom];

/// A column in the file. Those at one edge are listed from the documents
/// outward.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "holds", rename_all = "kebab-case", deny_unknown_fields)]
enum StoredColumn {
    Tools {
        edge: Edge,
        lanes: Lanes,
    },
    Panels {
        edge: Edge,
        fold: Fold,
        groups: Vec<StoredGroup>,
    },
}

/// A group of panels in the file.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredGroup {
    panels: Vec<Panel>,
    front: Panel,
    collapsed: bool,
}

/// Fails, saying why, when `table` holds no arrangement the dock can take.
pub(crate) fn check(table: &Table) -> Result<(), String> {
    read(table).map(drop)
}

/// The arrangement in `table`, without sizes; the default where it holds
/// none. Fails, saying why, when the dock cannot take it as it is: with
/// anything unknown, a panel twice, or not one column of tools.
pub(crate) fn read(table: &Table) -> Result<Workspace, String> {
    let Some(columns) = table.get(COLUMNS) else {
        return Ok(Workspace::default());
    };
    let columns: Vec<StoredColumn> = columns
        .clone()
        .try_into()
        .map_err(|error: toml::de::Error| error.to_string())?;
    let mut workspace = Workspace {
        edges: Default::default(),
        next_id: 1,
    };
    for column in columns {
        let (edge, holds) = match column {
            StoredColumn::Tools { edge, lanes } => (edge, Holding::Tools { lanes }),
            StoredColumn::Panels { edge, fold, groups } => {
                let groups: Vec<Group> = groups
                    .iter()
                    .map(|group| restored(&mut workspace, group))
                    .collect::<Result<_, _>>()?;
                if groups.is_empty() {
                    return Err("a column without groups".to_owned());
                }
                let holds = Holding::Panels {
                    fold,
                    size: None,
                    groups,
                };
                (edge, holds)
            }
        };
        let id = ColumnId(workspace.new_id());
        workspace.edges[edge.slot()].push(Column { id, holds });
    }

    let tools = workspace
        .edges
        .iter()
        .flatten()
        .filter(|column| matches!(column.holds, Holding::Tools { .. }))
        .count();
    if tools != 1 {
        return Err(format!("{tools} columns of tools"));
    }
    let mut seen = HashSet::new();
    for panel in workspace.groups().flat_map(|group| &group.panels) {
        if !seen.insert(*panel) {
            return Err(format!("{panel:?} twice"));
        }
    }
    Ok(workspace)
}

/// The group `stored` describes, new in `workspace`.
fn restored(workspace: &mut Workspace, stored: &StoredGroup) -> Result<Group, String> {
    if !stored.panels.contains(&stored.front) {
        return Err(format!("{:?} in front of a group without it", stored.front));
    }
    let group = workspace.group(&stored.panels);
    let mut group = group.ok_or_else(|| "a group without panels".to_owned())?;
    group.front = stored.front;
    group.collapsed = stored.collapsed;
    Ok(group)
}

/// Puts where `workspace` has everything in `table`, which holds nothing
/// for the default. Fails, saying why, when it cannot be written as TOML.
pub(crate) fn write(workspace: &Workspace, table: &mut Table) -> Result<(), String> {
    let columns = stored(workspace);
    if columns == stored(&Workspace::default()) {
        table.remove(COLUMNS);
    } else {
        let columns = Value::try_from(columns).map_err(|error| error.to_string())?;
        table.insert(COLUMNS.to_owned(), columns);
    }
    Ok(())
}

fn stored(workspace: &Workspace) -> Vec<StoredColumn> {
    let mut columns = Vec::new();
    for edge in EDGES {
        for column in workspace.columns(edge) {
            columns.push(match &column.holds {
                Holding::Tools { lanes } => StoredColumn::Tools {
                    edge,
                    lanes: *lanes,
                },
                Holding::Panels { fold, groups, .. } => StoredColumn::Panels {
                    edge,
                    fold: *fold,
                    groups: groups
                        .iter()
                        .map(|group| StoredGroup {
                            panels: group.panels.clone(),
                            front: group.front,
                            collapsed: group.collapsed,
                        })
                        .collect(),
                },
            });
        }
    }
    columns
}

/// Gives the parts of `workspace` the sizes `table` holds for them, kept
/// within the dock's limits. A size that is not a number is left out.
pub(crate) fn read_sizes(workspace: &mut Workspace, table: &Table) {
    let size = |part: &str, panel: Option<&Panel>, [least, most]: [u32; 2]| {
        let sizes = table.get(DOCK)?.get(part)?;
        let size = sizes.get(layout::panel_id(*panel?))?.as_integer()?;
        let size = u32::try_from(size.max(0)).unwrap_or(u32::MAX);
        Some(size.clamp(least, most))
    };
    for column in workspace.edges.iter_mut().flatten() {
        if let Holding::Panels {
            size: across,
            groups,
            ..
        } = &mut column.holds
        {
            *across = size(COLUMN_SIZE, first_panel(groups), COLUMN_SIZES);
            for group in groups {
                group.size = size(GROUP_SIZE, group.panels.first(), GROUP_SIZES);
            }
        }
    }
}

/// Puts the sizes the parts of `workspace` were given in `table`, instead
/// of those of panels this build knows; any other stays.
pub(crate) fn write_sizes(workspace: &Workspace, table: &mut Table) {
    let mut columns = Vec::new();
    let mut groups = Vec::new();
    for column in workspace.edges.iter().flatten() {
        if let Holding::Panels {
            size,
            groups: parts,
            ..
        } = &column.holds
        {
            columns.extend(first_panel(parts).copied().zip(*size));
            groups.extend(
                parts
                    .iter()
                    .filter_map(|group| group.panels.first().copied().zip(group.size)),
            );
        }
    }
    let mut dock = match table.remove(DOCK) {
        Some(Value::Table(dock)) => dock,
        _ => Table::new(),
    };
    put(&mut dock, COLUMN_SIZE, columns);
    put(&mut dock, GROUP_SIZE, groups);
    if !dock.is_empty() {
        table.insert(DOCK.to_owned(), Value::Table(dock));
    }
}

/// Replaces the sizes of known panels under `part` of `dock` with `sizes`.
fn put(dock: &mut Table, part: &str, sizes: Vec<(Panel, u32)>) {
    let mut kept = match dock.remove(part) {
        Some(Value::Table(kept)) => kept,
        _ => Table::new(),
    };
    kept.retain(|key, _| layout::panels().all(|(_, id, _)| id != key));
    for (panel, size) in sizes {
        let size = Value::Integer(i64::from(size));
        kept.insert(layout::panel_id(panel).to_owned(), size);
    }
    if !kept.is_empty() {
        dock.insert(part.to_owned(), Value::Table(kept));
    }
}

fn first_panel(groups: &[Group]) -> Option<&Panel> {
    groups.first()?.panels.first()
}

#[cfg(test)]
mod tests {
    use toml::{Table, Value};

    use super::{check, read, read_sizes, stored, write, write_sizes};
    use crate::layout::{self, Fold, Panel};
    use crate::settings::{WORKSPACE_FILE, render};
    use crate::workspace::{COLUMN_SIZES, DockItem, DockPlace, Edge, Holding, Lanes, Workspace};

    /// The tools in two lanes, History in a column of its own at the start,
    /// the layers group collapsed behind Paths.
    fn rearranged() -> Workspace {
        let mut workspace = Workspace::default();
        workspace.arrange_tools(Lanes::Two);
        let item = DockItem::Panel {
            panel: Panel::History,
        };
        let to = DockPlace::Column {
            edge: Edge::Start,
            index: 0,
        };
        workspace.place(item, to).unwrap();
        workspace.select(Panel::Paths).unwrap();
        let (layers, _) = workspace.locate(Panel::Layers).unwrap();
        workspace.collapse(layers, true).unwrap();
        workspace
    }

    const REARRANGED: &str = r#"version = 1

[[columns]]
edge = "start"
fold = "open"
holds = "panels"

[[columns.groups]]
collapsed = false
front = "history"
panels = ["history"]

[[columns]]
edge = "start"
holds = "tools"
lanes = "two"

[[columns]]
edge = "end"
fold = "open"
holds = "panels"

[[columns.groups]]
collapsed = false
front = "color"
panels = ["color", "swatches", "gradients", "patterns"]

[[columns.groups]]
collapsed = false
front = "properties"
panels = ["properties", "adjustments"]

[[columns.groups]]
collapsed = true
front = "paths"
panels = ["layers", "channels", "paths"]
"#;

    fn table(text: &str) -> Table {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn an_arrangement_is_written_in_words_and_read_back() {
        let workspace = rearranged();
        let mut written = Table::new();
        write(&workspace, &mut written).unwrap();
        assert_eq!(render(&WORKSPACE_FILE, &written), REARRANGED);
        let back = read(&table(REARRANGED)).unwrap();
        assert_eq!(stored(&back), stored(&workspace));
        // what it names can be used
        let ids: Vec<u64> = back.groups().map(|group| group.id.0).collect();
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]), "{ids:?}");
    }

    #[test]
    fn the_default_is_not_written_and_unknown_keys_stay() {
        let mut kept = table("[someday]\nfeature = true\n");
        write(&rearranged(), &mut kept).unwrap();
        assert!(kept.contains_key("columns"));
        write(&Workspace::default(), &mut kept).unwrap();
        assert_eq!(kept, table("[someday]\nfeature = true\n"));
        assert_eq!(read(&kept).unwrap(), Workspace::default());
    }

    #[test]
    fn an_arrangement_the_dock_cannot_take_as_it_is_is_refused() {
        let tools = "[[columns]]\nholds = \"tools\"\nedge = \"start\"\nlanes = \"one\"\n";
        let column = |groups: &str| {
            format!(
                "{tools}[[columns]]\nholds = \"panels\"\nedge = \"end\"\nfold = \"open\"\ngroups = [{groups}]\n"
            )
        };
        let group = |panels: &str, front: &str| {
            format!("{{ panels = [{panels}], front = \"{front}\", collapsed = false }}")
        };
        let layers = group("\"layers\"", "layers");
        for (text, problem) in [
            ("columns = 3\n".to_owned(), "invalid type"),
            ("columns = []\n".to_owned(), "0 columns of tools"),
            (format!("{tools}{tools}"), "2 columns of tools"),
            (format!("{tools}glow = 1\n"), "glow"),
            (tools.replace("start", "middle"), "middle"),
            (column(""), "without groups"),
            (column(&group("", "layers")), "Layers in front"),
            (column(&group("\"layers\"", "paths")), "Paths in front"),
            (column(&group("\"layers\", \"moon\"", "layers")), "moon"),
            (column(&layers.replace(" }", ", glow = 1 }")), "glow"),
            (column(&format!("{layers}, {layers}")), "Layers twice"),
        ] {
            let error = check(&table(&text)).unwrap_err();
            assert!(error.contains(problem), "{text}\n{error}");
        }
        assert!(check(&table(&column(&layers))).is_ok());
    }

    /// An older build leaves a file of a newer version alone, and sets
    /// aside one of its own version that names something unknown to it. So
    /// a new panel raises the version; then both numbers change here.
    #[test]
    fn a_new_panel_raises_the_version_of_the_file() {
        assert_eq!(
            (WORKSPACE_FILE.version(), layout::panels().count()),
            (1, 29)
        );
    }

    #[test]
    fn a_panel_is_called_the_same_in_both_files() {
        for (panel, id, _) in layout::panels() {
            assert_eq!(Value::try_from(panel).unwrap().as_str(), Some(id));
        }
    }

    #[test]
    fn sizes_stand_under_the_first_panel_of_their_part() {
        let mut workspace = Workspace::default();
        let (color, _) = workspace.locate(Panel::Color).unwrap();
        workspace.resize_group(color, 200).unwrap();
        let open = workspace.columns(Edge::End)[1].id;
        workspace.resize_column(open, 360).unwrap();

        let mut written = Table::new();
        write_sizes(&workspace, &mut written);
        let expected = table("[dock.columns]\ncolor = 360\n\n[dock.groups]\ncolor = 200\n");
        assert_eq!(written, expected);
        let mut back = Workspace::default();
        read_sizes(&mut back, &written);
        assert_eq!(back, workspace);

        // a reset takes them out again
        write_sizes(&Workspace::default(), &mut written);
        assert!(written.is_empty(), "{written}");
    }

    #[test]
    fn only_the_sizes_of_known_panels_are_replaced() {
        let mut kept = table(
            "[dock]\nlater = 1\n\n[dock.groups]\nlayers = 120\nmoon = 99\n\n[window]\nwidth = 800\n",
        );
        write_sizes(&Workspace::default(), &mut kept);
        assert_eq!(
            kept,
            table("[dock]\nlater = 1\n\n[dock.groups]\nmoon = 99\n\n[window]\nwidth = 800\n")
        );
    }

    #[test]
    fn sizes_are_kept_within_the_limits_and_anything_else_is_left_out() {
        let sizes = table(
            "[dock.columns]\nhistory = \"wide\"\ncolor = -5\n\n[dock.groups]\nlayers = 9000000000\n",
        );
        let mut workspace = Workspace::default();
        read_sizes(&mut workspace, &sizes);
        let across: Vec<Option<u32>> = workspace
            .columns(Edge::End)
            .iter()
            .map(|column| match &column.holds {
                Holding::Panels { size, .. } => *size,
                Holding::Tools { .. } => None,
            })
            .collect();
        assert_eq!(across, [None, Some(COLUMN_SIZES[0])]);
        let (layers, _) = workspace.locate(Panel::Layers).unwrap();
        let layers = workspace.group_ref(layers).unwrap();
        assert_eq!(layers.size, Some(super::GROUP_SIZES[1]));
        // a part given no size keeps the design's
        assert!(matches!(
            workspace.columns(Edge::End)[0].holds,
            Holding::Panels {
                fold: Fold::Icons,
                size: None,
                ..
            }
        ));
    }
}
