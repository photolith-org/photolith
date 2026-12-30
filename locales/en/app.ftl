# SPDX-FileCopyrightText: 2026 Photolith contributors
# SPDX-License-Identifier: GPL-3.0-or-later

-app-name = Photolith

## Commands, as menus and accessibility name them.

command-document-open = Open
command-document-close = Close
command-document-activate = Switch to Document
command-document-move = Move Document
command-view-zoom = Zoom
command-view-pan = Pan
command-view-scroll = Scroll
# a screenful or a few pixels, as the Page Up and Page Down keys scroll
command-view-step = Scroll a Step
# as the Home and End keys bring the canvas's top-left or bottom-right corner into view
command-view-corner = Scroll to a Corner
command-view-fit = Fit on Screen
command-view-actual-size = Actual Size
command-view-resize = Resize View
command-job-cancel = Cancel
command-environment-change = Follow System Settings
command-dock-select = Show Panel Tab
command-dock-collapse = Collapse Panel Group
command-dock-fold = Fold Panel Column
command-dock-lanes = Arrange Tools
command-dock-resize-column = Resize Panel Column
command-dock-resize-group = Resize Panel Group
command-dock-move = Rearrange Workspace
command-dock-close = Close Panel
command-dock-close-group = Close Panel Group
command-dock-show = Show Panel
command-dock-reset = Reset Workspace
command-window-geometry = Remember Window Size
command-preference-set = Change Preference

## The window. $name is a document's name.

app-title = { -app-name }
window-title = { $name } – { -app-name }
empty-title = No Image Open
empty-hint = Open an image to start.
about-copyright = © 2026 { -app-name } contributors
about-developer = { -app-name } Contributors
open-title = Open Images
# a filter in the choice of files
open-supported = Supported image formats
# a filter in the choice of files
open-all = All files
# over the window, while files are held over it
open-drop = Drop Images to Open

## The menu. An ellipsis means a dialog follows.

