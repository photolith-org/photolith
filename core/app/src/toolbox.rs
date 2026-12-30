// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Toolbox definitions, slot grouping, and active-tool selection.

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::input::KeyPress;
use crate::text::{Message, Text};
use crate::topics::Rejection;

/// Editor tool identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[expect(missing_docs, reason = "variant names are self-explanatory tool names")]
pub enum Tool {
    Move,
    Artboard,
    RectangularMarquee,
    EllipticalMarquee,
    SingleRowMarquee,
    SingleColumnMarquee,
    Lasso,
    PolygonalLasso,
    MagneticLasso,
    ObjectSelection,
    QuickSelection,
    MagicWand,
    Crop,
    PerspectiveCrop,
    Slice,
    SliceSelect,
    Frame,
    Eyedropper,
    ColorSampler,
    Ruler,
    Note,
    Count,
    SpotHealingBrush,
    Remove,
    HealingBrush,
    Patch,
    MoveAndFill,
    RedEye,
    Brush,
    Pencil,
    ColorReplacement,
    MixerBrush,
    CloneStamp,
    PatternStamp,
    HistoryBrush,
    ArtHistoryBrush,
    Eraser,
    BackgroundEraser,
    MagicEraser,
    Gradient,
    PaintBucket,
    Blur,
    Sharpen,
    Smudge,
    Dodge,
    Burn,
    Sponge,
    Pen,
    FreeformPen,
    CurvaturePen,
    AddAnchorPoint,
    DeleteAnchorPoint,
    ConvertPoint,
    HorizontalType,
    VerticalType,
    VerticalTypeMask,
    HorizontalTypeMask,
    PathSelection,
    DirectSelection,
    Rectangle,
    Ellipse,
    Triangle,
    Polygon,
    Line,
    CustomShape,
    Hand,
    RotateView,
    Zoom,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gate {
    Open,
    Gated,
}

/// The Move tool's icon, which also stands for the tools as a whole.
pub(crate) const TOOLS_ICON: &str = "move";

/// `(shortcut_letter, &[(tool, label, icon, gate)])`
type Slot = (Option<char>, &'static [(Tool, Message, &'static str, Gate)]);

