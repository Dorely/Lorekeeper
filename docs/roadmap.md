# Lorekeeper modernization

**Status** — Phases 1 and 2 are complete. The [document decision and migration plan](decisions/0004-manuscript-format.md)
select constrained XHTML and separate CSS. The current writer remains v7.
[Independent Press](decisions/0005-independent-press.md) now builds on its own.
Phase 3 has a [working study and measured results](evidence/interactive-typesetting.md).
Input accessibility and complex reflow remain open. See the [architecture map](architecture.md)
for what ships today and [VISION](../VISION.md) for product goals.

The order matters. Prove the book can be represented, typeset and edited before
committing the rest of the application to a new client. Keep the working product
usable until its replacement can open and recover existing projects.

| Phase | Result needed to proceed |
|---|---|
| 1. Document architecture | A smaller, lossless document and style contract with a migration design |
| 2. Independent Press | A second caller can make a PDF without Lorekeeper |
| 3. Interactive typesetting | Responsive editing and exported PDF use the same resolved pages |
| 4. Application architecture | One complete workflow in a Blazor-free client backed by application services |
| 5. Product migration | All supported workflows accounted for and the replacement ready to rehearse |
| 6. Data migration and cutover | Verified recovery and a single supported runtime |

## Where decisions belong

| Owner | Responsibility |
|---|---|
| Authoring | Compact semantic content, stable identities, style intent, revisioned edits and recoverable drafts |
| Lorekeeper publishing | Resolve Core Book and release inheritance, section order, book conventions, vendor geometry, asset rights, validation, packaging and publication claims |
| Press | Accept a self-contained typesetting job, shape and paginate it, expose resolved pages and write PDF with technical diagnostics |
| Client | Capture input, display resolved pages, map selections and show local editing controls |
| Application services | Own commands, permissions, persistence, concurrency, recovery, jobs and projections across client, assistant and external callers |

The authoring document and a Press job have different lifetimes. One document
can produce many jobs. A caller outside Lorekeeper can construct a job directly.
A job can specify page size, styles, content, supplied fonts and images without
knowing what a project, chapter release, ISBN or vendor is. For example,
Lorekeeper may require a chapter to start on a right-hand page. Press only needs
the explicit break instruction.

## 1. Document architecture

