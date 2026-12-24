// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Serializable user commands and identifiers.

use serde::{Deserialize, Serialize};

use crate::layout::{Fold, Panel, SizeChange};
use crate::preferences::PreferenceValue;
use crate::text::Message;
use crate::toolbox::Tool;
use crate::workspace::{ColumnId, DockItem, DockPlace, GroupId, Lanes};

/// Unique handle for an open document (never reused within a session).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DocumentId(pub u64);

/// Unique handle for a background job (never reused within a session).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JobId(pub u64);

/// Correlation ID returned by [`crate::App::send`] to match rejections.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Ticket(pub u64);

/// Opaque file reference interpreted by the host [`crate::Files`] service.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FileToken(pub String);

/// Viewport position in device pixels from the top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    /// Horizontal offset in device pixels.
    pub x: f64,
    /// Vertical offset in device pixels.
    pub y: f64,
}

/// Viewport edge insets occluded by floating chrome, in device pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Covered {
    /// Top inset in device pixels.
    pub top: u32,
    /// Bottom inset in device pixels.
    pub bottom: u32,
    /// Left inset in device pixels.
    pub left: u32,
    /// Right inset in device pixels.
    pub right: u32,
}

/// Requested zoom adjustment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "kebab-case")]
pub enum ZoomChange {
    /// Next predefined zoom stop up.
    StepIn,
    /// Next predefined zoom stop down.
    StepOut,
    /// Multiplicative scale factor (e.g. `2.0` doubles zoom).
    Scale {
        /// Finite positive multiplier.
        factor: f64,
    },
    /// Explicit zoom percentage (`100.0` = 1:1 device pixels), clamped to valid range.
    To {
        /// Finite positive percentage.
        percent: f64,
    },
}

/// What the text entered in the zoom field asks for.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "typed", rename_all = "kebab-case")]
pub enum TypedZoom {
    /// The text as shown: the view stays, as the rounded number would move it off its zoom.
    Unchanged,
    /// Another zoom.
    Change {
        /// The change to send.
        change: ZoomChange,
    },
    /// No positive percentage.
    Invalid,
}

impl ZoomChange {
    /// What `text`, entered in a zoom field that showed `shown`, asks for: nothing when it is as
    /// shown, else a percentage (dot or comma decimal separator, optional `%`). Marks that steer
    /// text direction are ignored, so a shown zoom parses once edited or copied.
    #[must_use]
    pub fn typed(text: &str, shown: &str) -> TypedZoom {
        if text == shown {
            return TypedZoom::Unchanged;
        }
        let visible: String = text.chars().filter(|&c| !steers_direction(c)).collect();
        let number = visible.trim().trim_matches('%').trim().replace(',', ".");
        match number.parse::<f64>() {
            Ok(percent) if percent.is_finite() && percent > 0.0 => TypedZoom::Change {
                change: Self::To { percent },
            },
            _ => TypedZoom::Invalid,
        }
    }
}

/// The side of the canvas a view's step brings into view; right-to-left text turns none of them
/// around, as the canvas does not mirror.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Toward {
    /// The canvas's top.
    Up,
    /// The canvas's bottom.
    Down,
    /// The canvas's left side.
    Left,
    /// The canvas's right side.
    Right,
}

/// How far a view's step goes (`docs/behavior.md` section 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepSize {
    /// The uncovered viewport's length along the step, less a small overlap.
    Screenful,
    /// Ten document pixels, in whole device pixels and at least one.
    Small,
}

/// A corner of the canvas a view can show in its own corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    /// The top-left corner.
    TopLeft,
    /// The bottom-right corner.
    BottomRight,
}

