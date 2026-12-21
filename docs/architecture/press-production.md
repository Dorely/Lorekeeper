# Press production architecture

## When to read

Read this chapter when a change touches the owned native renderer, protocol v15,
render requests, deterministic pagination or shaping, Press runtime packaging,
print-artifact profile registry entries, stock/spine/cover geometry, cover surfaces,
PDF versions/output intent/color/ink/transparency, tagged Digital PDF,
artifact inspection, EPUB structural validation, immutable artifact/package
bytes, renderer integrity, cancellation/atomicity, or publication claims.
Read it with `publishing-model.md` for Core Book, release, section, inheritance,
edition-content, Publish UI, and effective projection rules. Read it with
`composition-media.md` for source image/font staging, scene semantics, canvas
previews, Figures, Designed Pages, page setup, and geometry-bound generation.
Read it with `persistence-migrations-import.md` for durable render/preparation
rows, recovery, lock ownership, artifact hashes, and import/export boundaries.

This chapter defines Lorekeeper’s evidence boundary. A successful renderer
process is not by itself proof of print readiness, vendor compatibility,
accessibility certification, or third-party reader behavior. Claims must name
the exact profile and validation evidence that produced them.

## Scope and ownership

The Rust workspace has two owners. The outer `lorekeeper-press` package
is Lorekeeper's protocol v15 adapter. It accepts the app's historical inputs,
checks vendor descriptors, applies book conventions, resolves physical surfaces
and controls multi-artifact publication. Its checks supplement the managed
publication and geometry services below. In this chapter, references to Press
enforcing book or product rules mean this adapter.

The adapter pins [press-engine 1.2.0](../../Lorekeeper.Press/engine/Cargo.toml).
The engine has no print registry or application dependency. Its
[standalone CLI and library](../../Lorekeeper.Press/engine/README.md) accept
flow job v1. The adapter supplies richer composed pages directly in Rust.
Both share line measurement, page flow, font and image handling, PDF writing
and inspection. The standalone CLI has no role in the app's process launch.
See the [extraction record](../decisions/0005-independent-press.md) for
contract limits, output changes and verification.

Adapter 2.4.0 includes the experimental local command `resolve --job-root <root>`.
It uses the render job's input, validation and whole-book composition through
the final cover and link adjustments. It emits private manuscript data on
stdout. Never log or publish it. The `resolved-book-v1` snapshot contains the
input/version/font key, face hashes, page map, bleed in points and resolved
book and cover pages. It carries the used glyph outlines in 1000-unit y-up
coordinates, declared asset hashes and the book image transforms shared
with PDF drawing. Asset references require the same validated job.
It neither publishes files nor certifies print readiness. Output conversion,
flattening and inspection still happen during render.

The app bundles a release-optimized WebAssembly build of the same adapter
as `press-runtime/editor.wasm`. The local host serves it through the verified
runtime. A [dedicated worker](../../Lorekeeper/wwwroot/js/press-layout-worker.js)
owns the font scope and book. It checks font and image bytes and sends a
raster of the visible page and source coordinates to the client. Each
book sends a given face and glyph outline to its worker once. The worker
retains every received path before the client can discard a superseded
page. Opening a book starts with a fresh worker and outline set. Native
snapshots remain self-contained. The
[canvas renderer](../../Lorekeeper/wwwroot/js/press-draw.js) consumes source
outlines and the same placement matrices as PDF. Read uses the chapter
preview request and retains its selectable browser trace.

The native job and the worker resolve interior leaves in physical order.
The layout stays in bottom-up trim coordinates. Each page records its
physical width, height and `contentOffset` in points. On a sheet with
bleed the bottom offset is the bleed amount. The left offset is also the
bleed amount on even-numbered pages. Resolution extends eligible edge
art before computing image matrices. The PDF writer and canvas translate
all marks once. Hit testing and selection use that same offset. A job
with a `monochrome` interior uses grayscale on the page canvas only.
Selection and caret retain their UI colors. Screen rendering does not
simulate a printer profile or replace final PDF inspection.

Typeset captures a saved Core Book or draft release through the publication
request builder and checks the active revision. This advisory read never
freezes the writer. Each worker processes one change at a time. During a
continuous run of local keyboard edits the client shows completed pages in
order with their own selection, then sends any further changes as one delta
against the last sent document. A change of focus, history, composition or
book context invalidates superseded results. Ordinary text and marks can
replace a contiguous block range.
Changes involving numbering, citations, notes or artwork refresh from the
saved document. Generic serif, sans and mono selections use embedded
faces. A newly requested font outside the captured set requires another
saved book with the matching face data. Reopening Typeset recaptures other
chapters and settings.

For repeated text edits the worker can retain one opaque bitmap of the
lines painted before the caret. Its limit is 4,194,304 pixels. A page
with art or a custom paint sequence gets a full repaint. Reuse requires
exact agreement on density, sheet geometry, line data and positioned
glyphs. The worker draws the remaining lines and folio over this layer
in order, then returns a complete page. It always computes caret stops
from the new layout. The layer is optional. A failed copy falls back to
a full repaint. Read and native PDF output never use this layer.

