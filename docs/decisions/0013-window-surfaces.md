# The Linux window: the document in a frame of one surface

Status: accepted

The window has two surfaces. The **document** is its canvas and nothing else, on a surface of its own. The **frame** is everything around it: the title bar with the menus and the documents' tabs at the top, the status bar at the foot, and all panels between the two: the active tool's options across the top, and the dock's columns at the sides, above and below. The frame is one tone in every theme. A column is a side panel as the platform has them, with that panel's own border toward the document; a line inside a panel, between columns or groups, stops short of its sides.

This is how GTK's interface places and builds what the core publishes; another platform decides for itself (decision 0009). Its parts are stock ones, where they stand in GNOME's own apps:

- The frame's bars are those of an `AdwToolbarView`, in the style that libadwaita has for apps that show images (`raised-border`): no shadow falls on the image, and the border is that of the side panels. The header bar is as simple as that of GNOME's text editor: the menu bar and the name of the document in front. Under it an `AdwTabBar` shows itself from the second document on (its default, `autohide`).
- The active tool and its options are a panel that does not move: across the whole width, as high as one control for every tool, with the surface of the dock's columns and, toward them and the image, their border. The title bar and the tabs cast libadwaita's shadow on it, as in GNOME's text editor. It is the last top bar of that `AdwToolbarView`, as libadwaita has bars above side panels and nothing else between them. It takes the presses on itself, as a bar there otherwise moves and sizes the window.
- The dock's columns at the start and the end of the documents stand in the sidebars of two `AdwOverlaySplitView`s, one within the other, directly under the bars: the pattern GNOME's guidelines have for tool palettes and side panels ("Utility Panes"). Everything that knows libadwaita, a theme included, so meets side panels around one main content. The sidebars are as wide as the user makes the columns in them, and take one tone.
- What stands between the sidebars is the window's main content: the document, and the columns above and below it, for which libadwaita has no widget and which look like its sidebar. With such a column the documents have a border of their own, in place of the sidebars', around whatever shape a theme gives them; only what is shown, not what lies behind it, has the color around the image. The border and the shadow under the title bar go where the user's stylesheet takes libadwaita's own away, as it cannot know these.
- A panel's content stands on the column's own surface under its tabs, as in the sidebars of GNOME's apps. Between two columns, wherever they stand, between groups and between sections of icons stands the separator that libadwaita's sidebar has between its sections: one pixel, six from everything around it. The borders and the separators are also what resizes the parts, except those at the ends of a column above or below the documents.
- A column's handle is the pill that libadwaita's bottom sheet has, across the whole width of the column.
- The status bar is the window's bottom bar, the header bar's opposite: it stands with and without a document, and keeps the six pixels of a libadwaita `toolbar` to the window's edges, so that a button in its corner follows the window's. It is made as Builder's: small text, and a flat button, lower than others, for what can be changed. The zoom's opens a popover with a field, ready to type in, over the presets. Nothing floats over the canvas: GNOME's guidelines keep controls off the content where they get in the way of editing an image.
- Reading and writing the file in front shows as a thin bar at the foot of the title bar and the tabs, where GNOME's guidelines put one, over the edge of the panel below, so that nothing moves. A tab, if there are several, spins and tells the stage in its tooltip. Work on the image (`docs/behavior.md`, section 10) belongs at the end of the status bar: its name, a progress bar and a button to cancel it. Work that is done within a second does not show.
- The canvas has libadwaita's overlay scroll bars. The core publishes a span per axis, and moving a scroll bar sends `view.scroll`.
- The preferences are a window of their own, laid out as GNOME's settings: a sidebar of categories with a search, and the page of one category.

## Why

- The image stands out when all that is not the image is one quiet surface.
- Stock bars, sidebars and tabs are what the toolkit draws best, in every theme, contrast and scale, with the least code of the app's own.
- A canvas that is an ordinary widget has the size it shows, so a fit, the scroll range and the scroll bars need no word of what covers it.

## Consequences

- A column's border takes the pointer only from the column's side where it meets the documents, so that the canvas and its scroll bar keep every pixel.
- The canvas clips its tiles to itself, and starts them on a whole device pixel when the toolkit places it between two.
