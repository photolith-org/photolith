# The document format

What is known about PSD and PSB, how Photolith reads and writes them, and how compatibility is measured. Code that reads or writes a field cites the section of the format's published specification it comes from, or is marked as observed, with the test file that shows it ([0005](decisions/0005-psd-document-format.md)).

Each fact below is tagged with its source:
- **[V]** read in the specification;
- **[K]** known from open implementations and real files; confirm it on the corpus before relying on it;
- **[U]** unverified.

## 1. File structure

Five sections, in order **[V]**:

| # | Section | Contents |
|---|---|---|
| 1 | Header (fixed) | Signature `8BPS`, version (1 = PSD, 2 = PSB), channel count (1 to 56), height, width, depth (1, 8, 16, 32), color mode |
| 2 | Color mode data | The palette for indexed (768 bytes), undocumented data for duotone, empty otherwise |
| 3 | Image resources | A list of `8BIM` blocks, each with a numeric id, a name and data |
| 4 | Layer and mask information | Layer records, channel image data, global mask info, then tagged "additional layer information" blocks |
| 5 | Image data | The flattened composite, planar, one compression code for all channels |

All integers are big-endian **[K]**.

### Layer records [V]

Each record holds:
- the bounds;
- the channel count and, per channel, an id and a data length;
- the blend signature and its four-character blend key;
- opacity and the clipping byte;
- flags: bit 0 transparency protected, bit 1 visibility (its sense is inverted in practice **[K]**), bit 3 marks bit 4 as valid, bit 4 "pixel data irrelevant to appearance";
- extra data: the mask data, blending ranges, the legacy name, and a sequence of tagged blocks.

Channel ids: 0, 1, 2 ... color channels; -1 transparency; -2 the user layer mask; -3 the raster mask when a vector mask is also present.

Mask data: the rectangle, the default color, flags (position relative to the layer, disabled, invert, came from rendering other data, parameters present), then optional density and feather for the raster and vector masks.

Layers are stored bottom to top **[K]**. A group is a pair of marker layers with a section divider block (`lsct`): a hidden bounding marker at the bottom, and an open or closed folder marker at the top that carries the group's blend key **[K]**. Divider types: 0 other, 1 open folder, 2 closed folder, 3 hidden bounding divider; a sub-type marks timeline scene groups **[V]**. A negative layer count means the composite's first alpha channel holds merged transparency **[K]**.

### Channel data and compression

Compression codes, per channel in layers and once for the composite **[V]**: 0 raw, 1 RLE (PackBits), 2 ZIP, 3 ZIP with prediction.

- RLE stores a table of per-row byte counts (2 bytes each in PSD, 4 in PSB **[V]**), then the packed rows.
- ZIP with prediction stores per-row deltas before deflate. At 16 bits the delta is on 16-bit values; at 32 bits each row's bytes are reordered by significance, then delta-coded **[K]**.
- In 16- and 32-bit documents the layer records live inside `Lr16` or `Lr32` blocks instead of the main layer info. The keys exist and take 8-byte lengths in PSB **[V]**; their placement is **[K]**.

### PSB [V]

PSB is version 2, with dimensions up to 300,000. It uses 8-byte lengths for the layer and mask section, the layer info, each channel's data length, and these tagged blocks: `LMsk`, `Lr16`, `Lr32`, `Layr`, `Mt16`, `Mt32`, `Mtrn`, `Alph`, `FMsk`, `lnk2`, `FEid`, `FXid`, `PxSD`. RLE row counts take 4 bytes. PSD's 4-byte lengths cap a file near 2 GB in practice **[K]**. Photolith parses PSB only for embedded smart-object contents.

### Image resources worth knowing [K]

| Id | Content | Id | Content |
|---|---|---|---|
| 1005 | Resolution | 1039 | ICC profile |
| 1006, 1045 | Alpha channel names (legacy, Unicode) | 1050 | Slices |
| 1024 | Target layer index | 1053 | Alpha channel identifiers |
| 1026, 1072 | Layer group info, groups enabled | 1057 | Version info, including whether a real composite is present |
| 1028 | IPTC record | 1058, 1059 | EXIF |
| 1032 | Grid and guides: a 16-byte header with the grid cycle and guide count, then 5 bytes per guide **[V]** | 1060 | XMP |
| 1033, 1036 | Thumbnail (old, current) | 1064 | Pixel aspect ratio |
| 1037, 1049 | Global light angle and altitude | 1065 | Layer comps |
| 1069 | Layer selection ids | 1077 | Channel display info |
| 2000 to 2997 | Saved paths | 2999 | Clipping path name |
| 1025 | Working path | 3000 | Path origination info |