The [interactive adapter](../../Lorekeeper.Press/src/renderer/interactive.rs)
keeps the resolved style and measured lines for unchanged prose in
one book, font and style context. Measurements follow the source blocks
in chapter order. A replacement clears the affected range even if the
same block IDs return in a different order. An in-place rewrap removes
the previous measurement before checking eligibility. Only a fresh
measurement can take its place. Other positions move with their original
blocks, so the worker need not compare their entire contents on each edit.
It reevaluates vertical gaps, note reservations, widows and orphans.
Wrapped images require fresh measurement.
A single body paragraph can retain its baselines across consecutive pages
of the current chapter. Its cached source ranges must cover the same lines,
its presentation must be unchanged and the affected pages must be free of
images and shapes. The compositor rewraps the paragraph and replaces its
lines together only if their count, sizes and baseline offsets still match.
Other changes rerun book placement. The edited chapter always participates.
An unchanged chapter can supply complete pages when its visible heading
starts a fresh page, its blocks are identified prose with text inlines,
and it has no notes. Any footnote reservation in its new page range forces
normal placement. Reused pages receive current flow IDs, page numbers and
reading order before running heads, labels and destinations are applied.
The worker retains up to two contents layouts, keyed by every chapter
title and start page plus the first body page. Opening a book clears all
reuse state, even if chapter or block IDs repeat.

The worker cannot publish files. Export still requires a fresh,
fenced native render. Closing the view drops the worker and all reuse state.
No project format change or rollback conversion is needed.

The [interactive study](../../tools/typesetting/README.md) is an isolated
consumer. See the [comparison](../evidence/interactive-typesetting.md)
for scope and acceptance limits.

`IPrintArtifactProfileRegistry` and `PrintArtifactProfileRegistry` own the checked-in offline
print-artifact catalog, immutable registry version/hash, internal profile keys,
vendor/interior-process/paper-weight-and-thickness/construction/cover-mode
rules, trim choices, submitted and manufacturing page limits, required
artifacts, and frozen spine evidence. Paper color and finish are absent because
they do not change Lorekeeper's generated bytes or geometry.
Specific artifact profiles are versioned application-owned contracts. Generic artifact profiles
make no named-vendor claim. They fix construction, interior process, bleed, and
page limits, and take spine and case measurements from the printer dimensions
the user enters on the release.
No runtime path contacts a vendor site. The UI exposes direct artifact-affecting
choices after release creation; internal profile identity exists only for
resolution and provenance, not as a user-facing catalog choice.

`IPrintGeometryService` owns submitted, normalized cover-calculation, and
reported production page counts, exact stock/spine calculations, trim, bleed,
safe, hinge, board, wrap, flap, gutter, barcode, and duplex no-ink regions.
The interior layout pass precedes final cover geometry. Constraint-bound cover
objects reflow when geometry changes; free-positioned objects retain their
coordinates and produce actionable compatibility warnings. Page-constrained
crop-to-fill or stretch-to-fill artwork that covered the prior canvas continues
to cover the recalculated canvas instead of retaining a stale absolute wrap size.

`PublicationCoverService`, `PublicationCoverDesign`, and the cover-oriented
publication services own release cover aggregates and artifact-surface scenes.
Core owns the reusable front scene; physical releases project it into the
artifact front panel while retaining profile-owned outside, inside, case,
jacket, cloth, spine, flap, and barcode regions. Canonical title, subtitle,
author, spine, and publication Description remain bindings, not duplicated frame text.
Cover reads and mutations normalize a valid current-schema scene to effective
trim/bleed/page-count geometry before validation. Incomplete copy bindings,
accessibility choices, reading order, and layout placement remain editable
draft state and visible readiness blockers; autosave must not discard them.
Intentional full-surface Page/Front artwork may cross the inset safe area while
remaining bounded by the physical surface. Background artwork may continue
through the barcode placement area; important semantic copy or foreground
content there produces a targeted warning rather than blocking output because
the printer may overlay it. Accessibility, reading order, and image-resolution
rules still apply. Text and ordinary figure placement remain inside their safe
regions. Structured diagnostics retain object IDs only as internal navigation
metadata; publishing UI messages sanitize identifiers at their service/view
boundaries.
Opening a physical-release cover or preparing its artifacts first asks Press for
a compact interior-only pagination result. The resulting page count is bound to
the current pagination fingerprint and renderer version; cover mutations fail
closed when that evidence is missing or stale. The fingerprint contains only
inputs that can affect the interior layout, so printer identity, paper/caliper,
cover construction, project use, identifier mode, cover-submission choices, and
cover artwork do not discard an otherwise current page count. The producing
profile remains recorded as provenance but is not part of pagination validity.
This pass does not create or claim a prepared interior PDF. It establishes the
real page count needed for spine and wrap geometry. Both editor entry and the
background render processor run it before loading or validating physical cover
scenes, so an artifact or renderer-version invalidation never substitutes
minimum-page placeholder geometry during production validation.

