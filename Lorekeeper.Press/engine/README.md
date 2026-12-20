# Press engine 1.2.0

Press typesets English, left-to-right text and writes PDF offline. A flow job
describes the pages the caller wants. The engine never inserts a title, cover,
contents, page number or extra leaf unless the caller requested it.

## First PDF

Use Rust 1.97.1 and the supplied lockfile. From an unpacked source crate
run the following commands in PowerShell. With a prepared Cargo cache add
`--offline` to the builds. A built binary needs no network or host application.

```powershell
cargo build --locked --bin press
$job = New-Item -ItemType Directory ./first-job
Copy-Item examples/card.json "$job/job.json"
./target/debug/press render --job-root $job
```

[The card](examples/card.json) is a 312 × 90 point transit slip.
[The book](examples/book.json) uses odd-page starts and two chapter headings.
The same commands work from the workspace root with `-p press-engine` on the
build and `engine/examples/card.json` as the input path.

## Command contract

- `press describe --json` returns `engineVersion`, `jobVersion` and the
  [JSON Schema](job-v1.schema.json). Versions are independent. Reject unknown
  versions. The CLI takes one job per invocation.
- `press render --job-root DIR` reads `DIR/job.json`. Caller supplies a
  private, stable directory per job. Stage only declared flat files next to
  it. The engine checks regular files and refuses symlinks, reparse points,
  path separators, alternate streams, relative traversal and remote URLs.
  Keep other writers out during rendering. Use OS isolation for hostile jobs.
- Success returns exit 0 and a JSON object on stdout with `engineVersion`,
  `file`, `pages` and lowercase `sha256`. The CLI checks PDF structure and
  page boxes on a temporary file, then publishes `output.pdf` without replacing
  existing work. Consume only a successful result and verify the hash.
- Failure returns exit 2 and `{"error":{"severity":"error","code":"…","message":"…"}}`.
  Where available `sourceKind` and `sourceId` locate the JSON pointer, input
  line and column or affected resource. PDF diagnostics can include `page`.
  Create `cancel.requested` to request cooperative cancellation. The engine
  checks around resource loading, between blocks, during writing and before
  publication. A request racing final publication can complete normally.
  Retry in a new directory after inspecting any existing result.

## Flow job v1

All lengths are PDF points (72 per inch). The root has `version: 1`, named
`masters`, named `styles` and ordered `sections`. Optional `title` and `author`
set metadata only. The default is ordinary untagged PDF 1.7 with RGB images.
`grayscale: true` converts images to gray. Output implies no certification.

- Each master gives `width`, `height` (1–14,400) and a uniform nonnegative
  `margin` leaving positive space. Sections start on a new page of their named
  `master`. `start` is `next` by default. `odd` or `even` inserts a blank if
  necessary, counting the first physical page as 1. Continuations use the
  same master.
- A paragraph uses `style` and one or more `runs` containing `text` and optional
  `bold`, `italic` and `underline` booleans. LF breaks lines. Wrap uses the
  shared English line breaker and font measurements. Paragraph `breakBefore`
  starts a fresh page when one is in use. `keepWithNext` prefers starting on
  a page with at least three available lines. Both default to false.
- A style supplies `family` (`serif`, `sans`, `mono` or declared family key),
  `size` and unitless `lineHeight`. Optional `align` defaults to `left`, with
  `center`, `right` and `justify` available. `spaceBefore` between paragraphs
  and `firstLineIndent` default to zero. The first line must fit.
- An `imagePage` references an image by `asset` and fits it proportionally
  inside the margins on a dedicated page. Optional `alt` is descriptive
  metadata. Image input is PNG or JPEG with declared pixel dimensions.
  Transparent pixels are composited on white.