menu-main = Main Menu
# An entry's `access` is the letter of its name that chooses it from the keyboard; without one it
# gets the first that is free in its menu.
menu-file = File
menu-new = New…
menu-open = Open…
menu-open-recent = Open Recent
menu-close = Close
menu-close-all = Close All
menu-save = Save
menu-save-as = Save As…
menu-export-as = Export As…
menu-place = Place…
menu-print = Print…
menu-quit = Quit
menu-edit = Edit
menu-undo = Undo
menu-redo = Redo
menu-cut = Cut
menu-copy = Copy
menu-copy-merged = Copy Merged
menu-paste = Paste
menu-clear = Clear
menu-fill = Fill…
menu-free-transform = Free Transform
menu-transform = Transform
menu-scale = Scale
menu-rotate = Rotate
menu-skew = Skew
menu-distort = Distort
menu-perspective = Perspective
menu-warp = Warp
menu-rotate-180 = Rotate 180°
menu-rotate-clockwise = Rotate 90° Clockwise
menu-rotate-counterclockwise = Rotate 90° Counterclockwise
menu-flip-horizontal = Flip Horizontal
menu-flip-vertical = Flip Vertical
menu-assign-profile = Assign Profile…
menu-convert-to-profile = Convert to Profile…
menu-keyboard-shortcuts = Keyboard Shortcuts…
menu-preferences = Preferences…
menu-image = Image
menu-mode = Mode
menu-mode-grayscale = Grayscale
menu-mode-rgb = RGB Color
menu-mode-cmyk = CMYK Color
menu-mode-lab = Lab Color
menu-depth-8 = 8 Bits/Channel
menu-depth-16 = 16 Bits/Channel
menu-depth-32 = 32 Bits/Channel
menu-adjustments = Adjustments
menu-brightness-contrast = Brightness/Contrast…
menu-levels = Levels…
menu-curves = Curves…
menu-exposure = Exposure…
menu-vibrance = Vibrance…
menu-hue-saturation = Hue/Saturation…
menu-color-balance = Color Balance…
menu-black-and-white = Black and White…
menu-photo-filter = Photo Filter…
menu-channel-mixer = Channel Mixer…
menu-invert = Invert
menu-posterize = Posterize…
menu-threshold = Threshold…
menu-gradient-map = Gradient Map…
menu-selective-color = Selective Color…
menu-image-size = Image Size…
menu-canvas-size = Canvas Size…
menu-image-rotation = Image Rotation
menu-canvas-rotate-180 = 180°
menu-canvas-rotate-clockwise = 90° Clockwise
menu-canvas-rotate-counterclockwise = 90° Counterclockwise
menu-canvas-flip-horizontal = Flip Canvas Horizontal
menu-canvas-flip-vertical = Flip Canvas Vertical
menu-crop = Crop
menu-trim = Trim…
menu-reveal-all = Reveal All
menu-layer = Layer
menu-layer-new = New
menu-new-layer = Layer…
menu-new-group = Group…
menu-layer-via-copy = Layer via Copy
menu-layer-via-cut = Layer via Cut
menu-duplicate-layer = Duplicate Layer…
menu-delete-layer = Delete Layer
menu-rename-layer = Rename Layer…
menu-layer-style = Layer Style
menu-drop-shadow = Drop Shadow…
menu-inner-shadow = Inner Shadow…
menu-outer-glow = Outer Glow…
menu-inner-glow = Inner Glow…
menu-bevel-emboss = Bevel and Emboss…
menu-satin = Satin…
menu-stroke = Stroke…
menu-color-overlay = Color Overlay…
menu-gradient-overlay = Gradient Overlay…
menu-pattern-overlay = Pattern Overlay…
menu-new-fill-layer = New Fill Layer
menu-fill-layer-solid = Solid Color…
menu-fill-layer-gradient = Gradient…
menu-fill-layer-pattern = Pattern…
menu-new-adjustment-layer = New Adjustment Layer
menu-adjustment-layer-brightness-contrast = Brightness/Contrast…
menu-adjustment-layer-levels = Levels…
menu-adjustment-layer-curves = Curves…
menu-adjustment-layer-exposure = Exposure…
menu-adjustment-layer-vibrance = Vibrance…
menu-adjustment-layer-hue-saturation = Hue/Saturation…
menu-adjustment-layer-color-balance = Color Balance…
menu-adjustment-layer-black-and-white = Black and White…
menu-adjustment-layer-photo-filter = Photo Filter…
menu-adjustment-layer-channel-mixer = Channel Mixer…
menu-adjustment-layer-invert = Invert
menu-adjustment-layer-posterize = Posterize…
menu-adjustment-layer-threshold = Threshold…
menu-adjustment-layer-gradient-map = Gradient Map…
menu-adjustment-layer-selective-color = Selective Color…
menu-layer-mask = Layer Mask
menu-mask-reveal-all = Reveal All
menu-mask-hide-all = Hide All
menu-mask-reveal-selection = Reveal Selection
menu-mask-hide-selection = Hide Selection
menu-mask-delete = Delete
menu-mask-apply = Apply
menu-mask-disable = Disable
menu-vector-mask = Vector Mask
menu-vector-mask-reveal-all = Reveal All
menu-vector-mask-hide-all = Hide All
menu-vector-mask-current-path = Current Path
menu-vector-mask-delete = Delete
menu-create-clipping-mask = Create Clipping Mask
menu-embedded-documents = Embedded Documents
menu-convert-to-embedded = Convert to Embedded Document
menu-replace-contents = Replace Contents…
menu-edit-contents = Edit Contents
menu-convert-to-pixels = Convert to Pixels
menu-group-layers = Group Layers
menu-ungroup-layers = Ungroup Layers
menu-hide-layers = Hide Layers
menu-arrange = Arrange
menu-bring-to-front = Bring to Front
menu-bring-forward = Bring Forward
menu-send-backward = Send Backward
menu-send-to-back = Send to Back
menu-lock-layers = Lock Layers…
menu-merge-down = Merge Down
menu-merge-visible = Merge Visible
menu-flatten-image = Flatten Image
menu-type = Type
    .access = y
menu-anti-alias = Anti-Alias
menu-anti-alias-none = None
menu-anti-alias-sharp = Sharp
menu-anti-alias-crisp = Crisp
menu-anti-alias-strong = Strong
menu-anti-alias-smooth = Smooth
menu-orientation = Orientation
menu-orientation-horizontal = Horizontal
menu-orientation-vertical = Vertical
menu-create-work-path = Create Work Path
menu-convert-to-shape = Convert to Shape
menu-rasterize-type = Rasterize Type Layer
menu-warp-text = Warp Text…
menu-update-text-layers = Update All Text Layers
menu-select = Select
menu-select-all = All
menu-deselect = Deselect
menu-reselect = Reselect
menu-inverse = Inverse
menu-all-layers = All Layers
menu-deselect-layers = Deselect Layers
menu-color-range = Color Range…
menu-modify = Modify
menu-modify-border = Border…
menu-modify-smooth = Smooth…
menu-modify-expand = Expand…
menu-modify-contract = Contract…
menu-modify-feather = Feather…
menu-grow = Grow
menu-similar = Similar
menu-transform-selection = Transform Selection
menu-quick-mask = Edit in Quick Mask Mode
menu-load-selection = Load Selection…
menu-save-selection = Save Selection…
menu-filter = Filter
    .access = t
