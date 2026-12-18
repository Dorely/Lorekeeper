# 0004. Manuscript format and migration

**Accepted for design and prototyping.** Use the [constrained XHTML and CSS
profile](../manuscript-profile.md) for the next authoring format. Keep v7 JSON
as the only live writer. There is no production schema change in Phase 1.

One owned document has one XHTML fragment and local CSS. The book supplies
shared style rules. A versioned owner record carries identity, revision and
resource references. Use collision-checked 11-character keys for new editable
blocks and retain existing keys. Keep structure and inline meaning at the text
they describe. Reserve separate ranges for things that actually point into the
text, such as comments. Neither editor nodes nor generated page coordinates
belong in the saved manuscript.

## Evidence and tradeoffs

The [prose fixture](../../Lorekeeper.Tests/ManuscriptProfile/ProfileBookTests.cs)
generates 24 paragraphs (600 words) and 32 chapters of 100 paragraphs
(80,000 words). Seed 836 varies words and keys. Every tenth paragraph has
emphasis and every 23rd a direct italic-off rule. Measure UTF-8 bytes, with
gzip at Optimal per nonempty resource per chapter. Include local CSS. There
are no shared styles, images or notes in this size sample. Exclude database,
transport and package wrappers. V7 carries the owner and revision internally,
while the profile stores them outside the fragment. Figures below are total
bytes for each work.

| Representation | Short raw | Short gzip | Book raw | Book gzip |
|---|---:|---:|---:|---:|
| Plain text projection | 3,350 | 1,115 | 446,921 | 129,805 |
| Compact JSON tuples for this sample | 3,952 | 1,480 | 526,857 | 174,619 |
| v7, short keys | 13,011 | 2,048 | 1,728,873 | 212,495 |
| XHTML + CSS, short keys | 4,001 | 1,575 | 524,937 | 177,772 |
| v7, existing 32-character keys | 13,515 | 2,357 | 1,796,073 | 248,803 |
| XHTML + CSS, same existing keys | 4,505 | 1,859 | 592,137 | 213,978 |

Holding IDs constant, book savings are **69.6% raw and 16.3% compressed**
for short keys, **67.0% and 14.0%** for existing keys. Migration can keep
all old references. Re-keying offers too little to justify its risks.

Plain text loses all identities and formatting in this comparison. Restoring
them needs structural data and synchronized ranges through every edit. The
tuple estimate carries ID, text and two formatting flags, enough for this
corpus alone. It beats compressed XHTML by 1.8%. The small difference favors
choosing on semantics. XHTML gives readable paragraphs, nested lists, tables,
marks and reference targets without a separate range maintenance protocol.
A compact typed tree remains useful in memory. CSS remains a typed,
allowlisted description of style intent.

### Cost of conversion

Windows x64, .NET 10.0.14, Release. Medians of 15 synchronous runs after four
warmups per operation. Each cell gives milliseconds and allocated bytes on
the calling thread for the entire work. These are allocation totals, not
peak memory. Reproduce from PowerShell in the repository root.

```powershell
$env:LOREKEEPER_PROFILE_MEASURE = '1'
dotnet test Lorekeeper.Tests/Lorekeeper.Tests.csproj -c Release --filter "FullyQualifiedName~ProfileBook" --logger "console;verbosity=detailed"
Remove-Item Env:LOREKEEPER_PROFILE_MEASURE
```

| Operation with short keys | Short ms | Short bytes | Book ms | Book bytes |
|---|---:|---:|---:|---:|
| v7 serialize | 0.059 | 35,624 | 9.153 | 4,653,640 |
| Profile write | 0.073 | 49,176 | 11.119 | 5,181,712 |
| v7 deserialize | 0.091 | 42,200 | 19.962 | 5,460,032 |
| Profile read and check | 0.121 | 110,472 | 14.146 | 12,180,728 |
| Generate and reserve fresh keys | 0.004 | 4,432 | 0.426 | 538,184 |

Both paths start or end with the v7 object model. The prototype builds an
XML tree and re-encodes on read to catch silent loss. Its book read allocated
2.23 times as much as v7 and its write took longer. Timing varies with JIT,
machine and workload. No speed claim or timing threshold follows from this
sample. Load only the affected chapter and measure a streaming reader against
this reference implementation before cutover. ID allocation includes a fresh
reservation set, separately from serialization.

### One word through the current system

Replace `light` with `storm` in the middle paragraph of the middle chapter,
retaining its ID. The [codec](../../Lorekeeper/Manuscripts/ManuscriptCodec.cs)
validates the v7 owner and revision. The [editor](../../tools/semantic-editor/src/semantic-editor.js)
can send `replaceBlockText` for this ordinary paragraph and reapply desired
marks. [Authoring persistence](../../Lorekeeper/Authoring/AuthoringPersistence.cs)
reads a complete document, serializes it and fingerprints the document and
blocks. The [batch service](../../Lorekeeper/Authoring/AuthoringBatchService.cs)
stores the complete result including the target and inverse in a receipt.

