# Changelog

Changes that users will notice are recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- A native Linux window built with GTK 4 and libadwaita: a menu bar, the active tool's options, the tool strip, document tabs, and panel columns laid out as in professional image editors, with a status bar for the zoom and the document's size. It opens at the size it had. Tools and panels not built yet are shown as unavailable.
- Opening PNG images from the File menu, by dropping them on the window, or from the file manager; each has its tab at once, which shows how far it is and cancels it when closed. A file already open switches to its tab, and a second launch uses the running app.
- Panning by dragging, with the wheel (sideways with Ctrl, a screen at a time with Shift), with a touchpad, and with Page Up, Page Down, Home and End; zooming with Alt and the wheel, with a pinch and with keys; fit and 100%, a zoom field that shows up to two decimals and takes a typed percentage, and scroll bars. A preference makes the wheel zoom instead. While a zoom moves the image keeps up with it, its pixels sharp from 100% up; below 100% it turns sharp as soon as the zoom stops, and fine detail shows without aliasing. At 100% the image is shown pixel for pixel at every display scale.
- Panels and tools that can be docked on any side of the documents by dragging, from menus, or with the keyboard, columns and groups that resize and fold, by dragging their edges, by a press on a column's handle, or from their menus, and Window > Reset Workspace. The arrangement is kept between sessions.
- Tools chosen by their letter keys on any keyboard layout, and menus by Alt and a letter.
- A preferences window with a search, interface themes (Black, Dark, Gray, Light, or the system's) that color every part of the app, and accent colors.
- Clear messages for damaged files and for images too large for the memory available, which are refused before decoding.