menu-raw-development = Raw Development…
menu-lens-correction = Lens Correction…
menu-liquify = Liquify…
menu-blur = Blur
menu-box-blur = Box Blur…
menu-gaussian-blur = Gaussian Blur…
menu-motion-blur = Motion Blur…
menu-noise = Noise
menu-add-noise = Add Noise…
menu-median = Median…
menu-pixelate = Pixelate
menu-mosaic = Mosaic…
menu-render = Render
menu-clouds = Clouds
menu-sharpen = Sharpen
menu-unsharp-mask = Unsharp Mask…
menu-stylize = Stylize
menu-emboss = Emboss…
menu-find-edges = Find Edges
menu-other = Other
menu-high-pass = High Pass…
menu-maximum = Maximum…
menu-minimum = Minimum…
menu-offset = Offset…
menu-view = View
menu-zoom-in = Zoom In
menu-zoom-out = Zoom Out
menu-fit = Fit on Screen
menu-actual-size = Actual Size
menu-screen-mode = Screen Mode
menu-screen-mode-standard = Standard Screen Mode
menu-screen-mode-full = Full Screen Mode
menu-show = Show
menu-show-pixel-grid = Pixel Grid
menu-show-guides = Guides
menu-show-grid = Grid
menu-rulers = Rulers
menu-snap = Snap
menu-snap-to = Snap To
menu-snap-guides = Guides
menu-snap-grid = Grid
menu-snap-layers = Layers
menu-snap-document = Document Bounds
menu-lock-guides = Lock Guides
menu-clear-guides = Clear Guides
menu-new-guide = New Guide…
menu-window = Window
menu-reset-workspace = Reset Workspace
menu-show-options = Options
menu-show-tools = Tools
menu-help = Help
menu-about = About { -app-name }

## The zoom and the size of the document. $percent is the zoom as a percentage, sign included;
## $width and $height are whole numbers.

# The text of the zoom field, which is typed over to zoom, so the value stands
# alone; where the sign goes is set in percent.
status-zoom = { $percent }
status-size = { $width } × { $height } px

## Regions of the window, for accessibility.

region-tools = Tools
region-panels = Panels
region-options = Tool Options
region-status = Document Status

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

## Tools. $name is a tool's name; $key the key that chooses it.

tool-move = Move
tool-artboard = Artboard
tool-rectangular-marquee = Rectangular Marquee
tool-elliptical-marquee = Elliptical Marquee
tool-single-row-marquee = Single Row Marquee
tool-single-column-marquee = Single Column Marquee
tool-lasso = Lasso
tool-polygonal-lasso = Polygonal Lasso
tool-magnetic-lasso = Magnetic Lasso
tool-object-selection = Object Selection
tool-quick-selection = Quick Selection
tool-magic-wand = Magic Wand
tool-crop = Crop
tool-perspective-crop = Perspective Crop
tool-slice = Slice
tool-slice-select = Slice Select
tool-frame = Frame
tool-eyedropper = Eyedropper
tool-color-sampler = Color Sampler
tool-ruler = Ruler
tool-note = Note
tool-count = Count
tool-spot-healing-brush = Spot Healing Brush
tool-remove = Remove
tool-healing-brush = Healing Brush
tool-patch = Patch
tool-move-and-fill = Move and Fill
tool-red-eye = Red Eye
tool-brush = Brush
tool-pencil = Pencil
tool-color-replacement = Color Replacement
tool-mixer-brush = Mixer Brush
tool-clone-stamp = Clone Stamp
tool-pattern-stamp = Pattern Stamp
tool-history-brush = History Brush
tool-art-history-brush = Art History Brush
tool-eraser = Eraser
tool-background-eraser = Background Eraser
tool-magic-eraser = Magic Eraser
tool-gradient = Gradient
tool-paint-bucket = Paint Bucket
tool-blur = Blur
tool-sharpen = Sharpen
tool-smudge = Smudge
tool-dodge = Dodge
tool-burn = Burn
tool-sponge = Sponge
tool-pen = Pen
tool-freeform-pen = Freeform Pen
tool-curvature-pen = Curvature Pen
tool-add-anchor-point = Add Anchor Point
tool-delete-anchor-point = Delete Anchor Point
tool-convert-point = Convert Point
tool-horizontal-type = Horizontal Type
tool-vertical-type = Vertical Type
tool-vertical-type-mask = Vertical Type Mask
tool-horizontal-type-mask = Horizontal Type Mask
tool-path-selection = Path Selection
tool-direct-selection = Direct Selection
tool-rectangle = Rectangle
tool-ellipse = Ellipse
tool-triangle = Triangle
tool-polygon = Polygon
tool-line = Line
tool-custom-shape = Custom Shape
tool-hand = Hand
tool-rotate-view = Rotate View
tool-zoom = Zoom
tool-with-key = { $name } ({ $key })
tool-plain = { $name }
unavailable = { $name }: not available in this version
tool-more = More tools
strip-foreground = Foreground Color
strip-background = Background Color
strip-swap-colors = Swap Colors
strip-default-colors = Default Colors
strip-quick-mask = Edit in Quick Mask Mode
strip-screen-mode = Change Screen Mode
command-tool-select = Choose Tool

