# SPDX-FileCopyrightText: 2026 Photolith contributors
# SPDX-License-Identifier: GPL-3.0-or-later

-app-name = Photolith

## Commands, as menus and accessibility name them.

command-document-open = Open
command-document-close = Close
command-document-activate = Switch to Document
command-view-zoom = Zoom
command-view-pan = Pan
command-view-fit = Fit on Screen
command-view-actual-size = Actual Size
command-view-resize = Resize View
command-job-cancel = Cancel
command-environment-change = Follow System Settings
command-preference-set = Change Preference

## The window. $name is a document's name.

app-title = { -app-name }
window-title = { $name } – { -app-name }
empty-title = No Image Open
empty-hint = Open an image to start.

## The menu. An ellipsis means a dialog follows.

menu-main = Main Menu
menu-open = Open…
menu-close = Close
menu-zoom-in = Zoom In
menu-zoom-out = Zoom Out
menu-fit = Fit on Screen
menu-actual-size = Actual Size

## The status bar. $percent, $width and $height are whole numbers.

status-zoom = { $percent }%
status-size = { $width } × { $height } px

## Regions of the window, for accessibility.

region-tools = Tools
region-options = Tool Options
region-panels = Panels
region-status = Status Bar

## Panels.

panel-color = Color
panel-swatches = Swatches
panel-gradients = Gradients
panel-patterns = Patterns
panel-properties = Properties
panel-adjustments = Adjustments
panel-layers = Layers
panel-channels = Channels
panel-paths = Paths
panel-history = History
panel-actions = Actions
panel-brush-settings = Brush Settings
panel-brushes = Brushes
panel-character = Character
panel-character-styles = Character Styles
panel-clone-source = Clone Source
panel-glyphs = Glyphs
panel-histogram = Histogram
panel-info = Info
panel-layer-compositions = Layer Compositions
panel-measurement-log = Measurement Log
panel-navigator = Navigator
panel-notes = Notes
panel-paragraph = Paragraph
panel-paragraph-styles = Paragraph Styles
panel-shapes = Shapes
panel-styles = Styles
panel-timeline = Timeline
panel-tool-presets = Tool Presets
panel-unavailable = Not available in this version.

## Preferences: a name, and a sentence saying what it does.

preference-theme = Theme
preference-theme-about = The gray tones of windows and panels. “System” uses your desktop’s own colors and its light or dark setting.
preference-accent = Accent color
preference-accent-about = The color of highlighted controls. “System” uses your desktop’s accent color.

## Values of the theme and accent preferences.

theme-dark = Dark
theme-light = Light
theme-system = System
accent-system = System
accent-blue = Blue
accent-teal = Teal
accent-green = Green
accent-yellow = Yellow
accent-orange = Orange
accent-red = Red
accent-pink = Pink
accent-purple = Purple
accent-slate = Slate
# shown black on light themes
accent-white = White
preference-memory-limit = Memory limit
preference-memory-limit-about = How much of this computer’s memory { -app-name } may use for documents, in percent.

## Work in progress. $name is the name of a file as the system shows it.

job-open = Opening “{ $name }”
job-stage-reading = Reading the file
job-stage-decoding = Decoding the image
job-stage-preparing = Preparing the view
job-stage-waiting = Waiting to start
job-stage-stopping = Stopping

## Sizes of memory and files. $amount is a number, with at most one digit
## after the decimal point from kilobytes up.

size-bytes =
    { $amount ->
        [one] { $amount } byte
       *[other] { $amount } bytes
    }
size-kilobytes = { $amount } kB
size-megabytes = { $amount } MB
size-gigabytes = { $amount } GB

## Problems. Each says what happened and, where something can be done, what.
## $name is the name of a file as the system shows it.

error-unrecognized = “{ $name }” is not an image that { -app-name } can open.
error-damaged = “{ $name }” is damaged or incomplete and cannot be opened.
error-unreadable = “{ $name }” could not be read. Check that the file still exists and that you may open it.
# $needed and $limit are sizes of memory.
error-too-large = “{ $name }” needs { $needed } of memory and { $limit } is available to { -app-name }. Close other documents and try again.
# $needed is a size of memory.
error-out-of-memory = The system could not provide { $needed } of memory. Close other documents or applications and try again.
# $kept is the name of a file.
error-settings-damaged = Your preferences could not be read and were reset. The old file was kept as “{ $kept }”.
error-not-saved = Your preferences could not be saved. They apply until { -app-name } is closed.
# $log is the location of a file.
error-defect = { -app-name } ran into a problem it did not expect. The details are in the log at { $log }.
