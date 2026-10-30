# Persistence, migrations, and import architecture

## When to read

Read this chapter when a change touches SQLite, `AppDbContext`, EF migrations,
repositories, write leases, revision tokens, project mutation coordination,
backup/recovery, startup migration order, import/export, durable jobs,
artifact bytes or hashes, local data placement, credentials/tokens, or the
authorized application-test boundaries. Read it with
`publishing-model.md` or `press-production.md` for publication rows, render and
package freshness, and native artifact semantics. Read it with
`manuscript-authoring.md` for manuscript/schema/history data, and with
`composition-media.md` for image/font/composition ownership and migration
relationships. Read it with [`version-history-sync.md`](version-history-sync.md)
for the separate deterministic Git snapshot, checkpoint, restore, and remote
transport boundary.

This chapter is the persistence and data-safety authority. Runtime services
must use its operation and repository boundaries rather than circuit-scoped
EF state, ad hoc SQL writers, or direct database paths. Historical migrations
are immutable schema history; current runtime compatibility belongs in forward
migrations and guarded transformation services, not in retained obsolete
runtime branches.

The frequently used browser-development database is `Lorekeeper/lorekeeper.db`
relative to the repository root. It contains developer working data, not a
disposable fixture. Migration validation must use a copied database and
must never mutate this developer-owned original.

New Contest batches store a versioned immutable task/target/context envelope in
the existing `ContestBatch.ContextSnapshotJson` field. The envelope records the
coordinator-established prose task, stable boundary anchors, expected source
revision, captured candidate system prompt, and quoted evidence in envelope v3
without requiring a schema migration. Older bare
context snapshots remain valid historical audit payloads; unresolved legacy rows
are never reinterpreted as new prose-runner input after restart.

The forward `PreserveChatResponseProtocol` migration adds nullable
`ResponseMetadataJson` to all six conversational message families, revision-worker
messages, and contest candidates. Version 1 stores reasoning protocol separately
from display text, plus connection ID, model ID, a SHA-256 endpoint fingerprint,
finish reason, incomplete status, and usage. The same version-1 JSON envelope now
also carries transport provenance, effective cache mode, cached-input count, and
named cache-write counts without an EF schema change. An absent transport means
the historical Chat Completions protocol; switching to a native transport never
replays those incompatible opaque blocks. Exact native response blocks are kept
for active-turn tool follow-ups and durable audit, not cross-turn tool replay.
It stores no credentials or raw endpoint URL. Pre-migration rows remain null; legacy/foreign-model prose is quoted
history, and protocol is restored only to the originating connection/model.
Ingest rounds retain equivalent response data and partial prose in existing job
event payloads. These operational records remain outside canonical version history
and portable project creative-state exports. Migration coverage verifies old
transcripts and exact opaque metadata storage.

The forward AddWorldWorkspace migration preserves Research conversation/message
identities, selected models, attachment surface identities, and cached webpage
conversation provenance while renaming their runtime ownership to World. It adds
one empty WorldBrief row per existing project, with Markdown Content and a
concurrency Revision. New projects create an empty brief.

Archive-record schema 4 carries WorldBrief in both full and non-structural
documents. Record predecessors and legacy JSON adapt to an empty brief. Import
fills an empty destination brief, preserves an identical brief, and refuses
conflicting nonempty content inside the rollback-safe transaction. Graph voice
properties travel with their entities and remapped entity identities.

The forward GenericPrinterDimensions migration adds four nullable
PublicationEditions columns for the user-entered paper thickness, spine
allowance, case wrap, and case hinge of Other printer print releases. It maps the
eight retired paper-specific Generic profile keys to the three per-process
`UserDefined` keys for each construction and stamps those rows with registry
`2026.10.1`. Existing rows keep null dimensions, so their releases report
`PRINTER_DIMENSIONS_REQUIRED` instead of preparing from an estimated caliper.
Named-vendor rows are unchanged. Startup migration stages that read releases
through the current model on older schemas add these columns temporarily and
remove them before the migration owns them, as with the citation-style
compatibility column.

Archive-record schema 5 adds an optional `printerDimensions` object to
publication releases. It is written only when entered, so schema 1-4 records
read unchanged. Import rejects dimensions on a named-vendor or digital release
and values outside the application's ranges, rolling back the whole import.
Legacy and archived Generic profile keys map to the per-process `UserDefined`
keys without dimensions.

The forward AddWorldWorkingNotes migration adds non-null `WorkingNotes` text
(default empty) and an independent `WorkingNotesRevision` to WorldBriefs, so a
notes save never conflicts with a brief edit. Existing brief content and
revisions are unchanged.

Archive-record schema 6 adds optional `worldWorkingNotes` to full and
non-structural documents. Schema 1-5 records and legacy JSON adapt to empty
notes. Import applies the World Brief rule: fill empty destination notes, keep
identical notes, and refuse conflicting nonempty notes, rolling back the import.

The forward RemoveOpenAiAccountEmbeddings migration deletes the singleton
embedding configuration when it references an account-backed `LlmProvider`,
because OpenAI account connections no longer serve embeddings. Provider,
account, token, and stored vector rows are unchanged; semantic features remain
disabled until another embedding connection is tested and saved.

