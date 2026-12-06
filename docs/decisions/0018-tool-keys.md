# A tool key is the letter typed, by keyboard layout

Status: accepted

A tool is chosen by the letter its key types. In a layout without Latin letters, the key counts as what it types in the user's first Latin layout, and only without such a layout as its place on a US keyboard. The layout decides, not the character: in Hebrew, W types a sign. The Turkish ı and İ count as an I. Signs and accented Latin letters choose nothing. A key's repeats are ignored. The interface reports all three facts (the character, the Latin-layout letter, the key's place) and the core decides.

## Why

Inkscape (`get_latin_keyval`) and Qt's shortcut code look in the user's Latin layouts and have no US fallback. Blender tries the typed key, then another layout, and the place only for a few keys. Satty does these three steps by the character. None of them puts the key's place first. The W3C specifications define `key` and `code`, but no rule for this choice.

## Consequences

Layouts without Latin letters, and the Turkish I keys, need a test whenever input handling changes.
