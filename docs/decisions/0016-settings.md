# Settings are readable files, the same on every platform

Status: accepted

Preferences, shortcuts, the dock's arrangement and machine state are separate, readable, versioned TOML files. One table defines every preference. Preferences, shortcuts and workspaces can be exported, imported (with a preview and a backup) and reset. There is one table and one file format on every platform, so an export from any platform imports on any other. A setting only one toolkit can honor travels in every export but applies only where it means something.

Every settings file has a version and migrations, keeps keys it does not know, and is replaced in one step. Versions stay at 1 until the first release.

The app's settings win: under a theme of the app's every color is that theme's, whatever else is installed, and only the `system` accent is the platform's. Style stays the platform's under every theme, with what the user changed about it: spacing, corners, fonts, and which parts are filled and which are bare. On GTK the theme's colors sit above user priority, and libadwaita's own color rules with them, or a user's `gtk.css` would show through; what that file says in libadwaita's color names passes, a color it brings does not. The System theme leaves everything to libadwaita, which applies that file as usual.

A setting is explained, where it needs it, by one short line under its label, the platform's own place for it: libadwaita's row subtitle, WinUI's `SettingsCard` description, Compose's supporting text. Most settings need none. There are no "?" buttons and no tooltips for it. A disabled setting says why in the same line. Anything longer than a sentence belongs in the help.

## Why

- Preferences are the user's: readable, portable between machines and platforms, and never lost to an update.
- Neither platform uses a help button per setting. GNOME's guidelines say not to rely on tooltips, which fail on touch; WinUI builds a setting from a header, an optional description and its control.

## Consequences

- The preference table marks which descriptions are shown.
- A file that fails its check after migration is kept aside as `<name>.damaged`, the user is told, and the defaults apply.