`PublicationPressRuntime` owns packaged executable discovery, exact manifest
validation, platform/architecture checks, file hashes, environment isolation,
dynamic `describe`, and renderer readiness. Readiness and `describe` reads sit
on interactive paths such as every print-cover save, so they reuse the last
verified manifest while no runtime file has changed name, size, timestamp, or
attributes; any change or unreadable folder falls back to full hashing, and
starting a render always re-verifies the full inventory. `PublicationRenderService` owns
render queue state, request assembly, image/font staging, native progress,
immutable artifact bytes/hashes, renderer/profile provenance, and block/page
maps. `PublicationRenderWorker` owns recovery/cancellation and
`PublicationRenderProcessor` owns the bounded child process. `PublicationPackageService`
owns final format-specific preflight and deterministic package assembly, consuming
validated evidence rather than silently rerunning a different validation path.
Physical preparation is an ordered Interior-then-Cover pipeline. It reuses each
scope independently, reports the reused/regenerated phase as job progress
rather than as production notes, and packages one
validated Interior job with a complete cover set from one validated Cover job.
Production cover requests fail closed when that current Interior evidence and
trusted page count are absent; a cover fingerprint depends on page count rather
than interior artifact identity, so an unchanged count permits cover reuse.
Managed request assembly resolves every cover text template against the
effective Core/release title, subtitle, author, spine text, and Description before
protocol serialization. Press therefore receives concrete selectable text and
does not own application metadata-token semantics.

The native `Lorekeeper.Press` project owns protocol v15, shaping, pagination,
PDF serialization, color/asset normalization, and post-write inspection.
The application may request a compact browser layout trace and rasterize it for
preview, but Press remains the pagination and typesetting authority. App-owned
preview surfaces do not delegate layout to a browser-native PDF viewer.

### Current M5A rich-layout contract

Press receives the canonical recursive table/note projection and retains stable
semantic identities in page maps. Protocol v15 carries formatted citation runs,
resolved list ordinals and nesting, and generated citation back matter. Table
cells retain inline formatting and note-reference identities. Runtime manifest admission, request
and response validation, and packaging require the same current protocol.
It repeats contiguous leading table headers after a break and does not split a
normal row. A row taller than a page splits only at semantic block boundaries,
never through a row-span group; an unplaceable atomic group reports
`UnplaceableTableRowGroup`. Each cell wraps to its measured column width (the
column weights share the body width less one body-size gutter between columns)
and sits at its column on the row's shared baselines.

Footnotes reserve space before body flow through a bounded pagination pass.
The region occupies no more than 40% of the usable body area, retains at least
two note lines with the reference where possible, and labels continuations.
Reference constraints apply to paragraph lines, table row groups, and figure
captions. Styled text and fitting note artwork retain their semantic output;
oversized atomic content reports `UnplaceableFootnoteContent`, and failure to
stabilize within the pass limit reports `PRESS_FOOTNOTE_NONCONVERGENT`.
Designed Pages retain their composition and use available space below artwork;
when that space is insufficient, note content flows onto following eligible
pages. Repeated placements have separate note identities and backlinks.
Endnotes form one final section grouped by top-level document, with authored
notes and citations labelled separately when both occur, followed by the
nonempty bibliography. Numbering restarts independently for each chapter or
publication section. Frame ranges continue to use stored text offsets, with
zero-width reference atoms owned once at range boundaries.

## Current architecture and invariants

Every Press request stages `input/request.json`, declared PNG/JPEG assets, and
approved project TTF/OTF fonts under a bounded job root. Declarations carry
media type, byte length, dimensions where applicable, rights state, and
SHA-256. Print requests carry an artifact-profile descriptor, registry version/hash,
submitted/normalized/reported page counts, and explicit cover-surface scenes.
Press rejects descriptors that differ from the packaged registry. Unsupported
Generic print profiles use a `UserDefined` spine model: spine width is the
normalized even page count times the user's paper thickness per page plus an
optional spine allowance, and a Generic case wrap adds the user's wrap and
hinge to each edge. Press fails closed with `PRESS_PRINTER_DIMENSIONS_REQUIRED`
or `PRESS_PRINTER_DIMENSIONS_INVALID` when they are missing or out of range, and
named-vendor profiles reject printer dimensions. KDP paperback uses the published
paper-thickness formula; KDP hardcover and Ingram profiles require an exact frozen
calculator measurement for normalized even page count. B&N profiles own calibrated,
rounded page-count formulas and construction-specific panel geometry derived from the
official B&N cover generator. Imported printer templates and Lorekeeper-estimated
calipers are not permitted; Generic geometry comes only from the release's entered
dimensions.

