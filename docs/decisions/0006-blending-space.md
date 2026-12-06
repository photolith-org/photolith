# Blending happens in gamma-encoded space for 8 and 16 bits

Status: accepted

Layers blend in gamma-encoded space at 8 and 16 bits per channel and in linear space at 32 bits. Linear blending at 8 and 16 bits is a per-document option.

## Why

Existing files are made to look right with these rules; blending them differently would change how they look.

## Consequences

- The compositor takes the blending space as a parameter.
- The per-document option is a setting the format cannot hold, so it lives in the local store per document (decision 0007).
