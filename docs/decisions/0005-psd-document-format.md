# PSD is the document format, read and written by the project's own code

Status: accepted

PSD is the document format. PSB is parsed only for embedded smart-object contents and is never offered for opening or saving. The reader and the writer are the project's own, and anything in a file that is not understood is preserved and written back.

A document that can only be viewed shows its stored composite when that is RGB, grayscale, indexed or bitmap, at any depth. Other color modes show only when the color crate can convert them with the embedded profile; otherwise the document opens with its layer list and a notice, without an image.

## Why

- No existing library reads and writes the format with the fidelity the product needs; fidelity is the product.
- Embedded smart-object contents are commonly PSB.
- Showing a stored composite in every color mode would be hidden scope.

## Consequences

- Every field read or written cites the specification section, or is marked as observed with the test file that shows it.
- Every parser has a fuzz target, and never trusts a length, count or offset from a file.