The forward AddVoiceWorkspace migration renames the Writing Coach conversation
and message tables to Voice, preserving IDs, transcripts, protocol metadata, and
model selections, migrating attachment surfaces, and adding sample Revision.
Voice profiles remain canonical graph properties carried by archives and history.

## Scope and ownership

`PreservePublicationBlockIdentifiers` advances the page-map EF model from GUID
to string block IDs. SQLite already stores this column as non-null TEXT, so the
migration preserves existing rows and indexes without rewriting data. New maps
retain exact manuscript identifiers, including non-GUID and case-sensitive IDs;
manuscript content and references are unchanged.

`AppDbContext` owns the EF model and relationships for projects, Book Briefs,
outline, graph, manuscripts, annotations, page setup, styles, fonts, images,
chats, ingest/import, publishing, composition, jobs, and audit state.
`IAppDatabaseOperationFactory` and `AppDatabaseOperations` own short
no-tracking read and tracking write lifetimes. `DatabaseRepositories` owns the
operation-scoped repository bundle; repositories stage changes but never
commit. `ProjectMutationCoordinator` owns project-scoped serialization for
manuscript-reference writes and asset/style deletion integrity.

`IDatabaseMigrationRecoveryService` owns provider-specific backup paths,
owner-only permissions, SQLite Online Backup creation, restore confirmations,
scheduled restore markers, recovery-shell creation, backup discovery, and
protected pruning. `IDatabaseStartupMigrationService` is the one ordered
schema/data migration orchestrator used by the real host and migration-safety
fixtures. It applies scheduled restores and recovery markers before ordinary
EF operations or background workers begin.

`ManuscriptMigrationService`, `VisualCompositionMigrationService`,
`AuthoringPageMigrationService`, `PublicationEditionMigrationService`,
`PublicationCoreMigrationService`, `PublicationPressMigrationService`,
`PrintArtifactProfileMigrationService`, `PublicationSectionMigrationService`, and
other feature migration owners each own their guarded transformation contract.
They create protected backups, validate pre/post invariants, journal progress,
and delegate failure to the shared recovery service. Applied EF migration files
remain immutable; these owners do not make historical files into runtime
compatibility code.

`IProjectImportExportService` and `ProjectImportExportService` own the portable
project document boundary. `ProjectImportJobProcessor` owns transactional
application of a validated versioned document, ID remapping, reference/source
scope rules, report rows, and post-commit index refresh. Import jobs and other
background work use durable records, queues, and workers; a Blazor circuit or
renderer process never owns their lifetime.

Version history is a separate transformation boundary. SQLite remains the live
authority; `VersionHistorySnapshotWriter` emits only the deterministic canonical
creative areas documented in [`version-history-sync.md`](version-history-sync.md)
to an app-managed bare Git repository. It never serializes the SQLite file,
provider credentials, chats, jobs, derived projections, or generated
publication artifacts. Restore/import uses the same project mutation lease,
database write lease, and transaction ordering as other guarded transformations
and repairs projections only after canonical rows commit.

The `ProjectVersionOperation` journal is also the durable boundary for automatic
checkpoint pushes. A successful checkpoint inserts deduplicated remote/target
intent rows in the same database write transaction. A startup-gated hosted
worker reclaims pending or interrupted intents through fresh scopes; its
process-local queue is only a wake-up and never replaces the journal or a
database migration.

Credential/API-key rows, OpenAI account/token rows, and provider configuration
remain within the provider persistence boundary. `OpenAiAccount` owns OpenAI
OAuth tokens; account-backed `LlmProvider` rows retain their stable IDs for
conversation and job selection. The account-ownership migration re-parents the
legacy root and direct credential-sharing children atomically, preserves token
rows and duplicate model IDs, and fails closed on ambiguous legacy ownership.
Account-backed model rows persist catalog, manual, or account-discovered origin.
Bundled effort, capability, and usable-budget metadata remains versioned
code-owned catalog data; account-discovered rows store the account-reported
efforts, capabilities, budget, and priority as non-secret
`AccountModelMetadataJson`. `AccountAvailability` (`Unknown`, `Available`,
`Unavailable`) and its check time record the last successful plan refresh, and
`OpenAiAccount.LastModelRefreshAt`/`LastModelRefreshError` record the latest
attempt with a sanitized message. The account-model-availability migration
reintroduces availability after the earlier static-catalog migration removed it;
existing rows start `Unknown` and stay usable until a refresh succeeds. Its
downgrade rewrites account-discovered rows as manual rows so earlier builds keep
the same model identities.
`OpenAiAccount.Kind` (`Codex`, `ChatGptPlan`; existing rows are `Codex`)
selects the authorization protocol and transport. A ChatGPT plan account also
persists its issued client ID, stable host ID, verified email, plan-usage grant,
not-eligible time, and welcome acknowledgement; `OAuthToken.IdToken` keeps the
latest ID token inside the credential boundary for `id_token_hint`. The
ChatGPT-plan-accounts migration adds these columns; its downgrade deletes plan
accounts with their token and model rows first, because earlier builds would
treat them as Codex logins.
`OpenAiAccount.ExternalAccountId` is the persisted request identity populated only
after a successful authorization exchange (the Codex ChatGPT account ID, or the
verified ID-token `sub` for a plan account). `RequiresReauthenticationAt` and the
sanitized last-authentication error distinguish terminal refresh rejection or a
migrated credential lacking that identity from transient refresh failure. A
reconnect does not overwrite the current `OAuthToken` row until its single-use
flow commits; terminal refresh failures retain the row, while explicit
disconnect removes it.
`ImageProvider` and `ImageProviderModel` rows are provider configuration under
the same boundary: an image provider's API key stays on its row, and the ChatGPT
account kind references its `OpenAiAccount` (restrict on delete) instead of
copying tokens. They are never exported or versioned. The image-providers
forward migration creates a default `chatgpt-account` provider with the bundled
GPT Image models only when a Codex account already holds a token, and points
every existing image job at it; otherwise no provider is created and image work
waits for explicit configuration. Its downgrade drops the provider tables and
the job column.
The forward `ExplicitImageModelConfiguration` migration removes only non-default
`Bundled` and `Discovered` image-model rows that the old refresh automatically
inserted. Each provider's existing default and every manually saved model retain
their identities and settings. Providers, credentials, authored assets, and image
job requests/audit fields remain unchanged; soft job model references do not
cascade. Future discovery is read-only, and explicit Save model is the only
Settings path that adds a model. Downgrade does not repopulate discovered models.
The local database is not an
operating-system credential vault or an encryption-at-rest claim. Secrets,
authorization codes, tokens, and sensitive payloads must never be copied into
unrelated feature entities, project exports, assistant tool payloads, or logs.