/// Slots in their order, as image editors have them.
const SLOTS: [Slot; 21] = [
    (
        Some('v'),
        &[
            (Tool::Move, Message::ToolMove {}, TOOLS_ICON, Gate::Open),
            (
                Tool::Artboard,
                Message::ToolArtboard {},
                "layout-template",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('m'),
        &[
            (
                Tool::RectangularMarquee,
                Message::ToolRectangularMarquee {},
                "square-dashed",
                Gate::Open,
            ),
            (
                Tool::EllipticalMarquee,
                Message::ToolEllipticalMarquee {},
                "circle-dashed",
                Gate::Open,
            ),
            (
                Tool::SingleRowMarquee,
                Message::ToolSingleRowMarquee {},
                "marquee-row",
                Gate::Open,
            ),
            (
                Tool::SingleColumnMarquee,
                Message::ToolSingleColumnMarquee {},
                "marquee-column",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('l'),
        &[
            (Tool::Lasso, Message::ToolLasso {}, "lasso", Gate::Open),
            (
                Tool::PolygonalLasso,
                Message::ToolPolygonalLasso {},
                "lasso-polygon",
                Gate::Open,
            ),
            (
                Tool::MagneticLasso,
                Message::ToolMagneticLasso {},
                "magnet",
                Gate::Gated,
            ),
        ],
    ),
    (
        Some('w'),
        &[
            (
                Tool::ObjectSelection,
                Message::ToolObjectSelection {},
                "square-dashed-mouse-pointer",
                Gate::Gated,
            ),
            (
                Tool::QuickSelection,
                Message::ToolQuickSelection {},
                "wand-sparkles",
                Gate::Gated,
            ),
            (
                Tool::MagicWand,
                Message::ToolMagicWand {},
                "wand",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('c'),
        &[
            (Tool::Crop, Message::ToolCrop {}, "crop", Gate::Open),
            (
                Tool::PerspectiveCrop,
                Message::ToolPerspectiveCrop {},
                "crop-perspective",
                Gate::Open,
            ),
            (Tool::Slice, Message::ToolSlice {}, "slice", Gate::Open),
            (
                Tool::SliceSelect,
                Message::ToolSliceSelect {},
                "scissors",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('k'),
        &[(Tool::Frame, Message::ToolFrame {}, "frame", Gate::Open)],
    ),
    (
        Some('i'),
        &[
            (
                Tool::Eyedropper,
                Message::ToolEyedropper {},
                "pipette",
                Gate::Open,
            ),
            (
                Tool::ColorSampler,
                Message::ToolColorSampler {},
                "crosshair",
                Gate::Open,
            ),
            (Tool::Ruler, Message::ToolRuler {}, "ruler", Gate::Open),
            (Tool::Note, Message::ToolNote {}, "sticky-note", Gate::Open),
            (Tool::Count, Message::ToolCount {}, "hash", Gate::Open),
        ],
    ),
    (
        Some('j'),
        &[
            (
                Tool::SpotHealingBrush,
                Message::ToolSpotHealingBrush {},
                "bandage",
                Gate::Gated,
            ),
            (
                Tool::Remove,
                Message::ToolRemove {},
                "brush-cleaning",
                Gate::Gated,
            ),
            (
                Tool::HealingBrush,
                Message::ToolHealingBrush {},
                "heart-pulse",
                Gate::Gated,
            ),
            (Tool::Patch, Message::ToolPatch {}, "scan-line", Gate::Gated),
            (
                Tool::MoveAndFill,
                Message::ToolMoveAndFill {},
                "move-diagonal",
                Gate::Gated,
            ),
            (Tool::RedEye, Message::ToolRedEye {}, "eye", Gate::Open),
        ],
    ),
    (
        Some('b'),
        &[
            (Tool::Brush, Message::ToolBrush {}, "brush", Gate::Open),
            (Tool::Pencil, Message::ToolPencil {}, "pencil", Gate::Open),
            (
                Tool::ColorReplacement,
                Message::ToolColorReplacement {},
                "replace",
                Gate::Open,
            ),
            (
                Tool::MixerBrush,
                Message::ToolMixerBrush {},
                "paintbrush",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('s'),
        &[
            (
                Tool::CloneStamp,
                Message::ToolCloneStamp {},
                "stamp",
                Gate::Open,
            ),
            (
                Tool::PatternStamp,
                Message::ToolPatternStamp {},
                "spray-can",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('y'),
        &[
            (
                Tool::HistoryBrush,
                Message::ToolHistoryBrush {},
                "history-brush",
                Gate::Open,
            ),
            (
                Tool::ArtHistoryBrush,
                Message::ToolArtHistoryBrush {},
                "sparkle",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('e'),
        &[
            (Tool::Eraser, Message::ToolEraser {}, "eraser", Gate::Open),
            (
                Tool::BackgroundEraser,
                Message::ToolBackgroundEraser {},
                "image-minus",
                Gate::Open,
            ),
            (
                Tool::MagicEraser,
                Message::ToolMagicEraser {},
                "droplet-off",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('g'),
        &[
            (
                Tool::Gradient,
                Message::ToolGradient {},
                "gradient",
                Gate::Open,
            ),
            (
                Tool::PaintBucket,
                Message::ToolPaintBucket {},
                "paint-bucket",
                Gate::Open,
            ),
        ],
    ),
    (
        None,
        &[
            (Tool::Blur, Message::ToolBlur {}, "droplet", Gate::Open),
            (
                Tool::Sharpen,
                Message::ToolSharpen {},
                "triangle",
                Gate::Open,
            ),
            (Tool::Smudge, Message::ToolSmudge {}, "pointer", Gate::Open),
        ],
    ),
    (
        Some('o'),
        &[
            (Tool::Dodge, Message::ToolDodge {}, "dodge", Gate::Open),
            (Tool::Burn, Message::ToolBurn {}, "flame", Gate::Open),
            (Tool::Sponge, Message::ToolSponge {}, "cloud", Gate::Open),
        ],
    ),
    (
        Some('p'),
        &[
            (Tool::Pen, Message::ToolPen {}, "pen-tool", Gate::Open),
            (
                Tool::FreeformPen,
                Message::ToolFreeformPen {},
                "pen",
                Gate::Open,
            ),
            (
                Tool::CurvaturePen,
                Message::ToolCurvaturePen {},
                "spline-pointer",
                Gate::Open,
            ),
            (
                Tool::AddAnchorPoint,
                Message::ToolAddAnchorPoint {},
                "diamond-plus",
                Gate::Open,
            ),
            (
                Tool::DeleteAnchorPoint,
                Message::ToolDeleteAnchorPoint {},
                "diamond-minus",
                Gate::Open,
            ),
            (
                Tool::ConvertPoint,
                Message::ToolConvertPoint {},
                "tangent",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('t'),
        &[
            (
                Tool::HorizontalType,
                Message::ToolHorizontalType {},
                "type",
                Gate::Open,
            ),
            (
                Tool::VerticalType,
                Message::ToolVerticalType {},
                "a-arrow-down",
                Gate::Open,
            ),
            (
                Tool::VerticalTypeMask,
                Message::ToolVerticalTypeMask {},
                "text-select",
                Gate::Open,
            ),
            (
                Tool::HorizontalTypeMask,
                Message::ToolHorizontalTypeMask {},
                "type-outline",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('a'),
        &[
            (
                Tool::PathSelection,
                Message::ToolPathSelection {},
                "mouse-pointer-2",
                Gate::Open,
            ),
            (
                Tool::DirectSelection,
                Message::ToolDirectSelection {},
                "mouse-pointer",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('u'),
        &[
            (
                Tool::Rectangle,
                Message::ToolRectangle {},
                "square",
                Gate::Open,
            ),
            (Tool::Ellipse, Message::ToolEllipse {}, "circle", Gate::Open),
            (
                Tool::Triangle,
                Message::ToolTriangle {},
                "triangle",
                Gate::Open,
            ),
            (
                Tool::Polygon,
                Message::ToolPolygon {},
                "hexagon",
                Gate::Open,
            ),
            (Tool::Line, Message::ToolLine {}, "slash", Gate::Open),
            (
                Tool::CustomShape,
                Message::ToolCustomShape {},
                "shapes",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('h'),
        &[
            (Tool::Hand, Message::ToolHand {}, "hand", Gate::Open),
            (
                Tool::RotateView,
                Message::ToolRotateView {},
                "rotate-ccw",
                Gate::Open,
            ),
        ],
    ),
    (
        Some('z'),
        &[(Tool::Zoom, Message::ToolZoom {}, "zoom-in", Gate::Open)],
    ),
];

/// Published toolbox state rendered by the tool strip.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolsState {
    /// Accessible name of the tools.
    pub name: Text,
    /// Tool slots in their order.
    pub slots: Vec<SlotEntry>,
    /// Currently active tool.
    pub active: Option<Tool>,
    /// Accessible name of what shows the active tool and its options.
    pub options: Text,
    /// Accessible indicator label for multi-tool slots.
    pub more: Text,
    /// The colors that tools paint with.
    pub colors: ToolColors,
    /// Quick mask mode toggle.
    pub quick_mask: ControlEntry,
    /// Screen mode cycle button.
    pub screen_mode: ControlEntry,
}

/// The foreground and background colors, and what changes both.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolColors {
    /// Foreground color swatch.
    pub foreground: SwatchEntry,
    /// Background color swatch.
    pub background: SwatchEntry,
    /// Swap foreground and background colors button.
    pub swap: ControlEntry,
    /// Reset swatches to black/white button.
    pub reset: ControlEntry,
}

/// A color that tools paint with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwatchEntry {
    /// Encoded sRGB color.
    pub srgb: [u8; 3],
    /// Localized accessible name.
    pub name: Text,
    /// Localized tooltip.
    pub tooltip: Text,
    /// `true` if interactive.
    pub available: bool,
}

/// A control that goes with the tools.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlEntry {
    /// Localized accessible name.
    pub name: Text,
    /// Icon name from the project icon set.
    pub icon: String,
    /// Localized tooltip.
    pub tooltip: Text,
    /// `true` if interactive.
    pub available: bool,
}

/// One slot in the tool strip.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotEntry {
    /// Tools stacked in this slot in display order.
    pub tools: Vec<ToolEntry>,
    /// Currently visible tool in this slot.
    pub front: Tool,
}

/// Display metadata for a single tool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolEntry {
    /// Tool identifier.
    pub tool: Tool,
    /// Localized tool name.
    pub name: Text,
    /// Icon name from the project icon set.
    pub icon: String,
    /// Uppercase shortcut letter, if assigned.
    pub key: Option<String>,
    /// Localized tooltip including shortcut or unavailability reason.
    pub tooltip: Text,
    /// `true` if the tool can be selected.
    pub available: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Toolbox {
    active: Tool,
    fronts: [Tool; SLOTS.len()],
}

impl Default for Toolbox {
    fn default() -> Self {
        // Default each slot to its first open tool so gated entries don't mask usable tools.
        let fronts = SLOTS.map(|(_, tools)| {
            let open = tools.iter().find(|(.., gate)| *gate == Gate::Open);
            open.unwrap_or(&tools[0]).0
        });
        Self {
            active: Tool::Move,
            fronts,
        }
    }
}

impl Toolbox {
    pub(crate) fn select(&mut self, tool: Tool) -> Result<(), Rejection> {
        let (slot, gate) = SLOTS
            .iter()
            .enumerate()
            .find_map(|(index, (_, tools))| {
                tools
                    .iter()
                    .find(|(known, ..)| *known == tool)
                    .map(|(_, _, _, gate)| (index, *gate))
            })
            .ok_or(Rejection::ToolUnavailable { tool })?;
        if gate == Gate::Gated {
            return Err(Rejection::ToolUnavailable { tool });
        }
        self.active = tool;
        self.fronts[slot] = tool;
        Ok(())
    }

    /// Resolves a key press to a new tool (plain key selects slot front; Shift cycles when active).
    pub(crate) fn chosen_by(&self, pressed: &KeyPress) -> Option<Tool> {
        let held = pressed.modifiers;
        // Ignore repeats so holding a key does not rapidly cycle tools.
        if pressed.repeated || held.primary || held.alt {
            return None;
        }
        let key = pressed.letter()?;
        let (slot, (_, tools)) = SLOTS
            .iter()
            .enumerate()
            .find(|(_, (known, _))| *known == Some(key))?;
        let front = self.fronts[slot];
        let mut open = tools
            .iter()
            .filter(|(.., gate)| *gate == Gate::Open)
            .map(|(tool, ..)| *tool);
        let first = open.next()?;
        let tool = if held.shift && front == self.active {
            std::iter::once(first)
                .chain(open)
                .skip_while(|tool| *tool != front)
                .nth(1)
                .unwrap_or(first)
        } else {
            front
        };
        (tool != self.active).then_some(tool)
    }

    pub(crate) fn state(&self, catalog: &Catalog) -> ToolsState {
        let slots = SLOTS
            .iter()
            .zip(self.fronts)
            .map(|((key, tools), front)| {
                let key = key.map(|letter| letter.to_ascii_uppercase().to_string());
                SlotEntry {
                    tools: tools
                        .iter()
                        .map(|(tool, name, icon, gate)| {
                            let name = catalog.text(name);
                            let tooltip = match (gate, &key) {
                                (Gate::Gated, _) => Message::Unavailable {
                                    name: name.as_str().to_owned(),
                                },
                                (Gate::Open, Some(key)) => Message::ToolWithKey {
                                    name: name.as_str().to_owned(),
                                    key: key.clone(),
                                },
                                (Gate::Open, None) => Message::ToolPlain {
                                    name: name.as_str().to_owned(),
                                },
                            };
                            ToolEntry {
                                tool: *tool,
                                tooltip: catalog.text(&tooltip),
                                name,
                                icon: (*icon).to_owned(),
                                key: key.clone(),
                                available: *gate == Gate::Open,
                            }
                        })
                        .collect(),
                    front,
                }
            })
            .collect();
        ToolsState {
            name: catalog.text(&Message::RegionTools {}),
            slots,
            active: Some(self.active),
            options: catalog.text(&Message::RegionOptions {}),
            more: catalog.text(&Message::ToolMore {}),
            colors: ToolColors {
                foreground: swatch(catalog, &Message::StripForeground {}, [0, 0, 0]),
                background: swatch(catalog, &Message::StripBackground {}, [255, 255, 255]),
                swap: control(catalog, &Message::StripSwapColors {}, "swap-colors"),
                reset: control(catalog, &Message::StripDefaultColors {}, "default-colors"),
            },
            quick_mask: control(catalog, &Message::StripQuickMask {}, "quick-mask"),
            screen_mode: control(catalog, &Message::StripScreenMode {}, "app-window"),
        }
    }
}

/// A name and what its tooltip says until the control works.
fn unavailable(catalog: &Catalog, name: &Message) -> (Text, Text) {
    let name = catalog.text(name);
    let tooltip = catalog.text(&Message::Unavailable {
        name: name.as_str().to_owned(),
    });
    (name, tooltip)
}

/// One of the usual default colors, until colors can be chosen.
fn swatch(catalog: &Catalog, name: &Message, srgb: [u8; 3]) -> SwatchEntry {
    let (name, tooltip) = unavailable(catalog, name);
    SwatchEntry {
        srgb,
        name,
        tooltip,
        available: false,
    }
}

fn control(catalog: &Catalog, name: &Message, icon: &str) -> ControlEntry {
    let (name, tooltip) = unavailable(catalog, name);
    ControlEntry {
        name,
        icon: icon.to_owned(),
        tooltip,
        available: false,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{Gate, SLOTS, Tool, Toolbox};
    use crate::catalog::Catalog;
    use crate::input::{KeyLayout, KeyPress, Modifiers};
    use crate::topics::Rejection;

    fn pressed(key: &str, shift: bool) -> KeyPress {
        KeyPress {
            typed: key.chars().next(),
            layout: KeyLayout::Latin,
            place: None,
            named: None,
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            repeated: false,
        }
    }

    #[test]
    fn a_key_held_down_chooses_once() {
        let toolbox = Toolbox::default();
        for shift in [false, true] {
            let mut key = pressed("m", shift);
            assert_eq!(toolbox.chosen_by(&key), Some(Tool::RectangularMarquee));
            key.repeated = true;
            assert_eq!(toolbox.chosen_by(&key), None);
        }
    }

    #[test]
    fn a_key_chooses_its_slot_and_shift_goes_round_what_can_be_chosen() {
        for (key, tools) in &SLOTS {
            let Some(key) = key.map(String::from) else {
                continue;
            };
            let open: Vec<Tool> = tools
                .iter()
                .filter(|(.., gate)| *gate == Gate::Open)
                .map(|(tool, ..)| *tool)
                .collect();
            let mut toolbox = Toolbox::default();
            if let Some(tool) = toolbox.chosen_by(&pressed(&key, false)) {
                toolbox.select(tool).unwrap();
            }
            if open.is_empty() {
                assert_eq!(toolbox.active, Tool::Move, "{key}");
                continue;
            }
            let mut seen = vec![toolbox.active];
            for _ in 1..open.len() {
                let tool = toolbox.chosen_by(&pressed(&key, true)).unwrap();
                toolbox.select(tool).unwrap();
                seen.push(tool);
            }
            assert_eq!(seen, open, "{key}");
            // and round again, unless there is only the one
            let next = toolbox.chosen_by(&pressed(&key, true));
            assert_eq!(next, (open.len() > 1).then(|| open[0]), "{key}");
        }
    }

    #[test]
    fn a_key_brings_back_the_tool_its_slot_shows() {
        let mut toolbox = Toolbox::default();
        toolbox.select(Tool::EllipticalMarquee).unwrap();
        toolbox.select(Tool::Move).unwrap();
        // not in use yet, so Shift does not step on
        for shift in [false, true] {
            assert_eq!(
                toolbox.chosen_by(&pressed("m", shift)),
                Some(Tool::EllipticalMarquee)
            );
        }
        // capitals too, as Shift or Caps Lock make them
        assert_eq!(
            toolbox.chosen_by(&pressed("M", false)),
            Some(Tool::EllipticalMarquee)
        );
    }

    #[test]
    fn other_keys_and_shortcuts_choose_no_tool() {
        let toolbox = Toolbox::default();
        // the tool in use stays
        assert_eq!(toolbox.chosen_by(&pressed("v", false)), None);
        for key in ["", "5", " ", "\r", ",", "é"] {
            assert_eq!(toolbox.chosen_by(&pressed(key, false)), None, "{key}");
        }
        for (primary, alt) in [(true, false), (false, true)] {
            let mut shortcut = pressed("m", false);
            shortcut.modifiers = Modifiers {
                primary,
                alt,
                shift: false,
            };
            assert_eq!(toolbox.chosen_by(&shortcut), None);
        }
    }

    #[test]
    fn the_strip_starts_with_the_move_tool_in_use() {
        let state = Toolbox::default().state(&Catalog::new(&[]));
        assert_eq!(state.slots.len(), 21);
        assert_eq!(state.active, Some(Tool::Move));
        let first = &state.slots[0].tools[0];
        assert_eq!(first.key.as_deref(), Some("V"));
        assert!(first.tooltip.as_str().contains("Move"));
    }

    #[test]
    fn choosing_a_tool_brings_it_to_the_front_of_its_slot() {
        let mut toolbox = Toolbox::default();
        toolbox.select(Tool::EllipticalMarquee).unwrap();
        let state = toolbox.state(&Catalog::new(&[]));
        assert_eq!(state.active, Some(Tool::EllipticalMarquee));
        assert_eq!(state.slots[1].front, Tool::EllipticalMarquee);
    }

    #[test]
    fn a_slot_shows_a_tool_that_can_be_chosen_first() {
        let state = Toolbox::default().state(&Catalog::new(&[]));
        // object selection and spot healing are gated
        assert_eq!(state.slots[3].front, Tool::MagicWand);
        assert_eq!(state.slots[7].front, Tool::RedEye);
    }

    #[test]
    fn a_gated_tool_is_shown_but_cannot_be_chosen() {
        let mut toolbox = Toolbox::default();
        assert_eq!(
            toolbox.select(Tool::SpotHealingBrush),
            Err(Rejection::ToolUnavailable {
                tool: Tool::SpotHealingBrush
            })
        );
        let state = toolbox.state(&Catalog::new(&[]));
        let healing = state
            .slots
            .iter()
            .flat_map(|slot| &slot.tools)
            .find(|entry| entry.tool == Tool::SpotHealingBrush)
            .unwrap();
        assert!(!healing.available);
        assert_eq!(state.active, Some(Tool::Move));
    }

    #[test]
    fn every_tool_has_one_slot_and_every_icon_is_in_the_set() {
        let tools: Vec<Tool> = SLOTS
            .iter()
            .flat_map(|(_, tools)| tools.iter().map(|(tool, ..)| *tool))
            .collect();
        let unique: HashSet<Tool> = tools.iter().copied().collect();
        assert_eq!(unique.len(), tools.len());
        let manifest: toml::Table = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../design/icons/manifest.toml"
        ))
        .parse()
        .unwrap();
        let icons = manifest["icons"].as_table().unwrap();
        for (_, tools) in &SLOTS {
            for (tool, _, icon, _) in *tools {
                assert!(icons.contains_key(*icon), "{tool:?}: {icon}");
            }
        }
        let state = Toolbox::default().state(&Catalog::new(&[]));
        let (swap, reset) = (state.colors.swap, state.colors.reset);
        for control in [swap, reset, state.quick_mask, state.screen_mode] {
            assert!(icons.contains_key(&control.icon), "{}", control.icon);
        }
    }

    #[test]
    fn the_colors_are_black_over_white_and_say_that_nothing_changes_them_yet() {
        let state = Toolbox::default().state(&Catalog::new(&[]));
        let colors = state.colors;
        assert_eq!(colors.foreground.srgb, [0, 0, 0]);
        assert_eq!(colors.background.srgb, [255, 255, 255]);
        assert!(!colors.foreground.available && !colors.background.available);
        for control in [
            colors.swap,
            colors.reset,
            state.quick_mask,
            state.screen_mode,
        ] {
            assert!(!control.available, "{}", control.icon);
            assert_eq!(control.tooltip.id(), "unavailable");
            assert!(
                control.tooltip.as_str().contains(control.name.as_str()),
                "{}",
                control.tooltip.as_str()
            );
        }
    }
}