Path records **[V]** are 26 bytes each. Selectors 0 and 3 are closed and open subpath length records; 1, 2, 4 and 5 are linked and unlinked knots; 6 is the path fill rule; 7 clipboard; 8 initial fill. Points are two signed 8.24 fixed-point numbers, vertical first, as fractions of the image size.

### Tagged layer blocks [V]

The specification's list, grouped by what the blocks do:

- **Identity and state:** `luni` Unicode name, `lyid` id, `lclr` color tag, `lspf` protection, `lnsr` name source, `lyvr` version, `fxrp` reference point, `shmd` metadata (timeline data lives here **[K]**), `lsct` section divider.
- **Blending:** `clbl`, `infx`, `knko`, `brst`, `tsly`, `lmgm`, `vmgm`; fill opacity `iOpa` **[K]**.
- **Effects:** `lrFX` (legacy fixed structures: common state, drop shadow, inner shadow, outer glow, inner glow, bevel, solid fill), `lfx2` (two version numbers, then one descriptor), `ffxi`; multi-instance effects in a newer block **[K]**.
- **Adjustment and fill content:** `SoCo`, `GdFl`, `PtFl`, `brit`, `levl`, `curv`, `expA`, `vibA`, `hue ` (old), `hue2`, `blnc`, `blwh`, `phfl`, `mixr`, `clrL`, `nvrt`, `post`, `thrs`, `grdm`, `selc`, and `CgEd` content generator data.
- **Vector:** `vmsk` and `vsms` mask path (flags for invert, not linked, disabled, then path records), `vstk` stroke, `vscg` stroke content, `vogk` origination (live shapes), `pths`.
- **Text:** `TySh` (current), `tySh` (legacy), document-level `Txt2`.
- **Smart objects:** `PlLd` (old), `SoLd`, `SoLE` on the layer; `lnkD`, `lnk2`, `lnk3` data at document level; `FMsk` filter mask; `FXid`, `FEid` filter effects caches.
- **Artboards:** `artb`, `artd`, `abdd`.
- **Document level:** `Patt`, `Pat2`, `Pat3` patterns; `Mtrn`, `Mt16`, `Mt32` merged transparency; `LMsk` user mask; `Anno` annotations; `cinf` compositor info; `PxSc`, `PxSD` pixel source; `anFX`; `sn2P`.

Not in the specification, but present in real files and known from open implementations **[K]**: the fill-opacity block, the nested-group divider variant, the multi-instance effects block, and the external-link data block. Each is implemented from observed files and marked so.

### Descriptors

Many blocks (`lfx2`, `SoLd`, `TySh`, `vogk`, `vstk`, `artb`, most newer adjustments) are serialized descriptors: a self-describing tree of typed key-value items. Item types **[V]**: reference, descriptor, list, double, unit float, string, enumerated, integer, large integer, boolean, global object, class (two codes), alias, raw data. Unit codes cover angle, density, distance, none, percent and pixels. One generic descriptor reader and writer covers a large share of the format and round-trips every descriptor block losslessly before any of them is understood.

### Text