- Supply `images` and `fonts` arrays as needed. Each declaration has a unique
  `id`, `relativePath` file name, `mediaType`, `byteLength` and `sha256`.
  Use ASCII letters, digits, dot, hyphen and underscore with an alphanumeric
  first character, no trailing dot, at most 96 bytes. Avoid device names. Resource metadata can
  include extra fields. Fonts require `familyKey`, numeric `weight`, `italic`
  and `embeddingRightsConfirmed: true`. Supply TTF or OTF with embeddable,
  subsettable outlines. The closest available face in that family is used.
- Limits per job are 8 MiB input JSON, 128 resources including up to 64 fonts,
  32 MiB per resource, 128 MiB combined, 32 million decoded pixels, 16,000
  pixels per axis and 10,000 pages. A paragraph holds up to 256 runs and
  16,384 UTF-8 bytes. Runtime checks also enforce references, dimensions,
  embedding permissions, digest and layout feasibility.

## Rust API

```rust
use press_engine::job;

fn card() -> Result<Vec<u8>, press_engine::model::Diagnostic> {
    let input = include_bytes!("examples/card.json");
    let output = job::parse(input)?.render(
        |_| Err(std::io::ErrorKind::NotFound.into()),
        || false,
    )?;
    Ok(output.bytes)
}
```

The resource callback resolves a validated flat name to bytes. The second
callback reports cancellation. Calls are synchronous. Supplied fonts and
decoded images live within the job. Use `inspect::validate_flow` on a staged
file before publishing from a custom host.

For trusted compositors the lower-level `flow::append_styled_runs_with_gap`
accepts explicit run and geometry data. `pdf::render_pages` takes composed
pages, subset fonts, prepared images, technical PDF options and cancellation
and progress callbacks. Keep the font scope alive from composition through
writing. This path supports positioned text, shapes, mixed geometry, tags
and print color options. The host owns semantic adaptation and policy.
These Rust structures are internal to a pinned integration and are not a
second serialized job format.

## Verification and local packaging

Run `cargo test --locked`. From an unpacked source crate with a prepared
Cargo cache, `./Package.ps1 -Destination <new-directory>` builds and stages
the CLI, resources, schema, examples, third-party notices, software bill of
materials and SHA-256 inventory. `-Development` selects a development build.
Verify each file against `integrity.json` from a trusted build. The manifest
alone cannot authenticate its own origin. Keep font licenses and the
[unaltered ICC profile terms](assets/profiles/SOURCE.md) with the binary.

## Reusing final positions

Use `resolved::Page::resolve` in the active font scope. The immutable result
holds the layout, ordered runs, label and source font glyphs. Coordinates
are PDF points from the bottom left before line rotation and sheet bleed
translation. For bound interiors use `resolved::Page::resolve_interior`
with the zero-based leaf index, trim width, trim height and bleed in points.
It extends eligible edge art and exposes the translation in
`Page::content_offset()`. Apply this once to all marks, including the label.
Pass those same pages in order to `pdf::render_resolved` with matching
geometry. Raw `render_pages` callers can still supply bleed at encoding.

Cluster ranges are half-open UTF-16 offsets within the rendered line.
Byte ranges address the individual run. Flow line source offsets
exclude inserted hyphens. Generated matter may have no editable source.
Keep the same font scope for `font::subset_for_resolved` and
`pdf::render_resolved`. Missing subset entries fail encoding. The wrapper
`render_pages` resolves its pages on entry. The bundled inspector requires
a native target. Composition and encoding also build for wasm32.
Use `screen::paths` within the same font scope for 1000-unit vector paths
and `resolved::image_matrix` for a unit image inside a clipped, rotated
frame. A path key combines the serialized face name and source glyph ID,
separated by a hyphen. Treat the paths as private job data.

For an ordered, reliable stream to one screen, keep a
`screen::PathStream` per font scope. Its `additional` method returns only
outlines the consumer has not received. Retain each path at the consumer
before discarding any superseded pages. Reset both sides if the consumer,
book or font scope changes. A standalone snapshot uses `screen::paths` for
the complete set.