| UTF-8 bytes for that edit | Short | Book chapter |
|---|---:|---:|
| Changed byte positions, v7 including revision | 6 | 6 |
| Changed byte positions, XHTML | 5 | 5 |
| Complete revised v7 | 13,011 | 54,009 |
| Complete revised XHTML, CSS unchanged | 3,976 | 16,361 |
| One v1 canonical target in result JSON | 22,131 | 91,107 |
| Canonical forward operations alone | 1,247 | 1,268 |
| Canonical inverse operations alone | 1,247 | 1,268 |

The target estimate uses empty selection, generation zero and real element
fingerprints. It is one component of a receipt, excluding its envelope and
history metadata. The operation rows measure the reducer's canonical deltas,
not a captured browser request. The revision changes in the profile owner.
These numbers describe serialized values, not disk sectors or network traffic.

[ChapterService](../../Lorekeeper/Chapters/ChapterService.cs) also coordinates
plain-text projections, index and graph work. Session undo uses deltas.
A project checkpoint separately writes a validated history tree with manuscript
and dependency files. Search, indexing, checkpoint creation, compression,
storage I/O and rendering are outside the timed loops. A smaller fragment
alone leaves repeated full-target transfer intact. For the next command
protocol, return a verified delta and resulting version when the client has
the exact base. Retain a full recovery path for missing or divergent bases.
Measure end-to-end costs before changing receipt retention.

## Complex chapter and recovery rehearsal