Requests explicitly identify `outputPurpose` as `publication` or
`reading-copy`, `renderScope` as `book`, `interior`, or `cover`, and `renderMode`
as `production` or `preview`. Reading-copy output is accepted only by the generic
Digital PDF profile used by Core Book and cannot weaken a publication profile.
Physical production uses independent Interior and Cover requests; a Cover
request carries the trusted validated interior page count and emits only its
required cover artifact set. Book remains the inseparable Core/Digital PDF
scope. Preview is cover-only, returns validated transient PDFs plus warning
diagnostics without production evidence, and never establishes artifact claims.
That protocol mode is a renderer conformance surface, not the interactive cover
editor path; the editor uses the in-process composition raster described in
[Composition and media](composition-media.md) so visual review never starts Press.
Terminal responses echo protocol version and job identity. If malformed input
prevents the body from being decoded and no identity can be recovered, the
application preserves the Press diagnostic rather than inventing an identity
mismatch. Protocol JSON is BOM-free UTF-8; the renderer tolerates an optional
UTF-8 BOM for compatibility. Redirected stdout/stderr are decoded as UTF-8 on
all platforms.

The renderer rejects absolute paths, traversal, links/reparse points,
undeclared or changed bytes, corrupt assets, restricted/unsupported fonts,
existing output, and cancellation before promotion. It creates a fresh
staging directory, validates every PDF independently, and atomically renames
only after all checks succeed. Within its own staging directory it never
overwrites previous output; superseded publication jobs are pruned at the
application level instead, as described below. Declared
rasters are decoded and structurally validated once; validated pixels are
reused only by interior or cover surfaces that reference them. Shared color
transforms are reused when interior and cover intent match.

Publication render output is retained latest-only per edition and scope. When a
render job completes successfully, every other terminal (non-Queued/Rendering)
job in the same project/edition/scope group is deleted, and its artifacts, page
maps, and evidence disappear through the owning cascades. The new artifact set
is committed before older jobs are pruned, so there is never a window without a
usable artifact, and queued or rendering jobs are never touched. Startup
recovery applies the same prune, keeping the newest artifact-bearing terminal
job per group; the one-time historical prune was performed by the applied
`PruneSupersededPublicationRenderJobs` migration, which is immutable applied
history and not an active code path. Startup also sweeps stale temporary Press
directories under `%TEMP%\Lorekeeper`: `press-jobs` directories not owned by a
queued or rendering job are deleted immediately, while `press-previews` and
`version-history` directories older than 24 hours are removed behind a guard
against racing live operations.

Press protocol v15 owns deterministic layout, English/Latin shaping and glyph
diagnostics, custom TTF/OTF staging and embedding, subsetting and ToUnicode
maps, bounded pagination, headings/TOC, stable block/page maps, inline
typography, sparse paragraph presentation, flowing Figures, crop positioning,
bleed, captions, structured Designed Pages and cover scenes, reusable styles,
vector shapes, reading order, page-size overrides for eligible Digital PDFs,
full-wrap geometry, EAN-13 bars, and PDF serialization. Structured text
remains selectable text rather than a rasterized page image.
Scope-specific staging, containment, cancellation, inspection, and atomic
promotion retain the same limits as complete rendering. Interior scope does not
load or validate cover content. Cover scope does not paginate the manuscript and
uses only declared cover assets/fonts plus its trusted page-count dependency.
The [editor stylesheet](../../Lorekeeper/Fonts/manuscript-typography-v2.json)
belongs to Lorekeeper. [TypographyDefaultsService](../../Lorekeeper/Fonts/TypographyDefaultsService.cs)
applies effective page settings and supplies the same typed rules to the
editor and to `document.typography` in book, pagination and chapter requests.
The app requires the `documentTypography` capability. This additive v15 field
is scoped to one composition, including all footnote passes. Malformed
sheets and inconsistent body metrics fail before placement. For older jobs
without the field, the adapter reads the embedded compatibility sheet and
the job's trim settings. The independent engine has no Lorekeeper stylesheet.
The versioned rules include bundled family aliases and default
metrics for body text, heading levels 1-6, captions, lists, scene breaks, and
inline marks. Version 2 also owns inset-quotation text/rule colors and rule/gap
geometry plus ordinary and overlay-caption paint. Page setup supplies the
effective body size and leading for body and quotation text; named styles and
direct manuscript presentation remain sparse overrides, with direct explicit
`false` values able to disable inherited italic and small caps. Figure-caption
paragraph indents constrain the caption measure without moving its image. A role selector
such as `chapter-heading` or `block-quote` receives the same built-in visual
defaults regardless of its semantic block type. Paragraph styles on Figures
apply to their captions.