### Authoring, archive, and import persistence contract

Authoring sessions and batch receipts are durable rows. One SQLite
transaction validates a multi-target batch, applies all targets, advances its
session sequence, and inserts the request-hash receipt; same identity returns
the receipt only when the hash matches. Receipts remain until client
reconciliation acknowledgment. Undo/Redo uses its history-request ID as the
durable batch ID, so response-loss retry resolves the committed receipt before
reserving another cursor move. Checkpoint, restore/sync, publishing, assistant,
and similar consumers invoke the authoring mutation fence rather than reading
through a dirty registered client.

New portable output is streamed `.lorekeeper`; legacy JSON v1-v31 is
import-only. Capture freezes canonical project mutation, reads bounded
no-tracking descriptors, and releases the lease before compression or transport.
Import validates paths, duplicate entries, links/reparse points, compressed and
expanded limits, hashes, JSON/XML limits, and reference closure before one
transactional application. Job state is Uploaded, Staged, Validated, Applying,
Committed, Indexing, Completed, CompletedWithWarnings, Failed, or Cancelled.
Cancellation ends at Applying; a committed import cannot later be failed or
cancelled, while indexing may be retried and add warnings. Uploaded content is
hashed into an application-owned staged file before a job row is created; the
database stores only its opaque key, declared length, and SHA-256. Terminal jobs
remove their staged files. Startup fails interrupted pre-commit work, but resumes
`Committed` or `Indexing` work strictly at the post-commit indexing phase so the
creative transaction is never replayed.

`SourceExtractionVersion` is the sole normalized-text/hash authority. The M4
migration copies legacy `IngestSources.SourceText`/`SourceHash` into the
identity-preserving legacy extraction and then removes those obsolete columns;
JSON v1-v31 fields survive only in the import adapter and rollback path.

`SourceJobProcessingModes` adds the durable ingest mode and nullable pinned
extraction identity. Existing jobs default to `ExtractEntities`, retaining their
checkpoint state. Index-only jobs pin the initial ready extraction; explicit
Restart repins to the current active version after a later re-extraction. Conversion
jobs pin the legacy version and use their job identity for the newly published
version. Conversion adds all new children and changes the active pointer in one
transaction, leaving historical extraction/evidence rows and unavailable
original metadata untouched. Job mode/pinning are operational state and do not
enter project archive or history payloads.
Local re-extraction publishes the new extraction and its queued index-only job in
the same save. Initial preprocessing attempts can exist before a job is created;
startup recovery marks pre-host interrupted attempts failed without changing
original bytes or activating incomplete extractions. Reader projections fall
back to the latest attempt only when no active extraction exists.

## Current architecture and invariants

### External operational state and atomic commands

[External Access](external-access.md) persists grants, logical workspaces, retry
receipts, source identity links, transfer captures and upload reservations as
local operational state. These tables are excluded from creative exports and
canonical Git snapshots. Grant credentials use the installation's Data Protection
boundary and never enter project content.

`ApplicationTransactions.BeginMutationTransactionAsync` joins an enclosing
application transaction through a savepoint while preserving ordinary standalone
service transactions. External content, safe actor provenance and its immutable
request/outcome receipt commit together. `MutationCommitEffects` defers process
effects until commit and attempts every effect even if another fails. A durable
projection-repair receipt preserves successful content while derived work retries.

