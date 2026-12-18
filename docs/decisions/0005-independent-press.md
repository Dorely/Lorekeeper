# 0005. Independent Press

**Accepted.** Ship a single typesetter with two entry points. Keep the
application adapter and independently versioned engine in one Cargo workspace.
The [adapter](../../Lorekeeper.Press/Cargo.toml) is version 2.2.0 and pins
`press-engine = "=1.0.0"`. The standalone binary is `press`. The application
continues to launch its bundled `lorekeeper-press` adapter over protocol v15.
The adapter reports both versions. Previous protocol readers remain at the
adapter boundary.

## Ownership

| Caller or component | Responsibility |
|---|---|
| Standalone [flow job v1](../../Lorekeeper.Press/engine/job-v1.schema.json) | Explicit named masters, sections, starting side, text runs, paragraph styles, breaks, dedicated image pages, local assets, fonts and output options. The caller chooses all content. |
| Lorekeeper managed services and [native adapter](../../Lorekeeper.Press/src/renderer.rs) | Edition projection, typography defaults, book-level sequencing, required matter, notes and contents planning, cover composition, product registry, spine calculations, vendor checks, durable jobs and artifact set. |
| Shared [flow](../../Lorekeeper.Press/engine/src/flow.rs) and [PDF writer](../../Lorekeeper.Press/engine/src/pdf.rs) | Measure runs, break lines, continue paragraphs, reserve space, shape glyphs, subset fonts, paint composed pages, apply technical color and PDF options and emit bytes. |
| [Inspector](../../Lorekeeper.Press/engine/src/inspect.rs) | Reopen written bytes with a separate PDF reader. Check boxes, fonts, text maps, actions, color, tags and other properties requested by the caller. Publication claims stay in Lorekeeper. |

The [public job](../../Lorekeeper.Press/engine/README.md) is a transient
typesetting instruction. The Phase 1 XHTML and CSS profile is durable
authoring intent. No production authoring migration or general HTML/CSS
parser is part of this work. The application retains v7 and its existing
publication projection. Flow v1 targets ordinary documents. It does not expose
all of the adapter's rich book operations. For example, a host placing a
multi-frame spread, numbered notes, tables or cover artwork supplies a richer
composed job through the Rust API. Both paths call the same
`append_styled_runs_with_gap` and `render_pages` functions. No alternate PDF
implementation or registry is embedded in the independent package.

Fonts use a synchronous thread-local scope that restores the previous
registry when dropped, including early return. Supplied font buffers are
reference counted. The renderer no longer leaks font data or names. Decoded
images, prepared rasters, page trees and subsets belong to the current job.
The CLI uses a private directory and bounded flat inputs with digest checks.
Treat it as a local command. A service accepting hostile workloads must also
isolate the process and impose CPU, memory and wall-time limits.

## Evidence

On Windows x64, the integrated solution built without warnings, all 217 .NET
and 167 Rust tests passed, and the semantic editor build, Rust formatting,
Clippy and notice checks passed. Both example jobs validated against the
schema. The standalone debug and optimized builds produced matching hashes
for each example. Cargo reported the pre-existing locked transitive
`chacha20 0.10.1` via `lopdf` and `rand` as yanked. The offline build used
the verified lockfile. Review that pin at the next dependency update.

- The [standalone check](../../eng/TestStandalonePress.ps1) unpacks the locked
  source crate under a fresh temporary directory, runs the engine tests offline,
  builds and inventories the binary, then runs both examples from the package.
  The Rust toolchain and cached dependencies are needed at build time. There
  is no dependency on the app, a database, vendor catalog or managed runtime
  for compilation or rendering. PowerShell orchestrates verification only.
- The [card](../../Lorekeeper.Press/engine/examples/card.json) is a single
  312 × 90 pt transit slip. The [book](../../Lorekeeper.Press/engine/examples/book.json)
  is an explicit five-page reading sample drawn from the chapters of
  [The Cartographer's Lantern](../../Lorekeeper.Press/fixtures/full-model-v13.json).
  It uses the fixture's text, author, trim and body measurements, with a title
  leaf and odd-page chapter starts. This is a text selection, excluding the
  original figure, complex formatting and spread design. The separate
  [adapter cases](../../Lorekeeper.Press/tests/conformance_v12.rs) exercise
  complete production fixtures.
- [Engine tests](../../Lorekeeper.Press/engine/tests/standalone.rs) compare
  CLI and library bytes, parse actual PDFs, check selectable text, fonts,
  blank leaves and geometry, and exercise cancellation, output collisions,
  unsupported jobs, traversal rejection, resource hashes and font teardown.
  The packaged source includes the license texts, OFL fonts, ICC terms and
  profile. Packaging checks dependency checksums, generates notices and
  records SHA-256 and length for each staged file.
- For an output comparison on Windows x64, take `full-model-v13.json`,
  set protocol 15 and `generic-digital-pdf-v1`, clear the physical descriptor
  and cover surfaces, set barcode mode to `None` and supply the conformance
  pixel PNG with its length and hash. Run the verified 2.1.17 and 2.2.0
  adapters against identical inputs. The digital book went from 3,089,436 to
  3,089,412 bytes. Normalizing the two PDF metadata values
  `Lorekeeper Press 2.1.17` → `Press 1.0.0` and the resulting cross-reference
  offsets made the files identical. PDF/A producer metadata also uses the new
  name. Artifact hashes should change. Keep prior artifacts immutable.
- The archived [paperbacks](../../examples/README.md) supply finished output.
  The adapter conformance case verifies manifest lengths and hashes, checks
  354 and 34 interior pages plus one cover each and inspects the four files
  using current adapter options and stock geometry. Those projects were not
  regenerated. No external vendor acceptance, GUI session or cross-platform
  package verification follows from these checks.

## Operation and rollback

The app build stages only its adapter inputs and verifies matching
font resources and ICC bytes. The new standalone package is a separate local
build. Distribution and repository relocation remain independent decisions.
For rollback, use the previous complete adapter and matching runtime manifest
together. Never swap just the executable, change historical hashes or downgrade
a stored project. The next gate is [shared interactive layout](../roadmap.md#3-interactive-typesetting).
The PDF writer can still shape again. Phase 2 does not establish display parity.
