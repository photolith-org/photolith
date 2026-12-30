// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Localized message identifiers and formatted [`Text`] values.

use std::fmt;

/// Byte count formatted in SI decimal units by [`crate::Catalog`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bytes(pub u64);

/// Percentage formatted with its sign and without trailing zeros by [`crate::Catalog`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Percent {
    /// Hundredths of a percent (`3333` is 33.33%).
    pub hundredths: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    Verbatim(String),
    Size(Bytes),
    Percentage(Percent),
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

impl From<Percent> for Value {
    fn from(percentage: Percent) -> Self {
        Self::Percentage(percentage)
    }
}

/// Each variant maps 1:1 to an entry in `locales/en/app.ftl` (verified by catalog tests).
macro_rules! messages {
    ($(
        $(#[$about:meta])*
        $variant:ident = $id:literal {
            $( $(#[$about_value:meta])* $value:ident: $kind:ty ),* $(,)?
        }
    )*) => {
        /// Typed Fluent message identifier with named arguments.
        #[derive(Clone, Debug, PartialEq, Eq)]
        #[expect(missing_docs, reason = "variant names mirror locales/en/app.ftl IDs")]
        pub enum Message {
            $(
                $(#[$about])*
                $variant {
                    $( $(#[$about_value])* $value: $kind ),*
                }
            ),*
        }

        impl Message {
            /// Stable Fluent message ID.
            #[must_use]
            pub const fn id(&self) -> &'static str {
                match self {
                    $( Self::$variant { .. } => $id ),*
                }
            }

            pub(crate) fn values(&self) -> Vec<(&'static str, Value)> {
                match self {
                    $( Self::$variant { $($value),* } => vec![
                        $( (stringify!($value), Value::from($value.clone())) ),*
                    ] ),*
                }
            }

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
    CommandDocumentOpen = "command-document-open" {}
    CommandDocumentClose = "command-document-close" {}
    CommandDocumentActivate = "command-document-activate" {}
    CommandDocumentMove = "command-document-move" {}
    CommandViewZoom = "command-view-zoom" {}
    CommandViewPan = "command-view-pan" {}
    CommandViewScroll = "command-view-scroll" {}
    CommandViewStep = "command-view-step" {}
    CommandViewCorner = "command-view-corner" {}
    CommandViewFit = "command-view-fit" {}
    CommandViewActualSize = "command-view-actual-size" {}
    CommandViewResize = "command-view-resize" {}
    CommandJobCancel = "command-job-cancel" {}
    CommandPreferenceSet = "command-preference-set" {}
    PreferencesTitle = "preferences-title" {}
    PreferencesSearch = "preferences-search" {}
    PreferencesSearchPlaceholder = "preferences-search-placeholder" {}
    PreferencesNoResults = "preferences-no-results" {}
    PreferencesNoResultsHint = "preferences-no-results-hint" {}
    PreferenceCategoryAppearance = "preference-category-appearance" {}
    PreferenceCategoryTools = "preference-category-tools" {}
    PreferenceCategoryMemory = "preference-category-memory" {}
    PreferenceTheme = "preference-theme" {}
    PreferenceMemoryLimit = "preference-memory-limit" {}
    PreferenceMemoryLimitAbout = "preference-memory-limit-about" {}
    PreferenceAccent = "preference-accent" {}
    PreferenceWheelZoom = "preference-wheel-zoom" {}
    PreferenceWheelZoomAbout = "preference-wheel-zoom-about" {}
    ThemeBlack = "theme-black" {}
    ThemeDark = "theme-dark" {}
    ThemeGray = "theme-gray" {}
    ThemeLight = "theme-light" {}
    ThemeSystem = "theme-system" {}
    AccentSystem = "accent-system" {}
    AccentBlue = "accent-blue" {}
    AccentTeal = "accent-teal" {}
    AccentGreen = "accent-green" {}
    AccentYellow = "accent-yellow" {}
    AccentOrange = "accent-orange" {}
    AccentRed = "accent-red" {}
    AccentPink = "accent-pink" {}
    AccentPurple = "accent-purple" {}
    AccentSlate = "accent-slate" {}
    AccentWhite = "accent-white" {}
    SettingsDamaged = "error-settings-damaged" {
        kept: String,
    }
    NotSaved = "error-not-saved" {}
    AppTitle = "app-title" {}
    WindowTitle = "window-title" {
        name: String,
    }
    EmptyTitle = "empty-title" {}
    EmptyHint = "empty-hint" {}
    AboutCopyright = "about-copyright" {}
    AboutDeveloper = "about-developer" {}
    OpenTitle = "open-title" {}
    OpenSupported = "open-supported" {}
    OpenAll = "open-all" {}
    OpenDrop = "open-drop" {}
    RegionTools = "region-tools" {}
    RegionPanels = "region-panels" {}
    RegionOptions = "region-options" {}
    RegionStatus = "region-status" {}
    MenuMain = "menu-main" {}
    MenuFile = "menu-file" {}
    MenuNew = "menu-new" {}
    MenuOpen = "menu-open" {}
    MenuOpenRecent = "menu-open-recent" {}
    MenuClose = "menu-close" {}
    MenuCloseAll = "menu-close-all" {}
    MenuSave = "menu-save" {}
    MenuSaveAs = "menu-save-as" {}
    MenuExportAs = "menu-export-as" {}
    MenuPlace = "menu-place" {}
    MenuPrint = "menu-print" {}
    MenuQuit = "menu-quit" {}
    MenuEdit = "menu-edit" {}
    MenuUndo = "menu-undo" {}
    MenuRedo = "menu-redo" {}
    MenuCut = "menu-cut" {}
    MenuCopy = "menu-copy" {}
    MenuCopyMerged = "menu-copy-merged" {}
    MenuPaste = "menu-paste" {}
    MenuClear = "menu-clear" {}
    MenuFill = "menu-fill" {}
    MenuFreeTransform = "menu-free-transform" {}
    MenuTransform = "menu-transform" {}
    MenuScale = "menu-scale" {}
    MenuRotate = "menu-rotate" {}
    MenuSkew = "menu-skew" {}
    MenuDistort = "menu-distort" {}
    MenuPerspective = "menu-perspective" {}
    MenuWarp = "menu-warp" {}
    MenuRotate180 = "menu-rotate-180" {}
    MenuRotateClockwise = "menu-rotate-clockwise" {}
    MenuRotateCounterclockwise = "menu-rotate-counterclockwise" {}
    MenuFlipHorizontal = "menu-flip-horizontal" {}
    MenuFlipVertical = "menu-flip-vertical" {}
    MenuAssignProfile = "menu-assign-profile" {}
    MenuConvertToProfile = "menu-convert-to-profile" {}
    MenuKeyboardShortcuts = "menu-keyboard-shortcuts" {}
    MenuPreferences = "menu-preferences" {}
    MenuImage = "menu-image" {}
    MenuMode = "menu-mode" {}
    MenuModeGrayscale = "menu-mode-grayscale" {}
    MenuModeRgb = "menu-mode-rgb" {}
    MenuModeCmyk = "menu-mode-cmyk" {}
    MenuModeLab = "menu-mode-lab" {}
    MenuDepth8 = "menu-depth-8" {}
    MenuDepth16 = "menu-depth-16" {}
    MenuDepth32 = "menu-depth-32" {}
    MenuAdjustments = "menu-adjustments" {}
    MenuBrightnessContrast = "menu-brightness-contrast" {}
    MenuLevels = "menu-levels" {}
    MenuCurves = "menu-curves" {}
    MenuExposure = "menu-exposure" {}
    MenuVibrance = "menu-vibrance" {}
    MenuHueSaturation = "menu-hue-saturation" {}
    MenuColorBalance = "menu-color-balance" {}
    MenuBlackAndWhite = "menu-black-and-white" {}
    MenuPhotoFilter = "menu-photo-filter" {}
    MenuChannelMixer = "menu-channel-mixer" {}
    MenuInvert = "menu-invert" {}
    MenuPosterize = "menu-posterize" {}
    MenuThreshold = "menu-threshold" {}
    MenuGradientMap = "menu-gradient-map" {}
    MenuSelectiveColor = "menu-selective-color" {}
    MenuImageSize = "menu-image-size" {}
    MenuCanvasSize = "menu-canvas-size" {}
    MenuImageRotation = "menu-image-rotation" {}
    MenuCanvasRotate180 = "menu-canvas-rotate-180" {}
    MenuCanvasRotateClockwise = "menu-canvas-rotate-clockwise" {}
    MenuCanvasRotateCounterclockwise = "menu-canvas-rotate-counterclockwise" {}
    MenuCanvasFlipHorizontal = "menu-canvas-flip-horizontal" {}
    MenuCanvasFlipVertical = "menu-canvas-flip-vertical" {}
    MenuCrop = "menu-crop" {}
    MenuTrim = "menu-trim" {}
    MenuRevealAll = "menu-reveal-all" {}
    MenuLayer = "menu-layer" {}
    MenuLayerNew = "menu-layer-new" {}
    MenuNewLayer = "menu-new-layer" {}
    MenuNewGroup = "menu-new-group" {}
    MenuLayerViaCopy = "menu-layer-via-copy" {}
    MenuLayerViaCut = "menu-layer-via-cut" {}
    MenuDuplicateLayer = "menu-duplicate-layer" {}
    MenuDeleteLayer = "menu-delete-layer" {}
    MenuRenameLayer = "menu-rename-layer" {}
    MenuLayerStyle = "menu-layer-style" {}
    MenuDropShadow = "menu-drop-shadow" {}
    MenuInnerShadow = "menu-inner-shadow" {}
    MenuOuterGlow = "menu-outer-glow" {}
    MenuInnerGlow = "menu-inner-glow" {}
    MenuBevelEmboss = "menu-bevel-emboss" {}
    MenuSatin = "menu-satin" {}
    MenuStroke = "menu-stroke" {}
    MenuColorOverlay = "menu-color-overlay" {}
    MenuGradientOverlay = "menu-gradient-overlay" {}
    MenuPatternOverlay = "menu-pattern-overlay" {}
    MenuNewFillLayer = "menu-new-fill-layer" {}
    MenuFillLayerSolid = "menu-fill-layer-solid" {}
    MenuFillLayerGradient = "menu-fill-layer-gradient" {}
    MenuFillLayerPattern = "menu-fill-layer-pattern" {}
    MenuNewAdjustmentLayer = "menu-new-adjustment-layer" {}
    MenuAdjustmentLayerBrightnessContrast = "menu-adjustment-layer-brightness-contrast" {}
    MenuAdjustmentLayerLevels = "menu-adjustment-layer-levels" {}
    MenuAdjustmentLayerCurves = "menu-adjustment-layer-curves" {}
    MenuAdjustmentLayerExposure = "menu-adjustment-layer-exposure" {}
    MenuAdjustmentLayerVibrance = "menu-adjustment-layer-vibrance" {}
    MenuAdjustmentLayerHueSaturation = "menu-adjustment-layer-hue-saturation" {}
    MenuAdjustmentLayerColorBalance = "menu-adjustment-layer-color-balance" {}
    MenuAdjustmentLayerBlackAndWhite = "menu-adjustment-layer-black-and-white" {}
    MenuAdjustmentLayerPhotoFilter = "menu-adjustment-layer-photo-filter" {}
    MenuAdjustmentLayerChannelMixer = "menu-adjustment-layer-channel-mixer" {}
    MenuAdjustmentLayerInvert = "menu-adjustment-layer-invert" {}
    MenuAdjustmentLayerPosterize = "menu-adjustment-layer-posterize" {}
    MenuAdjustmentLayerThreshold = "menu-adjustment-layer-threshold" {}
    MenuAdjustmentLayerGradientMap = "menu-adjustment-layer-gradient-map" {}
    MenuAdjustmentLayerSelectiveColor = "menu-adjustment-layer-selective-color" {}
    MenuLayerMask = "menu-layer-mask" {}
    MenuMaskRevealAll = "menu-mask-reveal-all" {}
    MenuMaskHideAll = "menu-mask-hide-all" {}
    MenuMaskRevealSelection = "menu-mask-reveal-selection" {}
    MenuMaskHideSelection = "menu-mask-hide-selection" {}
    MenuMaskDelete = "menu-mask-delete" {}
    MenuMaskApply = "menu-mask-apply" {}
    MenuMaskDisable = "menu-mask-disable" {}
    MenuVectorMask = "menu-vector-mask" {}
    MenuVectorMaskRevealAll = "menu-vector-mask-reveal-all" {}
    MenuVectorMaskHideAll = "menu-vector-mask-hide-all" {}
    MenuVectorMaskCurrentPath = "menu-vector-mask-current-path" {}
    MenuVectorMaskDelete = "menu-vector-mask-delete" {}
    MenuCreateClippingMask = "menu-create-clipping-mask" {}
    MenuEmbeddedDocuments = "menu-embedded-documents" {}
    MenuConvertToEmbedded = "menu-convert-to-embedded" {}
    MenuReplaceContents = "menu-replace-contents" {}
    MenuEditContents = "menu-edit-contents" {}
    MenuConvertToPixels = "menu-convert-to-pixels" {}
    MenuGroupLayers = "menu-group-layers" {}
    MenuUngroupLayers = "menu-ungroup-layers" {}
    MenuHideLayers = "menu-hide-layers" {}
    MenuArrange = "menu-arrange" {}
    MenuBringToFront = "menu-bring-to-front" {}
    MenuBringForward = "menu-bring-forward" {}
    MenuSendBackward = "menu-send-backward" {}
    MenuSendToBack = "menu-send-to-back" {}
    MenuLockLayers = "menu-lock-layers" {}
    MenuMergeDown = "menu-merge-down" {}
    MenuMergeVisible = "menu-merge-visible" {}
    MenuFlattenImage = "menu-flatten-image" {}
    MenuType = "menu-type" {}
    MenuAntiAlias = "menu-anti-alias" {}
    MenuAntiAliasNone = "menu-anti-alias-none" {}
    MenuAntiAliasSharp = "menu-anti-alias-sharp" {}
    MenuAntiAliasCrisp = "menu-anti-alias-crisp" {}
    MenuAntiAliasStrong = "menu-anti-alias-strong" {}
    MenuAntiAliasSmooth = "menu-anti-alias-smooth" {}
    MenuOrientation = "menu-orientation" {}
    MenuOrientationHorizontal = "menu-orientation-horizontal" {}
    MenuOrientationVertical = "menu-orientation-vertical" {}
    MenuCreateWorkPath = "menu-create-work-path" {}
    MenuConvertToShape = "menu-convert-to-shape" {}
    MenuRasterizeType = "menu-rasterize-type" {}
    MenuWarpText = "menu-warp-text" {}
    MenuUpdateTextLayers = "menu-update-text-layers" {}
    MenuSelect = "menu-select" {}
    MenuSelectAll = "menu-select-all" {}
    MenuDeselect = "menu-deselect" {}
    MenuReselect = "menu-reselect" {}
    MenuInverse = "menu-inverse" {}
    MenuAllLayers = "menu-all-layers" {}
    MenuDeselectLayers = "menu-deselect-layers" {}
    MenuColorRange = "menu-color-range" {}
    MenuModify = "menu-modify" {}
    MenuModifyBorder = "menu-modify-border" {}
    MenuModifySmooth = "menu-modify-smooth" {}
    MenuModifyExpand = "menu-modify-expand" {}
    MenuModifyContract = "menu-modify-contract" {}
    MenuModifyFeather = "menu-modify-feather" {}
    MenuGrow = "menu-grow" {}
    MenuSimilar = "menu-similar" {}
    MenuTransformSelection = "menu-transform-selection" {}
    MenuQuickMask = "menu-quick-mask" {}
    MenuLoadSelection = "menu-load-selection" {}
    MenuSaveSelection = "menu-save-selection" {}
    MenuFilter = "menu-filter" {}
    MenuRawDevelopment = "menu-raw-development" {}
    MenuLensCorrection = "menu-lens-correction" {}
    MenuLiquify = "menu-liquify" {}
    MenuBlur = "menu-blur" {}
    MenuBoxBlur = "menu-box-blur" {}
    MenuGaussianBlur = "menu-gaussian-blur" {}
    MenuMotionBlur = "menu-motion-blur" {}
    MenuNoise = "menu-noise" {}
    MenuAddNoise = "menu-add-noise" {}
    MenuMedian = "menu-median" {}
    MenuPixelate = "menu-pixelate" {}
    MenuMosaic = "menu-mosaic" {}
    MenuRender = "menu-render" {}
    MenuClouds = "menu-clouds" {}
    MenuSharpen = "menu-sharpen" {}
    MenuUnsharpMask = "menu-unsharp-mask" {}
    MenuStylize = "menu-stylize" {}
    MenuEmboss = "menu-emboss" {}
    MenuFindEdges = "menu-find-edges" {}
    MenuOther = "menu-other" {}
    MenuHighPass = "menu-high-pass" {}
    MenuMaximum = "menu-maximum" {}
    MenuMinimum = "menu-minimum" {}
    MenuOffset = "menu-offset" {}
    MenuView = "menu-view" {}
    MenuZoomIn = "menu-zoom-in" {}
    MenuZoomOut = "menu-zoom-out" {}
    MenuFit = "menu-fit" {}
    MenuActualSize = "menu-actual-size" {}
    MenuScreenMode = "menu-screen-mode" {}
    MenuScreenModeStandard = "menu-screen-mode-standard" {}
    MenuScreenModeFull = "menu-screen-mode-full" {}
    MenuShow = "menu-show" {}
    MenuShowPixelGrid = "menu-show-pixel-grid" {}
    MenuShowGuides = "menu-show-guides" {}
    MenuShowGrid = "menu-show-grid" {}
    MenuRulers = "menu-rulers" {}
    MenuSnap = "menu-snap" {}
    MenuSnapTo = "menu-snap-to" {}
    MenuSnapGuides = "menu-snap-guides" {}
    MenuSnapGrid = "menu-snap-grid" {}
    MenuSnapLayers = "menu-snap-layers" {}
    MenuSnapDocument = "menu-snap-document" {}
    MenuLockGuides = "menu-lock-guides" {}
    MenuClearGuides = "menu-clear-guides" {}
    MenuNewGuide = "menu-new-guide" {}
    MenuWindow = "menu-window" {}
    MenuResetWorkspace = "menu-reset-workspace" {}
    MenuShowOptions = "menu-show-options" {}
    MenuShowTools = "menu-show-tools" {}
    MenuHelp = "menu-help" {}
    MenuAbout = "menu-about" {}
    StatusZoom = "status-zoom" {
        percent: Percent,
    }
    StatusSize = "status-size" {
        width: String,
        height: String,
    }
    PanelColor = "panel-color" {}
    PanelSwatches = "panel-swatches" {}
    PanelGradients = "panel-gradients" {}
    PanelPatterns = "panel-patterns" {}
    PanelProperties = "panel-properties" {}
    PanelAdjustments = "panel-adjustments" {}
    PanelLayers = "panel-layers" {}
    PanelChannels = "panel-channels" {}
    PanelPaths = "panel-paths" {}
    PanelHistory = "panel-history" {}
    PanelActions = "panel-actions" {}
    PanelBrushSettings = "panel-brush-settings" {}
    PanelBrushes = "panel-brushes" {}
    PanelCharacter = "panel-character" {}
    PanelCharacterStyles = "panel-character-styles" {}
    PanelCloneSource = "panel-clone-source" {}
    PanelGlyphs = "panel-glyphs" {}
    PanelHistogram = "panel-histogram" {}
    PanelInfo = "panel-info" {}
    PanelLayerCompositions = "panel-layer-compositions" {}
    PanelMeasurementLog = "panel-measurement-log" {}
    PanelNavigator = "panel-navigator" {}
    PanelNotes = "panel-notes" {}
    PanelParagraph = "panel-paragraph" {}
    PanelParagraphStyles = "panel-paragraph-styles" {}
    PanelShapes = "panel-shapes" {}
    PanelStyles = "panel-styles" {}
    PanelTimeline = "panel-timeline" {}
    PanelToolPresets = "panel-tool-presets" {}
    PanelUnavailable = "panel-unavailable" {}
    ToolMove = "tool-move" {}
    ToolArtboard = "tool-artboard" {}
    ToolRectangularMarquee = "tool-rectangular-marquee" {}
    ToolEllipticalMarquee = "tool-elliptical-marquee" {}
    ToolSingleRowMarquee = "tool-single-row-marquee" {}
    ToolSingleColumnMarquee = "tool-single-column-marquee" {}
    ToolLasso = "tool-lasso" {}
    ToolPolygonalLasso = "tool-polygonal-lasso" {}
    ToolMagneticLasso = "tool-magnetic-lasso" {}
    ToolObjectSelection = "tool-object-selection" {}
    ToolQuickSelection = "tool-quick-selection" {}
    ToolMagicWand = "tool-magic-wand" {}
    ToolCrop = "tool-crop" {}
    ToolPerspectiveCrop = "tool-perspective-crop" {}
    ToolSlice = "tool-slice" {}
    ToolSliceSelect = "tool-slice-select" {}
    ToolFrame = "tool-frame" {}
    ToolEyedropper = "tool-eyedropper" {}
    ToolColorSampler = "tool-color-sampler" {}
    ToolRuler = "tool-ruler" {}
    ToolNote = "tool-note" {}
    ToolCount = "tool-count" {}
    ToolSpotHealingBrush = "tool-spot-healing-brush" {}
    ToolRemove = "tool-remove" {}
    ToolHealingBrush = "tool-healing-brush" {}
    ToolPatch = "tool-patch" {}
    ToolMoveAndFill = "tool-move-and-fill" {}
    ToolRedEye = "tool-red-eye" {}
    ToolBrush = "tool-brush" {}
    ToolPencil = "tool-pencil" {}
    ToolColorReplacement = "tool-color-replacement" {}
    ToolMixerBrush = "tool-mixer-brush" {}
    ToolCloneStamp = "tool-clone-stamp" {}
    ToolPatternStamp = "tool-pattern-stamp" {}
    ToolHistoryBrush = "tool-history-brush" {}
    ToolArtHistoryBrush = "tool-art-history-brush" {}
    ToolEraser = "tool-eraser" {}
    ToolBackgroundEraser = "tool-background-eraser" {}
    ToolMagicEraser = "tool-magic-eraser" {}
    ToolGradient = "tool-gradient" {}
    ToolPaintBucket = "tool-paint-bucket" {}
    ToolBlur = "tool-blur" {}
    ToolSharpen = "tool-sharpen" {}
    ToolSmudge = "tool-smudge" {}
    ToolDodge = "tool-dodge" {}
    ToolBurn = "tool-burn" {}
    ToolSponge = "tool-sponge" {}
    ToolPen = "tool-pen" {}
    ToolFreeformPen = "tool-freeform-pen" {}
    ToolCurvaturePen = "tool-curvature-pen" {}
    ToolAddAnchorPoint = "tool-add-anchor-point" {}
    ToolDeleteAnchorPoint = "tool-delete-anchor-point" {}
    ToolConvertPoint = "tool-convert-point" {}
    ToolHorizontalType = "tool-horizontal-type" {}
    ToolVerticalType = "tool-vertical-type" {}
    ToolVerticalTypeMask = "tool-vertical-type-mask" {}
    ToolHorizontalTypeMask = "tool-horizontal-type-mask" {}
    ToolPathSelection = "tool-path-selection" {}
    ToolDirectSelection = "tool-direct-selection" {}
    ToolRectangle = "tool-rectangle" {}
    ToolEllipse = "tool-ellipse" {}
    ToolTriangle = "tool-triangle" {}
    ToolPolygon = "tool-polygon" {}
    ToolLine = "tool-line" {}
    ToolCustomShape = "tool-custom-shape" {}
    ToolHand = "tool-hand" {}
    ToolRotateView = "tool-rotate-view" {}
    ToolZoom = "tool-zoom" {}
    ToolWithKey = "tool-with-key" {
        name: String,
        key: String,
    }
    ToolPlain = "tool-plain" {
        name: String,
    }
    Unavailable = "unavailable" {
        name: String,
    }
    ToolMore = "tool-more" {}
    StripForeground = "strip-foreground" {}
    StripBackground = "strip-background" {}
    StripSwapColors = "strip-swap-colors" {}
    StripDefaultColors = "strip-default-colors" {}
    StripQuickMask = "strip-quick-mask" {}
    StripScreenMode = "strip-screen-mode" {}
    CommandToolSelect = "command-tool-select" {}
    DockFold = "dock-fold" {}
    DockUnfold = "dock-unfold" {}
    DockCollapse = "dock-collapse" {}
    DockExpand = "dock-expand" {}
    DockMenu = "dock-menu" {}
    DockClose = "dock-close" {}
    DockCloseGroup = "dock-close-group" {}
    DockOneColumn = "dock-one-column" {}
    DockTwoColumns = "dock-two-columns" {}
    DockOneRow = "dock-one-row" {}
    DockTwoRows = "dock-two-rows" {}
    DockTabs = "dock-tabs" {}
    DockMovePanel = "dock-move-panel" {}
    DockMoveGroup = "dock-move-group" {}
    DockMoveColumn = "dock-move-column" {}
    DockTabEarlier = "dock-tab-earlier" {}
    DockTabLater = "dock-tab-later" {}
    DockPreviousGroup = "dock-previous-group" {}
    DockNextGroup = "dock-next-group" {}
    DockNewGroup = "dock-new-group" {}
    DockUp = "dock-up" {}
    DockDown = "dock-down" {}
    DockLeft = "dock-left" {}
    DockRight = "dock-right" {}
    DockPreviousColumn = "dock-previous-column" {}
    DockNextColumn = "dock-next-column" {}
    DockToward = "dock-toward" {}
    DockAway = "dock-away" {}
    DockBesideLeft = "dock-beside-left" {}
    DockBesideRight = "dock-beside-right" {}
    DockAbove = "dock-above" {}
    DockBelow = "dock-below" {}
    DockLarger = "dock-larger" {}
    DockSmaller = "dock-smaller" {}
    DockColumnSize = "dock-column-size" {}
    DockGroupSize = "dock-group-size" {}
    CommandEnvironmentChange = "command-environment-change" {}
    CommandDockSelect = "command-dock-select" {}
    CommandDockCollapse = "command-dock-collapse" {}
    CommandDockFold = "command-dock-fold" {}
    CommandDockLanes = "command-dock-lanes" {}
    CommandDockResizeColumn = "command-dock-resize-column" {}
    CommandDockResizeGroup = "command-dock-resize-group" {}
    CommandDockMove = "command-dock-move" {}
    CommandDockClose = "command-dock-close" {}
    CommandDockCloseGroup = "command-dock-close-group" {}
    CommandDockShow = "command-dock-show" {}
    CommandDockReset = "command-dock-reset" {}
    CommandWindowGeometry = "command-window-geometry" {}
    JobOpen = "job-open" {
        name: String,
    }
    JobStageReading = "job-stage-reading" {}
    JobStageDecoding = "job-stage-decoding" {}
    JobStagePreparing = "job-stage-preparing" {}
    JobStageWaiting = "job-stage-waiting" {}
    JobStageStopping = "job-stage-stopping" {}
    Unrecognized = "error-unrecognized" {
        name: String,
    }
    Damaged = "error-damaged" {
        name: String,
    }
    Unreadable = "error-unreadable" {
        name: String,
    }
    TooLarge = "error-too-large" {
        name: String,
        needed: Bytes,
        limit: Bytes,
    }
    OutOfMemory = "error-out-of-memory" {
        needed: Bytes,
    }
    Defect = "error-defect" {
        log: String,
    }
}

/// Localized string produced by [`crate::Catalog`], paired with its source message ID.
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

    /// Stable Fluent message ID.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Formatted localized string.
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