The application stores local state in SQLite through `AppDbContext`, including
provider/OAuth configuration, projects, Book Briefs, outline/graph state,
transcripts, review/contest state, writing samples, ingest/import jobs, images,
entity visual links, fonts, publication state, composition, and binary
assets. Image-generation partials are job-owned binary artifacts until
explicit promotion moves one into the ordinary project image library; SQLite
deletes unpromoted partials associated with a final image when that image is
deleted. Job history is disposable operational state and follows a
terminal-sibling purge on next use: creating an image-generation, ingest,
editor-revision, import, or publication-preparation job first deletes terminal
sibling jobs for the same project/edition, with their child rows removed by
cascade, and startup recovery sweeps unpromoted partials left by terminal jobs.
The applied `PurgeTerminalJobsWithChildren` migration removed orphaned child
rows once; migrations are immutable applied history, not active code paths.
SQLite startup uses a busy
timeout and WAL journal mode. sqlite-vec and
internal FTS5 structures are initialized outside ordinary EF migrations and are
regenerable indexes, not authoritative project data.

Runtime code receives `IAppDatabaseOperationFactory`, never a circuit-scoped
`AppDbContext`. `OpenReadAsync` creates a no-tracking context for one database
block; callers fully materialize entities/DTOs before disposal. `OpenWriteAsync`
acquires the singleton process-wide write lease and creates a short tracking
context whose operation alone owns `SaveChanges` and disposal. Project-scoped
writes acquire the project mutation lease first. The required lock order is:

1. project mutation lease;
2. database write lease;
3. SQLite transaction.

Nested helpers borrow the active operation instead of opening another writer.
Longer authoring-fence consumers hold only the project mutation lease and enter
an explicit caller-side same-project sharing scope; they never retain a write
operation or EF context across the consumer callback. A nested different-project
lease request fails closed.
Raw FTS5 and sqlite-vec mutations use the same write coordinator. No EF context
remains alive across model streaming, provider/network calls, render waits,
retry delays, or background polling. Repositories attach only intended root
entries for detached mutations; they do not attach detached navigation graphs.

Application-managed revision tokens are the concurrency contract. Explicit
revision predicates treat zero affected rows as conflicts, while EF concurrency
misses identify stale work without graph-wide merging. Interactive editors
reread and adopt the authoritative snapshot; out-of-order autosaves are
ignored rather than replacing the editing surface with an error. Revision-checked
assistant applies, guarded imports, and atomic server workflows reject stale
mutations before partial writes. The only bounded ordinary save retry is for
transient SQLite locks. Protected migrations may intentionally retain a
tracking context across explicit backup/schema/validation phases, and guarded
imports may share one transaction, but neither leaks tracker state after
rollback.

Every guarded migration creates a protected SQLite Online Backup, performs
integrity checks, transforms data transactionally, validates row counts,
foreign keys, hashes, ownership, artifacts, packages, and unaffected data, then
journals completion. Failures preserve the original backup and open a
projectless recovery shell. A scheduled restore is applied during the next
startup before normal migrations/workers. Recovery UI exposes only redacted
state and requires a short-lived explicit confirmation. Backup pruning never
removes a backup referenced by a running/failed journal, scheduled restore,
active recovery state, or protected transform.

Recovery-shell schema replay removes temporary startup compatibility columns
from the restored working copy before their owning EF migrations run, including
Review Edits, section start/order, recto chapter starts, and print artifact
profiles. This uses the same guarded removal helpers as normal startup and
leaves the protected source backup unchanged, so duplicate-column errors do not
replace the original migration failure or prevent access to Data Recovery.
Startup also provisions print-setting compatibility columns after the Press
schema boundary creates publication tables on fresh or sufficiently old
databases, before the composition migration reads them with the current model.
The composition geometry repair can remain pending after later schema upgrades.
Its edition read supplies defaults only for absent Core columns, retaining every
stored edition field, and its cover read omits retired cover copy.
These reads support both historical and current schemas without duplicating
column names or changing stored release overrides and cover content.
The Core Book data transform also supports schema cleanup that completed before
its journal: once release typography is removed, it reads the project page setup
that now owns typography. After default-release cleanup it uses the existing
deterministic release ordering instead of querying the retired default flag.
Missing page setup fails closed; projection checks still verify that release
content and effective settings survive the deferred transform.

The guarded startup order matters. The migration owner targets a historical EF
schema only when that schema migration is pending; a later unrelated EF
migration must not downgrade current application tables. Publication/Press
schema advancement shares a database-scoped process-local and crash-releasing
cross-process lease with the edition recovery handoff, preventing two startups
from entering the known SQLite table-rebuild/history-write window together.
Expected publication tables must exist before a cutover proceeds. Malformed
markers are quarantined: pending work restarts from a fresh protected snapshot,
while an already-applied cutover restores the newest protected source backup in
the projectless recovery shell.

The current persisted manuscript document is v7. Older v1-v6 documents and
historical/review payloads are upgraded only at guarded startup or isolated
versioned import boundaries. `ManuscriptDocument.CurrentSchemaVersion` and
`docs/schemas/manuscript-v7.schema.json` are the current-format authorities;
names such as `SchemaV3MigrationName` or “manuscript-v3 import” identify
historical transforms and must not be renamed merely to make prose look
current. Malformed current manuscripts, structurally invalid documents, and
malformed non-result audit payloads fail closed into protected recovery. Legacy
plain text is permitted only in its documented historical audit boundary and
is preserved byte-for-byte.

