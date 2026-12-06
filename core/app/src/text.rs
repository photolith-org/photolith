// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Text for the user. Every text is a message from the catalog; none is
//! written out in code.

use std::fmt;

/// A size of memory or of a file, in bytes, shown to the user in the unit
/// that suits it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bytes(pub u64);

/// A value that a message shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    /// Shown as it is: a name, a location.
    Verbatim(String),
    /// Shown in a unit chosen by its size.
    Size(Bytes),
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::Verbatim(text)
    }
}

impl From<Bytes> for Value {
    fn from(size: Bytes) -> Self {
        Self::Size(size)
    }
}

/// Declares every message the app can show: for each a variant, its
/// identifier in the catalogs, and the values it shows under the names the
/// catalogs use for them. Adding a message means adding it here and to
/// `locales/en/app.ftl`; a test fails while the two disagree.
macro_rules! messages {
    ($(
        $(#[$about:meta])*
        $variant:ident = $id:literal {
            $( $(#[$about_value:meta])* $value:ident: $kind:ty ),* $(,)?
        }
    )*) => {
        /// A text the app can show, with the values it needs.
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum Message {
            $(
                $(#[$about])*
                $variant {
                    $( $(#[$about_value])* $value: $kind ),*
                }
            ),*
        }

        impl Message {
            /// The identifier of the message in the catalogs.
            #[must_use]
            pub const fn id(&self) -> &'static str {
                match self {
                    $( Self::$variant { .. } => $id ),*
                }
            }

            /// The values the message shows, each under its name in the
            /// catalogs.
            pub(crate) fn values(&self) -> Vec<(&'static str, Value)> {
                match self {
                    $( Self::$variant { $($value),* } => vec![
                        $( (stringify!($value), Value::from($value.clone())) ),*
                    ] ),*
                }
            }

            /// One of every message, with empty values.
            #[cfg(test)]
            pub(crate) fn every() -> Vec<Self> {
                vec![
                    $( Self::$variant { $( $value: Default::default() ),* } ),*
                ]
            }
        }
    };
}

messages! {
    /// The name of the command that opens a file.
    CommandDocumentOpen = "command-document-open" {}
    /// The name of the command that closes a document.
    CommandDocumentClose = "command-document-close" {}
    /// The name of the command that shows a document's tab.
    CommandDocumentActivate = "command-document-activate" {}
    /// The name of the command that zooms.
    CommandViewZoom = "command-view-zoom" {}
    /// The name of the command that moves the view.
    CommandViewPan = "command-view-pan" {}
    /// The name of the command that scrolls a view to a position.
    CommandViewScroll = "command-view-scroll" {}
    /// The name of the command that shows the whole canvas.
    CommandViewFit = "command-view-fit" {}
    /// The name of the command that shows one pixel per device pixel.
    CommandViewActualSize = "command-view-actual-size" {}
    /// The name of the command that reports the size of the view.
    CommandViewResize = "command-view-resize" {}
    /// The name of the command that stops a job.
    CommandJobCancel = "command-job-cancel" {}
    /// The name of the command that changes a preference.
    CommandPreferenceSet = "command-preference-set" {}
    /// The title of the preferences window.
    PreferencesTitle = "preferences-title" {}
    /// The preferences for how the app looks.
    PreferenceCategoryAppearance = "preference-category-appearance" {}
    /// The preferences for how much memory the app uses.
    PreferenceCategoryMemory = "preference-category-memory" {}
    /// The name of the preference for the look of the app.
    PreferenceTheme = "preference-theme" {}
    /// What the preference for the look of the app does.
    PreferenceThemeAbout = "preference-theme-about" {}
    /// The name of the preference for the memory limit.
    PreferenceMemoryLimit = "preference-memory-limit" {}
    /// What the preference for the memory limit does.
    PreferenceMemoryLimitAbout = "preference-memory-limit-about" {}
    /// The name of the accent preference.
    PreferenceAccent = "preference-accent" {}
    /// What the accent preference does.
    PreferenceAccentAbout = "preference-accent-about" {}
    /// The name of the transparency effects preference.
    PreferenceTransparency = "preference-transparency" {}
    /// What the transparency effects preference does.
    PreferenceTransparencyAbout = "preference-transparency-about" {}
    /// The theme that is pure black where nothing sits, for OLED screens.
    ThemeBlack = "theme-black" {}
    /// The dark gray theme.
    ThemeDark = "theme-dark" {}
    /// The middle gray theme.
    ThemeGray = "theme-gray" {}
    /// The light gray theme.
    ThemeLight = "theme-light" {}
    /// The theme that uses the desktop's own colors.
    ThemeSystem = "theme-system" {}
    /// The desktop's own accent.
    AccentSystem = "accent-system" {}
    /// A blue accent.
    AccentBlue = "accent-blue" {}
    /// A teal accent.
    AccentTeal = "accent-teal" {}
    /// A green accent.
    AccentGreen = "accent-green" {}
    /// A yellow accent.
    AccentYellow = "accent-yellow" {}
    /// An orange accent.
    AccentOrange = "accent-orange" {}
    /// A red accent.
    AccentRed = "accent-red" {}
    /// A pink accent.
    AccentPink = "accent-pink" {}
    /// A purple accent.
    AccentPurple = "accent-purple" {}
    /// A slate accent.
    AccentSlate = "accent-slate" {}
    /// A white accent, black on light themes.
    AccentWhite = "accent-white" {}
    /// A settings file could not be understood, and its settings were reset.
    SettingsDamaged = "error-settings-damaged" {
        /// The name under which the old file was kept.
        kept: String,
    }
    /// A settings file could not be written.
    NotSaved = "error-not-saved" {}
    /// The window title with nothing open.
    AppTitle = "app-title" {}
    /// The window title with a document shown.
    WindowTitle = "window-title" {
        /// The document's name.
        name: String,
    }
    /// What the window says with nothing open.
    EmptyTitle = "empty-title" {}
    /// The line under it.
    EmptyHint = "empty-hint" {}
    /// The name of the tools region.
    RegionTools = "region-tools" {}
    /// The name of the tool options region.
    RegionOptions = "region-options" {}
    /// The name of the panel column.
    RegionPanels = "region-panels" {}
    /// The name of the status bar.
    RegionStatus = "region-status" {}
    /// The main menu's name.
    MenuMain = "menu-main" {}
    /// A menu of the menu bar: “File”.
    MenuFile = "menu-file" {}
    /// A menu item: “New…”.
    MenuNew = "menu-new" {}
    /// A menu item: “Open…”.
    MenuOpen = "menu-open" {}
    /// A menu item: “Open Recent”.
    MenuOpenRecent = "menu-open-recent" {}
    /// A menu item: “Close”.
    MenuClose = "menu-close" {}
    /// A menu item: “Close All”.
    MenuCloseAll = "menu-close-all" {}
    /// A menu item: “Save”.
    MenuSave = "menu-save" {}
    /// A menu item: “Save As…”.
    MenuSaveAs = "menu-save-as" {}
    /// A menu item: “Export As…”.
    MenuExportAs = "menu-export-as" {}
    /// A menu item: “Place…”.
    MenuPlace = "menu-place" {}
    /// A menu item: “Print…”.
    MenuPrint = "menu-print" {}
    /// A menu item: “Quit”.
    MenuQuit = "menu-quit" {}
    /// A menu of the menu bar: “Edit”.
    MenuEdit = "menu-edit" {}
    /// A menu item: “Undo”.
    MenuUndo = "menu-undo" {}
    /// A menu item: “Redo”.
    MenuRedo = "menu-redo" {}
    /// A menu item: “Cut”.
    MenuCut = "menu-cut" {}
    /// A menu item: “Copy”.
    MenuCopy = "menu-copy" {}
    /// A menu item: “Copy Merged”.
    MenuCopyMerged = "menu-copy-merged" {}
    /// A menu item: “Paste”.
    MenuPaste = "menu-paste" {}
    /// A menu item: “Clear”.
    MenuClear = "menu-clear" {}
    /// A menu item: “Fill…”.
    MenuFill = "menu-fill" {}
    /// A menu item: “Free Transform”.
    MenuFreeTransform = "menu-free-transform" {}
    /// A submenu: “Transform”.
    MenuTransform = "menu-transform" {}
    /// A menu item: “Scale”.
    MenuScale = "menu-scale" {}
    /// A menu item: “Rotate”.
    MenuRotate = "menu-rotate" {}
    /// A menu item: “Skew”.
    MenuSkew = "menu-skew" {}
    /// A menu item: “Distort”.
    MenuDistort = "menu-distort" {}
    /// A menu item: “Perspective”.
    MenuPerspective = "menu-perspective" {}
    /// A menu item: “Warp”.
    MenuWarp = "menu-warp" {}
    /// A menu item: “Rotate 180°”.
    MenuRotate180 = "menu-rotate-180" {}
    /// A menu item: “Rotate 90° Clockwise”.
    MenuRotateClockwise = "menu-rotate-clockwise" {}
    /// A menu item: “Rotate 90° Counterclockwise”.
    MenuRotateCounterclockwise = "menu-rotate-counterclockwise" {}
    /// A menu item: “Flip Horizontal”.
    MenuFlipHorizontal = "menu-flip-horizontal" {}
    /// A menu item: “Flip Vertical”.
    MenuFlipVertical = "menu-flip-vertical" {}
    /// A menu item: “Assign Profile…”.
    MenuAssignProfile = "menu-assign-profile" {}
    /// A menu item: “Convert to Profile…”.
    MenuConvertToProfile = "menu-convert-to-profile" {}
    /// A menu item: “Keyboard Shortcuts…”.
    MenuKeyboardShortcuts = "menu-keyboard-shortcuts" {}
    /// A menu item: “Preferences…”.
    MenuPreferences = "menu-preferences" {}
    /// A menu of the menu bar: “Image”.
    MenuImage = "menu-image" {}
    /// A submenu: “Mode”.
    MenuMode = "menu-mode" {}
    /// A menu item: “Grayscale”.
    MenuModeGrayscale = "menu-mode-grayscale" {}
    /// A menu item: “RGB Color”.
    MenuModeRgb = "menu-mode-rgb" {}
    /// A menu item: “CMYK Color”.
    MenuModeCmyk = "menu-mode-cmyk" {}
    /// A menu item: “Lab Color”.
    MenuModeLab = "menu-mode-lab" {}
    /// A menu item: “8 Bits/Channel”.
    MenuDepth8 = "menu-depth-8" {}
    /// A menu item: “16 Bits/Channel”.
    MenuDepth16 = "menu-depth-16" {}
    /// A menu item: “32 Bits/Channel”.
    MenuDepth32 = "menu-depth-32" {}
    /// A submenu: “Adjustments”.
    MenuAdjustments = "menu-adjustments" {}
    /// A menu item: “Brightness/Contrast…”.
    MenuBrightnessContrast = "menu-brightness-contrast" {}
    /// A menu item: “Levels…”.
    MenuLevels = "menu-levels" {}
    /// A menu item: “Curves…”.
    MenuCurves = "menu-curves" {}
    /// A menu item: “Exposure…”.
    MenuExposure = "menu-exposure" {}
    /// A menu item: “Vibrance…”.
    MenuVibrance = "menu-vibrance" {}
    /// A menu item: “Hue/Saturation…”.
    MenuHueSaturation = "menu-hue-saturation" {}
    /// A menu item: “Color Balance…”.
    MenuColorBalance = "menu-color-balance" {}
    /// A menu item: “Black and White…”.
    MenuBlackAndWhite = "menu-black-and-white" {}
    /// A menu item: “Photo Filter…”.
    MenuPhotoFilter = "menu-photo-filter" {}
    /// A menu item: “Channel Mixer…”.
    MenuChannelMixer = "menu-channel-mixer" {}
    /// A menu item: “Invert”.
    MenuInvert = "menu-invert" {}
    /// A menu item: “Posterize…”.
    MenuPosterize = "menu-posterize" {}
    /// A menu item: “Threshold…”.
    MenuThreshold = "menu-threshold" {}
    /// A menu item: “Gradient Map…”.
    MenuGradientMap = "menu-gradient-map" {}
    /// A menu item: “Selective Color…”.
    MenuSelectiveColor = "menu-selective-color" {}
    /// A menu item: “Image Size…”.
    MenuImageSize = "menu-image-size" {}
    /// A menu item: “Canvas Size…”.
    MenuCanvasSize = "menu-canvas-size" {}
    /// A submenu: “Image Rotation”.
    MenuImageRotation = "menu-image-rotation" {}
    /// A menu item: “180°”.
    MenuCanvasRotate180 = "menu-canvas-rotate-180" {}
    /// A menu item: “90° Clockwise”.
    MenuCanvasRotateClockwise = "menu-canvas-rotate-clockwise" {}
    /// A menu item: “90° Counterclockwise”.
    MenuCanvasRotateCounterclockwise = "menu-canvas-rotate-counterclockwise" {}
    /// A menu item: “Flip Canvas Horizontal”.
    MenuCanvasFlipHorizontal = "menu-canvas-flip-horizontal" {}
    /// A menu item: “Flip Canvas Vertical”.
    MenuCanvasFlipVertical = "menu-canvas-flip-vertical" {}
    /// A menu item: “Crop”.
    MenuCrop = "menu-crop" {}
    /// A menu item: “Trim…”.
    MenuTrim = "menu-trim" {}
    /// A menu item: “Reveal All”.
    MenuRevealAll = "menu-reveal-all" {}
    /// A menu of the menu bar: “Layer”.
    MenuLayer = "menu-layer" {}
    /// A submenu: “New”.
    MenuLayerNew = "menu-layer-new" {}
    /// A menu item: “Layer…”.
    MenuNewLayer = "menu-new-layer" {}
    /// A menu item: “Group…”.
    MenuNewGroup = "menu-new-group" {}
    /// A menu item: “Layer via Copy”.
    MenuLayerViaCopy = "menu-layer-via-copy" {}
    /// A menu item: “Layer via Cut”.
    MenuLayerViaCut = "menu-layer-via-cut" {}
    /// A menu item: “Duplicate Layer…”.
    MenuDuplicateLayer = "menu-duplicate-layer" {}
    /// A menu item: “Delete Layer”.
    MenuDeleteLayer = "menu-delete-layer" {}
    /// A menu item: “Rename Layer…”.
    MenuRenameLayer = "menu-rename-layer" {}
    /// A submenu: “Layer Style”.
    MenuLayerStyle = "menu-layer-style" {}
    /// A menu item: “Drop Shadow…”.
    MenuDropShadow = "menu-drop-shadow" {}
    /// A menu item: “Inner Shadow…”.
    MenuInnerShadow = "menu-inner-shadow" {}
    /// A menu item: “Outer Glow…”.
    MenuOuterGlow = "menu-outer-glow" {}
    /// A menu item: “Inner Glow…”.
    MenuInnerGlow = "menu-inner-glow" {}
    /// A menu item: “Bevel and Emboss…”.
    MenuBevelEmboss = "menu-bevel-emboss" {}
    /// A menu item: “Satin…”.
    MenuSatin = "menu-satin" {}
    /// A menu item: “Stroke…”.
    MenuStroke = "menu-stroke" {}
    /// A menu item: “Color Overlay…”.
    MenuColorOverlay = "menu-color-overlay" {}
    /// A menu item: “Gradient Overlay…”.
    MenuGradientOverlay = "menu-gradient-overlay" {}
    /// A menu item: “Pattern Overlay…”.
    MenuPatternOverlay = "menu-pattern-overlay" {}
    /// A submenu: “New Fill Layer”.
    MenuNewFillLayer = "menu-new-fill-layer" {}
    /// A menu item: “Solid Color…”.
    MenuFillLayerSolid = "menu-fill-layer-solid" {}
    /// A menu item: “Gradient…”.
    MenuFillLayerGradient = "menu-fill-layer-gradient" {}
    /// A menu item: “Pattern…”.
    MenuFillLayerPattern = "menu-fill-layer-pattern" {}
    /// A submenu: “New Adjustment Layer”.
    MenuNewAdjustmentLayer = "menu-new-adjustment-layer" {}
    /// A menu item: “Brightness/Contrast…”.
    MenuAdjustmentLayerBrightnessContrast = "menu-adjustment-layer-brightness-contrast" {}
    /// A menu item: “Levels…”.
    MenuAdjustmentLayerLevels = "menu-adjustment-layer-levels" {}
    /// A menu item: “Curves…”.
    MenuAdjustmentLayerCurves = "menu-adjustment-layer-curves" {}
    /// A menu item: “Exposure…”.
    MenuAdjustmentLayerExposure = "menu-adjustment-layer-exposure" {}
    /// A menu item: “Vibrance…”.
    MenuAdjustmentLayerVibrance = "menu-adjustment-layer-vibrance" {}
    /// A menu item: “Hue/Saturation…”.
    MenuAdjustmentLayerHueSaturation = "menu-adjustment-layer-hue-saturation" {}
    /// A menu item: “Color Balance…”.
    MenuAdjustmentLayerColorBalance = "menu-adjustment-layer-color-balance" {}
    /// A menu item: “Black and White…”.
    MenuAdjustmentLayerBlackAndWhite = "menu-adjustment-layer-black-and-white" {}
    /// A menu item: “Photo Filter…”.
    MenuAdjustmentLayerPhotoFilter = "menu-adjustment-layer-photo-filter" {}
    /// A menu item: “Channel Mixer…”.
    MenuAdjustmentLayerChannelMixer = "menu-adjustment-layer-channel-mixer" {}
    /// A menu item: “Invert”.
    MenuAdjustmentLayerInvert = "menu-adjustment-layer-invert" {}
    /// A menu item: “Posterize…”.
    MenuAdjustmentLayerPosterize = "menu-adjustment-layer-posterize" {}
    /// A menu item: “Threshold…”.
    MenuAdjustmentLayerThreshold = "menu-adjustment-layer-threshold" {}
    /// A menu item: “Gradient Map…”.
    MenuAdjustmentLayerGradientMap = "menu-adjustment-layer-gradient-map" {}
    /// A menu item: “Selective Color…”.
    MenuAdjustmentLayerSelectiveColor = "menu-adjustment-layer-selective-color" {}
    /// A submenu: “Layer Mask”.
    MenuLayerMask = "menu-layer-mask" {}
    /// A menu item: “Reveal All”.
    MenuMaskRevealAll = "menu-mask-reveal-all" {}
    /// A menu item: “Hide All”.
    MenuMaskHideAll = "menu-mask-hide-all" {}
    /// A menu item: “Reveal Selection”.
    MenuMaskRevealSelection = "menu-mask-reveal-selection" {}
    /// A menu item: “Hide Selection”.
    MenuMaskHideSelection = "menu-mask-hide-selection" {}
    /// A menu item: “Delete”.
    MenuMaskDelete = "menu-mask-delete" {}
    /// A menu item: “Apply”.
    MenuMaskApply = "menu-mask-apply" {}
    /// A menu item: “Disable”.
    MenuMaskDisable = "menu-mask-disable" {}
    /// A submenu: “Vector Mask”.
    MenuVectorMask = "menu-vector-mask" {}
    /// A menu item: “Reveal All”.
    MenuVectorMaskRevealAll = "menu-vector-mask-reveal-all" {}
    /// A menu item: “Hide All”.
    MenuVectorMaskHideAll = "menu-vector-mask-hide-all" {}
    /// A menu item: “Current Path”.
    MenuVectorMaskCurrentPath = "menu-vector-mask-current-path" {}
    /// A menu item: “Delete”.
    MenuVectorMaskDelete = "menu-vector-mask-delete" {}
    /// A menu item: “Create Clipping Mask”.
    MenuCreateClippingMask = "menu-create-clipping-mask" {}
    /// A submenu: “Embedded Documents”.
    MenuEmbeddedDocuments = "menu-embedded-documents" {}
    /// A menu item: “Convert to Embedded Document”.
    MenuConvertToEmbedded = "menu-convert-to-embedded" {}
    /// A menu item: “Replace Contents…”.
    MenuReplaceContents = "menu-replace-contents" {}
    /// A menu item: “Edit Contents”.
    MenuEditContents = "menu-edit-contents" {}
    /// A menu item: “Convert to Pixels”.
    MenuConvertToPixels = "menu-convert-to-pixels" {}
    /// A menu item: “Group Layers”.
    MenuGroupLayers = "menu-group-layers" {}
    /// A menu item: “Ungroup Layers”.
    MenuUngroupLayers = "menu-ungroup-layers" {}
    /// A menu item: “Hide Layers”.
    MenuHideLayers = "menu-hide-layers" {}
    /// A submenu: “Arrange”.
    MenuArrange = "menu-arrange" {}
    /// A menu item: “Bring to Front”.
    MenuBringToFront = "menu-bring-to-front" {}
    /// A menu item: “Bring Forward”.
    MenuBringForward = "menu-bring-forward" {}
    /// A menu item: “Send Backward”.
    MenuSendBackward = "menu-send-backward" {}
    /// A menu item: “Send to Back”.
    MenuSendToBack = "menu-send-to-back" {}
    /// A menu item: “Lock Layers…”.
    MenuLockLayers = "menu-lock-layers" {}
    /// A menu item: “Merge Down”.
    MenuMergeDown = "menu-merge-down" {}
    /// A menu item: “Merge Visible”.
    MenuMergeVisible = "menu-merge-visible" {}
    /// A menu item: “Flatten Image”.
    MenuFlattenImage = "menu-flatten-image" {}
    /// A menu of the menu bar: “Type”.
    MenuType = "menu-type" {}
    /// A submenu: “Anti-Alias”.
    MenuAntiAlias = "menu-anti-alias" {}
    /// A menu item: “None”.
    MenuAntiAliasNone = "menu-anti-alias-none" {}
    /// A menu item: “Sharp”.
    MenuAntiAliasSharp = "menu-anti-alias-sharp" {}
    /// A menu item: “Crisp”.
    MenuAntiAliasCrisp = "menu-anti-alias-crisp" {}
    /// A menu item: “Strong”.
    MenuAntiAliasStrong = "menu-anti-alias-strong" {}
    /// A menu item: “Smooth”.
    MenuAntiAliasSmooth = "menu-anti-alias-smooth" {}
    /// A submenu: “Orientation”.
    MenuOrientation = "menu-orientation" {}
    /// A menu item: “Horizontal”.
    MenuOrientationHorizontal = "menu-orientation-horizontal" {}
    /// A menu item: “Vertical”.
    MenuOrientationVertical = "menu-orientation-vertical" {}
    /// A menu item: “Create Work Path”.
    MenuCreateWorkPath = "menu-create-work-path" {}
    /// A menu item: “Convert to Shape”.
    MenuConvertToShape = "menu-convert-to-shape" {}
    /// A menu item: “Rasterize Type Layer”.
    MenuRasterizeType = "menu-rasterize-type" {}
    /// A menu item: “Warp Text…”.
    MenuWarpText = "menu-warp-text" {}
    /// A menu item: “Update All Text Layers”.
    MenuUpdateTextLayers = "menu-update-text-layers" {}
    /// A menu of the menu bar: “Select”.
    MenuSelect = "menu-select" {}
    /// A menu item: “All”.
    MenuSelectAll = "menu-select-all" {}
    /// A menu item: “Deselect”.
    MenuDeselect = "menu-deselect" {}
    /// A menu item: “Reselect”.
    MenuReselect = "menu-reselect" {}
    /// A menu item: “Inverse”.
    MenuInverse = "menu-inverse" {}
    /// A menu item: “All Layers”.
    MenuAllLayers = "menu-all-layers" {}
    /// A menu item: “Deselect Layers”.
    MenuDeselectLayers = "menu-deselect-layers" {}
    /// A menu item: “Color Range…”.
    MenuColorRange = "menu-color-range" {}
    /// A submenu: “Modify”.
    MenuModify = "menu-modify" {}
    /// A menu item: “Border…”.
    MenuModifyBorder = "menu-modify-border" {}
    /// A menu item: “Smooth…”.
    MenuModifySmooth = "menu-modify-smooth" {}
    /// A menu item: “Expand…”.
    MenuModifyExpand = "menu-modify-expand" {}
    /// A menu item: “Contract…”.
    MenuModifyContract = "menu-modify-contract" {}
    /// A menu item: “Feather…”.
    MenuModifyFeather = "menu-modify-feather" {}
    /// A menu item: “Grow”.
    MenuGrow = "menu-grow" {}
    /// A menu item: “Similar”.
    MenuSimilar = "menu-similar" {}
    /// A menu item: “Transform Selection”.
    MenuTransformSelection = "menu-transform-selection" {}
    /// A menu item: “Edit in Quick Mask Mode”.
    MenuQuickMask = "menu-quick-mask" {}
    /// A menu item: “Load Selection…”.
    MenuLoadSelection = "menu-load-selection" {}
    /// A menu item: “Save Selection…”.
    MenuSaveSelection = "menu-save-selection" {}
    /// A menu of the menu bar: “Filter”.
    MenuFilter = "menu-filter" {}
    /// A menu item: “Raw Development…”.
    MenuRawDevelopment = "menu-raw-development" {}
    /// A menu item: “Lens Correction…”.
    MenuLensCorrection = "menu-lens-correction" {}
    /// A menu item: “Liquify…”.
    MenuLiquify = "menu-liquify" {}
    /// A submenu: “Blur”.
    MenuBlur = "menu-blur" {}
    /// A menu item: “Box Blur…”.
    MenuBoxBlur = "menu-box-blur" {}
    /// A menu item: “Gaussian Blur…”.
    MenuGaussianBlur = "menu-gaussian-blur" {}
    /// A menu item: “Motion Blur…”.
    MenuMotionBlur = "menu-motion-blur" {}
    /// A submenu: “Noise”.
    MenuNoise = "menu-noise" {}
    /// A menu item: “Add Noise…”.
    MenuAddNoise = "menu-add-noise" {}
    /// A menu item: “Median…”.
    MenuMedian = "menu-median" {}
    /// A submenu: “Pixelate”.
    MenuPixelate = "menu-pixelate" {}
    /// A menu item: “Mosaic…”.
    MenuMosaic = "menu-mosaic" {}
    /// A submenu: “Render”.
    MenuRender = "menu-render" {}
    /// A menu item: “Clouds”.
    MenuClouds = "menu-clouds" {}
    /// A submenu: “Sharpen”.
    MenuSharpen = "menu-sharpen" {}
    /// A menu item: “Unsharp Mask…”.
    MenuUnsharpMask = "menu-unsharp-mask" {}
    /// A submenu: “Stylize”.
    MenuStylize = "menu-stylize" {}
    /// A menu item: “Emboss…”.
    MenuEmboss = "menu-emboss" {}
    /// A menu item: “Find Edges”.
    MenuFindEdges = "menu-find-edges" {}
    /// A submenu: “Other”.
    MenuOther = "menu-other" {}
    /// A menu item: “High Pass…”.
    MenuHighPass = "menu-high-pass" {}
    /// A menu item: “Maximum…”.
    MenuMaximum = "menu-maximum" {}
    /// A menu item: “Minimum…”.
    MenuMinimum = "menu-minimum" {}
    /// A menu item: “Offset…”.
    MenuOffset = "menu-offset" {}
    /// A menu of the menu bar: “View”.
    MenuView = "menu-view" {}
    /// A menu item: “Zoom In”.
    MenuZoomIn = "menu-zoom-in" {}
    /// A menu item: “Zoom Out”.
    MenuZoomOut = "menu-zoom-out" {}
    /// A menu item: “Fit on Screen”.
    MenuFit = "menu-fit" {}
    /// A menu item: “Actual Size”.
    MenuActualSize = "menu-actual-size" {}
    /// A submenu: “Screen Mode”.
    MenuScreenMode = "menu-screen-mode" {}
    /// A menu item: “Standard Screen Mode”.
    MenuScreenModeStandard = "menu-screen-mode-standard" {}
    /// A menu item: “Full Screen Mode”.
    MenuScreenModeFull = "menu-screen-mode-full" {}
    /// A submenu: “Show”.
    MenuShow = "menu-show" {}
    /// A menu item: “Pixel Grid”.
    MenuShowPixelGrid = "menu-show-pixel-grid" {}
    /// A menu item: “Guides”.
    MenuShowGuides = "menu-show-guides" {}
    /// A menu item: “Grid”.
    MenuShowGrid = "menu-show-grid" {}
    /// A menu item: “Rulers”.
    MenuRulers = "menu-rulers" {}
    /// A menu item: “Snap”.
    MenuSnap = "menu-snap" {}
    /// A submenu: “Snap To”.
    MenuSnapTo = "menu-snap-to" {}
    /// A menu item: “Guides”.
    MenuSnapGuides = "menu-snap-guides" {}
    /// A menu item: “Grid”.
    MenuSnapGrid = "menu-snap-grid" {}
    /// A menu item: “Layers”.
    MenuSnapLayers = "menu-snap-layers" {}
    /// A menu item: “Document Bounds”.
    MenuSnapDocument = "menu-snap-document" {}
    /// A menu item: “Lock Guides”.
    MenuLockGuides = "menu-lock-guides" {}
    /// A menu item: “Clear Guides”.
    MenuClearGuides = "menu-clear-guides" {}
    /// A menu item: “New Guide…”.
    MenuNewGuide = "menu-new-guide" {}
    /// A menu of the menu bar: “Window”.
    MenuWindow = "menu-window" {}
    /// A submenu: “Workspace”.
    MenuWorkspace = "menu-workspace" {}
    /// A menu item: “Reset Workspace”.
    MenuResetWorkspace = "menu-reset-workspace" {}
    /// A menu item: “Options”.
    MenuShowOptions = "menu-show-options" {}
    /// A menu item: “Tools”.
    MenuShowTools = "menu-show-tools" {}
    /// A menu of the menu bar: “Help”.
    MenuHelp = "menu-help" {}
    /// A menu item: “About Photolith”.
    MenuAbout = "menu-about" {}
    /// The zoom in the status bar.
    StatusZoom = "status-zoom" {
        /// The zoom in whole percent.
        percent: String,
    }
    /// The canvas size in the status bar.
    StatusSize = "status-size" {
        /// Pixel columns.
        width: String,
        /// Pixel rows.
        height: String,
    }
    /// The name of the Color panel.
    PanelColor = "panel-color" {}
    /// The name of the Swatches panel.
    PanelSwatches = "panel-swatches" {}
    /// The name of the Gradients panel.
    PanelGradients = "panel-gradients" {}
    /// The name of the Patterns panel.
    PanelPatterns = "panel-patterns" {}
    /// The name of the Properties panel.
    PanelProperties = "panel-properties" {}
    /// The name of the Adjustments panel.
    PanelAdjustments = "panel-adjustments" {}
    /// The name of the Layers panel.
    PanelLayers = "panel-layers" {}
    /// The name of the Channels panel.
    PanelChannels = "panel-channels" {}
    /// The name of the Paths panel.
    PanelPaths = "panel-paths" {}
    /// The name of the History panel.
    PanelHistory = "panel-history" {}
    /// The name of the Actions panel.
    PanelActions = "panel-actions" {}
    /// The name of the Brush Settings panel.
    PanelBrushSettings = "panel-brush-settings" {}
    /// The name of the Brushes panel.
    PanelBrushes = "panel-brushes" {}
    /// The name of the Character panel.
    PanelCharacter = "panel-character" {}
    /// The name of the Character Styles panel.
    PanelCharacterStyles = "panel-character-styles" {}
    /// The name of the Clone Source panel.
    PanelCloneSource = "panel-clone-source" {}
    /// The name of the Glyphs panel.
    PanelGlyphs = "panel-glyphs" {}
    /// The name of the Histogram panel.
    PanelHistogram = "panel-histogram" {}
    /// The name of the Info panel.
    PanelInfo = "panel-info" {}
    /// The name of the Layer Compositions panel.
    PanelLayerCompositions = "panel-layer-compositions" {}
    /// The name of the Measurement Log panel.
    PanelMeasurementLog = "panel-measurement-log" {}
    /// The name of the Navigator panel.
    PanelNavigator = "panel-navigator" {}
    /// The name of the Notes panel.
    PanelNotes = "panel-notes" {}
    /// The name of the Paragraph panel.
    PanelParagraph = "panel-paragraph" {}
    /// The name of the Paragraph Styles panel.
    PanelParagraphStyles = "panel-paragraph-styles" {}
    /// The name of the Shapes panel.
    PanelShapes = "panel-shapes" {}
    /// The name of the Styles panel.
    PanelStyles = "panel-styles" {}
    /// The name of the Timeline panel.
    PanelTimeline = "panel-timeline" {}
    /// The name of the Tool Presets panel.
    PanelToolPresets = "panel-tool-presets" {}
    /// Said in a panel that is not built yet.
    PanelUnavailable = "panel-unavailable" {}
    /// The name of the Move tool.
    ToolMove = "tool-move" {}
    /// The name of the Artboard tool.
    ToolArtboard = "tool-artboard" {}
    /// The name of the Rectangular Marquee tool.
    ToolRectangularMarquee = "tool-rectangular-marquee" {}
    /// The name of the Elliptical Marquee tool.
    ToolEllipticalMarquee = "tool-elliptical-marquee" {}
    /// The name of the Single Row Marquee tool.
    ToolSingleRowMarquee = "tool-single-row-marquee" {}
    /// The name of the Single Column Marquee tool.
    ToolSingleColumnMarquee = "tool-single-column-marquee" {}
    /// The name of the Lasso tool.
    ToolLasso = "tool-lasso" {}
    /// The name of the Polygonal Lasso tool.
    ToolPolygonalLasso = "tool-polygonal-lasso" {}
    /// The name of the Magnetic Lasso tool.
    ToolMagneticLasso = "tool-magnetic-lasso" {}
    /// The name of the Object Selection tool.
    ToolObjectSelection = "tool-object-selection" {}
    /// The name of the Quick Selection tool.
    ToolQuickSelection = "tool-quick-selection" {}
    /// The name of the Magic Wand tool.
    ToolMagicWand = "tool-magic-wand" {}
    /// The name of the Crop tool.
    ToolCrop = "tool-crop" {}
    /// The name of the Perspective Crop tool.
    ToolPerspectiveCrop = "tool-perspective-crop" {}
    /// The name of the Slice tool.
    ToolSlice = "tool-slice" {}
    /// The name of the Slice Select tool.
    ToolSliceSelect = "tool-slice-select" {}
    /// The name of the Frame tool.
    ToolFrame = "tool-frame" {}
    /// The name of the Eyedropper tool.
    ToolEyedropper = "tool-eyedropper" {}
    /// The name of the Color Sampler tool.
    ToolColorSampler = "tool-color-sampler" {}
    /// The name of the Ruler tool.
    ToolRuler = "tool-ruler" {}
    /// The name of the Note tool.
    ToolNote = "tool-note" {}
    /// The name of the Count tool.
    ToolCount = "tool-count" {}
    /// The name of the Spot Healing Brush tool.
    ToolSpotHealingBrush = "tool-spot-healing-brush" {}
    /// The name of the Remove tool.
    ToolRemove = "tool-remove" {}
    /// The name of the Healing Brush tool.
    ToolHealingBrush = "tool-healing-brush" {}
    /// The name of the Patch tool.
    ToolPatch = "tool-patch" {}
    /// The name of the Move and Fill tool.
    ToolMoveAndFill = "tool-move-and-fill" {}
    /// The name of the Red Eye tool.
    ToolRedEye = "tool-red-eye" {}
    /// The name of the Brush tool.
    ToolBrush = "tool-brush" {}
    /// The name of the Pencil tool.
    ToolPencil = "tool-pencil" {}
    /// The name of the Color Replacement tool.
    ToolColorReplacement = "tool-color-replacement" {}
    /// The name of the Mixer Brush tool.
    ToolMixerBrush = "tool-mixer-brush" {}
    /// The name of the Clone Stamp tool.
    ToolCloneStamp = "tool-clone-stamp" {}
    /// The name of the Pattern Stamp tool.
    ToolPatternStamp = "tool-pattern-stamp" {}
    /// The name of the History Brush tool.
    ToolHistoryBrush = "tool-history-brush" {}
    /// The name of the Art History Brush tool.
    ToolArtHistoryBrush = "tool-art-history-brush" {}
    /// The name of the Eraser tool.
    ToolEraser = "tool-eraser" {}
    /// The name of the Background Eraser tool.
    ToolBackgroundEraser = "tool-background-eraser" {}
    /// The name of the Magic Eraser tool.
    ToolMagicEraser = "tool-magic-eraser" {}
    /// The name of the Gradient tool.
    ToolGradient = "tool-gradient" {}
    /// The name of the Paint Bucket tool.
    ToolPaintBucket = "tool-paint-bucket" {}
    /// The name of the Blur tool.
    ToolBlur = "tool-blur" {}
    /// The name of the Sharpen tool.
    ToolSharpen = "tool-sharpen" {}
    /// The name of the Smudge tool.
    ToolSmudge = "tool-smudge" {}
    /// The name of the Dodge tool.
    ToolDodge = "tool-dodge" {}
    /// The name of the Burn tool.
    ToolBurn = "tool-burn" {}
    /// The name of the Sponge tool.
    ToolSponge = "tool-sponge" {}
    /// The name of the Pen tool.
    ToolPen = "tool-pen" {}
    /// The name of the Freeform Pen tool.
    ToolFreeformPen = "tool-freeform-pen" {}
    /// The name of the Curvature Pen tool.
    ToolCurvaturePen = "tool-curvature-pen" {}
    /// The name of the Add Anchor Point tool.
    ToolAddAnchorPoint = "tool-add-anchor-point" {}
    /// The name of the Delete Anchor Point tool.
    ToolDeleteAnchorPoint = "tool-delete-anchor-point" {}
    /// The name of the Convert Point tool.
    ToolConvertPoint = "tool-convert-point" {}
    /// The name of the Horizontal Type tool.
    ToolHorizontalType = "tool-horizontal-type" {}
    /// The name of the Vertical Type tool.
    ToolVerticalType = "tool-vertical-type" {}
    /// The name of the Vertical Type Mask tool.
    ToolVerticalTypeMask = "tool-vertical-type-mask" {}
    /// The name of the Horizontal Type Mask tool.
    ToolHorizontalTypeMask = "tool-horizontal-type-mask" {}
    /// The name of the Path Selection tool.
    ToolPathSelection = "tool-path-selection" {}
    /// The name of the Direct Selection tool.
    ToolDirectSelection = "tool-direct-selection" {}
    /// The name of the Rectangle tool.
    ToolRectangle = "tool-rectangle" {}
    /// The name of the Ellipse tool.
    ToolEllipse = "tool-ellipse" {}
    /// The name of the Triangle tool.
    ToolTriangle = "tool-triangle" {}
    /// The name of the Polygon tool.
    ToolPolygon = "tool-polygon" {}
    /// The name of the Line tool.
    ToolLine = "tool-line" {}
    /// The name of the Custom Shape tool.
    ToolCustomShape = "tool-custom-shape" {}
    /// The name of the Hand tool.
    ToolHand = "tool-hand" {}
    /// The name of the Rotate View tool.
    ToolRotateView = "tool-rotate-view" {}
    /// The name of the Zoom tool.
    ToolZoom = "tool-zoom" {}
    /// A tool's tooltip: its name and key.
    ToolWithKey = "tool-with-key" {
        /// The tool's name.
        name: String,
        /// Its key.
        key: String,
    }
    /// A tool's tooltip when it has no key.
    ToolPlain = "tool-plain" {
        /// The tool's name.
        name: String,
    }
    /// The tooltip of a tool or a control that cannot be used in this
    /// version.
    Unavailable = "unavailable" {
        /// Its name.
        name: String,
    }
    /// Says a slot holds more tools.
    ToolMore = "tool-more" {}
    /// The swatch of the foreground color, under the tools.
    StripForeground = "strip-foreground" {}
    /// The swatch of the background color, under the tools.
    StripBackground = "strip-background" {}
    /// The button under the tools that swaps the two colors.
    StripSwapColors = "strip-swap-colors" {}
    /// The button under the tools that sets the colors to black and white.
    StripDefaultColors = "strip-default-colors" {}
    /// The button under the tools that toggles quick mask mode.
    StripQuickMask = "strip-quick-mask" {}
    /// The button under the tools that changes the screen mode.
    StripScreenMode = "strip-screen-mode" {}
    /// The name of the command that chooses a tool.
    CommandToolSelect = "command-tool-select" {}
    /// The button that folds a dock column to icons.
    DockFold = "dock-fold" {}
    /// The button that opens a folded dock column.
    DockUnfold = "dock-unfold" {}
    /// The button that collapses a panel group to its tabs.
    DockCollapse = "dock-collapse" {}
    /// The button that opens a collapsed panel group.
    DockExpand = "dock-expand" {}
    /// The name of a panel group's menu.
    DockMenu = "dock-menu" {}
    /// The panel menu's item that closes the panel in front.
    DockClose = "dock-close" {}
    /// The panel menu's item that closes the whole group.
    DockCloseGroup = "dock-close-group" {}
    /// The button that stands the tools in one lane.
    DockOneLane = "dock-one-lane" {}
    /// The button that stands the tools in two lanes.
    DockTwoLanes = "dock-two-lanes" {}
    /// The list of a group's panels whose tabs do not fit.
    DockMore = "dock-more" {}
    /// The name of a group's row of panel tabs.
    DockTabs = "dock-tabs" {}
    /// The submenu that moves a panel.
    DockMovePanel = "dock-move-panel" {}
    /// The submenu that moves a panel group.
    DockMoveGroup = "dock-move-group" {}
    /// Moves a panel one tab toward the first.
    DockTabEarlier = "dock-tab-earlier" {}
    /// Moves a panel one tab toward the last.
    DockTabLater = "dock-tab-later" {}
    /// Moves a panel into the group before its own.
    DockPreviousGroup = "dock-previous-group" {}
    /// Moves a panel into the group after its own.
    DockNextGroup = "dock-next-group" {}
    /// Moves a panel out into a group of its own.
    DockNewGroup = "dock-new-group" {}
    /// Moves a group one place up its column.
    DockUp = "dock-up" {}
    /// Moves a group one place down its column.
    DockDown = "dock-down" {}
    /// Moves a group one place to the left in its column.
    DockLeft = "dock-left" {}
    /// Moves a group one place to the right in its column.
    DockRight = "dock-right" {}
    /// Moves a group into the column of panels before its own.
    DockPreviousColumn = "dock-previous-column" {}
    /// Moves a group into the column of panels after its own.
    DockNextColumn = "dock-next-column" {}
    /// Moves a column one place toward the documents.
    DockToward = "dock-toward" {}
    /// Moves a column one place away from the documents.
    DockAway = "dock-away" {}
    /// Moves something to a column against the documents' left side.
    DockBesideLeft = "dock-beside-left" {}
    /// Moves something to a column against the documents' right side.
    DockBesideRight = "dock-beside-right" {}
    /// Moves something to a column above the documents.
    DockAbove = "dock-above" {}
    /// Moves something to a column below the documents.
    DockBelow = "dock-below" {}
    /// Makes a column or a group larger.
    DockLarger = "dock-larger" {}
    /// Makes a column or a group smaller.
    DockSmaller = "dock-smaller" {}
    /// The name of the handle that resizes a column.
    DockColumnSize = "dock-column-size" {}
    /// The name of the handle that resizes a panel group.
    DockGroupSize = "dock-group-size" {}
    /// The name of the command that reports the user's settings.
    CommandEnvironmentChange = "command-environment-change" {}
    /// The name of the command that says what floating bars cover.
    CommandViewCover = "command-view-cover" {}
    /// The name of the command that brings a panel to the front.
    CommandDockSelect = "command-dock-select" {}
    /// The name of the command that collapses a panel group.
    CommandDockCollapse = "command-dock-collapse" {}
    /// The name of the command that folds a dock column.
    CommandDockFold = "command-dock-fold" {}
    /// The name of the command that stands the tools in lanes.
    CommandDockLanes = "command-dock-lanes" {}
    /// The name of the command that resizes a panel column.
    CommandDockResizeColumn = "command-dock-resize-column" {}
    /// The name of the command that resizes a panel group.
    CommandDockResizeGroup = "command-dock-resize-group" {}
    /// The name of the command that moves a panel, a group or a column.
    CommandDockMove = "command-dock-move" {}
    /// The name of the command that closes a panel.
    CommandDockClose = "command-dock-close" {}
    /// The name of the command that closes a panel group.
    CommandDockCloseGroup = "command-dock-close-group" {}
    /// The name of the command that shows a panel.
    CommandDockShow = "command-dock-show" {}
    /// The name of the command that puts every panel back.
    CommandDockReset = "command-dock-reset" {}
    /// What a job that opens a file does.
    JobOpen = "job-open" {
        /// The name of the file.
        name: String,
    }
    /// The stage of reading a file.
    JobStageReading = "job-stage-reading" {}
    /// The stage of decoding an image.
    JobStageDecoding = "job-stage-decoding" {}
    /// The stage of preparing the view of an image.
    JobStagePreparing = "job-stage-preparing" {}
    /// A job waits for a worker.
    JobStageWaiting = "job-stage-waiting" {}
    /// A job was asked to stop and is stopping.
    JobStageStopping = "job-stage-stopping" {}
    /// A file is not in a format the app reads.
    Unrecognized = "error-unrecognized" {
        /// The name of the file.
        name: String,
    }
    /// A file is in a known format but broken or cut short.
    Damaged = "error-damaged" {
        /// The name of the file.
        name: String,
    }
    /// A file could not be read from where it is stored.
    Unreadable = "error-unreadable" {
        /// The name of the file.
        name: String,
    }
    /// An image needs more memory than the app may use.
    TooLarge = "error-too-large" {
        /// The name of the file.
        name: String,
        /// The memory the image needs.
        needed: Bytes,
        /// The memory the app may still use.
        limit: Bytes,
    }
    /// The system refused memory the app asked for.
    OutOfMemory = "error-out-of-memory" {
        /// The memory that was asked for.
        needed: Bytes,
    }
    /// The app failed in a way its authors did not foresee.
    Defect = "error-defect" {
        /// Where the log is.
        log: String,
    }
}

/// A finished text in the user's language. It can only come from a message
/// in the catalog; the empty default only stands in before a topic is first
/// published.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Text {
    id: String,
    text: String,
}

impl Text {
    pub(crate) fn new(id: &str, text: String) -> Self {
        Self {
            id: id.to_owned(),
            text,
        }
    }

    /// The identifier of the message this text was made from. It is the
    /// same in every language.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The text to show.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}