Inset-quotation left indent is the total text inset. Press places the rule and
gap within that measure, emits a rule segment on each occupied page, retains
selectable quotation text, and exposes both authored colors in the layout
trace. Overlay captions paint their shared translucent backing above the image
and below selectable caption text; wrapped overlay lines retain top-to-bottom
reading order on flowing and dedicated Figures. Browser-preview traces carry the
Press-resolved face, color, run language, line language,
artifact/light-text state, semantic decoration IDs, paint order, and a
face-metric baseline offset so Read reproduces the authoritative layout without
reconstructing typography from browser defaults.
Empty chapter paragraphs and empty lines between hard breaks participate
in flow with the actual style, baseline and zero-length source range. They
need no replacement character, artificial glyph or PDF text alternative.
This can move subsequent pages and affect cover dimensions. Existing
artifacts remain immutable. Regenerate together under the current renderer
version when preparing new output. For rollback use the complete previous
application and runtime pair. No manuscript conversion is required.
Block spacing collapses across adjacent semantic blocks. A flowing Figure's
declared after-spacing participates in that same baseline calculation so the
following prose enters and remains within the active float exclusion region.
A wrapped flowing Figure reserves one band from its top through its image,
caption, and after-spacing. Prose whose line box meets that band wraps on the
requested side and returns to the full measure only once its ascent clears the
band, so it never runs over the caption. Wrapping applies only when the
requested side holds at least a quarter of the text measure; otherwise the
Figure reserves its band like an unwrapped Figure and the trace reports no
wrap. That share, the wrap gutter, the minimum Figure width, and the flowing
and dedicated frame height caps live in the `figure` section of the shared
typography defaults, relative to the text area, so the editor reaches the same
decisions at its own line width. Full-width and full-bleed placements use the
whole measure in chapters, publication sections, and notes. Content that cannot
share the band, such as a later Figure, a table, or an indented style without a
readable side measure, starts below it, and a detached caption keeps following
flow below itself. A Figure's fit check and placement use the same flow cursor.

Physical print profiles differ deliberately. KDP and Generic artifact profiles
emit PDF 1.7 and extend page-edge art through the vendor bleed box while the
authored scene remains trim-sized. Ingram emits PDF 1.3 with PDF/X-1a:2001
identification, the registered CGATS21 CRPC1 CMYK output intent, CMYK/gray-only
resources, flattened raster alpha, non-overlapping scene opacity, no
transparent PDF objects, embedded fonts, no encryption/annotations/actions,
and a 240% total-ink ceiling. The separate production `lopdf` pass reparses
completed bytes before atomic promotion. An independent black-box harness
parses raw PDF objects without calling the production validator.
Text, manuscript-decoration vectors, and images follow the selected interior
color space; a black-and-white job converts quotation-rule and caption tones to
gray while preserving color-cover independence.

Flowing manuscript and composition text distribute the complete residual line
width as inter-word spacing for justified soft-wrapped non-final lines. This
keeps exported composition text consistent with the editor surface while using
the same full-measure rule for manuscript typography. Final lines and explicit
hard-break paragraph endings remain ragged. A positive first-line indent
shortens the opening line's measure for both wrapping and justification, so
that line ends on the same right edge as the rest of the paragraph instead of
overrunning it by the indent. When a block is rewrapped after its opening
lines, a hyphen the source carries at the break stays on the earlier line;
only a hyphen inserted by hyphenation is absent from the remaining text. Composition text uses the scene's
Start, Center, End, or Justify alignment and applies identical spacing to
text-shadow and foreground paint in the layout trace and PDF.