**Result** — The [80,000-word sample](decisions/0004-manuscript-format.md#evidence-and-tradeoffs)
used 69.6% fewer raw bytes and 16.3% fewer gzip bytes with matching short keys.
The prototype allocated more memory on read. The [disposable rehearsal](decisions/0004-manuscript-format.md#complex-chapter-and-recovery-rehearsal)
verified conversion, edits, anchors, assets and replay. Production recovery
and layout parity remain later gates.

Trace one ordinary paragraph and one complex chapter from
[manuscript v7](../Lorekeeper/Manuscripts/ManuscriptModels.cs) through the
[codec](../Lorekeeper/Manuscripts/ManuscriptCodec.cs), editor, save, history,
[assistant projection](../Lorekeeper/Context/AgentManuscriptProjection.cs) and
[publication projection](../Lorekeeper/Publish/PublicationSemanticPayload.cs).
Measure raw and compressed size, allocation, load/save time and changed bytes
for a one-word edit on synthetic short and book-length examples. Separate
document cost from repeated transfer, receipts, indexing and history work.

- Evaluate constrained XHTML with embedded semantics and separate CSS against
  the compact block and plain text alternatives. Use the
  [document profile](manuscript-profile.md) to check feature coverage, identity
  costs and conversion risks. Keep the editor's internal tree and page
  coordinates out of the durable format.
- Specify stable block IDs, offset units, Unicode boundaries, split/join rules
  and how edits map comments, citations, review anchors and assistant ranges.
  Preserve nested content and distinguish inherited styles, explicit overrides
  including false, and clearing an override. Give style resolution one owner.
- Define revision checks, operation identity, acknowledgment and crash recovery
  before changing the writer. Trace [draft preservation](../Lorekeeper/Components/Pages/Projects/ChapterBodyEditor.razor)
  and [journal reconciliation](../tools/semantic-editor/src/semantic-editor.js).
  A failed preservation attempt must leave a recoverable rich draft. Never
  clear the journal on a log entry or overwrite a concurrent revision.
- Design versioned readers and conversions for each stored and external form.
  Keep the existing writer authoritative. Use isolated copies for experiments.

**Exit** — Record the chosen schema, worked examples, conversion table and
measured trade-offs. Demonstrate a material reduction against v7 on representative
books. Verify equivalent content, style intent, anchor targets and assets through
conversion and editing. If results are marginal, measure the surrounding save
costs again before committing to a new format.

## 2. Independent Press

**Phase 2 result** — [Press engine 1.0.0](../Lorekeeper.Press/engine/README.md)
accepts flow jobs through the library and standalone CLI. Lorekeeper's
2.2.0 adapter uses the shared compositor and PDF writer for its richer
book jobs. The [extraction record](decisions/0005-independent-press.md)
covers the isolated build, raw PDF comparison, limits and rollback.

Extract the reusable engine from the existing Rust implementation. Start at the
[request model](../Lorekeeper.Press/src/model.rs), [renderer](../Lorekeeper.Press/src/renderer.rs)
and [font loader](../Lorekeeper.Press/engine/src/font.rs).

- Publish a versioned job schema, minimal example, library API and standalone
  CLI contract. Specify units, content and style primitives, page masters,
  explicit pagination directives, asset references, supported output options,
  diagnostics with source locations, cancellation and atomic output.
- Move product registries, cover calculations, required matter, edition rules
  and vendor preflight to Lorekeeper's adapter. Press may reject malformed
  instructions, missing assets, unsafe paths or unsupported PDF features.
  It must accept an unconventional but technically valid page.
- Make fonts, assets and caches job or session scoped. Remove build-time paths
  into the app, package licensed resources explicitly and bound memory across
  repeated jobs. Keep job input contained and independent of network access.
- Split [conformance evidence](research/lorekeeper-press-requirements.md)
  by owner. Preserve independent raw-PDF checks in Press. Verify Lorekeeper's
  policy and adapter separately against existing production examples.

**Exit** — Build and run from a clean standalone source package with no app
tree, database, .NET host or vendor registry. Render a small unrelated document
and a Lorekeeper book through the same interface. Account for any changed
output. Pin the engine version and verify packaging, notices and integrity.
Independent versioning comes first. Repository relocation and public
distribution are separate decisions.

## 3. Interactive typesetting

**In progress.** The [study](../tools/typesetting/README.md) supports
Manuscript and Typeset modes. The [evidence](evidence/interactive-typesetting.md)
favors ProseMirror and a Wasm worker for interactive prose, with native
Press for production. Press now resolves source glyphs before encoding.
The shipping [chapter preview](../Lorekeeper/Composition/ChapterPreviewService.cs)
and [Read](../Lorekeeper/Components/Pages/Projects/ChapterReadPreview.razor)
still use their existing paths. The study changes no project data.

### Acceptance criteria

1. Give Press a single immutable page result keyed by document revision,
   effective edition, whole-book context, assets, font bytes and engine version.
   Include page boxes, lines, source glyph IDs, positions, clusters, source
   ranges, images, clipping, reading order and links. Resolve running matter,
   contents, numbering, facing pages and cover dependencies in context.
2. Paint the same results in the styled editor, preview and PDF. Map glyphs
   to subset font IDs during PDF encoding without reshaping. Keep Unicode text
   selectable and preserve accessibility structure. Zoom, selection and caret
   overlays do not affect layout. Free-flow or reflowable formats can have
   their own presentation and must be clearly identified.
3. Prototype a persistent native session and a WebAssembly worker on the same
   examples. Compare input latency, transport, font fidelity, memory and
   deployment. Evaluate ProseMirror as an input adapter alongside a custom
   input surface. Prove text composition, keyboard navigation, selection,
   clipboard, hit testing and assistive access before choosing.
4. Reflow from the earliest affected region until page state converges.
   Prioritize visible pages, cancel stale work and require the current complete
   revision for export. Measure local edits and early edits that repaginate a
   long book. Set numeric latency and memory budgets on named hardware before
   comparing prototypes. Report median and p95, including time to settle.

**Exit** — Compare incremental and full layout, then independently inspect PDF
positions, text mappings and assets against those same pages. Cover ligatures,
mixed styles, custom fonts, notes, tables, image wraps and page breaks. Require
the same breaks and placements within documented PDF rounding precision.
Screen antialiasing may differ. Verify actual editing with authorized manual
exercises. If responsiveness, fidelity or input accessibility fails, revise
this prototype before expanding the client. Do not introduce a second layout
engine to mask a failure.

## 4. Application architecture

Use the editor result to choose the client and desktop boundary. The working
proposal is TypeScript and React with C# application services and Electron
initially retained. Evaluate host startup, memory, isolation, offline packaging,
updates and platform support before fixing the bridge or shell. Inspect
`codex/react-rewrite` at `1d5538fe` for reusable ideas. It still mounts the
older editor and diverged from main. Evaluate pieces individually.

- Define typed commands, queries and revisioned events. Keep edit interaction
  local. Move durable state out of Blazor circuits. Give each operation a clear
  lifetime, authorization check, cancellation path and recovery result. Share
  services with assistants and MCP. Keep credentials and file authority in
  the host.
- Deliver one complete path on disposable data. Open a project, edit a chapter,
  save, handle a concurrent change, restart, recover, inspect the selected
  edition and generate a PDF. Acknowledge only durable writes. Bound receipt
  retention without breaking idempotent retries.
- Remove full project snapshots from routine save notifications. Refresh
  review state incrementally, keep network waits outside project write locks
  and define one reconnectable event stream for background work.

**Exit** — The path works without a Blazor circuit, including interrupted saves
and reconnects. Compare startup, memory and edit-to-save costs to the current
app. Record the client, transport and desktop decisions and how to revert the
isolated build. Keep the current product as the supported writer.

## 5. Product migration

Build a capability inventory from the shipping application, including assistant
and external entry points. Move complete workflows in dependency order. For
each, record the owner, data affected, acceptance evidence, gaps and disposition.

1. Project navigation, settings, local storage, credentials, dialogs and jobs.
2. Outline, canon, references, ingest, graph, search and retrieval.
3. Full authoring, review, annotations, revisions, undo, assistants and their
   shared streaming and cancellation behavior.
4. Fonts, images, composition, Designed Pages, covers and edition overrides.
5. Publishing, preflight, DOCX interchange, reflowable exports, PDF, print
   and artifact inspection.
6. External access, project transfer, history, restore, synchronization,
   installation and updates across supported desktops.

Use the same service contracts and converted copies throughout. Rehearse data
migration as each workflow moves. Keep a single writer for each project.
Retire temporary adapters as their last consumers move.

**Exit** — Each capability is verified or explicitly retired by product
decision. Review representative author journeys with authorized manual checks.
Record real provider and platform evidence separately. Unresolved critical
workflows block cutover. The old build can still open the untouched originals.

## 6. Data migration and cutover

Use the Phase 1 conversion table and Phase 5 rehearsals. Inspect current
[archive contracts](../Lorekeeper/ProjectArchive/ProjectArchiveContracts.cs)
and [history rules](architecture/version-history-sync.md) again at cutover.

- Rehearse on synthetic projects spanning supported predecessors, v7 documents,
  legacy JSON v1–31, archive records through v6 and history through v13.
  Include interrupted edits, stale receipts, queued jobs, release overrides,
  disconnected remotes, missing assets and unknown fields.
- Quiesce writers and sync, preserve pending drafts, verify free space and
  create a restorable backup. Convert into isolated storage using forward
  migrations. Keep applied migrations, Git snapshots and prior artifacts
  intact. Preserve unsupported content for recovery. Keep credentials local.
- Compare semantic content, IDs, anchors, asset hashes, edition output, history
  restoration and external transfer baselines. Rebuild derived graph, lexical
  and vector indexes. Verify restart and repeat conversion after interruption.
- Promote only verified state. Prevent older binaries writing the new format.
  Before new edits, rollback can reopen the original. After any new writes,
  preserve both states and recover or replay the new work before switching.
  Never silently push a converted checkpoint or overwrite newer edits.

**Exit** — Demonstrate interrupted migration, restore and recovery after a new
edit on disposable copies. Verify supported packages and update paths. Remove
Blazor, superseded editor and renderer paths, temporary switches and redundant
writers. Retain required versioned import and restore readers. Update current
architecture, user guidance and recovery procedures. Release separately with
explicit authorization.

## How to close a phase

Use the [verification policy](architecture/validation-documentation.md) for
affected work and run the full suites on each integrated phase result. Record
the decision, measurements, remaining risks, rollback and next dependency
here or link to the supporting evidence. Keep manual exercises opt-in. If
required evidence is missing, leave the phase open. No phase authorizes live
project conversion, external publication or a release.
