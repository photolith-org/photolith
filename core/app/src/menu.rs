// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The menus and their shortcuts, as data: the menu bar in the usual order
//! of image editors, the app's own items (preferences, shortcuts, about)
//! in their usual places in it. Each item says what to send now, so a UI
//! only builds its own native menus from it and sends. Items whose
//! commands are not built yet are listed and unavailable.

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::command::{Command, DocumentId, ZoomChange};
use crate::layout::{self, Panel, Resizable, Way};
use crate::text::{Message, Text};
use crate::workspace::Workspace;

/// A key combination. `key` uses the common key names: `o`, `plus`,
/// `equal`, `minus`, `0`, `bracketleft`, `F5`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chord {
    /// Control, or Command where that is the platform's primary modifier.
    pub primary: bool,
    /// Shift.
    pub shift: bool,
    /// Alt, or Option.
    pub alt: bool,
    /// The key.
    pub key: String,
}

/// Something an item needs before its command can be sent: from the user,
/// or a size only the interface can measure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ask {
    /// A file to open; then send `document.open` with it.
    FileToOpen,
    /// Values for the preferences, shown from the `preferences` topic; send
    /// `preference.set` for each change.
    Preferences,
    /// The size the part whose menu it is shows now, and the most the
    /// window has room for; then send `dock.resize-column` or
    /// `dock.resize-group` with [`layout::DockSizes::stepped`] of them.
    Resize {
        /// What the part is.
        part: Resizable,
        /// Which way.
        way: Way,
    },
}

/// The menus.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MenuState {
    /// The menu bar's name, for accessibility.
    pub name: Text,
    /// The menu bar, from the start.
    pub bar: Vec<MenuEntry>,
}

/// A menu: in the menu bar, or a submenu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuEntry {
    /// Stable, for the UI's own names.
    pub id: String,
    /// What it says.
    pub name: Text,
    /// Groups of entries, in order.
    pub sections: Vec<Vec<MenuNode>>,
}

/// One entry of a menu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "node", rename_all = "kebab-case")]
pub enum MenuNode {
    /// An item that does something.
    Item(MenuItem),
    /// A submenu.
    Menu(MenuEntry),
}

/// One menu item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuItem {
    /// Stable, for the UI's own action names.
    pub id: String,
    /// What it says.
    pub name: Text,
    /// Its shortcuts, the first one shown.
    pub shortcuts: Vec<Chord>,
    /// Whether it can be used now.
    pub enabled: bool,
    /// What to send when it is chosen, when nothing must be asked first.
    pub command: Option<Command>,
    /// What to ask the user first, instead.
    pub ask: Option<Ask>,
    /// For an item that is on or off, which it is.
    pub checked: Option<bool>,
}

/// What an item does.
#[derive(Clone, Copy)]
enum Does {
    Open,
    Close,
    ZoomIn,
    ZoomOut,
    Fit,
    ActualSize,
    ResetWorkspace,
    Preferences,
    /// Its command is not built yet.
    Later,
}

impl Does {
    /// What to ask the user before anything is sent, if anything.
    const fn ask(self) -> Option<Ask> {
        match self {
            Self::Open => Some(Ask::FileToOpen),
            Self::Preferences => Some(Ask::Preferences),
            _ => None,
        }
    }

    /// The command for the document shown, if it needs one and there is one.
    fn command(self, active: Option<DocumentId>) -> Option<Command> {
        // keyboard zoom keeps the view's center where it is
        let zoom = |document, change| Command::ViewZoom {
            document,
            change,
            anchor: None,
        };
        match self {
            Self::ResetWorkspace => Some(Command::DockReset),
            Self::Open | Self::Preferences | Self::Later => None,
            Self::Close => active.map(|document| Command::DocumentClose { document }),
            Self::ZoomIn => active.map(|document| zoom(document, ZoomChange::StepIn)),
            Self::ZoomOut => active.map(|document| zoom(document, ZoomChange::StepOut)),
            Self::Fit => active.map(|document| Command::ViewFit { document }),
            Self::ActualSize => active.map(|document| Command::ViewActualSize { document }),
        }
    }
}