/// Unicode's `Bidi_Control` characters (`PropList.txt`): invisible, they only steer text direction.
fn steers_direction(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Needs {
    Nothing,
    Document,
    CancellableJob,
}

/// Declares each command once: its variant, serde tag, `Command::id` arm and `COMMANDS` row.
macro_rules! commands {
    (
        $(
            $(#[$meta:meta])*
            $variant:ident $( { $( $(#[$field_meta:meta])* $field:ident : $ty:ty ),* $(,)? } )?
                => ($id:literal, $message:ident, $needs:ident),
        )*
    ) => {
        /// Serializable command dispatched to the core.
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(tag = "command")]
        pub enum Command {
            $(
                $(#[$meta])*
                #[serde(rename = $id)]
                $variant $( { $( $(#[$field_meta])* $field: $ty, )* } )?,
            )*
        }

        pub(crate) const COMMANDS: &[(&str, Message, Needs)] = &[
            $( ($id, Message::$message {}, Needs::$needs), )*
        ];

        impl Command {
            /// Stable wire identifier (matches the `command` serde tag).
            #[must_use]
            pub const fn id(&self) -> &'static str {
                match self {
                    $( commands!(@pat $variant $( { $($field),* } )?) => $id, )*
                }
            }
        }
    };
    (@pat $variant:ident { $($field:ident),* }) => {
        Self::$variant { .. }
    };
    (@pat $variant:ident) => {
        Self::$variant
    };
}

commands! {
    /// Opens a file in a new tab, or activates its existing tab.
    DocumentOpen {
        /// File token to open.
        file: FileToken,
    } => ("document.open", CommandDocumentOpen, Nothing),
    /// Closes an open document.
    DocumentClose {
        /// Target document.
        document: DocumentId,
    } => ("document.close", CommandDocumentClose, Document),
    /// Activates a document tab.
    DocumentActivate {
        /// Target document.
        document: DocumentId,
    } => ("document.activate", CommandDocumentActivate, Document),
    /// Zooms a document view.
    ViewZoom {
        /// Target document.
        document: DocumentId,
        /// Zoom operation.
        change: ZoomChange,
        /// Stationary anchor in viewport device pixels; defaults to viewport center.
        anchor: Option<Position>,
    } => ("view.zoom", CommandViewZoom, Document),
    /// Pans a document view by device-pixel deltas.
    ViewPan {
        /// Target document.
        document: DocumentId,
        /// Horizontal delta in device pixels (+right).
        right: f64,
        /// Vertical delta in device pixels (+down).
        down: f64,
    } => ("view.pan", CommandViewPan, Document),
    /// Scrolls a document view to absolute span offsets.
    ViewScroll {
        /// Target document.
        document: DocumentId,
        /// Horizontal offset in view-span device pixels.
        across: f64,
        /// Vertical offset in view-span device pixels.
        down: f64,
    } => ("view.scroll", CommandViewScroll, Document),
    /// Scrolls a document view a step toward a side of the canvas.
    ViewStep {
        /// Target document.
        document: DocumentId,
        /// The side the step brings into view.
        toward: Toward,
        /// How far the step goes.
        size: StepSize,
    } => ("view.step", CommandViewStep, Document),
    /// Scrolls a document view to show a corner of the canvas in its own, along each axis on
    /// which the canvas is longer than the uncovered viewport.
    ViewCorner {
        /// Target document.
        document: DocumentId,
        /// The corner to show.
        corner: Corner,
    } => ("view.corner", CommandViewCorner, Document),
    /// Fits the canvas within the uncovered viewport.
    ViewFit {
        /// Target document.
        document: DocumentId,
    } => ("view.fit", CommandViewFit, Document),
    /// Sets zoom to 100% (1:1 device pixels).
    ViewActualSize {
        /// Target document.
        document: DocumentId,
    } => ("view.actual-size", CommandViewActualSize, Document),
    /// Updates a document's viewport size in device pixels.
    ViewResize {
        /// Target document.
        document: DocumentId,
        /// Width in device pixels.
        width: u32,
        /// Height in device pixels.
        height: u32,
    } => ("view.resize", CommandViewResize, Document),
    /// Updates occluded viewport edge margins.
    ViewCover {
        /// Target document.
        document: DocumentId,
        /// Occluded edge insets in device pixels.
        covered: Covered,
    } => ("view.cover", CommandViewCover, Document),
    /// Cancels a running job.
    JobCancel {
        /// Target job.
        job: JobId,
    } => ("job.cancel", CommandJobCancel, CancellableJob),
    /// Updates a preference by key.
    PreferenceSet {
        /// Preference key (e.g. `memory.limit`).
        key: String,
        /// New preference value.
        value: PreferenceValue,
    } => ("preference.set", CommandPreferenceSet, Nothing),
    /// Updates platform environment settings.
    EnvironmentChange {
        /// New environment snapshot.
        environment: Environment,
    } => ("environment.change", CommandEnvironmentChange, Nothing),
    /// Selects a panel tab within its group.
    DockSelect {
        /// Panel to activate.
        panel: Panel,
    } => ("dock.select", CommandDockSelect, Nothing),
    /// Collapses or expands a panel group.
    DockCollapse {
        /// Target group.
        group: GroupId,
        /// `true` to collapse to the tab strip.
        collapsed: bool,
    } => ("dock.collapse", CommandDockCollapse, Nothing),
    /// Toggles a dock column between expanded and icon-strip modes.
    DockFold {
        /// Target column.
        column: ColumnId,
        /// Target fold state.
        fold: Fold,
    } => ("dock.fold", CommandDockFold, Nothing),
    /// Sets the tool strip column count (one or two lanes).
    DockLanes {
        /// Target lane count.
        lanes: Lanes,
    } => ("dock.lanes", CommandDockLanes, Nothing),
    /// Resizes a dock column's cross-axis extent.
    DockResizeColumn {
        /// Target column.
        column: ColumnId,
        /// An exact size or one step, in device-independent pixels.
        change: SizeChange,
    } => ("dock.resize-column", CommandDockResizeColumn, Nothing),
    /// Resizes a panel group along its column axis.
    DockResizeGroup {
        /// Target group.
        group: GroupId,
        /// An exact size or one step, in device-independent pixels.
        change: SizeChange,
    } => ("dock.resize-group", CommandDockResizeGroup, Nothing),
    /// Moves a panel, group, or column to a new dock destination.
    DockMove {
        /// Item to move.
        item: DockItem,
        /// Destination slot.
        to: DockPlace,
    } => ("dock.move", CommandDockMove, Nothing),
    /// Removes a panel from the dock.
    DockClose {
        /// Panel to close.
        panel: Panel,
    } => ("dock.close", CommandDockClose, Nothing),
    /// Removes a panel group from the dock.
    DockCloseGroup {
        /// Group to close.
        group: GroupId,
    } => ("dock.close-group", CommandDockCloseGroup, Nothing),
    /// Opens or focuses a panel in the dock.
    DockShow {
        /// Panel to show.
        panel: Panel,
    } => ("dock.show", CommandDockShow, Nothing),
    /// Resets the dock layout to defaults.
    DockReset => ("dock.reset", CommandDockReset, Nothing),
    /// Activates a tool.
    ToolSelect {
        /// Tool to activate.
        tool: Tool,
    } => ("tool.select", CommandToolSelect, Nothing),
}

/// Text reading direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    /// Left-to-right text direction.
    #[default]
    LeftToRight,
    /// Right-to-left text direction.
    RightToLeft,
}

/// Platform environment settings observed by the UI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Environment {
    /// Preferred BCP-47 language tags in priority order.
    pub languages: Vec<String>,
    /// UI text direction.
    pub direction: Direction,
    /// System dark color-scheme preference.
    pub dark: bool,
    /// System high-contrast preference.
    pub high_contrast: bool,
    /// System reduced-motion preference.
    pub reduced_motion: bool,
    /// System font scale factor (`1.0` = default).
    pub text_scale: f64,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            languages: Vec::new(),
            direction: Direction::LeftToRight,
            dark: false,
            high_contrast: false,
            reduced_motion: false,
            text_scale: 1.0,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{
        COMMANDS, ColumnId, Command, Corner, DockItem, DockPlace, DocumentId, FileToken, Fold,
        GroupId, JobId, Lanes, Panel, Position, SizeChange, StepSize, Toward, TypedZoom,
        ZoomChange,
    };
    use crate::layout::Way;

    pub(crate) fn every() -> Vec<Command> {
        let document = DocumentId(3);
        vec![
            Command::DocumentOpen {
                file: FileToken("file:///a.png".to_owned()),
            },
            Command::DocumentClose { document },
            Command::DocumentActivate { document },
            Command::ViewZoom {
                document,
                change: ZoomChange::Scale { factor: 1.5 },
                anchor: Some(Position { x: 1.0, y: 2.5 }),
            },
            Command::ViewPan {
                document,
                right: -4.0,
                down: 0.5,
            },
            Command::ViewScroll {
                document,
                across: 120.0,
                down: -8.5,
            },
            Command::ViewStep {
                document,
                toward: Toward::Right,
                size: StepSize::Small,
            },
            Command::ViewCorner {
                document,
                corner: Corner::BottomRight,
            },
            Command::ViewFit { document },
            Command::ViewActualSize { document },
            Command::ViewResize {
                document,
                width: 800,
                height: 600,
            },
            Command::ViewCover {
                document,
                covered: super::Covered {
                    top: 60,
                    bottom: 50,
                    left: 0,
                    right: 0,
                },
            },
            Command::JobCancel { job: JobId(9) },
            Command::PreferenceSet {
                key: "memory.limit".to_owned(),
                value: crate::preferences::PreferenceValue::Number(60),
            },
            Command::EnvironmentChange {
                environment: super::Environment::default(),
            },
            Command::DockSelect {
                panel: Panel::Layers,
            },
            Command::DockCollapse {
                group: GroupId(2),
                collapsed: true,
            },
            Command::DockFold {
                column: ColumnId(1),
                fold: Fold::Icons,
            },
            Command::DockLanes { lanes: Lanes::Two },
            Command::DockResizeColumn {
                column: ColumnId(1),
                change: SizeChange::To { size: 320 },
            },
            Command::DockResizeGroup {
                group: GroupId(2),
                change: SizeChange::Step {
                    way: Way::Larger,
                    most: 600,
                },
            },
            Command::DockMove {
                item: DockItem::Panel { panel: Panel::Info },
                to: DockPlace::Tab {
                    group: GroupId(2),
                    index: 0,
                },
            },
            Command::DockClose {
                panel: Panel::Paths,
            },
            Command::DockCloseGroup { group: GroupId(2) },
            Command::DockShow { panel: Panel::Info },
            Command::DockReset,
            Command::ToolSelect {
                tool: crate::toolbox::Tool::Brush,
            },
        ]
    }

    fn to(percent: f64) -> TypedZoom {
        TypedZoom::Change {
            change: ZoomChange::To { percent },
        }
    }

    #[test]
    fn a_typed_zoom_is_a_plain_percentage() {
        assert_eq!(ZoomChange::typed("150", "100%"), to(150.0));
        assert_eq!(ZoomChange::typed(" 66,5 % ", "100%"), to(66.5));
        assert_eq!(ZoomChange::typed("12.5%", "100%"), to(12.5));
        for wrong in ["", "abc", "-5", "0", "inf", "NaN"] {
            let typed = ZoomChange::typed(wrong, "100%");
            assert_eq!(typed, TypedZoom::Invalid, "{wrong}");
        }
    }

    #[test]
    fn a_zoom_entered_as_it_is_shown_changes_nothing() {
        let shown = "33.33%";
        assert_eq!(ZoomChange::typed(shown, shown), TypedZoom::Unchanged);
        // typed anew, the number is meant as it stands
        assert_eq!(ZoomChange::typed("33.33", shown), to(33.33));
    }

    #[test]
    fn marks_that_steer_text_direction_are_ignored_in_a_typed_zoom() {
        // a value between isolation marks, as a message shows one
        for marked in ["\u{2068}76\u{2069}%", "76\u{200E}%\u{200E}", "\u{200F}%76"] {
            assert_eq!(ZoomChange::typed(marked, "100%"), to(76.0), "{marked:?}");
        }
        let empty = ZoomChange::typed("\u{2068}\u{2069}%", "100%");
        assert_eq!(empty, TypedZoom::Invalid);
    }

    #[test]
    fn the_table_lists_every_command_once_in_order() {
        let ids: Vec<&str> = every().iter().map(Command::id).collect();
        let listed: Vec<&str> = COMMANDS.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(ids, listed);
    }

    #[test]
    fn the_serialized_form_names_the_command_by_its_identifier() {
        for command in every() {
            let data = serde_json::to_value(&command).unwrap();
            assert_eq!(data["command"], command.id());
            let back: Command = serde_json::from_value(data).unwrap();
            assert_eq!(back, command);
        }
    }

    #[test]
    fn the_serialized_form_is_plain() {
        let zoom = Command::ViewZoom {
            document: DocumentId(1),
            change: ZoomChange::StepIn,
            anchor: None,
        };
        assert_eq!(
            serde_json::to_string(&zoom).unwrap(),
            r#"{"command":"view.zoom","document":1,"change":{"by":"step-in"},"anchor":null}"#
        );
    }
}