## The dock's own controls.

dock-fold = Collapse to Icons
dock-unfold = Expand Panels
# a panel group, to its tabs
dock-collapse = Collapse
# a collapsed panel group
dock-expand = Expand
dock-menu = Panel Menu
# the panel in front
dock-close = Close
dock-close-group = Close Tab Group
dock-one-column = Show Tools in One Column
dock-two-columns = Show Tools in Two Columns
# the same where the tools lie above or below the documents
dock-one-row = Show Tools in One Row
dock-two-rows = Show Tools in Two Rows
dock-tabs = Panel Tabs
dock-move-panel = Move Panel
dock-move-group = Move Tab Group
dock-move-column = Move Column
dock-tab-earlier = Earlier in the Tabs
dock-tab-later = Later in the Tabs
dock-previous-group = To the Previous Tab Group
dock-next-group = To the Next Tab Group
dock-new-group = To a New Tab Group
# a tab group, one place within its column; also Down, Left and Right
dock-up = Up
dock-down = Down
dock-left = Left
dock-right = Right
dock-previous-column = To the Previous Column
dock-next-column = To the Next Column
dock-toward = Toward the Documents
dock-away = Away from the Documents
dock-beside-left = Left of the Documents
dock-beside-right = Right of the Documents
dock-above = Above the Documents
dock-below = Below the Documents
# a column or a tab group; also Smaller
dock-larger = Larger
dock-smaller = Smaller
dock-column-size = Column Size
dock-group-size = Tab Group Size

## Preferences: the window's title, its categories, and each preference's
## name and a sentence saying what it does. The sentence shows under the name
## only where the name does not say it.

preferences-title = Preferences
# verb: toggle button opening the preferences search bar
preferences-search = Search
preferences-search-placeholder = Search preferences
preferences-no-results = No Results Found
preferences-no-results-hint = Try a different search
preference-category-appearance = Appearance
preference-category-tools = Tools
preference-category-memory = Memory
preference-theme = Theme
preference-accent = Accent Color
# the mouse wheel zooms the image instead of scrolling it
preference-wheel-zoom = Zoom with Scroll Wheel
# two-finger scrolling: on a touchpad; Alt: the keyboard's Alt key
preference-wheel-zoom-about = The wheel and two-finger scrolling zoom; with Alt held, they scroll.
preference-memory-limit = Memory Limit
preference-memory-limit-about = How much of this computer’s memory { -app-name } may use for documents, in percent.

## Values of the theme and accent preferences.

# pure black where nothing sits, for OLED screens
theme-black = Black
theme-dark = Dark
# middle gray around the image
theme-gray = Gray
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

## Work in progress. $name is the name of a file as the system shows it.

job-open = Opening “{ $name }”
job-stage-reading = Reading the file
job-stage-decoding = Decoding the image
job-stage-preparing = Preparing the view
job-stage-waiting = Waiting to start
job-stage-stopping = Stopping

## Numbers with their units, each shown as one value. $amount is a number:
## in sizes of memory and files, with at most one digit after the decimal
## point from kilobytes up; in a percentage, with at most two.

size-bytes =
    { $amount ->
        [one] { $amount } byte
       *[other] { $amount } bytes
    }
size-kilobytes = { $amount } kB
size-megabytes = { $amount } MB
size-gigabytes = { $amount } GB
percent = { $amount }%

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
error-settings-damaged = Some of your settings could not be read and were reset. The old file was kept as “{ $kept }”.
error-not-saved = Some of your settings could not be saved. They apply until { -app-name } is closed.
# $log is the location of a file.
error-defect = { -app-name } ran into a problem it did not expect. The details are in the log at { $log }.