The v7 data migration scans chapters, release chapter overrides, publication
sections and matter, Designed Page content and predecessor compositions, books,
contest/revision payloads, and structured audit JSON under one protected
transaction. It upgrades v5/v6 directly, preserves the historical v1-v4 journal
identity for older or mixed payloads, validates normalized-text hashes, and is
idempotent on restart. Recovery restores the protected source database and
replays its unapplied EF boundaries without removing columns whose owning
migration was already recorded.

The manuscript migration preflight validates contest source snapshots
independently of the retired `AcceptedManuscriptJson` column, which is absent
from the current schema. Non-empty candidate proposals and drafts must be
structured v1-v7 documents; failed, invalid, pending, and running candidates
may legitimately retain empty proposal/draft fields, while completed and
selected candidates require a proposal. Legacy v1 discovery and upgrade also
includes `DraftManuscriptJson` when that optional column exists. Empty candidate
proposals remain empty during legacy transforms so an unsuccessful historical
runner is not rewritten as an empty manuscript.

The structured-manuscript cutover validates legacy paragraph counts, bounds,
anchor hashes, projection equality, normalized-text hashes, and visual anchor
mapping before commit. Legacy illustrated-prose layouts use runtime-authoritative
paragraph indices; stale advisory hashes may be recorded, but malformed hashes,
invalid indices, ambiguous mappings, and projection mismatches fail closed.
The Review Edits transition is an ordered, protected forward migration. It
renames the project workflow column to `ReviewEditsEnabled`, adds contest source
revision/hash, selected-candidate, and candidate-draft fields, and then
materializes any unresolved legacy `AiChange`/`AiChangeBatch` effective draft
into the owning live state in dependency order. Only after identities,
revisions, hashes, ownership, and relationships validate does cleanup remove
the obsolete staging/baseline tables and runtime contracts. The old names are
accepted only inside this guarded migration boundary; they are not current
workflow state. An unresolved legacy contest is converted to isolated durable
candidate drafts, its live target is restored to the captured original when
needed, and the project-wide Editor lock is enabled. Missing or conflicting
originals/drafts fail closed into the existing recovery boundary with the
protected backup retained. `DetachedAt` remains current schema; startup removes
history-only detached composition remnants because process-memory Undo/Redo is
necessarily empty after launch.

The composition, authoring-page, Core Book, edition-content, print-artifact-profile,
and publication-section cutovers each preserve semantic IDs, assets, foreign
keys, artifacts, hashes, packages, audits, and unaffected rows while removing
obsolete runtime columns/contracts only after validation. Existing artifacts
retain bytes/hashes and are marked Legacy when a new source/provenance model
means regeneration is required.

The configurable chapter-start migration adds default-false columns to Core
Books and releases. Because historical owner migrations rebuild those tables
through immutable models, startup supplies temporary compatibility columns at
each such boundary, removes them immediately before the current EF boundary,
and then lets the forward migration own the durable columns.

Legacy project export v31 is the final JSON format and is import-only. Its
adapter retains the durable print registry/profile fields, removes finish, and
accepts v20-v26 legacy
`printRegistryVersion`, `printProductKey`, and ignored `printFinish` fields only
at that boundary. New `.lorekeeper` full archives use archive-record schema 6
and include the current v7
manuscript model, Core/release annotations, the complete retained-source closure,
page setup, independent Designed
Pages with Core/release content and authored variants,
Core Book including its paginated chapter-start policy, sparse release overlays
including an explicit policy override when present, edition snapshots,
publication sections, cover surfaces, Book Text Styles, visual references, and
project-owned font families/faces with binary hashes. Version 26 adds print
project use, identifier mode, cover submission mode, provider-neutral template
evidence, and spine direction. Pre-v26 imports preserve existing behavior with
for-sale, user-supplied ISBN, measured full-wrap, and top-to-bottom defaults.
Legacy version 30 removes the cover-owned back-copy value and makes the visible effective
publication Description the sole descriptive-cover source. Current exports write
only `description`/`{{description}}` bindings. The legacy v1-v29 adapter rewrites the
retired binding in primary and exact-surface scenes and discards its hidden value;
it never overwrites the imported Book or release Description. Version 31
replaces chapter/section-owned page compositions with reusable project pages;
versions 1-30 are adapted only while importing. Import validates
current token names and rejects unknown `{{token}}` references while continuing
to accept exact bare canonical bindings as shorthand.
Non-structural archives apply their own dependency-traversal policy, omit source
evidence outside that closure, and include explicit warnings. Jobs, operational
review rows, temporary
visual candidates, unselected source bodies/provenance, assistant transcripts,
model selections, unpromoted image partials, and other operational review state
remain working-database data and are excluded. The current archive records only
`ReviewEditsEnabled`; a versioned legacy import may read the old preference
field at its input boundary, but current output never writes that alias. Manual
Undo/Redo is process memory only and therefore is also absent from every export
without adding database rows.

