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
    /// The dark gray theme.
    ThemeDark = "theme-dark" {}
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
    /// The preferences could not be understood and were reset.
    SettingsDamaged = "error-settings-damaged" {
        /// The name under which the old file was kept.
        kept: String,
    }
    /// The preferences could not be written.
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
    /// The menu item that opens a file.
    MenuOpen = "menu-open" {}
    /// The menu item that closes the document shown.
    MenuClose = "menu-close" {}
    /// The menu item that zooms in.
    MenuZoomIn = "menu-zoom-in" {}
    /// The menu item that zooms out.
    MenuZoomOut = "menu-zoom-out" {}
    /// The menu item that shows the whole canvas.
    MenuFit = "menu-fit" {}
    /// The menu item that shows one pixel per device pixel.
    MenuActualSize = "menu-actual-size" {}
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
    /// The name of the command that reports the user's settings.
    CommandEnvironmentChange = "command-environment-change" {}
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