`TySh` holds a version, a six-number transform, a text descriptor, a warp descriptor, and four-number bounds **[V]**. Inside the text descriptor, one key holds the plain string and another the engine data: a separate text-based dictionary format with nested dictionaries, arrays, names, numbers and UTF-16 strings. No public documentation of the engine data exists, only parsers ([psd.js](https://meltingice.github.io/psd.js/docs/lib/psd/layer_info/typetool.coffee.html), [ag-psd](https://github.com/Agamnentzar/ag-psd), [psd-tools](https://psd-tools.readthedocs.io/en/latest/reference/psd_tools.api.layers.html)):

- `EngineDict.Editor.Text`: the text, with paragraphs separated by carriage returns and one extra trailing return.
- `EngineDict.ParagraphRun` and `EngineDict.StyleRun`: parallel arrays of run lengths and run data.
- `ResourceDict.FontSet`: the font list; style runs refer to fonts by index.
- Style sheets carry font, size, leading, tracking, kerning, scale, baseline shift, faux styles, caps, underline, strikethrough, ligature and OpenType switches, fill and stroke colors, and language; paragraph sheets carry justification, indents, spacing, hyphenation and composer settings **[K]**.

The originating program's layout engine cannot be reproduced exactly, so the same text wraps or spaces slightly differently in any other program **[K]**.

### Smart objects

A smart object layer has a placement block (`SoLd` or `SoLE`) with a unique id, page and frame info, the transform as four corner points, an optional warp, the original size and the filter stack **[K]**. The content is stored once at document level in a linked-data block: per file a type code (embedded, external link or alias), a version (1 to 7), the unique id, the original file name, and for embedded content the file's bytes **[V]**. Embedded content is often another PSD or PSB, a vector file, a camera raw file, or any image; several layers can share one content block. The layer also carries a raster rendition in its pixel channels, which a reader shows when it cannot render the content **[K]**.

## 2. Rules for the reader and writer

1. **Lossless by default.** Every image resource, tagged block and descriptor that is not interpreted is kept as bytes and written back in place. Every block that is interpreted keeps the fields it does not understand.
2. **Staleness rules.** A preserved block can become wrong when the user edits around it, so each is classified:
   - *Independent* (color tag, guides, XMP): always kept.
   - *Derived cache* (thumbnails, the composite, filter effect caches, raster renditions): regenerated when possible, otherwise dropped.
   - *Authoritative but uninterpreted* (text that cannot be laid out, a smart object that cannot be rendered, an unknown effect): kept while the layer's pixels are untouched. Editing those pixels first asks the user to convert the layer to pixels.
3. **A composite and a thumbnail are always written,** so files open correctly in viewers and in programs that ignore layers. The version-info resource says a real composite is present.
4. **The file is never trusted.** Lengths, counts, offsets and dimensions are bounds-checked with overflow-safe arithmetic; decompression has output limits; no code path panics on input. A fuzz target exists before the reader meets real files.
5. **The format crate does not depend on the document model.** `core/psd` reads into and writes from a neutral structure that mirrors the file, and `core/psd-map` converts it to the editor's model, so round-trip fidelity is testable on its own.
6. **The app's own settings stay out of the file.** A setting the format has no place for, such as linear blending, lives in the local store per document ([0007](decisions/0007-metadata.md)).
7. **PSB is read, never written:** only for embedded smart-object contents ([0005](decisions/0005-psd-document-format.md)).

## 3. Compatibility

A feature is at one of three tiers:

- **P, preserve:** it survives open and save unchanged, as far as the staleness rules allow.
- **R, render:** it is displayed correctly from its source data, not from a stored rendition.
- **E, edit:** it can be created and changed, and is written back in a form other programs read as the real feature.

"Fallback" means: the stored raster rendition is shown and the data preserved. The columns are the prototype (M1), the first stable release (1.0), and the eventual target.

### File level

| Feature | M1 | 1.0 | Later |
|---|---|---|---|
| PSD read and write | E | E | E |
| PSB | Read inside smart objects only | Read inside smart objects only | Read inside smart objects only |
| Compression: raw, RLE | E | E | E |
| Compression: ZIP, ZIP with prediction | R (read) | E | E |
| 8 bits | E | E | E |
| 16 bits | P, fallback composite | E | E |
| 32-bit float | P, fallback composite | R | E |
| RGB | E | E | E |
| Grayscale | R | E | E |
| CMYK | Fallback, composite converted for display | R | E |
| Lab | Fallback | R | E |
| Indexed, bitmap | Opened converted | E by conversion | E |
| Duotone, multichannel | Fallback, P | P | R |
| Embedded ICC profile | P, used for display | E (assign, convert) | E |
| Resolution, units | E | E | E |
| Guides and grid | P | E | E |
| Composite and thumbnail | Regenerated | Regenerated | Regenerated |
| XMP, EXIF, IPTC | P | P, basic edit | E |
| Alpha channels | P | E | E |
| Spot channels | P | P | R |
| Saved paths | P | E | E |
| Layer comps | P | P | E |
| Slices, annotations, count, print settings | P | P | P |
| Timeline and animation | P | P | R, E |
| Unknown resources and blocks | P | P | P |

### Layer level

| Feature | M1 | 1.0 | Later |
|---|---|---|---|
| Pixel layers; nested groups | E | E | E |
| Pass-through and isolated groups | E | E | E |
| 27 blend modes | E | E | E |
| Opacity and fill; visibility, name, color tag, id | E | E | E |
| Locks | P | E | E |
| Raster layer mask | E | E | E |
| Mask density and feather | P | E | E |
| Vector mask | Fallback (rasterized on read) | E | E |
| Clipping masks | E | E | E |
| Blend-if ranges | P | R | E |
| Knockout, channel restrictions, advanced flags | P | R | E |
| Effects: shadows, glows, color and gradient overlay, stroke | P, fallback | E | E |
| Effects: bevel and emboss, satin, pattern overlay | P, fallback | R | E |
| Effects: contours, texture, several instances | P | R | E |
| Fill layers: solid; gradient and pattern | Solid E, others fallback | E | E |
| Adjustments: levels, curves, hue/saturation, brightness/contrast, invert, threshold, posterize | See below | E | E |
| Adjustments: color balance, vibrance, photo filter, black and white, gradient map, exposure, channel mixer, selective color | P, flagged | E | E |
| Adjustment: color lookup | P, flagged | R | E |
| Shape layers, live shape parameters, stroke | Fallback | E | E |
| Text layers | Fallback | R, basic E | E |
| Text: paragraph and character styles, vertical, on a path, warp | Fallback | Fallback | R, E |
| Smart objects, embedded | Fallback | R (PSD and raster contents), transform E | E (edit contents in a tab) |
| Smart objects, linked external | Fallback | Fallback | R |
| Smart filters | Fallback | Fallback | E for filters the app has |
| Artboards | As groups, P | R | E |
| Patterns, including ZIP-compressed | P | E | E |
| Frames, video layers, 3D | P | P | P |

An adjustment layer has no raster rendition. A prototype that cannot render one marks the document not fully rendered and offers the stored composite as a reference view, which is why adjustments come first after M1.

### Open libraries, for comparison

They show where files in the wild cause trouble. Structure is tractable; text and exact rendering are where compatibility is won or lost.

- **[ag-psd](https://github.com/Agamnentzar/ag-psd)** (TypeScript, MIT) converts every color mode to RGB and ignores embedded profiles; it reads 16 and 32 bits but writes 8; it cannot read ZIP-compressed patterns, and does not redraw layer or composite images after changes; its text support is incomplete.
- **[psd-tools](https://psd-tools.readthedocs.io/en/latest/)** (Python, MIT) reads and writes the whole structure, but its compositing is limited and it cannot edit text, shape or smart-object layers.
- **[Krita](https://docs.krita.org/en/general_concepts/file_formats/file_psd.html)** imports and exports raster layers, blend modes, styles, vector shapes, text, groups and masks; its manual says full fidelity is not achievable.

### Measuring compatibility

1. **Corpus.** Small documents, each exercising one feature, plus a few realistic ones, each with a clear license ([0008](decisions/0008-test-documents.md)). Files from programs that write a composite carry their own expected result.
2. **Render test.** Open, composite, compare with the embedded composite; report the largest channel difference and a perceptual difference, against thresholds per feature (one level for blend modes, looser for effects and text).
3. **Round-trip test.** Open and save without edits; every block is byte-identical or on the regenerated list.
4. **Edit round-trip.** Change one property, save, reopen: the change is there and nothing else changed.
5. **Cross-check.** Open Photolith's output in other editors and record whether each feature is still live there.
6. **Results.** One row per feature with the tier reached, kept with the corpus.

The corpus also settles everything marked **[U]**, including the open points of blending listed in the pixel engine's design.

## 4. Risks

| Risk | Answer |
|---|---|
| Text laid out again differs from the original | Keep the raster rendition until the text is edited; then lay it out, regenerate the rendition, and warn that line breaks may move |
| A written text block is rejected or misread by other programs | Write the minimum key set seen in real files; check in other editors; keep the original engine data when only non-text properties changed |
| Missing fonts | Preserve everything, show the rendition, flag the layer, offer substitution only on edit |
| Undocumented or newer blocks | Rule 1; the corpus grows with every compatibility report |
| Effects and adjustments rendering slightly differently | Tolerances per feature, and published results so users know what to expect |
| Huge files | Decode and encode by tile; never hold a whole decoded channel in memory |
| Hostile files | Rule 4 |