Archive import allocates explicit bibliography and source-location ID maps before
rewriting citations in chapters, release overrides, sections/matter, Designed
Pages, tables, and notes. Missing dependencies or a location belonging to a
different bibliography source abort the import transaction. Non-structural
archives retain independent bibliography records and source-linked records cited
by included manuscripts. Capture checks ownership before omitting source IDs and
source-location references, while preserving bibliography IDs and textual locators;
import restores the metadata with newly mapped identities. Core citation
style and release style/override fields travel through publication export DTOs
and restore. Citation-schema history snapshots validate the same reference
closure before restoration.

Bibliography saves and source detachment use the authoring fence and project
lease. Source changes clear the record's evidence links throughout current
manuscripts and retained matter in the same database transaction, preserving the
bibliographic metadata and textual locators. Detachment checks the opened record's
timestamp; affected authoring generations are invalidated so older history cannot
restore detached evidence. Metadata-only edits retain manuscript Undo history.
Review notifications and derived-state refresh follow commit. The shared
`AuthoringTargetMutationService` routes citation and batch mutations through the
same owning chapter, section, and Designed Page services.

`ProjectArchiveLimits` is bound once from `ProjectArchive` configuration and shared
by capture, export, upload, and job processing. Defaults permit 8 GiB compressed
input and 16 GiB expanded content, with 512 MiB per entry, a 4 MiB manifest, and
10,000 entries. Legacy JSON retains its separate 1 GiB ceiling. Export bounds
actual ZIP bytes as they are written and includes manifest bytes in expanded
accounting. Non-seekable input must pass through bounded temporary staging before
ZIP validation, avoiding the ZIP reader's aggregate memory fallback. Tests use
poorly compressible input with small configured limits; this is contract evidence,
not a native multi-GB memory measurement.

Archive creative state contains binary metadata only. Import validates font
binaries individually before acquiring the write transaction, then reads and
saves one image or font face at a time from the validated staged archive. Saved
binary entities are detached from EF tracking; image lineage is restored from ID
maps after all images exist. All writes remain inside the import transaction, so
failure still rolls back the complete import. Legacy JSON remains a bounded
aggregate compatibility reader.

Retained-source archive import likewise saves and detaches each source and its
extraction/evidence rows inside the outer transaction. Extraction text is released
after that source's locations have been validated; only identity maps persist
across the library. A later publication or asset failure rolls back these earlier
source writes as well as the rest of the import.
Archive creative-state capture includes source identities/provenance but no
source bodies or asset bytes; their owning traversal reads them individually.
Full archives retain provenance from every retained source, independently of
Book Brief canon selection. The obsolete aggregate JSON export route and binary
hydration branches are removed; v1-v31 JSON remains an import boundary only.
Archive canon selections validate against the source index, while predecessor
JSON validates against its embedded source records. Non-structural archives omit
source provenance nodes along with source bodies and evidence links.

Intermediate edition-content and publication-section schema transitions restore
citation compatibility columns after rebuilding their tables and before querying
with the current EF model. Compatibility columns remain a guarded startup
transition, not a second runtime schema.

The bibliography migration copies legacy access timestamps into calendar-date
components. A forward cleanup migration removes the superseded `AccessedAt`
column without changing prior migration history. Copied predecessor-database
coverage checks leap-day and absent dates, bibliographic identity and metadata,
and preservation of the original recovery database.

`PublicationInteriorPagination` caches a derived interior page count together
with its pagination fingerprint, Press renderer version, and producing profile
ID. This snapshot exists only to give print-cover geometry an authoritative spine
before a full interior artifact is prepared. It does not advance the edition
revision and is reused while the renderer and pagination-affecting interior state
still match; the profile ID is retained as provenance rather than a cache key.
It remains operational state:
project export/import and version-history snapshots omit it and regenerate it
when cover editing is next attempted.

Direct `ProjectReference` rows are deliberately omitted from both export kinds.
When outgoing links exist, the serialized document warning and returned file
warning must contain the same explicit omission text. Imports never infer links
from names or slugs. Legacy JSON full imports include only selected canonical
source bodies/evidence; unselected sources remain absent. `FullArchive` uses its
source index as authority and restores the complete retained-source closure.
Source and child IDs are remapped inside graph evidence/citations, selected-canon
mappings are restored, and lexical/context indexes rebuild without rerunning
extraction.

An import is one coherent transaction across project direction, images, fonts,
styles, structure, editions, publication sections, graph state, and supported
artifact metadata. Validation failure rolls back the destination mutation before
the failed job/report is recorded. The Completed job state commits in the same
transaction. Context/vector index work is deferred until the transaction
boundary and then rebuilt from committed state; post-commit indexing may add a
warning but cannot relabel committed imported data as a failed import. Older
formats are handled by isolated transformers only, and unsupported or
foreign custom-font keys fail closed rather than persisting an unsafe reference.

Durable job rows are the restart/reconciliation boundary for project imports,
ingest, image generation, embedding rebuilds, editor revision, publication
rendering, and preparation. Startup marks interrupted work according to each
feature’s contract; a queue or component must not assume in-memory progress is
durable. Migration fixtures use the same startup orchestrator and real import
path as the application rather than a parallel test-only migration sequence.