The [profile examples](../manuscript-profile.md#worked-complex-fragment)
and [vocabulary cases](../../Lorekeeper.Tests/ManuscriptProfile/ProfileRoundTripTests.cs)
cover nested content. The editor can use `replaceInlineContent` for changed
runs in a note or table and `replaceRichDocument` for structural changes.
The [migration rehearsal](../../Lorekeeper.Tests/ManuscriptProfile/ProfileMigrationRehearsal.cs)
uses a narrower synthetic project to exercise actual boundaries.

1. A Core chapter contains `We saw <strong>shore</strong>` and a captioned
   image. The Journal role requests italic, the paragraph explicitly turns
   it off. Removing that exception would inherit italic. A release owns a
   separate revision. The project also contains a publication section,
   Designed Page content and a review note on `shore` at [7, 12).
2. Write and read a disposable v13 snapshot. Take each manuscript and the
   style catalog through v7 → profile bytes → v7. Compare canonical JSON,
   style records, [assistant serialization](../../Lorekeeper/Context/AgentManuscriptProjection.cs)
   and [publication block payloads](../../Lorekeeper/Publish/PublicationSemanticPayload.cs).
   Confirm the linked image bytes. These checks stop before formatting
   citations, resolving fonts or producing finished pages.
3. Submit a serialized inline edit in a real SQLite batch transaction. A
   test adapter uses the manuscript operations and annotation service with
   profile conversion on either side. Interrupt after database save but
   before the receipt. The text and offset roll back. Retry from the same
   bytes, simulate losing the reply, retry again and compare receipt IDs.
   Verify the inverse, acknowledge, then reject a stale new batch. Reopen the
   old snapshot and independent release without applying the Core edit.
4. Export a full `.lorekeeper` archive and import into a second disposable
   project. Verify the new image ID resolves to identical bytes and check
   style, chapter text, block key and note. Prepending `At sea. ` keeps
   the old context and relocates `shore` to [15, 20). Inserting `finally `
   inside the context produces the same shift but today's
   [annotation service](../../Lorekeeper/Manuscripts/ManuscriptAnnotationService.cs)
   keeps the old range as outdated. Both the quote and note survive.

Run all these cases with `dotnet test Lorekeeper.Tests/Lorekeeper.Tests.csproj --filter "FullyQualifiedName~Profile"`.
At the Phase 1 boundary the solution built without warnings, all 217 .NET
tests and 163 Press tests passed, and the editor build, Rust formatting and
Clippy checks passed.

The adapter exercises transaction rollback and replay with synthetic data.
It bypasses editor dispatch, normal chapter side effects and process restart.
This is neither a live database migration nor evidence of visual parity.

### Position contract for the replacement writer

Carry owner, revision, container path (including note or table cell), block or
atom key, UTF-16 offset and before/after affinity. Use half-open text ranges.
Count LF once, preserve Unicode sequences verbatim and reject surrogate splits.
Snap interactive caret movement to grapheme boundaries. An inline reference
adds zero text units. Address adjacent references by atom key and side.
Citation item order, note targets and source IDs travel with their atom.

- A move retains the key and updates the path. For an insertion at an
  endpoint, before stays and after advances. For a replacement, shift later
  endpoints by the UTF-16 length difference. Preserve the original quote
  and flag an affected selection for review when its meaning is uncertain.
- On split at offset k, move endpoints beyond k to the new right block at
  offset minus k. At k use affinity. On join shift right endpoints by the
  old left length and keep the left key. Retain the inverse mapping.
- Apply the map atomically to annotations, review ranges and frame bindings.
  A deleted or ambiguous target keeps its original rich context for recovery.
  With no edit map, allow only a unique quote and context match in the right
  flow. Never redirect to the next equal paragraph. Recheck assistant edits
  against the base, range, element and neighbor fingerprints before applying.
  A mapped cursor alone cannot authorize a stale mutation.

## Conversion table

Read and validate each input with its own reader before conversion. Version
the new document, stylesheet, archive records, snapshot and command protocol
independently. Bind hashes to format and canonical bytes. Preserve the exact
input when an upgrade, reference or validation fails.

| Current form | Conversion and invariant |
|---|---|
| Core `Chapter.ManuscriptJson` v7 | Keep chapter ID, manuscript revision, ordered content, notes and owned keys. Rebuild plain text and search from semantic text. |
| Edition chapter override | Keep chapter ID under the edition target, override revision, base Core revision and plain-text hash. Preserve absence as inheritance. |
| Publication section | Bind to section ID and revision. Preserve ordered placement, bound fields and release scope outside the fragment. |
| Designed Page semantic content | Bind to content ID and revision. Retain Core and release content independently, page IDs, repeated placements, frame endpoints and separate canvas geometry. |
| Book Text Styles, direct formatting, fonts | Keep catalog metadata and immutable roles. Emit shared rules once and local exceptions per document. Preserve explicit false and zero. Clearing removes the declaration. Verify font and image dependencies by identity and bytes. |
| Annotations, citations, notes, links | Preserve original quote, context, resolution state, target, atom and source IDs. Apply one import map to every owner and dependent reference. Do not infer a match by text alone. |
| Historical manuscript v1–v6 and legacy JSON project exports through v31 | Use the supported [import adapters](../../Lorekeeper/ImportExport/ProjectImportJobProcessor.cs) first. Compare at upgraded v7. Allocate missing identities once at import. Keep adapters read-only. |
| [Project archive](../../Lorekeeper/ProjectArchive/ProjectArchiveContracts.cs) envelope 1, records 6 | Verify manifest, dependencies and paths, then decode v7. Bump records and manuscript version for new writes. Retain old readers and remap assets and source references in one transaction. |
| [History snapshots](../../Lorekeeper/VersionHistory/Snapshots/VersionHistorySnapshotReader.cs) through v13 | Verify original hashes before adaptation, including pre-v9 manuscript upgrades. Write a new version only for new snapshots. Restore selected content with fresh live revisions and explicit identity mappings. Never rewrite committed trees. |
| Session journal, batch v1, undo, receipts and pending imports | Reconcile using the original protocol, hashes and request identity. Keep incompatible work as complete rich drafts with resources. Start a new generation after migration. |
| Assistant `agent-manuscript-v4`, styles v1, MCP transfers | Keep bounded semantic projections, authorization, exact IDs and revision checks. Version changed shapes. Finish or invalidate old transfer baselines and reconcile receipts before new writes. |
| Word import, text, Markdown, HTML, EPUB, DOCX, preview and Press | Adapt at the semantic boundary. Regenerate derived output with versioned exporters. Keep prior approved artifacts and their hashes. Never treat private XHTML as ready-to-ship HTML. |

### Safe handoff and rollback

Today [PreserveUnsavedEdits](../../Lorekeeper/Components/Pages/Projects/ChapterBodyEditor.razor)
can return success for empty text or after an annotation failure that logs
authored text. The editor's `rebaseOntoServer` removes pending journal entries
and can queue a full replacement against a refreshed base. Treat these as
current recovery risks. This decision does not fix the live paths.

1. Before switching, persist the whole rich draft, resource dependencies,
   base version, selection, target, session, sequence, batch ID and request
   hash. Keep authored content out of logs. On preservation failure keep
   the journal and visible draft, pause the affected reset and offer retry.
2. Check ownership, permissions, revision, generation and fingerprints.
   Commit content, rule changes, reference maps, sequence and receipt in one
   transaction. Retry uncertain delivery with identical bytes. Reject the
   same identity with a different hash. After a crash retrieve the committed
   result first. Acknowledge only after durable local reconciliation. Remove
   only the reconciled entries. Keep both rich versions on conflict.
3. At Phase 6, fence writers and verify a protected backup and restore.
   Convert a separate copy with a resumable inventory by owner, source
   version and digest. Require exact canonical recovery, dependency closure
   and verified reopen before activating the new writer. On failure retain
   the original store and pending work. Before new edits, rollback selects
   that verified original. After edits, preserve the new store and recover
   subsequent changes explicitly before any rollback.
4. Remove the old writer at cutover. Keep versioned import and restore
   readers. Retire the prototype once production readers pass the same
   cases. Still required are bounded hostile-input parsing, canonicalization,
   offline key reservations, real restart recovery, full export and layout
   parity, and protected migration rehearsals. Phase 2 can independently
   define the Press job. Lorekeeper supplies the effective edition and
   policy. Press resolves the supplied style rules once for preview and PDF.
