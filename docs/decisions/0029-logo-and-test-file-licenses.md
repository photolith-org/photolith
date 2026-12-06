# The logo is CC BY-SA 4.0, and the corpus's own test files CC0

Status: accepted

- **The logo.** The drawings in `design/logo/`, and the forms `cargo xtask logo` makes from them, are licensed CC-BY-SA-4.0. The code that makes the forms stays GPL-3.0-or-later ([0025](0025-license.md)).
- **Test files.** Files the project makes for the test corpus, by its tests or with open-source tools, are licensed CC0-1.0. A file from elsewhere keeps its own license, recorded in its manifest entry ([0008](0008-test-documents.md)).

## Why

- A picture has no source code in the GPL's sense, and a logo goes into articles, sites and packages that could not meet the GPL's terms. CC BY-SA keeps the credit and keeps adaptations open, and its version 4.0 is one-way compatible with GPLv3, so the app icon ships inside the app.
- Test files are data that other projects, libraries and fuzzers can take without conditions; credit or share-alike on them would add work and protect nothing.

## Rejected

- CC BY 4.0 for the logo: adaptations need not stay open.
- CC BY 4.0 for test files: every copy would owe credit.

## Consequences

- `LICENSES/` holds the CC BY-SA 4.0 text; the corpus repository holds the CC0 text along with its first files.