Desktop development stores SQLite in the repository by default. Packaged builds
resolve per-user application-data storage so installed, portable, and mounted
DMG locations remain disposable. Database files, verification databases,
temporary migration backups, and publish output are local ignored state. Port
and OAuth redirect configuration remain local-host-only unless an explicit
security architecture change expands exposure. Version-history repositories use
the separate development `History/` root (ignored by the source repository) or
packaged `%LocalAppData%/Lorekeeper/History/<repository-id>.git`; they are not a
SQLite backup or a portable v26 export. The Store MSIX leaves filesystem
virtualization on, so Windows redirects these per-user paths into package
storage that survives updates but is deleted on uninstall; exports and GitHub
sync are the user's durable copies there.

`Persistence:BlockSchemaMigrations` (off by default, on in the
`electron-installed-data` launch profile) lets a development build open an
installed release's database without moving its schema. `DatabaseSchemaChangeGuard`
runs before `DatabaseStartupMigrationService`, so before scheduled restores,
compatibility-column repair, and migrations. It fails startup closed unless the
applied EF migrations exactly match the build's, in either direction. It does not
detect data-only startup conversions that ship without an EF migration.

Image-upscale lineage is durable portable state. V29 and later preserve parent identity
and structured upscale metadata, remap parents on import, and fail closed when
a v29 derivative names a missing parent. A non-structural export that includes an
upscale includes omitted ancestors transitively so the package remains valid.
Older inputs remain accepted through the versioned adapter; historical
`Resized` assets whose metadata identifies `print-resample` are reclassified as
`Upscaled` without changing their bytes or provenance.

The forward database migration adds the persisted preparation-summary JSON.
Database image sources are stored by enum name, so existing `Imported` rows
remain unchanged when `Imported = 5` and `Upscaled = 6` become the current code
values. The migration reclassifies only stored `Resized` rows whose historical
metadata proves they were print resamples. Existing preparation jobs and
unrelated imported/resized assets are preserved; older portable JSON's numeric
source value is handled separately by its versioned import adapter.

Image-generation jobs now persist normalized model, quality, output format,
compression, and `Background` settings before provider dispatch. The forward
background migration assigns existing jobs `auto` and preserves their audit
history; provider-reported model and quality remain separate result provenance.
Jobs also keep a soft `ImageProviderId` (no foreign key or cascade) beside the
non-secret `Provider` label, so deleting a provider leaves history intact and
fails only its unfinished jobs.

The cover-description forward migration rewrites persisted primary and
exact-surface scene bindings to `description`, then drops the obsolete
`PublicationCoverDesigns.BackCopy` column. The downgrade recreates the column
from each release's Description and rewrites the bindings back so the historical
runtime remains internally consistent.

The scoped-publication forward migration adds render scope and trusted cover
page-count dependency to render jobs and replaces each preparation's single
render link with Book, Interior, and Cover links. Existing artifact bytes,
hashes, rows, and digital/Core Book history are preserved. Previous combined
physical render jobs and their artifacts are marked legacy so they remain
downloadable historical data but cannot satisfy scoped production preflight;
non-physical preparation links move to the Book slot. Interrupted legacy
physical jobs are not recovered into the current scoped render queue.

## Key files and file families