B&N `bn-print-pdfa1b-v1` emits PDF 1.4 with PDF/A-1b identification, embedded
fonts, output intent, flattened transparency, and profile-calculated page boxes.
Authoring always remains one connected `[BACK][SPINE][FRONT]` scene, with
construction-owned flap space retained around those regions when applicable.
`FullWrapMeasured` produces one calculated full-wrap cover PDF including the spine.
`SeparatePanelsVendorSpine` crops that connected scene into front and back PDFs
and records the spine as vendor-generated; it never creates a separate spine
artifact. This matches B&N's documented template ZIP topology: the separate
front/back templates omit a spine, while the full template includes the
precisely measured spine ([B&N Cover Template Tool FAQs](https://help-press.barnesandnoble.com/hc/en-us/articles/5358927293211-Cover-Template-Tool-FAQs)).
B&N requires exact dimensions and embedded fonts and recommends PDF/A-1b
([B&N cover/interior acceptance guidance](https://help-press.barnesandnoble.com/hc/en-us/articles/5359031189787-Cover-Interior-Not-Accepted)).
Uploaded covers reserve the bottom-right barcode area and use `VendorOverlay`,
because B&N adds the applicable SKU or ISBN barcode
([B&N ISBN FAQs](https://help-press.barnesandnoble.com/hc/en-us/articles/5358254743963-ISBN-FAQs)).

Lulu `lulu-print-v1` emits PDF 1.7 with embedded fonts and flattened
transparency. Covers are always one integrated back-spine-front full wrap
produced through `FullWrapMeasured`; Lulu has no separate-panel submission mode.
Paperback spines use the published pages/444 + 0.06 inch formula and hardcover
casewrap spines use a frozen lookup expanded from Lulu's banded table for every
even page count in range. Spine text is only allowed at 100 pages or more so one
rule covers both the print network and Global Distribution. Personal-use
releases require no ISBN and ship without a barcode; for-sale releases use a
user-supplied ISBN-13 with an EAN-13 barcode generated in the reserved
bottom-right area. Registry version `2026.09.3` additionally freezes Lulu's
0.5-inch text-safety inset and 3.622-by-1.26-inch barcode reserve positioned
0.5 inch from the back-cover trim; Press fails closed when request geometry
differs from that bundled profile. No `print-setup.json` is produced for Lulu. See
[docs/research/lulu-print-requirements.md](../research/lulu-print-requirements.md).

Composition opacity rules preserve Digital PDF appearance with bounded
graphics states. KDP PDF 1.7 omits fully transparent backing paint and
deterministically composites translucent backing shapes where safe while
retaining selectable opaque text. Ingram PDF/X-1a flattens opacity against the
page or cover substrate. A translucent object overlapping lower page art is
rejected with exact object IDs when flattening would change appearance or
rasterize semantic text/vector content. For transparency-flattened print
profiles, decoded raster alpha and image-frame opacity remain separate until
the display list is complete. A transparent or translucent image immediately
above opaque lower artwork is deterministically precomposed into that artwork
before PDF serialization; only an image without eligible lower artwork is
flattened against the page or cover substrate. This keeps transparent PNG
icons and overlays from acquiring a white matte.

Image XObjects are encoded after that flattening, so the encoding choice never
depends on source alpha (generated art can carry incidental near-opaque alpha).
Each PDF embeds only the rasters its own pages paint: the job-wide image map
also holds other artifacts' images, and every flattening step leaves its lower
artwork and baked overlay behind, so serializing the whole map would ship each
cover-art intermediate and the interior's art inside the cover. Painted rasters
with identical samples share one XObject, and page content streams are Flate
compressed. Each RGB or gray raster is serialized at its placed resolution as
a baseline JPEG at quality 90 with 4:4:4 sampling when that stream is smaller
than the lossless Flate stream, and as Flate otherwise; photographic page art
therefore stays visually lossless (about 47 dB PSNR on generated 5100x3300
spreads) at roughly one ninth of the Flate size, while flat graphics stay
exact. CMYK rasters always stay Flate so PDF/X-1a total-ink inspection reads
the exact rendered separations. This keeps full-bleed illustrated books inside
the 256 MB artifact envelope that `PublicationRenderService` accepts.

Composition rotation remains clockwise-positive in the editor, Skia previews,
layout traces, and persisted scenes. The PDF writer negates that angle only
when crossing into PDF's bottom-up page coordinate system, so the final visual
direction matches the canvas without changing the shared scene contract.
Cover text alignment, vertical alignment, shadow, and image-fit values are
normalized at the protocol boundary so canonical or camel-case enum JSON
produces the same centered rotation origin and advance geometry as the editor.

Digital PDF jobs produce one immutable Book PDF whose front cover is page one,
followed by publication sections and manuscript content. Tagged structure,
bookmarks, links, document language, logical reading order, heading levels 1-6,
paragraphs, lists, Figures/Captions, alt text, and decorative artifacts are
mandatory output. Lorekeeper reports implemented tagged output within its
declared boundary; it does not claim formal PDF/UA certification. Digital
covers reject print-only barcode modes, and physical cover surfaces cannot be
silently reused across product constructions.

Chapter starts use the next available page by default and therefore introduce
no parity blanks. When the effective Core/release right-hand policy is enabled,
Press inserts only the blanks needed for recto chapter openings. Parity is based
on final artifact page numbers: a Digital PDF front cover counts as page one,
while coverless chapter layout traces have no synthetic leading-page offset.
Every deliberately inserted interior blank remains in the active Roman or Arabic
folio sequence and paints its page number; only covers and the intentionally
suppressed opening interior folio omit that label.

The application requests the full glyph-evidence `layout` trace for
conformance and `layoutTraceMode: browser-preview` for bounded chapter Read or
assistant page images. It uses `layoutTraceMode: pagination` for the compact,
coverless final interior page count required before print-cover authoring; that
response omits the page-paint array and is not an artifact. The browser trace
retains paint order and typographic runs but omits unused glyph arrays. Authoring traces may render unresolved
image accessibility as warnings and clip text at an authored frame; Core
reading-copy and publication renders retain strict overflow validation. A
composition text frame overflows when its line boxes, less the leading after the
last line, exceed the frame height; preview clipping hides exactly those lines,
and the application's canvas preview applies the same rule.
Publication renders reject meaningful images until alternative text or an
explicit decorative decision is present. Core reading copies may retain an
unresolved image as a warning-bearing private artifact so tagged reading order
remains structurally valid. The application resolves cover scene bindings and
inline tokens to the effective title, subtitle, author, spine, and Description
before Press, hiding a frame whose binding resolves to empty; Press likewise
omits a canonical binding or valid semantic content reference that resolves to
empty without creating a text frame, while a visible frame with neither text
nor reference remains a hard layout error. Effective DPI is never a cover,
Designed Page, or Press diagnostic: publication preparation upscales placed
rasters to the edition DPI before rendering, and Press reports per-image and
minimum effective DPI only as artifact evidence.

Press owns immutable artifact evidence. `PublicationRenderService` persists
edition/Core target, status, bytes, length, SHA-256, source fingerprint,
renderer/profile provenance, diagnostics, and stable block/page mappings.
Chapter page maps preserve opaque manuscript block IDs as strings, including
non-GUID IDs; only chapter ownership is GUID-based. Press maps every chapter
block, including empty paragraphs, to the page its flow reached, while
publication sections map only blocks that place content (text, list markers,
note references, citations, scene breaks, Figures, tables, and Designed Pages);
the application's expected map follows the same rule. Render comparisons match
GUID spellings by identity for existing maps while retaining ordinal opaque IDs.
Project-scoped range endpoints recompute length and hash before returning an
ETag or body. Corrupt rows fail closed. Renderer version, installed manifest,
selected profile/registry, source fingerprint, EPUB exporter version, and
applicable assembler/rule versions participate in staleness. A queued job
snapshots the dynamic `describe` version and rejects a different executable
response.

EPUB preparation and preview are artifact-backed. The exporter writes
semantic XHTML, EPUB 3 metadata/navigation, reflowable content, Figures, and
fixed-layout Designed Pages without synthetic empty spine siblings. The
preview parser revalidates length/hash, bounds ZIP entries and expanded bytes,
rejects traversal, duplicates, undeclared resources, scripts/remote
properties, and unsupported media, then parses container, OPF, manifest,
spine, navigation, and fixed-layout viewports in memory. Validated resources
are exposed through artifact-scoped endpoints with MIME enforcement,
no-sniff headers, external-resource blocking, and sanitized XHTML/SVG/CSS.
The opaque-origin sandboxed iframe never runs artifact scripts. This is artifact
inspection, not a general third-party EPUB reader or external compatibility
claim.

Product packages contain only the files required by the selected form. EPUB
packages contain normalized EPUB plus separately downloadable front cover;
paperback packages contain validated interior and required cover PDFs; Digital
PDF packages contain one validated Book PDF; hardcover and complex Ingram
products contain exact case/jacket/cloth/duplex roles from the registry.
B&N packages additionally contain `print-setup.json`; separate-panel packages
contain front and back PDFs, while full-wrap packages retain the construction's
ordinary full-cover role. The manifest records only artifact-relevant profile,
geometry, project-use identifier/barcode behavior, region
participation, and upload mapping. Account, rights, tax, pricing, and other
external business workflow are outside this boundary.
Package identity includes profile/rule/assembler versions, applicable input
hashes, deterministic ZIP metadata, and correlated validated render evidence.
Changing construction cannot pull an older surface artifact into a new
package.

The packaged runtime is built by `eng/BuildPressRuntime.ps1` from locked Rust
dependencies. It includes only the native executable, approved OFL fonts,
registered ICC profile, canonical print-product registry, notices, SBOM, and
exact hash manifest. Runtime resolution is relative to `AppContext.BaseDirectory`,
rejects missing/modified/linked/unexpected files, clears the child environment,
and provides no inherited PATH, Cargo, Python, uv, Typst, WeasyPrint,
Chromium, machine PDF tool, or repository fallback. Debug and Release use this
same boundary; Rust is not compiled at application runtime.

Press remains an artifact renderer and validator; publication-time image
upscaling is completed by the managed application before the existing Press
request is staged. Press receives only the effective publication document and
its already-selected assets, with no preparation mutation or image-lineage
responsibility. Managed staging permits at most a 12,000-pixel edge,
120-megapixel raster, and a configured per-asset byte limit no greater than
Press's existing 256 MiB containment boundary.

## Key files and file families

Local printer output is separate from publication production. Print preparation
reads the hash-verified original PDF and rasterizes selected pages at print
resolution, bypassing the 1600-pixel screen-preview cap. It preserves each page's
physical aspect before applying the user's sheet layout. It does not rerun Press
or produce a new PDF, and the printed raster is not a new publication-conformance
claim. The original downloadable PDF retains its text, vectors, and evidence.

| Path or family | Primary responsibility |
|---|---|
| `Lorekeeper.Press/src/model.rs` | Protocol-v15 request/response, recursive tables/notes, scoped render mode, artifact-profile/cover descriptors, purpose, diagnostics, artifacts, evidence, and layout contracts. |
| `Lorekeeper.Press/src/renderer.rs` | Containment, validation, deterministic pagination, composition, cover rendering, atomic promotion, progress, and evidence. |
| `Lorekeeper.Press/src/pdf.rs` and `src/image.rs` | Map publication profile, scope and ink to technical PDF and image options. |
| `Lorekeeper.Press/engine/src/job.rs` and `src/main.rs` in that crate | Standalone flow job, validation, cancellation and atomic file output. |
| `Lorekeeper.Press/engine/src/flow.rs` and `src/model.rs` in that crate | Shared runs, line wrapping, page geometry, pagination and positioned primitives. |
| `Lorekeeper.Press/engine/src/pdf.rs` | PDF writer, tagged structure, color/bleed/compositing, fonts, images, and barcodes. |
| `Lorekeeper.Press/engine/src/font.rs` | Job-scoped TTF/OTF validation, shaping, subsetting, widths, embedding, ToUnicode, and glyph outlines. |
| `Lorekeeper.Press/engine/src/image.rs` | Bounded raster decoding, alpha/color conversion, crop positioning, and total-ink enforcement. |
| `Lorekeeper.Press/engine/src/inspect.rs` | Independent post-write geometry, font, color, output-intent, transparency, security, annotation, and tagged-PDF inspection. |
| `Lorekeeper.Press/src/main.rs` / `src/lib.rs` | `describe`, layout traces, bounded protocol-v15 render CLI, and testable library surface. |
| `Lorekeeper.Press/tests/conformance_v12.rs` | Historical-name conformance harness covering the current protocol plus predecessor admission, containment, atomicity, determinism, rich layout, publication, artifact-profile, cover, typography, color, PDF, and negative evidence. |
| `Lorekeeper.Press/fixtures/` | Frozen full-model, negative protocol, malformed raw-PDF, and test asset fixtures. |
| `Lorekeeper.Press/assets/` | Canonical print-artifact profile registry, ICC source record and shared manuscript typography defaults. |
| `Lorekeeper.Press/engine/assets/` | Self-contained licensed fonts, notices and unaltered ICC profile. The app build checks font parity and the pinned ICC digest. |
| `Lorekeeper/Publish/PrintArtifactProfileRegistry.cs` | Application loader/validator for registry version/hash and profiles plus submitted/normalized/reported page counts, spine, paper thickness, surfaces, cover regions, barcode, duplex, case, jacket, and cloth geometry. |
| `Lorekeeper/Publish/PublicationCoverService.cs` | Revisioned Core/release cover aggregate, independent artifact surfaces, canonical bindings, geometry reflow, diagnostics, and acknowledgement invalidation. |
| `Lorekeeper/Publish/PublicationPressRuntime.cs` | Exact packaged runtime manifest, integrity, `describe`, controlled child environment, and readiness. |
| `Lorekeeper/Publish/PublicationRenderService.cs` | Queue, canonical staging, protocol requests, progress, hash-verified artifacts, page maps and staleness plus interrupted-job recovery, cancellation, bounded child process, and output verification. |
| `Lorekeeper/Publish/PublicationPackageService.cs` | Versioned preflight, correlated render evidence, exact artifact roles, deterministic EPUB/package assembly, and package freshness. |
| `Lorekeeper/Publish/PublicationArtifactPreviewService.cs` | Bounded cached PDF-to-PNG rendering from immutable Lorekeeper artifacts. |
| `Lorekeeper/Publish/PublicationEpubPreviewService.cs` | Hash-verified bounded EPUB parser/cache, sanitized preview metadata, spine/navigation, and resource safety. |
| `Lorekeeper/Publish/PublishEndpoints.cs` | Project-scoped immutable artifact, range, PDF-page preview, and validated EPUB resource endpoints. |
| `Lorekeeper/Models/PublicationRender.cs` / publication artifact models | Durable target, status, artifact bytes/hash, provenance, diagnostics, and page-map data. |
| `eng/BuildPressRuntime.ps1` | Locked native build, license audit, notices/SBOM, registry packaging, and exact hash manifest. |
| `eng/ReviewPrintArtifactProfileRegistry.ps1` | Maintainer-only registry candidate validation, frozen-measurement coverage, hash/evidence report, and installer. |

## Related chapters

- [`publishing-model.md`](./publishing-model.md) owns Core/release model,
  inheritance, sections, edition content, Publish UI/tools, projections, and
  preparation intent.
- [`composition-media.md`](./composition-media.md) owns images, Figures,
  fonts, page setup, Designed Pages, scene semantics, canvas previews, and
  source asset staging contracts.
- [`persistence-migrations-import.md`](./persistence-migrations-import.md)
  owns render/preparation persistence, lock ordering, migration/recovery,
  import/export, and local-data/security boundaries.
- [`manuscript-authoring.md`](./manuscript-authoring.md) owns semantic text,
  styles, annotations, revision/history, and target-aware authoring.
- [`validation-documentation.md`](./validation-documentation.md) owns the
  evidence matrix and documentation-level verification policy.

## Relevant verification

Apply the [verification policy](validation-documentation.md) for native Press
and affected application integration. Inspect protocol fixtures,
negative cases, raw-PDF black-box cases, registry version/hash, packaged
runtime manifest, artifact length/hash checks, and atomic promotion behavior.
Search for stale renderer/profile/product names and obsolete machine-tool
fallbacks. Do not claim vendor upload acceptance, formal PDF/UA certification,
or third-party reader compatibility unless the exact external integration and
scope were exercised. Browser UI, screenshots, Playwright, and manual release
checks require explicit authorization.
