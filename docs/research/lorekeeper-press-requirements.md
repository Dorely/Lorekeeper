# Lorekeeper Press requirements and evidence matrix

Last reviewed: 2026-08-27

## Scope

The [independent engine tests](../../Lorekeeper.Press/engine/tests/standalone.rs)
own neutral job acceptance, resource isolation, cancellation, atomic output
and raw PDF checks. Engine unit cases also check invalid PDF structures and
font behavior. The [adapter suite](../../Lorekeeper.Press/tests/conformance_v12.rs)
owns book conventions, product admission, cover calculations, packaging and
the two archived paperback examples. The [Phase 2 record](../decisions/0005-independent-press.md)
separates the technical output checks from publication claims.

The Lorekeeper Press 2.4.0 adapter targets English/Latin, left-to-right paperback and
hardcover interiors, product-specific cover surfaces, and tagged Digital PDF
books with front cover page one. Physical print jobs resolve through the
checked-in registry `2026.10.1`; digital output uses
`generic-digital-pdf-v1`. The application does not require a separate PDF
converter or preflight product.

KDP's current [front-matter guidance](https://kdp.amazon.com/en_US/help/topic/GDDYZG2C7RVF5N9J)
describes a conventional title-before-copyright order and right/left placement,
while KDP separately states that a [copyright page is not required](https://kdp.amazon.com/en_US/help/topic/G200672400).
These conventions are non-blocking recommendations: Lorekeeper preserves the
author's explicit inclusion, order, and starting side. Ingram's current
[file-creation guide](https://www.ingramspark.com/hubfs/downloads/file-creation-guide.pdf)
defines PDF, geometry, single-page, and manufacturing constraints but does not
mandate title/copyright presence or sequence. A real two-leaf facing spread still
begins on a verso leaf because both rendered leaves must share one opening.

These profiles establish the durable taxonomy used by the application:
Generic profiles provide configurable output without a named-vendor claim,
while Specific products are built-in, versioned contracts for a named vendor,
binding construction, print process, exact paper stock/weight, trim,
cover mode, artifact set, and geometry. KDP paperback/hardcover, Ingram
paperback, duplex, case, cloth, and jacket constructions, B&N Press 6 × 9
products, and Lulu paperback and casewrap hardcover are the current
Specific print-artifact profiles. Additional vendors require new reviewed registry
entries; they are never aliases for a neighboring stock or unverified geometry.

“Lorekeeper validated” means the artifact passed the renderer's scoped
post-write rules and the corresponding independently implemented test fixture.
It does not mean a retailer accepted an upload.

Canonical fixtures are requirements inputs, not snapshots of renderer output.
After the in-flow illustration test exposed that the initial full-model fixture
omitted the protocol's anchor position, alignment, and page-break fields, those
fields were added explicitly as a requirements correction. No conformance
assertion was removed or relaxed.

The case `document_styles_and_leading_blank_lines_survive_pdf_encoding`
checks supplied type, empty paragraphs, spaces at line edges, hard breaks and
the PDF text matrices. The case `print_full_bleed_uses_vendor_leaf_and_trim_boxes`
compares the resolved sheet offset, trim box, text and image transforms
with the print PDF. See the [comparison](../evidence/interactive-typesetting.md)
for the separate screen and print boundaries.

## Requirements matrix

| Area | Required behavior | Evidence boundary |
|---|---|---|
| Protocol | Version 15; absolute job root; BOM-free UTF-8 app requests with compatible BOM parsing; job-bound terminal responses and bounded job-bound progress sidecar; staged request; declared relative image/font assets; resolved print-artifact profile with registry version/hash; explicit cover surfaces for artifact renders; hashes, sizes, dimensions/rights where applicable, limits, explicit publication/reading-copy purpose, anchored publication sections, full glyph-evidence, compact browser-preview traces, and coverless pagination-only traces, structured layout response, and diagnostics; browser preview, pagination-only layout, and Core reading-copy output report unfinished accessibility decisions as warnings while publication artifact rendering rejects them | Black-box CLI adversarial fixtures, including BOM compatibility, artifact-profile/progress identity, deterministic page-paint responses, publication-section ordering, pending-accessibility preview/pagination/reading-copy/publication separation, reading-purpose profile containment, compact-trace payload assertions, pagination-only final-count/no-page-payload assertions, and parsed-rejection identity assertions |
| Rich manuscript output | Semantic citation runs, ordered/unordered nested lists, reference-aware footnote reservation within 40% of usable body height, explicit continuation, fitting note artwork, named unplaceable-content rejection, one final Endnotes section before bibliography, and distinct repeated Designed Page occurrences without changing stored range offsets | Protocol-v15 headless layout and raw-PDF regressions for long notes, styled table references, artwork fit/rejection, repeated page notes, list ordinals, and final back-matter ordering |
| Containment | Reject traversal, absolute asset paths, symlinks/reparse points, undeclared files, corrupt/changed assets, pre-existing output, unsupported formats, and unsupported scripts | Test-owned filesystem fixtures; no production validator calls |
| Atomicity | Cancellation before or during rendering and any failure leave no promoted artifact; existing output is never overwritten | Process tests, staging observation, and sentinel bytes |
| Determinism | Identical semantic input, settings, assets, fonts, profile, and renderer produce byte-identical PDFs and hashes | Two independent job roots compared byte for byte |
| Typography | Versioned shared defaults for body, heading levels 1-6, quotations, lists, scene breaks, captions, overlays, and inline marks; bundled OFL Lora/Nunito/Roboto Mono plus declared rights-confirmed project TTF and TrueType/CFF OTF; OpenType shaping with emitted advances/offsets; paragraph/character/object styles; role-derived built-in defaults; explicit-false direct precedence; semantic inline marks; glyph coverage and embedding-right failure; subset embedding; shaped widths and ToUnicode, including multi-codepoint ligatures | Deterministic CLI layout trace plus role/default, quotation color/rule, caption color/overlay, direct-false, mixed-run/custom-font assertions and raw font dictionaries, descendant descriptors, streams, CMaps, paint operations, and selectable text parsed with test-only `lopdf` |
| Line layout | Unicode line opportunities, English hyphenation, bounded overflow, widow/orphan minima, full-measure inter-word spacing on justified non-final lines, named and sparse alignment/whole/right/first-line/hanging indent and spacing/pagination settings with direct-override precedence, caption indents constrained within the image measure, page-setup size/leading for body and quotation text, total quotation text inset with contained rule/gap, a rule segment per occupied page, and deterministic line positions | Intermediate layout unit fixtures, styled-caption and multi-page quotation browser-preview traces, protocol-v9 page-paint responses, plus extracted PDF content |
| Pagination | Configurable publication-section next/recto/verso starts, next-page or recto chapter starts, final-artifact parity that counts a Digital PDF cover, verso-starting physical spreads, intentional blanks only when the selected parity policy requires them, running heads, page numbers, bounded/wrapped multi-page TOC convergence, stable chapter/block page maps, and page limit | Configured front-matter order/side fixtures, facing-spread parity, two-short-chapter Digital PDF fixtures with the policy off and on, long-title/long-TOC glyph-bound fixtures, forced nonconvergence, narrow pages, long prose, and repeated renders |
| Publication model | Fixed Core act/chapter order; author-controlled system-front-matter inclusion, order, and starting side; advisory KDP/common-design diagnostics; anchored publication sections with semantic text, flowing Figures, shared muted/overlay caption treatments with top-to-bottom wrapped-line order, exact-geometry Designed Pages/spreads, globally numbered acts/chapters, structured cover scenes, and Digital PDF page overrides | Canonical full-model request, configured nonstandard front-matter preservation, linked recommendation diagnostics, layout traces, section-anchor/order/dynamic-contents assertions, caption color/background/paint-order/wrapped-order, flow/page-box assertions, semantic page maps, and structured-object evidence |
| Images | Single-pass hash-validated arbitrary-aspect PNG/JPEG decoding, retained source alpha through print display-list composition, precomposition of transparent/translucent image frames into immediately lower opaque artwork before PDF serialization, substrate fallback when no lower raster exists, B&W conversion, color-cover independence, flow/wrap (caption-inclusive wrap bands, a relative quarter-measure wrap-side rule shared with the editor, and band clearance for following non-wrapping content), proportional contain-or-cover, explicit stretching, crop-position/bleed geometry, page-edge clipping for frames that extend beyond a surface, effective-DPI evidence, facing-spread splitting, and deterministic serialization that embeds RGB/gray rasters as quality-90 4:4:4 baseline JPEG only when smaller than lossless Flate while CMYK rasters stay lossless | Image XObjects and decoded samples, including RGBA-over-artwork fixtures and a photographic DCTDecode PSNR fixture; page maps, transformations, clipping paths, boxes, hashes, and color spaces parsed independently |
| Composition | Text, image, rectangle, ellipse, line, resolved group transforms/visibility/opacity/z-order, layer/style behavior, clockwise-positive editor rotation with bottom-up PDF coordinate conversion, alignment, vertical alignment, letter spacing, backgrounds, shadows, logical reading order, vector shapes, selectable text, empty optional bound fields, strict invalid-range/overflow failure, and no C#/Skia page rasterization | Layout traces, range-resolution unit evidence, and raw PDF text/path/image operations and rotation matrices |
| Physical products | Exact submitted/normalized/reported page counts, supported process/paper-thickness/trim/construction/upload-topology combinations, fixed-point geometry, and fail-closed registry version/hash matching. KDP paperback uses published stock formulas; KDP hardcover and every Ingram stock use complete frozen even-page calculator tables; B&N uses generator-calibrated rounded formulas and profile-owned panel geometry. Generic (other-printer) profiles use `UserDefined` spines: Press requires the release's user-entered paper thickness per page (plus optional spine allowance) and, for hardcover, case wrap (plus optional hinge), rejects missing or out-of-range values, and rejects dimensions sent to named-vendor profiles. | Registry coverage assertions, boundary/representative golden measurements, B&N generator-sample assertions, absence-of-fallback negatives, Generic paperback and case-wrap width goldens from entered dimensions, and missing/out-of-range/misapplied printer-dimension negatives |
| B&N | PDF/A-1b interior and cover output; vendor-overlay barcode reserve; Personal use SKU or For sale ISBN behavior; connected full-wrap authoring with measured full-wrap output or derived front/back panel files; no spine copy at 50 pages or fewer | Exact artifact-role/count and manifest assertions, generator-sample rounded-caliper checks, project-use/identifier combinations, separate-panel crops, and narrow-spine rejection |
| Lulu | PDF 1.7 interior and full-wrap cover output with embedded fonts and flattened transparency; always single integrated back-spine-front `FullWrapMeasured` covers; Personal use without ISBN or barcode and For sale with a user-supplied ISBN-13 and Lorekeeper-generated EAN-13 barcode; paperback pages/444 + 0.06 spine formula and banded hardcover frozen lookup; no spine text below 100 pages; no print-setup manifest | Registry frozen-table completeness assertions, spine spot checks, project-use/identifier combinations, and barcode-mode combination fixtures |
| Covers | Structured front-only digital and product-derived print scenes; perfect-bound outside/inside, case-wrap, dust-jacket, and Digital Cloth surfaces; trim/bleed/safe/fold/hinge/wrap/flap regions; canonical copy bindings; barcode reserve; and valid EAN-13 bars | Raw geometry inspection; exact artifact-role/count assertions; two-page duplex order and inside-spine no-ink negatives; case/jacket/cloth fixtures |
| KDP | PDF 1.7, embedded fonts, ToUnicode, correct page tree/boxes, no encryption, immutable interior and required paperback/case-laminate cover | Raw object and stream inspection plus exact paperback/hardcover product geometry |
| Ingram | PDF 1.3; PDF/X-1a:2001 identification; embedded registered CMYK output intent; CMYK/gray only; no transparency, actions, annotations, or encryption; embedded fonts; maximum 240% total ink; exact simplex/duplex/case/jacket/cloth artifacts | Raw object/resource/content inspection plus deliberate RGB/structure/ink negatives and product-specific artifact fixtures |
| Digital PDF | One PDF with front cover page one; PDF 1.7; uniform geometry unless overrides are explicitly enabled; bookmarks, internal TOC links, metadata, selectable text, document language, structure/parent trees, MCIDs, logical block grouping, list parents, Figure/Caption nesting, H1-H6 semantic roles, alt text, decorative artifacts, and logical reading order. Private Core reading copies may temporarily artifact unresolved images and retain warnings; publication outputs remain strict. | Raw catalog, page-tree, annotation, marked-content, H4-H6 structure-tree, and page-box inspection; reading-copy warning/publication rejection fixtures; no formal PDF/UA claim |
| Object opacity | Digital PDF preserves scene-object opacity through bounded graphics states. Transparency-flattened print profiles precompose transparent or translucent image frames into immediately lower opaque artwork before PDF serialization. KDP PDF 1.7 and Ingram PDF/X-1a also omit fully transparent backing paint, deterministically composite supported translucent backing shapes and decorative text shadows into immediately lower page artwork while retaining selectable opaque semantic text, and flatten remaining non-overlapping opacity against the page substrate. PDF/X-1a rejects overlapping semantic text or vector effects that cannot be precomposed without changing their meaning. | Display-list order and graphics-state operators are parsed for Digital PDF; conformance verifies RGBA image-over-artwork samples, baked backing shapes and glyph-outline shadows, retained semantic text, absence of transparency in KDP/PDF-X artifacts, and fail-closed overlapping semantic-text opacity. |
| Post-write validation | Reparse candidates independently from the writer and reject mismatched version, boxes, fonts, CMaps, color, output intent, actions, annotations, security, or transparency | Production `lopdf` inspector challenged by malformed fixtures |
| Packaging | Rust 1.97.1; exact `Cargo.lock`; approved license-expression allowlist; native executable, approved font faces/profile, asset-inclusive notices/SBOM, and exact hash manifest only | Locked Debug/Release build and license audit plus the native release matrix |
| Application | Current render states are NotGenerated, Rendering, Invalid, Validated, Stale, and Legacy; renderer/profile upgrades invalidate prior readiness; immutable downloads; database-scoped cross-process guarded backup/journal/recovery cutover; package provenance | Fully populated whole-database migration/hash/image-byte fixtures cover only the cutover and data-preservation boundary; state, endpoint, packaging, and C#-to-Rust integration behavior require build/static/manual verification |
| Assistant | Dynamic renderer capabilities, complete configuration/render/preflight/package tools, structured refresh notices, and truthful scoped claims | Manual prompt and tool-catalog inspection |

## Dependencies and distribution

The production crate exact-pins `pdf-writer 0.15.0`, `harfrust 0.12.0`,
`skrifa 0.42.1` for glyph outlines used by deterministic shadow precomposition,
`subsetter 0.2.6`, `unicode-linebreak 0.1.5`, `unicode-segmentation 1.13.3`,
English-only `hypher 0.1.7`, `moxcms 0.9.0`, `png 0.18.1`,
`zune-jpeg 0.5.15`, `zune-core 0.5.1`, `jpeg-encoder 0.7.1` (IJG-acknowledged
encoder, `std` feature only so output is CPU-independent), `flate2 1.1.9`,
`serde 1.0.229`, `serde_json 1.0.151`, and `sha2 0.11.0`. `lopdf 0.44.0`
is isolated to post-write inspection. The build audits the complete transitive
graph rather than assuming direct licenses cover it.

The regular, italic, bold, and bold-italic faces of Lora, Nunito, and Roboto
Mono are distributed under the SIL Open Font License.
CGATS21 CRPC1 is the registered 240% TAC profile; its source and redistribution
conditions are shipped beside the profile. The runtime notice includes the
English hyphenation component's pattern-license notice as well as crate license
files. The generated SBOM fingerprints both the complete Cargo graph and every
bundled font/profile asset. An unknown license expression fails the build;
there is no bypass flag.

## Security model

The runtime manifest is an integrity and provisioning boundary, not a defense
against a user who can replace the application and its manifest together. The
renderer has no network loader and no general document-language execution. The
app normalizes project images into staged PNGs and passes no source filesystem
paths. The renderer accepts no undeclared file and inherits no `PATH`.

## Known 2.1 limitations and future phases

- Multilingual typography: add script/direction segmentation, tested fallback
  chains, language-specific line breaking and dictionaries, and complex-script
  fixtures before enabling another locale.
- Vector art and advanced paths: add contained SVG parsing/editing with resource
  and complexity limits; never execute scripts or resolve external references.
- Advanced print color: add spot colors and PDF/X-4 as new versioned profiles,
  preserving PDF/X-1a and adding explicit overprint rules.
- Accessibility certification: retain the implemented tagged structure, reading
  order, artifact tags, language, roles, and alt-text associations while adding
  an independent formal PDF/UA validator/evidence profile. No PDF/UA claim is
  made today.
- Composition productivity: add master pages/templates, linked text frames,
  baseline/column grids, alignment/distribution, advanced effects, and manual
  page intervention without changing semantic ownership.
- Manual page intervention: add stable page/column breaks and keep controls that
  remain edition-scoped, revisioned, assistant-accessible, and comparable.
- Additional physical vendors and bindings: add only reviewed registry products
  with complete availability, artifact, calculator evidence, and conformance
  fixtures. Generic print remains a destination label but preparation must fail
  closed until an application-owned geometry profile supports the construction.
- Standalone extraction: move `Lorekeeper.Press` only after its protocol,
  fixtures, licenses, release matrix, and deterministic build remain independently
  versioned without weakening the app's integrity checks.