/// One entry of a menu table.
enum Entry {
    /// An item: id, name, shortcuts as modifier words and a key
    /// (`"primary shift s"`), what it does. The shortcuts are the usual ones
    /// of image editors.
    Item(&'static str, Message, &'static [&'static str], Does),
    /// A submenu: id, name, its sections.
    Menu(&'static str, Message, &'static [&'static [Entry]]),
    /// Every panel, checked when it has a place in the dock.
    Panels,
}

/// The menu bar: id, name, sections.
const BAR: [(&str, Message, &[&[Entry]]); 10] = [
    ("file", Message::MenuFile {}, FILE),
    ("edit", Message::MenuEdit {}, EDIT),
    ("image", Message::MenuImage {}, IMAGE),
    ("layer", Message::MenuLayer {}, LAYER),
    ("type", Message::MenuType {}, TYPE),
    ("select", Message::MenuSelect {}, SELECT),
    ("filter", Message::MenuFilter {}, FILTER),
    ("view", Message::MenuView {}, VIEW),
    ("window", Message::MenuWindow {}, WINDOW),
    ("help", Message::MenuHelp {}, HELP),
];

/// Panel shortcuts in the Window menu.
const PANEL_KEYS: [(Panel, &[&str]); 5] = [
    (Panel::BrushSettings, &["F5"]),
    (Panel::Color, &["F6"]),
    (Panel::Layers, &["F7"]),
    (Panel::Info, &["F8"]),
    (Panel::Actions, &["F9"]),
];

const FILE: &[&[Entry]] = &[
    &[
        Entry::Item("new", Message::MenuNew {}, &["primary n"], Does::Later),
        Entry::Item("open", Message::MenuOpen {}, &["primary o"], Does::Open),
        Entry::Item("open-recent", Message::MenuOpenRecent {}, &[], Does::Later),
    ],
    &[
        Entry::Item("close", Message::MenuClose {}, &["primary w"], Does::Close),
        Entry::Item(
            "close-all",
            Message::MenuCloseAll {},
            &["primary alt w"],
            Does::Later,
        ),
    ],
    &[
        Entry::Item("save", Message::MenuSave {}, &["primary s"], Does::Later),
        Entry::Item(
            "save-as",
            Message::MenuSaveAs {},
            &["primary shift s"],
            Does::Later,
        ),
        Entry::Item(
            "export-as",
            Message::MenuExportAs {},
            &["primary alt shift w"],
            Does::Later,
        ),
    ],
    &[Entry::Item(
        "place",
        Message::MenuPlace {},
        &[],
        Does::Later,
    )],
    &[Entry::Item(
        "print",
        Message::MenuPrint {},
        &["primary p"],
        Does::Later,
    )],
    &[Entry::Item(
        "quit",
        Message::MenuQuit {},
        &["primary q"],
        Does::Later,
    )],
];

const EDIT: &[&[Entry]] = &[
    &[
        Entry::Item("undo", Message::MenuUndo {}, &["primary z"], Does::Later),
        Entry::Item(
            "redo",
            Message::MenuRedo {},
            &["primary shift z"],
            Does::Later,
        ),
    ],
    &[
        Entry::Item("cut", Message::MenuCut {}, &["primary x"], Does::Later),
        Entry::Item("copy", Message::MenuCopy {}, &["primary c"], Does::Later),
        Entry::Item(
            "copy-merged",
            Message::MenuCopyMerged {},
            &["primary shift c"],
            Does::Later,
        ),
        Entry::Item("paste", Message::MenuPaste {}, &["primary v"], Does::Later),
        Entry::Item("clear", Message::MenuClear {}, &[], Does::Later),
    ],
    &[Entry::Item(
        "fill",
        Message::MenuFill {},
        &["shift F5"],
        Does::Later,
    )],
    &[
        Entry::Item(
            "free-transform",
            Message::MenuFreeTransform {},
            &["primary t"],
            Does::Later,
        ),
        Entry::Menu(
            "transform",
            Message::MenuTransform {},
            &[
                &[
                    Entry::Item("scale", Message::MenuScale {}, &[], Does::Later),
                    Entry::Item("rotate", Message::MenuRotate {}, &[], Does::Later),
                    Entry::Item("skew", Message::MenuSkew {}, &[], Does::Later),
                    Entry::Item("distort", Message::MenuDistort {}, &[], Does::Later),
                    Entry::Item("perspective", Message::MenuPerspective {}, &[], Does::Later),
                    Entry::Item("warp", Message::MenuWarp {}, &[], Does::Later),
                ],
                &[
                    Entry::Item("rotate-180", Message::MenuRotate180 {}, &[], Does::Later),
                    Entry::Item(
                        "rotate-clockwise",
                        Message::MenuRotateClockwise {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "rotate-counterclockwise",
                        Message::MenuRotateCounterclockwise {},
                        &[],
                        Does::Later,
                    ),
                ],
                &[
                    Entry::Item(
                        "flip-horizontal",
                        Message::MenuFlipHorizontal {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "flip-vertical",
                        Message::MenuFlipVertical {},
                        &[],
                        Does::Later,
                    ),
                ],
            ],
        ),
    ],
    &[
        Entry::Item(
            "assign-profile",
            Message::MenuAssignProfile {},
            &[],
            Does::Later,
        ),
        Entry::Item(
            "convert-to-profile",
            Message::MenuConvertToProfile {},
            &[],
            Does::Later,
        ),
    ],
    &[
        Entry::Item(
            "keyboard-shortcuts",
            Message::MenuKeyboardShortcuts {},
            &["primary alt shift k", "primary question"],
            Does::Later,
        ),
        Entry::Item(
            "preferences",
            Message::MenuPreferences {},
            &["primary k"],
            Does::Preferences,
        ),
    ],
];

const IMAGE: &[&[Entry]] = &[
    &[Entry::Menu(
        "mode",
        Message::MenuMode {},
        &[
            &[
                Entry::Item(
                    "mode-grayscale",
                    Message::MenuModeGrayscale {},
                    &[],
                    Does::Later,
                ),
                Entry::Item("mode-rgb", Message::MenuModeRgb {}, &[], Does::Later),
                Entry::Item("mode-cmyk", Message::MenuModeCmyk {}, &[], Does::Later),
                Entry::Item("mode-lab", Message::MenuModeLab {}, &[], Does::Later),
            ],
            &[
                Entry::Item("depth-8", Message::MenuDepth8 {}, &[], Does::Later),
                Entry::Item("depth-16", Message::MenuDepth16 {}, &[], Does::Later),
                Entry::Item("depth-32", Message::MenuDepth32 {}, &[], Does::Later),
            ],
        ],
    )],
    &[Entry::Menu(
        "adjustments",
        Message::MenuAdjustments {},
        &[
            &[
                Entry::Item(
                    "brightness-contrast",
                    Message::MenuBrightnessContrast {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "levels",
                    Message::MenuLevels {},
                    &["primary l"],
                    Does::Later,
                ),
                Entry::Item(
                    "curves",
                    Message::MenuCurves {},
                    &["primary m"],
                    Does::Later,
                ),
                Entry::Item("exposure", Message::MenuExposure {}, &[], Does::Later),
            ],
            &[
                Entry::Item("vibrance", Message::MenuVibrance {}, &[], Does::Later),
                Entry::Item(
                    "hue-saturation",
                    Message::MenuHueSaturation {},
                    &["primary u"],
                    Does::Later,
                ),
                Entry::Item(
                    "color-balance",
                    Message::MenuColorBalance {},
                    &["primary b"],
                    Does::Later,
                ),
                Entry::Item(
                    "black-and-white",
                    Message::MenuBlackAndWhite {},
                    &["primary alt shift b"],
                    Does::Later,
                ),
                Entry::Item(
                    "photo-filter",
                    Message::MenuPhotoFilter {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "channel-mixer",
                    Message::MenuChannelMixer {},
                    &[],
                    Does::Later,
                ),
            ],
            &[
                Entry::Item(
                    "invert",
                    Message::MenuInvert {},
                    &["primary i"],
                    Does::Later,
                ),
                Entry::Item("posterize", Message::MenuPosterize {}, &[], Does::Later),
                Entry::Item("threshold", Message::MenuThreshold {}, &[], Does::Later),
                Entry::Item(
                    "gradient-map",
                    Message::MenuGradientMap {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "selective-color",
                    Message::MenuSelectiveColor {},
                    &[],
                    Does::Later,
                ),
            ],
        ],
    )],
    &[
        Entry::Item(
            "image-size",
            Message::MenuImageSize {},
            &["primary alt i"],
            Does::Later,
        ),
        Entry::Item(
            "canvas-size",
            Message::MenuCanvasSize {},
            &["primary alt c"],
            Does::Later,
        ),
        Entry::Menu(
            "image-rotation",
            Message::MenuImageRotation {},
            &[
                &[
                    Entry::Item(
                        "canvas-rotate-180",
                        Message::MenuCanvasRotate180 {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "canvas-rotate-clockwise",
                        Message::MenuCanvasRotateClockwise {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "canvas-rotate-counterclockwise",
                        Message::MenuCanvasRotateCounterclockwise {},
                        &[],
                        Does::Later,
                    ),
                ],
                &[
                    Entry::Item(
                        "canvas-flip-horizontal",
                        Message::MenuCanvasFlipHorizontal {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "canvas-flip-vertical",
                        Message::MenuCanvasFlipVertical {},
                        &[],
                        Does::Later,
                    ),
                ],
            ],
        ),
        Entry::Item("crop", Message::MenuCrop {}, &[], Does::Later),
        Entry::Item("trim", Message::MenuTrim {}, &[], Does::Later),
        Entry::Item("reveal-all", Message::MenuRevealAll {}, &[], Does::Later),
    ],
];

const LAYER: &[&[Entry]] = &[
    &[
        Entry::Menu(
            "layer-new",
            Message::MenuLayerNew {},
            &[
                &[
                    Entry::Item(
                        "new-layer",
                        Message::MenuNewLayer {},
                        &["primary shift n"],
                        Does::Later,
                    ),
                    Entry::Item("new-group", Message::MenuNewGroup {}, &[], Does::Later),
                ],
                &[
                    Entry::Item(
                        "layer-via-copy",
                        Message::MenuLayerViaCopy {},
                        &["primary j"],
                        Does::Later,
                    ),
                    Entry::Item(
                        "layer-via-cut",
                        Message::MenuLayerViaCut {},
                        &["primary shift j"],
                        Does::Later,
                    ),
                ],
            ],
        ),
        Entry::Item(
            "duplicate-layer",
            Message::MenuDuplicateLayer {},
            &[],
            Does::Later,
        ),
        Entry::Item(
            "delete-layer",
            Message::MenuDeleteLayer {},
            &[],
            Does::Later,
        ),
        Entry::Item(
            "rename-layer",
            Message::MenuRenameLayer {},
            &[],
            Does::Later,
        ),
    ],
    &[
        Entry::Menu(
            "layer-style",
            Message::MenuLayerStyle {},
            &[
                &[
                    Entry::Item("drop-shadow", Message::MenuDropShadow {}, &[], Does::Later),
                    Entry::Item(
                        "inner-shadow",
                        Message::MenuInnerShadow {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item("outer-glow", Message::MenuOuterGlow {}, &[], Does::Later),
                    Entry::Item("inner-glow", Message::MenuInnerGlow {}, &[], Does::Later),
                ],
                &[
                    Entry::Item(
                        "bevel-emboss",
                        Message::MenuBevelEmboss {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item("satin", Message::MenuSatin {}, &[], Does::Later),
                    Entry::Item("stroke", Message::MenuStroke {}, &[], Does::Later),
                ],
                &[
                    Entry::Item(
                        "color-overlay",
                        Message::MenuColorOverlay {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "gradient-overlay",
                        Message::MenuGradientOverlay {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "pattern-overlay",
                        Message::MenuPatternOverlay {},
                        &[],
                        Does::Later,
                    ),
                ],
            ],
        ),
        Entry::Menu(
            "new-fill-layer",
            Message::MenuNewFillLayer {},
            &[&[
                Entry::Item(
                    "fill-layer-solid",
                    Message::MenuFillLayerSolid {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "fill-layer-gradient",
                    Message::MenuFillLayerGradient {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "fill-layer-pattern",
                    Message::MenuFillLayerPattern {},
                    &[],
                    Does::Later,
                ),
            ]],
        ),
        Entry::Menu(
            "new-adjustment-layer",
            Message::MenuNewAdjustmentLayer {},
            &[
                &[
                    Entry::Item(
                        "adjustment-layer-brightness-contrast",
                        Message::MenuAdjustmentLayerBrightnessContrast {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-levels",
                        Message::MenuAdjustmentLayerLevels {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-curves",
                        Message::MenuAdjustmentLayerCurves {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-exposure",
                        Message::MenuAdjustmentLayerExposure {},
                        &[],
                        Does::Later,
                    ),
                ],
                &[
                    Entry::Item(
                        "adjustment-layer-vibrance",
                        Message::MenuAdjustmentLayerVibrance {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-hue-saturation",
                        Message::MenuAdjustmentLayerHueSaturation {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-color-balance",
                        Message::MenuAdjustmentLayerColorBalance {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-black-and-white",
                        Message::MenuAdjustmentLayerBlackAndWhite {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-photo-filter",
                        Message::MenuAdjustmentLayerPhotoFilter {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-channel-mixer",
                        Message::MenuAdjustmentLayerChannelMixer {},
                        &[],
                        Does::Later,
                    ),
                ],
                &[
                    Entry::Item(
                        "adjustment-layer-invert",
                        Message::MenuAdjustmentLayerInvert {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-posterize",
                        Message::MenuAdjustmentLayerPosterize {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-threshold",
                        Message::MenuAdjustmentLayerThreshold {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-gradient-map",
                        Message::MenuAdjustmentLayerGradientMap {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "adjustment-layer-selective-color",
                        Message::MenuAdjustmentLayerSelectiveColor {},
                        &[],
                        Does::Later,
                    ),
                ],
            ],
        ),
    ],
    &[
        Entry::Menu(
            "layer-mask",
            Message::MenuLayerMask {},
            &[
                &[
                    Entry::Item(
                        "mask-reveal-all",
                        Message::MenuMaskRevealAll {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "mask-hide-all",
                        Message::MenuMaskHideAll {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "mask-reveal-selection",
                        Message::MenuMaskRevealSelection {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "mask-hide-selection",
                        Message::MenuMaskHideSelection {},
                        &[],
                        Does::Later,
                    ),
                ],
                &[
                    Entry::Item("mask-delete", Message::MenuMaskDelete {}, &[], Does::Later),
                    Entry::Item("mask-apply", Message::MenuMaskApply {}, &[], Does::Later),
                    Entry::Item(
                        "mask-disable",
                        Message::MenuMaskDisable {},
                        &[],
                        Does::Later,
                    ),
                ],
            ],
        ),
        Entry::Menu(
            "vector-mask",
            Message::MenuVectorMask {},
            &[
                &[
                    Entry::Item(
                        "vector-mask-reveal-all",
                        Message::MenuVectorMaskRevealAll {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "vector-mask-hide-all",
                        Message::MenuVectorMaskHideAll {},
                        &[],
                        Does::Later,
                    ),
                    Entry::Item(
                        "vector-mask-current-path",
                        Message::MenuVectorMaskCurrentPath {},
                        &[],
                        Does::Later,
                    ),
                ],
                &[Entry::Item(
                    "vector-mask-delete",
                    Message::MenuVectorMaskDelete {},
                    &[],
                    Does::Later,
                )],
            ],
        ),
        Entry::Item(
            "create-clipping-mask",
            Message::MenuCreateClippingMask {},
            &["primary alt g"],
            Does::Later,
        ),
    ],
    &[
        Entry::Menu(
            "embedded-documents",
            Message::MenuEmbeddedDocuments {},
            &[&[
                Entry::Item(
                    "convert-to-embedded",
                    Message::MenuConvertToEmbedded {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "replace-contents",
                    Message::MenuReplaceContents {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "edit-contents",
                    Message::MenuEditContents {},
                    &[],
                    Does::Later,
                ),
            ]],
        ),
        Entry::Item(
            "convert-to-pixels",
            Message::MenuConvertToPixels {},
            &[],
            Does::Later,
        ),
    ],
    &[
        Entry::Item(
            "group-layers",
            Message::MenuGroupLayers {},
            &["primary g"],
            Does::Later,
        ),
        Entry::Item(
            "ungroup-layers",
            Message::MenuUngroupLayers {},
            &["primary shift g"],
            Does::Later,
        ),
        Entry::Item(
            "hide-layers",
            Message::MenuHideLayers {},
            &["primary comma"],
            Does::Later,
        ),
        Entry::Menu(
            "arrange",
            Message::MenuArrange {},
            &[&[
                Entry::Item(
                    "bring-to-front",
                    Message::MenuBringToFront {},
                    &["primary shift bracketright"],
                    Does::Later,
                ),
                Entry::Item(
                    "bring-forward",
                    Message::MenuBringForward {},
                    &["primary bracketright"],
                    Does::Later,
                ),
                Entry::Item(
                    "send-backward",
                    Message::MenuSendBackward {},
                    &["primary bracketleft"],
                    Does::Later,
                ),
                Entry::Item(
                    "send-to-back",
                    Message::MenuSendToBack {},
                    &["primary shift bracketleft"],
                    Does::Later,
                ),
            ]],
        ),
        Entry::Item(
            "lock-layers",
            Message::MenuLockLayers {},
            &["primary slash"],
            Does::Later,
        ),
    ],
    &[
        Entry::Item(
            "merge-down",
            Message::MenuMergeDown {},
            &["primary e"],
            Does::Later,
        ),
        Entry::Item(
            "merge-visible",
            Message::MenuMergeVisible {},
            &["primary shift e"],
            Does::Later,
        ),
        Entry::Item(
            "flatten-image",
            Message::MenuFlattenImage {},
            &[],
            Does::Later,
        ),
    ],
];

const TYPE: &[&[Entry]] = &[
    &[
        Entry::Menu(
            "anti-alias",
            Message::MenuAntiAlias {},
            &[&[
                Entry::Item(
                    "anti-alias-none",
                    Message::MenuAntiAliasNone {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "anti-alias-sharp",
                    Message::MenuAntiAliasSharp {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "anti-alias-crisp",
                    Message::MenuAntiAliasCrisp {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "anti-alias-strong",
                    Message::MenuAntiAliasStrong {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "anti-alias-smooth",
                    Message::MenuAntiAliasSmooth {},
                    &[],
                    Does::Later,
                ),
            ]],
        ),
        Entry::Menu(
            "orientation",
            Message::MenuOrientation {},
            &[&[
                Entry::Item(
                    "orientation-horizontal",
                    Message::MenuOrientationHorizontal {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "orientation-vertical",
                    Message::MenuOrientationVertical {},
                    &[],
                    Does::Later,
                ),
            ]],
        ),
    ],
    &[
        Entry::Item(
            "create-work-path",
            Message::MenuCreateWorkPath {},
            &[],
            Does::Later,
        ),
        Entry::Item(
            "convert-to-shape",
            Message::MenuConvertToShape {},
            &[],
            Does::Later,
        ),
        Entry::Item(
            "rasterize-type",
            Message::MenuRasterizeType {},
            &[],
            Does::Later,
        ),
    ],
    &[
        Entry::Item("warp-text", Message::MenuWarpText {}, &[], Does::Later),
        Entry::Item(
            "update-text-layers",
            Message::MenuUpdateTextLayers {},
            &[],
            Does::Later,
        ),
    ],
];

const SELECT: &[&[Entry]] = &[
    &[
        Entry::Item(
            "select-all",
            Message::MenuSelectAll {},
            &["primary a"],
            Does::Later,
        ),
        Entry::Item(
            "deselect",
            Message::MenuDeselect {},
            &["primary d"],
            Does::Later,
        ),
        Entry::Item(
            "reselect",
            Message::MenuReselect {},
            &["primary shift d"],
            Does::Later,
        ),
        Entry::Item(
            "inverse",
            Message::MenuInverse {},
            &["primary shift i"],
            Does::Later,
        ),
    ],
    &[
        Entry::Item(
            "all-layers",
            Message::MenuAllLayers {},
            &["primary alt a"],
            Does::Later,
        ),
        Entry::Item(
            "deselect-layers",
            Message::MenuDeselectLayers {},
            &[],
            Does::Later,
        ),
    ],
    &[Entry::Item(
        "color-range",
        Message::MenuColorRange {},
        &[],
        Does::Later,
    )],
    &[
        Entry::Menu(
            "modify",
            Message::MenuModify {},
            &[&[
                Entry::Item(
                    "modify-border",
                    Message::MenuModifyBorder {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "modify-smooth",
                    Message::MenuModifySmooth {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "modify-expand",
                    Message::MenuModifyExpand {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "modify-contract",
                    Message::MenuModifyContract {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "modify-feather",
                    Message::MenuModifyFeather {},
                    &["shift F6"],
                    Does::Later,
                ),
            ]],
        ),
        Entry::Item("grow", Message::MenuGrow {}, &[], Does::Later),
        Entry::Item("similar", Message::MenuSimilar {}, &[], Does::Later),
        Entry::Item(
            "transform-selection",
            Message::MenuTransformSelection {},
            &[],
            Does::Later,
        ),
    ],
    &[Entry::Item(
        "quick-mask",
        Message::MenuQuickMask {},
        &[],
        Does::Later,
    )],
    &[
        Entry::Item(
            "load-selection",
            Message::MenuLoadSelection {},
            &[],
            Does::Later,
        ),
        Entry::Item(
            "save-selection",
            Message::MenuSaveSelection {},
            &[],
            Does::Later,
        ),
    ],
];

const FILTER: &[&[Entry]] = &[
    &[
        Entry::Item(
            "raw-development",
            Message::MenuRawDevelopment {},
            &["primary shift a"],
            Does::Later,
        ),
        Entry::Item(
            "lens-correction",
            Message::MenuLensCorrection {},
            &["primary shift r"],
            Does::Later,
        ),
        Entry::Item(
            "liquify",
            Message::MenuLiquify {},
            &["primary shift x"],
            Does::Later,
        ),
    ],
    &[
        Entry::Menu(
            "blur",
            Message::MenuBlur {},
            &[&[
                Entry::Item("box-blur", Message::MenuBoxBlur {}, &[], Does::Later),
                Entry::Item(
                    "gaussian-blur",
                    Message::MenuGaussianBlur {},
                    &[],
                    Does::Later,
                ),
                Entry::Item("motion-blur", Message::MenuMotionBlur {}, &[], Does::Later),
            ]],
        ),
        Entry::Menu(
            "noise",
            Message::MenuNoise {},
            &[&[
                Entry::Item("add-noise", Message::MenuAddNoise {}, &[], Does::Later),
                Entry::Item("median", Message::MenuMedian {}, &[], Does::Later),
            ]],
        ),
        Entry::Menu(
            "pixelate",
            Message::MenuPixelate {},
            &[&[Entry::Item(
                "mosaic",
                Message::MenuMosaic {},
                &[],
                Does::Later,
            )]],
        ),
        Entry::Menu(
            "render",
            Message::MenuRender {},
            &[&[Entry::Item(
                "clouds",
                Message::MenuClouds {},
                &[],
                Does::Later,
            )]],
        ),
        Entry::Menu(
            "sharpen",
            Message::MenuSharpen {},
            &[&[Entry::Item(
                "unsharp-mask",
                Message::MenuUnsharpMask {},
                &[],
                Does::Later,
            )]],
        ),
        Entry::Menu(
            "stylize",
            Message::MenuStylize {},
            &[&[
                Entry::Item("emboss", Message::MenuEmboss {}, &[], Does::Later),
                Entry::Item("find-edges", Message::MenuFindEdges {}, &[], Does::Later),
            ]],
        ),
        Entry::Menu(
            "other",
            Message::MenuOther {},
            &[&[
                Entry::Item("high-pass", Message::MenuHighPass {}, &[], Does::Later),
                Entry::Item("maximum", Message::MenuMaximum {}, &[], Does::Later),
                Entry::Item("minimum", Message::MenuMinimum {}, &[], Does::Later),
                Entry::Item("offset", Message::MenuOffset {}, &[], Does::Later),
            ]],
        ),
    ],
];

/// The zoom items, also offered by the status bar's zoom control.
const ZOOM: &[Entry] = &[
    Entry::Item(
        "zoom-in",
        Message::MenuZoomIn {},
        &["primary plus", "primary equal"],
        Does::ZoomIn,
    ),
    Entry::Item(
        "zoom-out",
        Message::MenuZoomOut {},
        &["primary minus"],
        Does::ZoomOut,
    ),
    Entry::Item("fit", Message::MenuFit {}, &["primary 0"], Does::Fit),
    Entry::Item(
        "actual-size",
        Message::MenuActualSize {},
        &["primary 1"],
        Does::ActualSize,
    ),
];

const VIEW: &[&[Entry]] = &[
    ZOOM,
    &[Entry::Menu(
        "screen-mode",
        Message::MenuScreenMode {},
        &[&[
            Entry::Item(
                "screen-mode-standard",
                Message::MenuScreenModeStandard {},
                &[],
                Does::Later,
            ),
            Entry::Item(
                "screen-mode-full",
                Message::MenuScreenModeFull {},
                &[],
                Does::Later,
            ),
        ]],
    )],
    &[
        Entry::Menu(
            "show",
            Message::MenuShow {},
            &[&[
                Entry::Item(
                    "show-pixel-grid",
                    Message::MenuShowPixelGrid {},
                    &[],
                    Does::Later,
                ),
                Entry::Item(
                    "show-guides",
                    Message::MenuShowGuides {},
                    &["primary semicolon"],
                    Does::Later,
                ),
                Entry::Item(
                    "show-grid",
                    Message::MenuShowGrid {},
                    &["primary apostrophe"],
                    Does::Later,
                ),
            ]],
        ),
        Entry::Item(
            "rulers",
            Message::MenuRulers {},
            &["primary r"],
            Does::Later,
        ),
    ],
    &[
        Entry::Item(
            "snap",
            Message::MenuSnap {},
            &["primary shift semicolon"],
            Does::Later,
        ),
        Entry::Menu(
            "snap-to",
            Message::MenuSnapTo {},
            &[&[
                Entry::Item("snap-guides", Message::MenuSnapGuides {}, &[], Does::Later),
                Entry::Item("snap-grid", Message::MenuSnapGrid {}, &[], Does::Later),
                Entry::Item("snap-layers", Message::MenuSnapLayers {}, &[], Does::Later),
                Entry::Item(
                    "snap-document",
                    Message::MenuSnapDocument {},
                    &[],
                    Does::Later,
                ),
            ]],
        ),
    ],
    &[
        Entry::Item(
            "lock-guides",
            Message::MenuLockGuides {},
            &["primary alt semicolon"],
            Does::Later,
        ),
        Entry::Item(
            "clear-guides",
            Message::MenuClearGuides {},
            &[],
            Does::Later,
        ),
        Entry::Item("new-guide", Message::MenuNewGuide {}, &[], Does::Later),
    ],
];

const WINDOW: &[&[Entry]] = &[
    &[Entry::Item(
        "reset-workspace",
        Message::MenuResetWorkspace {},
        &[],
        Does::ResetWorkspace,
    )],
    &[Entry::Panels],
    &[
        Entry::Item(
            "show-options",
            Message::MenuShowOptions {},
            &[],
            Does::Later,
        ),
        Entry::Item("show-tools", Message::MenuShowTools {}, &[], Does::Later),
    ],
];

const HELP: &[&[Entry]] = &[&[Entry::Item(
    "about",
    Message::MenuAbout {},
    &[],
    Does::Later,
)]];

/// The menus with `active` as the document shown and the panels where
/// `workspace` has them.
pub(crate) fn menu(
    active: Option<DocumentId>,
    workspace: &Workspace,
    catalog: &Catalog,
) -> MenuState {
    let build = Build {
        active,
        workspace,
        catalog,
    };
    let bar = BAR
        .iter()
        .map(|(id, name, sections)| build.menu(id, name, sections))
        .collect();
    MenuState {
        name: catalog.text(&Message::MenuMain {}),
        bar,
    }
}

/// The zoom items with `active` as the document shown.
pub(crate) fn zoom_items(active: Option<DocumentId>, catalog: &Catalog) -> Vec<MenuItem> {
    ZOOM.iter()
        .filter_map(|entry| entry.item(active, catalog))
        .collect()
}

impl Entry {
    /// The item this entry is, for `active` as the document shown; `None`
    /// for a submenu or the panels.
    fn item(&self, active: Option<DocumentId>, catalog: &Catalog) -> Option<MenuItem> {
        let Self::Item(id, name, shortcuts, does) = self else {
            return None;
        };
        let ask = does.ask();
        let command = does.command(active);
        Some(MenuItem {
            id: (*id).to_owned(),
            name: catalog.text(name),
            shortcuts: shortcuts.iter().filter_map(|spec| chord(spec)).collect(),
            enabled: ask.is_some() || command.is_some(),
            command,
            ask,
            checked: None,
        })
    }
}

/// What the tables become for the document shown and the dock.
struct Build<'a> {
    active: Option<DocumentId>,
    workspace: &'a Workspace,
    catalog: &'a Catalog,
}

impl Build<'_> {
    fn menu(&self, id: &str, name: &Message, sections: &[&[Entry]]) -> MenuEntry {
        MenuEntry {
            id: id.to_owned(),
            name: self.catalog.text(name),
            sections: sections
                .iter()
                .map(|section| section.iter().flat_map(|entry| self.nodes(entry)).collect())
                .collect(),
        }
    }

    /// The nodes an entry stands for: one, or every panel.
    fn nodes(&self, entry: &Entry) -> Vec<MenuNode> {
        match entry {
            Entry::Item(..) => entry
                .item(self.active, self.catalog)
                .map(MenuNode::Item)
                .into_iter()
                .collect(),
            Entry::Menu(id, name, sections) => vec![MenuNode::Menu(self.menu(id, name, sections))],
            Entry::Panels => {
                let mut items: Vec<MenuItem> = layout::panels()
                    .map(|(panel, id, name)| MenuItem {
                        id: format!("panel-{id}"),
                        name: self.catalog.text(name),
                        shortcuts: PANEL_KEYS
                            .iter()
                            .filter(|(known, _)| *known == panel)
                            .flat_map(|(_, keys)| keys.iter().filter_map(|spec| chord(spec)))
                            .collect(),
                        enabled: true,
                        command: Some(if self.workspace.holds(panel) {
                            Command::DockClose { panel }
                        } else {
                            Command::DockShow { panel }
                        }),
                        ask: None,
                        checked: Some(self.workspace.holds(panel)),
                    })
                    .collect();
                // in the order of their names, as the reader sees them
                items.sort_by(|a, b| a.name.as_str().cmp(b.name.as_str()));
                items.into_iter().map(MenuNode::Item).collect()
            }
        }
    }
}

/// A shortcut from its modifier words and key; `None` for an unknown word.
fn chord(spec: &str) -> Option<Chord> {
    let mut words: Vec<&str> = spec.split_whitespace().collect();
    let key = words.pop()?;
    let mut chord = Chord {
        primary: false,
        shift: false,
        alt: false,
        key: key.to_owned(),
    };
    for word in words {
        match word {
            "primary" => chord.primary = true,
            "shift" => chord.shift = true,
            "alt" => chord.alt = true,
            _ => return None,
        }
    }
    Some(chord)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{Ask, BAR, Entry, MenuEntry, MenuItem, MenuNode, PANEL_KEYS, chord, menu};
    use crate::catalog::Catalog;
    use crate::command::{Command, DocumentId, ZoomChange};
    use crate::workspace::Workspace;

    fn items(menus: &[MenuEntry]) -> Vec<&MenuItem> {
        let mut found = Vec::new();
        for menu in menus {
            for node in menu.sections.iter().flatten() {
                match node {
                    MenuNode::Item(item) => found.push(item),
                    MenuNode::Menu(menu) => found.extend(items(std::slice::from_ref(menu))),
                }
            }
        }
        found
    }

    fn state(active: Option<DocumentId>) -> super::MenuState {
        menu(active, &Workspace::default(), &Catalog::new(&[]))
    }

    #[test]
    fn the_menu_bar_has_the_usual_menus_in_the_usual_order() {
        let names: Vec<String> = state(None)
            .bar
            .iter()
            .map(|menu| menu.name.as_str().to_owned())
            .collect();
        assert_eq!(
            names,
            [
                "File", "Edit", "Image", "Layer", "Type", "Select", "Filter", "View", "Window",
                "Help"
            ]
        );
    }

    #[test]
    fn with_nothing_open_only_open_preferences_and_the_window_menu_work() {
        let state = state(None);
        let enabled: Vec<&str> = items(&state.bar)
            .into_iter()
            .filter(|item| item.enabled)
            .map(|item| item.id.as_str())
            .filter(|id| !id.starts_with("panel-"))
            .collect();
        assert_eq!(enabled, ["open", "preferences", "reset-workspace"]);
        let asks = |id: &str| {
            items(&state.bar)
                .into_iter()
                .find(|item| item.id == id)
                .and_then(|item| item.ask)
        };
        assert_eq!(asks("open"), Some(Ask::FileToOpen));
        assert_eq!(asks("preferences"), Some(Ask::Preferences));
    }

    /// Reset Workspace is an item of the Window menu itself: an item of a
    /// submenu of the menu bar could leave the window without clicks on
    /// GTK 4.24 under Wayland.
    #[test]
    fn reset_workspace_stands_in_the_window_menu_itself() {
        let state = state(None);
        let window = state.bar.iter().find(|menu| menu.id == "window").unwrap();
        let reset = window
            .sections
            .iter()
            .flatten()
            .find_map(|node| match node {
                MenuNode::Item(item) if item.id == "reset-workspace" => Some(item),
                _ => None,
            });
        assert_eq!(
            reset.and_then(|item| item.command.clone()),
            Some(Command::DockReset)
        );
    }

    #[test]
    fn items_carry_the_command_for_the_document_shown() {
        let state = state(Some(DocumentId(4)));
        let zoom_in = items(&state.bar)
            .into_iter()
            .find(|item| item.id == "zoom-in")
            .unwrap();
        assert_eq!(
            zoom_in.command,
            Some(Command::ViewZoom {
                document: DocumentId(4),
                change: ZoomChange::StepIn,
                anchor: None,
            })
        );
        assert_eq!(zoom_in.shortcuts.len(), 2);
        assert_eq!(zoom_in.name.as_str(), "Zoom In");
    }

    #[test]
    fn no_two_items_share_a_shortcut_or_an_id() {
        let state = state(None);
        let all = items(&state.bar);
        let ids: HashSet<&str> = all.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids.len(), all.len());
        let chords: Vec<String> = all
            .iter()
            .flat_map(|item| item.shortcuts.iter().map(|chord| format!("{chord:?}")))
            .collect();
        let unique: HashSet<&String> = chords.iter().collect();
        assert_eq!(unique.len(), chords.len());
    }

    #[test]
    fn every_shortcut_in_the_tables_is_well_formed() {
        fn check(sections: &[&[Entry]]) {
            for entry in sections.iter().flat_map(|section| section.iter()) {
                match entry {
                    Entry::Item(id, _, shortcuts, _) => {
                        for spec in *shortcuts {
                            assert!(chord(spec).is_some(), "{id}: {spec}");
                        }
                    }
                    Entry::Menu(_, _, sections) => check(sections),
                    Entry::Panels => {}
                }
            }
        }
        for (_, _, sections) in &BAR {
            check(sections);
        }
        for (_, keys) in &PANEL_KEYS {
            assert!(keys.iter().all(|spec| chord(spec).is_some()));
        }
        assert!(chord("primary hyper s").is_none());
    }

    #[test]
    fn the_window_menu_lists_every_panel_checked_when_docked() {
        let state = state(None);
        let window = state.bar.iter().find(|menu| menu.id == "window").unwrap();
        let panels: Vec<&MenuItem> = items(std::slice::from_ref(window))
            .into_iter()
            .filter(|item| item.id.starts_with("panel-"))
            .collect();
        assert_eq!(panels.len(), 29);
        let checked = |id: &str| panels.iter().find(|item| item.id == id).unwrap().checked;
        assert_eq!(checked("panel-layers"), Some(true));
        assert_eq!(checked("panel-info"), Some(false));
        let command = |id: &str| {
            panels
                .iter()
                .find(|item| item.id == id)
                .unwrap()
                .command
                .clone()
        };
        assert_eq!(
            command("panel-layers"),
            Some(Command::DockClose {
                panel: crate::layout::Panel::Layers
            })
        );
        assert_eq!(
            command("panel-info"),
            Some(Command::DockShow {
                panel: crate::layout::Panel::Info
            })
        );
        let names: Vec<&str> = panels.iter().map(|item| item.name.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
    }

    /// The ids of every item in `sections`, through their submenus.
    fn ids<'a>(sections: &'a [Vec<MenuNode>], found: &mut Vec<&'a str>) {
        for node in sections.iter().flatten() {
            match node {
                MenuNode::Item(item) => found.push(&item.id),
                MenuNode::Menu(menu) => ids(&menu.sections, found),
            }
        }
    }

    #[test]
    fn the_apps_own_items_are_in_the_bar() {
        let state = state(None);
        let mut found = Vec::new();
        for menu in &state.bar {
            ids(&menu.sections, &mut found);
        }
        for own in ["preferences", "keyboard-shortcuts", "about"] {
            assert!(found.contains(&own), "{own}");
        }
    }
}