| Path or family | Primary responsibility |
|---|---|
| `Lorekeeper/Persistence/AppDbContext.cs` | EF Core model, relationships, indexes, JSON property bags, concurrency, target normalization, and transient SQLite lock handling. |
| `Lorekeeper/Persistence/AppDatabaseOperations.cs` | Operation-owned read/write contexts, process/project leases, lock ordering, nested operation sharing, and commit/disposal. |
| `Lorekeeper/Persistence/Repositories/DatabaseRepositories.cs` | Operation-scoped repository bundle and stage-only repository contract. |
| `Lorekeeper/Persistence/Repositories/` | Feature repository implementations that stage rows and never commit independently. |
| `Lorekeeper/Persistence/ProjectMutationCoordinator.cs` | Project-scoped serialization for manuscript-reference and asset/style deletion integrity. |
| `Lorekeeper/Persistence/SqliteConnectionSettings.cs` | Local SQLite paths, PRAGMAs, WAL, busy timeout, and packaged per-user placement. |
| `Lorekeeper/Persistence/DatabaseMigrationRecoveryService.cs` | Protected backup/restore, markers, recovery shell, confirmation, discovery, and pruning. |
| `Lorekeeper/Persistence/DatabaseStartupMigrationService.cs` | Ordered startup migration/recovery orchestration and readiness-boundary integration. |
| `Lorekeeper/Persistence/DatabaseSchemaChangeGuard.cs` | Opt-in pre-startup refusal to open a database whose applied EF migrations differ from the build's. |
| `Lorekeeper/Persistence/Migrations/` | Immutable EF schema history and current model snapshot; never edit applied files. |
| `Lorekeeper/Manuscripts/ManuscriptMigrationService.cs` | WAL-safe structured-manuscript migration, recovery, validation, journaling, and current v7 upgrade across every persisted manuscript-bearing payload. |
| `Lorekeeper/Manuscripts/VisualCompositionMigrationService.cs` / `AuthoringPageMigrationService.cs` | Guarded visual/composition and authoring-page cutovers with protected invariants. |
| `Lorekeeper/Publish/Publication*MigrationService.cs` | Core, edition, Press, section, print-artifact-profile, and edition-content transformations. |
| `Lorekeeper/ImportExport/ProjectExportModels.cs` | Final JSON v31 portable DTOs and isolated older input adapters. |
| `Lorekeeper/ImportExport/ProjectImportExportService.cs` | UI-facing Full/Non-structural export, warnings, queueing, and import job lifecycle. |
| `Lorekeeper/ImportExport/ProjectImportJobProcessor.cs` | Transactional v26 import, ID remapping, rollback/report behavior, legacy conversion, and post-commit indexing. |
| `Lorekeeper/ImportExport/ProjectImportJobQueue.cs` / `ProjectImportJobNotifier.cs` | Import job dispatch and ephemeral live UI updates; the provider/background chapter owns hosted worker execution. |
| `Lorekeeper/VersionHistory/Snapshots/`, `Git/`, `Services/`, `Restore/`, and `Sync/` | Deterministic creative snapshot trees, bare Git/checkpoint metadata, guarded restore/import, explicit remote attachment, and durable automatic transport; detailed ownership is in `version-history-sync.md`. |
| `Lorekeeper.Tests/DatabaseMigrationRecoveryTests.cs` | Recovery markers, protected backup retention, and fail-closed startup behavior. |
| `Lorekeeper.Tests/DatabaseSchemaChangeGuardTests.cs` | Blocked-migration guard refusal for pending and unknown migrations without database changes. |
| `Lorekeeper.Tests/ManuscriptMigrationIntegrationTests.cs` | Real legacy WAL migration, backup/journal/hash validation, restore, and audit compatibility. |
| `Lorekeeper.Tests/ProjectExportCompatibilityTests.cs` / `ProjectImportJobIntegrationTests.cs` | v26 export/import preservation, warnings, remapping, rollback, and legacy adapters. |
| `Lorekeeper.Tests/LorekeeperPressMigrationTests.cs` | Installed-schema Press/Core projection, migration preservation, recovery, and byte/hash invariants. |
| `Lorekeeper.Tests/ScopedPublicationRenderingMigrationTests.cs` | Combined-physical legacy classification, artifact byte/hash preservation, and unaffected Digital PDF Book-link migration. |
| `Lorekeeper/Models/OpenAiAccount.cs`, `OAuthToken.cs`, `LlmProvider.cs`, `SearchProvider.cs`, `Lorekeeper/Llm/OpenAiAccountModelCatalog.cs` | Credential/configuration persistence and the versioned fallback account-model catalog; OpenAI tokens are account-owned, while API/search secrets remain in their owning provider rows. |
| `.gitignore` | Ignored local databases, migration backups, verification databases, temporary output, and repository-root publish artifacts. |

## Related chapters

- [`manuscript-authoring.md`](./manuscript-authoring.md) owns manuscript,
  styles, annotations, in-process authoring history, Git-backed Review Edits,
  and semantic editor contracts.
- [`composition-media.md`](./composition-media.md) owns image/font/composition
  relationships, deletion guards, page setup, variants, and canvas previews.
- [`publishing-model.md`](./publishing-model.md) owns Core/release/section
  semantics, effective configuration, Publish UI/tools, and projections.
- [`press-production.md`](./press-production.md) owns native Press, products,
  geometry, covers, rendering, validation, artifacts, and packages.
- [`assistants-chat.md`](./assistants-chat.md) owns transcript/runtime state;
  assistant conversations and model selections are intentionally excluded from
  project export/import.
- [`version-history-sync.md`](./version-history-sync.md) owns the Git-backed
  snapshot, checkpoint, restore, clone, and synchronization boundary; SQLite
  rows remain the live state and Git history is not a database backup.

## Relevant verification

Persistence and import/migration changes require the solution build and the
approved data-safety tests:

```powershell
dotnet build Lorekeeper.sln
dotnet test Lorekeeper.Tests\Lorekeeper.Tests.csproj
dotnet test Lorekeeper.Tests\Lorekeeper.Tests.csproj --no-restore -c Release --filter "FullyQualifiedName~ProjectReferenceMigrationTests|FullyQualifiedName~V25ExportPreservesRectoSettingsWarnsAndDoesNotInferProjectReferences"
```

For startup behavior, only with explicit authorization, run the HTTP profile, confirm no startup
exception, and terminate the host:

```powershell
dotnet run --project Lorekeeper --launch-profile http
```

Review migration changes against protected-backup, journal, lock-order,
foreign-key, row-count, projection-hash, artifact-byte/hash, rollback, and
recovery-shell invariants. Search for obsolete runtime names, old schema fields,
deleted migration paths, and accidental compatibility shims. Confirm applied
EF migrations are unchanged and that every new schema change has a forward
migration. Do not run destructive restore/delete operations as part of routine
documentation or source verification.

The repository’s approved .NET tests are limited to the data-safety core:
startup database migration, versioned project import/export, archive and history
preservation and fail-closed behavior, and recovery. The validation chapter owns
this boundary. Do not add UI, assistant, ordinary service, provider, packaging,
or runtime-behavior suites outside it.
Provider calls, OAuth, embeddings, search, image generation, publication output,
packaging, and OS-specific behavior require explicit integration exercise before
claiming they work.
