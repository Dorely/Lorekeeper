# Assistants, Chat Runtime, and Review Workflows

## When to read

Read this chapter completely before changing any user-facing assistant, shared
chat UI/runtime, prompt composition, model selection, tool schema or payload,
tool streaming, transcript persistence, context compaction, Review Edits,
Contest Mode, or Editor revision workers. Also read it when changing an owning
domain service in a way that affects assistant parity, mutation notices,
revision checks, or post-tool refresh behavior.

Pair it with the chapter for every domain a tool reads or mutates. In
particular, use [narrative-context.md](narrative-context.md) for canon and
retrieval, [manuscript-authoring.md](manuscript-authoring.md) for manuscript and
annotation behavior, and [composition-media.md](composition-media.md) or
[publishing-model.md](publishing-model.md) for visual and publication tools.

## Scope and ownership

This chapter owns the six interactive assistant surfaces—Outline, Editor,
Voice, World, Images, and Publish—and their shared conversation
protocol. It covers active-turn lifetime, transcript replay, model selection,
tool invocation and streaming, prompt assembly, token accounting and
compaction, image attachments, mutation refresh signals, Git-backed Review Edits,
contests, and prose revision workers.

Feature adapters choose the charter, automatic context, and intentional subset
of domain tools for their surface. They do not reimplement domain validation or
persistence. Every mutation crosses the same owning application service used by
manual UI actions and updates live SQLite immediately. Domain chapters remain
authoritative for the state being read or changed; this chapter is authoritative
for how assistants reach those boundaries and how the user reviews their work
against Git HEAD.

## Current architecture and invariants

### External workspace audience

[External agents](external-access.md) use application-built context below chat
adapters. ContextBuilder and SystemPromptComposer accept an external-workspace
audience that omits built-in chat-reply and fresh-turn assumptions. The adapter
filters authored context against current grant permissions and uses explicit
project, chapter and Core/release targets. It creates no assistant conversation,
turn, implicit selection or internal tool-loop state. External mutation actors
identify the configured client and logical work rather than a built-in turn.

### Six surfaces over one shared protocol

`ChatTurnSurface` has exactly six user-facing values: `Outline`, `Editor`,
`World`, `Images`, `Voice`, and `Publish`. Each surface owns one
project-scoped persisted conversation and ordered messages, including a nullable
selected-provider override. Feature services adapt their repository, prompt
context, tools, and typed streaming updates to the common `ChatTurnEngine`.
`ChatSurface` provides the shared transcript, composer, model picker, image
attachments, tool chips, scrolling, and textarea behavior.
`ChatMarkdown` renders assistant text and reasoning as display-only
GitHub-flavored Markdown through Markdig, with raw HTML escaped and model-authored
links and images rendered as inert text, so a reply cannot navigate the app, open
an external browser, or fetch remote content. User messages remain plain text.

The shared engine owns the provider-facing loop: persist the outgoing user
message, stream assistant text, reasoning, and function-call argument deltas,
invoke the registered application tools, return correlated results, persist the
completed visible transcript, and emit typed updates. Tool rounds retain the
provider's `FunctionCallContent` only until its correlated tool result has been
submitted and in subsequent tool rounds. OpenAI-compatible clients preserve tool-call
extensions such as Gemini thought signatures alongside complete supported reasoning
protocol. Cross-turn replay retains conversational prose and same-connection/model
assistant reasoning metadata; historical tool calls, tool results, and model-only
visual attachments are never replayed. Legacy or foreign-model assistant prose is
labeled quoted history, without inventing missing reasoning. Images Chat
appends an app-recorded image log (image IDs, file names, and whether the user
attached or a tool returned each image) to each replayed user turn, and resupplies
the two most recent attached or produced images with the current message, so
follow-up references resolve without replaying tool results. Deleted images
drop out of the log.

Reasoning deltas (`TextReasoningContent`) stream into a collapsed-by-default,
expandable transcript section per assistant message and are persisted on the
message row. Display text is separate from versioned protocol metadata: flat
reasoning fields and structured details, signatures, and opaque values survive
assistant reconstruction and are restored only to their originating connection,
endpoint fingerprint, and model. A round that ends with no visible text and no tool
calls fails visibly ("empty response" or "reasoning without an answer") instead
of persisting a silently empty completed message; failed rounds keep any
reasoning they received. Finish reasons and usage are preserved. Output-budget
exhaustion explicitly fails the round, retains partial output, and prevents pending
tools from running. Contest candidates likewise remain incomplete on truncation.
No truncation retry or reasoning-disable fallback is introduced.

Because historical tool records are omitted on later turns, assistant prose is the
durable work log. A tool-using assistant narrates meaningful phases and closes
with a self-contained account of completed work, decisions,
verification, diagnostics, and remaining actions. That prose supports historical
continuity but never replaces fresh context or focused rereads for mutable IDs,
revisions, or project state.

`ChatTurnRuntime` is a singleton coordinator keyed by project and surface.
Feature turn runners execute scoped work outside the Razor component lifetime,
buffer updates for reopened panels, and preserve explicit Stop as the
cancellation path. Active-turn ownership must not move into a component or
SignalR circuit. Surface-scoped maintenance leases make reset atomic against an
active or newly starting turn across windows.

Panels read their subscription with `ReadBatchesAsync`, which yields every
buffered update as one ordered batch, and apply each batch through the shared
`ChatTurnUpdateBatch` in one dispatcher callback with one transcript token
recount and one render. The cost of a streamed fragment therefore never scales
with the transcript, system prompt, or accumulated tool arguments. This keeps
the circuit dispatcher responsive while a large tool call streams, so the
authoring-fence flush that a manuscript mutation sends to the open editor
answers within its response timeout instead of queuing behind per-fragment UI
work.

Reset keeps the existing conversation root and its exact `SelectedProviderId`,
including a soft reference to a deleted or unavailable provider. It clears the
surface's message-owned image attachments, replaces all transcript messages with
that surface's normal initial greeting in one owning database write, and leaves
the root available for the panel's existing full reload path. The maintenance
lease prevents an active or newly starting turn from racing this replacement.

Chat data is the retained exception to the disposable job-history rule applied
elsewhere: transcripts, tool-call rows, and their visual BLOBs persist until
the author presses Reset, which permanently deletes them through the owning
cascades. Compaction is in-memory only and never rewrites persisted rows.

The composer stores unsent text in unencrypted browser/Electron local storage,
keyed by project and surface. Drafts survive remounts, navigation, and circuit
reloads without crossing project or assistant boundaries and are deleted on
send. They are outside SQLite, backups, and project export; clearing site data
removes them. Temporary selected attachments are not part of the draft, while
pasted or uploaded images are normal project assets and message associations.

Images Chat builds one authoritative snapshot of the union of current-message
and persistent conversation attachments at the start of each turn. The provider
receives an ordered attachment manifest containing each image's complete project-
library metadata and, when the selected provider is vision-ready, the full
image bytes. That same snapshot is available to the Images tool context:
`list_project_images` excludes its IDs and `read_project_image` short-circuits
them without another repository read or another visual delivery. Because
cross-turn replay omits images and providers do not retain Lorekeeper's
binary context, a later turn must resolve and resubmit its persistent attachment
bytes once; this is distinct from redundant tool-driven rereads within a turn.
The Images context also carries the World Brief and a Canonical Entity Visual
References item listing every entity's canonical images by ID; pixels are
supplied only for entities named in the current message.
The one exception is `read_project_image` with `fullResolution=true`, which
rereads an attached image so its original bytes bypass the provider image
compaction described in [Providers and background work](providers-background.md).

### Model selection, tokens, and compaction

Each conversation's nullable `SelectedProviderId` is a soft reference. `null`
follows the current working global default. An explicit selection is usable only
while that connection/model passes chat readiness. If it is deleted or becomes
unavailable, the stored selection remains visible and the surface fails closed;
there is no silent fallback. Choosing the global default clears the override,
and resetting a conversation clears only its transcript and attachments; the
selection remains sticky until the author changes it.

The shared picker groups working models by connection, labels options by model,
marks the global default, and retains unavailable explicit selections for
recovery. A turn captures provider ID, model ID, display label, resolved input
budget, and resolved account/catalog metadata: account identity, origin,
supported efforts, capabilities, catalog version/source/date, and effective
effort. Editing settings during a turn cannot
switch those values halfway through client creation, compaction, or tool
execution. Contest candidates, revision workers, ingest jobs, embeddings, image
generation, and Press rendering keep their separate selection contracts.
For OpenAI account models, client creation resolves the account-owned access token
and persisted external account identity together. An unavailable credential or
reauthentication requirement fails the selected provider explicitly; assistants
never infer account identity from token shape or substitute a different model.

All six surfaces use the active model's resolved input-token limit (explicit
provider-row value, then the bundled account catalog when applicable, then the
`ChatTokens` configuration mapping and configured default) and shared token
counter. Account-backed model discovery never participates in this resolution.
After a complete tool-call batch, reaching
90% of that limit tombstones completed function results oldest-first, one result
at a time, until usage falls below 70%, using
the exact structural tombstone marker and payload. The original
`FunctionCallContent`, call ID, name, arguments, result row, and audit rendering
remain intact; only the active in-memory result payload is replaced. Each
replacement is recounted, so newer results are preserved once older results bring
usage under 70%. Each trim rewrites the request from its oldest tombstoned result,
so trimming well below the trigger lets several later rounds extend one stable
cached prefix instead of rewriting it on every request at the limit. Marked tool-derived visual messages and display-only reasoning may be
removed after every result in that tool round is tombstoned. Required protocol
reasoning stays with retained assistant/tool messages, even when all results are
tombstoned. Protocol reasoning (including opaque values) is counted without counting
its display text twice; repeated compaction is idempotent. The budget is checked
before each request, including the first request with replayed history.

Each turn emits the shared trim state (original/final token counts, token limit,
newly tombstoned call IDs, completed-round call IDs whose transient context was
removed, and limit-exceeded state) through its typed service, runner, and panel
update path. Live chips remain visible with their original audit result and use
`Active` or `ResultTombstoned` state for token projection.
When every eligible result is tombstoned and usage remains at or above 90%, the
current assistant row is persisted as failed, an actionable reset or
larger-context-model error is emitted, and no further provider request is made.
There is no summarization call, full-prune fallback, runtime warning, or new
synthetic `Chat Compacted` row/chip. Historical compaction rows remain inert and
renderable. Revision workers and both ingest loops use the same compaction policy;
contests, image jobs, and publication workers do not use interactive chat compaction.
Transcript token previews include compatible persisted protocol; live previews
estimate display text until complete protocol is available.

### Prompts, context, and tool boundaries

SystemPromptComposer owns typed application and project sections. It separates
book-format guidance from active-page guidance. ContextAssembly.ToPrompt
classifies enabled sections as stable application instructions, reusable project
direction, or a fresh turn workspace; Assemble is a complete inspection/contest
projection, not a wire system message. Project Guidance is reusable on all six
surfaces. Book Brief and its format guidance are fresh on Outline and Images and
reusable elsewhere; World Brief is fresh on World and reusable elsewhere. Every
section is rebuilt each turn, including reusable direction. Editing a prefix
brief legitimately invalidates the following cached conversation.

ChatRequestLayout places application instructions and reusable direction before
canonical history/current user text, then adds fresh manuscript, references,
retrieval, review, capabilities, target/selection state, image logs, and pixels.
Initial visuals and current attachments never precede canonical history. Images'
regenerated image log retains originating turn IDs in the fresh workspace instead
of modifying historical user text. Only actual user rows are canonical user cache
endpoints: foreign-model assistant prose quoted into a user role is not one.
Successful later mutations supersede the turn-start snapshot. Operating rules no
longer embed Publish's selected release/visible surface or Editor's changing
retrieval/review capability state. Assistant Memory and token previews still
include every enabled section and keep user direction distinguishable from app
rules. Context snapshot traces and immutable contest captures remain intact.

Each surface service exposes `GetContextAsync`, returning the same
ContextAssembly its turn builds (previews pass empty user text). Turn-only
target state is a protected item rather than appended text: Outline's direct
reference manifest, Publish's selected target and visible workspace, and the
Editor's non-Core content target. Every panel's header token estimate counts that
assembly (Voice included) and, when clicked, opens the shared application-owned
ChatContextModal: a fresh rebuild grouped by prompt lifetime with per-item and
per-group token estimates, excluded Assistant Memory items, visual thumbnails, and
a full-text projection. Send-time image history and attachment pixels are not
part of the assembly.

The shared image-payload client recomputes semantic cache endpoints on a copied
request after each tool batch/trim, at most four in priority order: application
instructions, the current canonical user, the previous request's endpoint, the
current workspace endpoint, and the previous canonical user when a slot remains.
The previous request's endpoint is the last non-assistant row before the newest
assistant message: replayed history on a turn's first request, then the prior tool
round. Re-marking it reads that round's cache entry exactly however many blocks the
latest round added. Active-turn context can be cached within that turn but is
discarded on the next user turn. The layout also carries the conversation (or
revision-worker session) ID as a stable cache-routing key.
Provider adapters own wire markers, capability fallback, and usage normalization
(see the providers chapter). Compaction still counts the complete input, never
subtracts cache reads from the input budget, and retains its existing result
pairing and audit ownership. Native protocol blocks are counted without duplicating
their displayed prose or tool arguments. Native signed/opaque content is retained
for active tool follow-ups; cross-turn replay carries native prose without those
context-bound blocks. Generic compatible reasoning keeps its existing provenance
checks. Revision workers use the shared layout; contests keep their immutable
captured inputs and ingest keeps its separate composition.

The six user-facing roles also receive
`AssistantWorkflowInstructions.ChatReplyFormatting`, which encourages Markdown
replies for the chat panel while leaving tool-written project content in each
tool's own format. Contest Candidate and Revision Worker prompts omit it because
their prose is parsed into the manuscript or reported to the coordinating Editor.

`SystemPromptComposer` adds the shared
`AssistantWorkflowInstructions.ProjectSearchQueryDiscipline` to every
composed assistant role, including Voice. Its tool-scope sentence is role-specific: Editor
also has `find_impacted_chapters`, revision workers do not, Contest Candidate
has no project-search tools, and World's external `web_search` remains a
separate contract. Project-search facets are concise 2–6-term source-content
queries with rare canonical names, aliases, exact events, objects, or other
distinctive terms first. Conceptual facets use hybrid `search_project`; exact
wording or known-source facets use filtered `lexicalOnly=true` search.
Independent facets are split into separate calls, then unioned and deduped by
stable IDs before paginated exact reads. Search continues until focused work
stops adding relevant evidence or resolving ambiguity, rather than using a
fixed call cap; one grounded reformulation is required before reporting no
project evidence. This discipline explicitly excludes external `web_search`.

Editor impact mapping narrows the same contract further. Each
`find_impacted_chapters` call carries one 2–6-term facet, with query and optional
coexisting exact keywords together staying below ten high-signal terms. Exact
chapter, entity, and event IDs are resolved first and limited to directly
affected anchors. `anchorChapterId` is used only for forward propagation from a
known origin; backward, whole-book, bidirectional, and direction-neutral audits
omit it. The Editor unions and deduplicates candidates across facets, verifies
each with focused `search_project` and `read_chapter` evidence, and rejects
proximity-only, generic-match-only, or unexplained-score-only candidates before
assigning revision workers. The complete requested continuity change belongs in
the later chapter-specific revision instructions, not in an impact query. An
exact downstream read that demonstrates the requested consequence is sufficient
even without a lexical hit, and explicit whole-book or multi-chapter scope must
not be silently narrowed because one facet is weak. Mapping and exact
verification precede mutation. For three or more verified semantic prose
chapters, Editor makes exactly one `start_revision_agents` call containing the
complete set. For one or two chapters, direct manuscript tools are the default,
unless the user explicitly requests one worker call for two genuinely distributed
chapters. The direct-versus-worker choice is made before mutation; discovery,
exact reads, and warranted canon updates finish before a separate assistant
round and tool batch for the worker call. For a set classified as one or two
chapters, direct manuscript mutations are limited to those verified targets.
Editor cannot edit the first two targets and delegate the remainder. Pure canon,
reusable style, typography, Designed Page, layout, and page-scene work remains
with the coordinator. In a mixed request, qualifying prose is delegated first
and the coordinator then applies its remaining owned work to the resulting
projected manuscript.
Workers receive semantic manuscript tools, may edit text and Figures, preserve
Designed Page references, and do not own composition or layout. Related Figure
operations may accompany an assigned prose revision, but Figure-only work does
not count toward the three-prose-chapter threshold.

`AssistantWorkflowInstructions.EditorContinuityMemory`, appended by
`EditorChatWorkflow` regardless of semantic retrieval availability,
keeps Editor continuity memory narrower than ordinary drafting. Continuity-
sensitive drafting or revision requires focused project searches and relevant
current-record reads for grounding; search does not itself authorize
persistence, and a normal prose draft does not trigger a post-draft entity
reconciliation pass. Stable facts may be persisted only when user-directed or
corroborated by multiple current/canonical passages and durable beyond the
scene. Explicit canon changes route to the narrowest owner. Ordinary drafting
may add a metadata-free `RelevantTo` link for a materially relevant entity, but
a mere mention does not qualify. Chapter-involvement recaps, choreography,
temporary state, dialogue/quote archives, and assistant-invented drafting
texture remain outside entity memory. Voice memory is limited to compact
abstract traits supported by multiple passages or explicit direction; exact
dialogue is evidence rather than automatically reusable phrasing and is not
auto-stored. The examples in this guidance illustrate routing and are not a
whitelist.

All assistants receive a bounded one-hop direct-reference manifest and
origin-qualified list/search/read tools. Foreign IDs are valid only through the
active project's direct links; referenced evidence is read-only and never a
placement or mutation target. Tools return compact, paged envelopes with stable
identity and provenance. After compaction or across turns, the assistant must
reacquire any exact IDs, revisions, or values it needs.

Feature adapters must accept any valid JSON shape returned by a read-only tool.
Only object envelopes that can carry mutation notices are inspected for
workspace refresh metadata; arrays and scalars continue normally. Tool schemas,
prompts, persistence behavior, mutation notices, and UI consumers must evolve
together. Results should return changed identities, revisions, counts,
diagnostics, and recovery guidance—not entire unchanged documents or binary
payloads.

Large or sensitive mutations use bounded, revision-safe owning-service writes.
Editor manuscript changes validate and apply one complete operation set in a
single call against the exact source revision. Review Edits changes checkpoint
policy only: when enabled, the mutation is written to live SQLite and remains
uncheckpointed for Git review; when disabled, the completed mutating turn may
checkpoint the complete live project.
The operation contract distinguishes additive insertion from revision:
`InsertBlock` never supersedes existing prose and accepts plain text or marked
inline runs (its text must match the runs when both are given), single-block revisions preserve
identity with `ReplaceBlockText`, and multi-block rewrites must replace or
delete every superseded source block in the atomic batch. Text/structure
mutation results include operation and block counts, diagnostics, a full source
hash, and bounded readback ranges. Editor must read every returned range from
the live source before continuing; insertion-only text against a
non-empty manuscript remains legal but returns the non-blocking
`MANUSCRIPT_INSERT_WITHOUT_REPLACEMENT` warning.
Blocks containing citation/note atoms reject lossy plain-text replacement,
split/merge, and range-mark operations. `ReplaceInlineContent` addresses one leaf
through its complete position and preserves unrelated atoms and formatting; it
is bounded to 1,024 inlines and 65,536 text characters. Agent projection v4 exposes
the canonical inline content for rich leaf blocks and UTF-16 positions only for
the returned page of blocks plus notes, and nested changes map
readback to the owning top-level block rather than an unrelated opening range.

Editor and Publish use `CitationAssistantTools` for bounded `list_bibliography`,
single-record `read_bibliographic_record`, and `save_bibliographic_record` calls.
Writes use `IProjectSourcesService`, including expected-update timestamps,
project/source ownership, mutation coordination, evidence detachment, review
refresh, and output invalidation. Contest mode exposes bibliography reads only.
Creating metadata does not insert a manuscript citation. The save tool warns
against blindly retrying a create after an uncertain response; metadata creation
does not yet use an authoring receipt.
Page and cover scenes use persisted, hashed, expiring, project/conversation-
scoped stages that cannot be replayed. Image generation creates an unattached
durable image job; another explicit mutation places or associates the completed
asset. Free-standing generation and editing default to a provider-valid
raster with the configured Core Book page aspect; a concrete layout target
replaces that default when the composition must honor a Figure, page, frame, or
cover. Publish exposes only target identity, aspect, protected regions, and exact
surface bounds to the model; its tool schema has no pixel-size or density controls,
and its results return the application-prepared placement image ID without native
or production raster diagnostics. The application selects the target-specific
native request and any required derivative. Editor, Images, and
Outline retain the moderate concept-art default unless their tools explicitly
request `minimumDpi` and an optional custom aspect. Free-standing DPI uses the
exact Core Book page or its largest fitting custom-aspect rectangle. An
infeasible explicit minimum outside Publish fails before job creation; a concrete
size cannot bypass that explicit minimum.
The Images workspace refreshes its library and job projections only for an
explicit image-mutation update; ordinary tool completion, assistant completion,
and turn errors remain local chat updates and must not reload the workspace.
Same-aspect up-resolution uses the ordinary source-driven edit operation: the
latest accepted image is supplied directly, the complete framing and content
are preserved, and the prompt restates the requested change and constraints
while asking for credible reconstructed detail without outward extension or
cropping. Edits make only the requested change plus directly dependent
adaptations, preserving named invariants, unrelated scene details, and existing
open space unless the request explicitly changes them. Intentional expansion is a distinct outpainting
request whose prompt describes the larger framing, including left-and-right or
above-and-below surroundings as appropriate. The prompt alone locates an
edit's change. Every generated or edited result is
inspected in full before the assistant presents, promotes, associates, or places
it. Deterministic resize creates a new
unattached source-linked asset and adds no visual detail; it is never evidence
of publication-quality enhancement.

Image tools always use the user's selected default image provider and model.
Their schemas and the shared agent image workflow accept no model or provider
override. Parameter guidance exposes only the default model's qualities,
formats, and capabilities, or names the missing configuration and its Settings
action. Only explicitly saved image models are available; discovery alone never
enables them. The highest qualities are reserved for a concrete unmet need.
Layout-target and raster-preflight payloads report the
resolved model's raster constraints. Requested model, background,
quality, output format, and compression are captured per job; provider-reported
values remain separate audit evidence. Transparent output keeps an empty alpha
backdrop unless the brief explicitly requests background elements, while opaque
output receives an appropriate plain or scene-integrated background. User-grounded
exclusions are allowed; assistants do not invent blanket exclusions.

Publish target-bound generation always uses crop-to-fill. For unusually narrow
or wide targets, the application chooses the closest supported native aspect,
keeps important content inside the centered target window, and prepares a
same-aspect derivative large enough to cover the physical target. The assistant
does not receive or manage a panel plan. Release covers still prefer server-owned
Back, Spine, and Front regions and require annotated plus clean whole-wrap
inspection.
Failed, cancelled, or stale calls must not create partial destination state. A completed assistant mutation may be captured by the separate
version-history checkpoint service; that durable Git snapshot history is not
the process-lifetime Undo/Redo history described by the manuscript chapter.

### Surface charters

Outline is structural planning and canon. Its automatic snapshot includes
Project Guidance, Book Brief, structure-only format guidance, acts, chapters,
synopses, beats, facts, chapter/beat entity associations, entity/source
inventories, and canonical-source distinctions. It mutates Book Brief, World
Brief, outline, entities, relationships, and facts; it may read chapter bodies only for focused
reconciliation. It has no manuscript, Figure, Designed Page, page-setup, or
publication geometry mutation tools. Its only image workflow creates a
geometry-free canonical appearance candidate and explicitly associates the
inspected result with an entity.

Editor is the complete Core/release authoring assistant. It receives the active
chapter's full `agent-manuscript-v4` projection and versioned named-style
definitions automatically and can read
or mutate the outline, canon, manuscript, annotations, Figures, Designed Pages,
styles, composition, page setup, and image workflows appropriate to the
protected `EditorContentTarget`. In Core mode it also edits the World Brief, but
only when the user asks for or approves a specific change. The conversation is project-scoped, not
chapter-scoped. In release-content mode the target is fixed; outline/canon, World
Brief, and unsafe shared-style mutations are omitted. Page and canvas previews are the
visual verification gates for pagination and composition work. When Review Edits
is enabled, Editor also receives a protected compact summary of pending targets
and read-only `list_pending_review_changes` and `read_pending_review_diff` tools.
Those tools are project-scoped, revision-bound evidence only; they do not
approve, reject, or mutate changes and are not exposed to Contest Preparation or
revision-worker turns.

Voice owns writing samples and free-form Character voice profiles. Its tools create,
read, revise, and delete samples with expected revisions, and save or clear the
canonical voiceProfile entity property with an exact previous-value check. It can
create a Character when requested work requires one. Dialogue and POV guidance
travel with relevant entity context; samples remain project-wide style evidence.
Samples hold only the author's own writing or writing the author supplies to
influence style; a character's described speech characteristics and example
dialogue belong together in that character's profile.
Voice uses shared prompts, mutation fencing, workspace refresh, and checkpoints.

World is one adaptive assistant for world development and research. It combines
bounded project/direct-reference reads, guarded cached webpage reads, source/image
promotion, and entity/fact/relationship tools. web_search uses the selected
model's built-in search when its chat client offers one (OpenAI account models)
and otherwise the active search provider; local work and ordinary chat need
neither. The World Brief and Working Notes views share its
conversation with a separate Research Activity view, derived from touched
entities and cached sources. Each editor grows with its text inside a
scrolling column beside the shared Outline entity list, which refreshes with
World activity. Search/fetch security stays in research services.
World maintains the free-form World Brief through read_world_brief and
update_world_brief, which `OutlineCollaborationTools` shares with Outline and Core
Editor, and its Working Notes through the World-only read_world_working_notes and
update_world_working_notes, each with its own exact revision and the shared
authoring mutation fence. Every assistant's protected World Brief section carries
the brief's revision, and World context adds the notes with their revision plus a
Project Entity Inventory, so saves need no readback. The author owns
invention: direct build/edit requests authorize saves, while proposals, open
questions, and contradictions stay in chat or Working Notes until approved.
Saved Brief text and entity data read as present canon, without status markers or
draft-relative wording. Brief changes trigger editor refresh, profile reindexing,
Pending changes, and the existing assistant checkpoint policy; notes changes skip
reindexing.

World's shared entity tools add list_entities, delete_entity (after the author
confirms the entity), list_ingested_sources, and update_entity_link /
delete_entity_link, which Outline also receives. Link edits mirror the graph
editor and refuse structural, AutoMention, and source-evidenced links.
update_entity accepts a type to move a misfiled non-structural entity to another
non-structural type through IEntityService.ChangeTypeAsync, which keeps identity,
properties, and links and refreshes indexing and auto-links; beats cannot change
type. save_research_source queues an index-only ingest of a read web page after
the author agrees, so it becomes searchable evidence without entity extraction.

Project Guidance, Book Brief, and World Brief are protected user-owned sections
in all six assistants, revision workers, and captured contest context. World
Brief remains that name for every book type. Fiction captures established world
principles; nonfiction captures scope, supported findings, terminology, uncertainty,
and background. Detailed canon stays in entities/facts and evidence in Sources.
Research does not automatically promote sources to canon. World Working Notes are
World-only: no other assistant, revision worker, or contest capture receives them.

Images is concept art and visual canon. It can read narrative context for
grounding and can mutate project images, canonical entity associations, and the
user-approved Book Brief Visual Direction. It cannot author Figures, Designed Pages, covers, or publication
placements. Visual Direction uses an exact previously-read value so a stale turn
cannot overwrite newer direction.

Publish is the Core Book/release production assistant. Each turn receives the
complete outline and the protected visible Publish surface—overview, cover,
prose section, or designed section—with exact revisions and selection. It can
mutate Core/release metadata and settings, publication sections, covers, page
setup/styles where allowed, and preparation workflows. It cannot mutate chapter
manuscript or reorder the project outline. Low-level renderer invocation, raw
profile versions, ISBN invention, and vendor-acceptance claims are unavailable.
When it creates an ordinary custom single-page publication section without a
user-directed side, it uses the next available leaf rather than inventing a
parity blank. Contents retains its authored recto start, so any required numbered
parity leaf sits immediately before Contents instead of before preceding custom
matter.
For a full-wrap cover it uses the exact region tools to read and preview Back,
Spine, or Front before editing, then fills only the selected region or changes
the persisted spine direction with an expected revision. A narrow spine
generation target reports its aspect, protected geometry, fingerprint, and a
reusable target token; Lorekeeper prepares the crop-to-fill asset internally.
Generation remains unattached and never stretches to fit. Spine
art contains no baked-in words, title/author remain real
text above the art, US/English defaults to top-to-bottom unless the user asks
otherwise, and successful mutations are followed by annotated spine and
whole-wrap inspection plus clean final previews.
Bindable cover copy uses the token catalog returned by the cover read. The
assistant can place `{{title}}`, `{{subtitle}}`, `{{author}}`, `{{spineText}}`,
or `{{description}}` inside any text frame, including repeated author or title
frames on the spine, and may combine tokens with literal copy. Large cover-scene
stages must name the same exact surface role that was read and previewed; apply
is surface-bound and must not target an implicit default. `{{description}}`
means the effective Description returned from the visible Book details; the
assistant must not invent or maintain separate back-cover metadata.
Every successful durable Core or release cover mutation, including an
exact-surface patch or placement, emits a cover-specific workspace update as
soon as that tool completes. An open cover canvas reloads from that update
during the turn and preserves a returned object selection; it does not wait for
the assistant's final message before reflecting the persisted scene.

### Review Edits and approval

Review Edits is a project workflow preference, not a second manuscript or
overlay store. The top bar places the Review Edits toggle beside Checkpoint and
shows Pending changes with its count. Enabling the toggle keeps existing dirty
work and lets assistant tools mutate live SQLite without checkpointing. When it
is disabled, a completed mutating assistant turn checkpoints the complete live
project; read-only and no-op turns do not checkpoint. The shared checkpoint
adapter checks the preference itself, so image and Publish callers cannot bypass
the policy. A checkpoint failure stays visible and leaves the project dirty and
reviewable.

Pending Review compares Git HEAD with the current live state. Its chooser lists
affected `(chapter, Core|edition)` targets and an Other changes aggregate rather
than individual assistant batches. The
Review page is the full manuscript review surface: it groups semantic text edits
by stable block ID, supports inline text
editing and Approve/Undo, and keeps insertions, deletions, moves, formatting,
Figures, and Designed Pages semantic. Figure metadata includes editable
captions; Designed Pages expose visual before/after previews. Partial approval
creates a `ReviewApproval` checkpoint for selected live semantic groups; Approve
All checkpoints the complete live snapshot. Operations reject stale Git HEAD,
live-manuscript, or contest tokens.

A clean chapter/target opens Last approved mode. The service finds the newest
affecting approved commit (cached by HEAD SHA, chapter, and target) and compares
that commit with its parent. Historical Undo writes the parent value into live
SQLite and therefore creates a normal pending reversal. Manuscript groups and
chapter-owned Designed Pages support historical undo; composition restore also
repairs or refuses coupled manuscript references so it cannot orphan a Designed
Page block. Other changes display only current pending work. There is no
semantic-manuscript warning or plain-text normalization path.

Repository review operations use the project mutation and database write
boundaries, retain concurrency tokens, and leave any failed or stale operation
visible for recovery. Approved work advances Git; unapproved local work remains
dirty and blocks push or checkout until it is approved or undone.

While Review Edits is enabled, the normal Editor assistant's pending-review inspector rereads the
current review for every request and emits a bounded compact summary only when
pending work exists. `list_pending_review_changes` returns deterministic
outline-ordered chapter Core/release targets followed by entity, relationship,
and Other entries; `read_pending_review_diff` returns semantic manuscript
hunks/rows, Designed Page details, or bounded comparer text for one exact target.
Both envelopes carry an opaque `reviewRevision` through every continuation and
return `REVIEW_STALE` when live state or approved history changes. The assistant
must relist after that error, keep unrelated pre-existing pending work separate,
and use owning mutation/readback or visual-verification tools for any change.

### Contest Mode and revision workers

Contest Mode is a one-chapter, exact-scope prose review context with one durable
candidate draft per configured provider/model. The coordinating Editor assistant
first uses its read-only context tools to establish a concise standalone task,
the current manuscript revision, and two stable boundary anchors for an exact
replacement span anywhere in the chapter. A null before anchor means document
start, a null after anchor means document end, and both null means the full
chapter. The replacement begins after the before anchor and ends before the after
anchor, so the anchors and every block outside the span remain immutable. The
interior may cross scene breaks and include Figures, Designed Pages, headings,
lists, or other semantic structure; all such interior blocks are intentionally
replaced because the coordinator selected that span. The contest service validates
the source fence and boundary order before launch; empty spans at either document
edge, between adjacent anchors, or in an empty full chapter are valid insertion
targets. Each candidate receives an
immutable context branch plus the explicit standalone writing brief and exact
source manuscript, runs with tool use explicitly disabled, and returns natural
Markdown prose rather than JSON or semantic operations. The service parses any
nonzero prose into fresh semantic Paragraph and SceneBreak blocks, normalizing
ATX headings, blockquotes, list prefixes, links/images, emphasis, and inline code
into paragraph text. Standalone `***`, `###`, `---`, and `___` become scene
breaks. Empty, machine-readable, stale, or invalid-boundary results fail closed;
apart from those scene separators, structural output is never interpreted as a
manuscript operation.

The Review page shows an
equal-width, keyboard-accessible selector containing only configured slots
(`Contest 1 | Contest 2 | Contest 3`); running candidates show progress, failed
candidates are disabled with their error, and completed candidates are
selectable. The selected candidate persists, defaulting to the first completed
candidate. The page renders only that candidate's semantic diff against the
captured contest original.

Each completed candidate has an independent draft. Inline text edits, rejected
text rows, Figure caption edits, and supported semantic formatting stay in that
candidate; switching candidates never mixes changes or writes directly to the
live manuscript. Structural operations remain atomic, and Reset candidate
restores the generated proposal. Resolve with selected result is available only
after every configured candidate is completed, failed, or invalid. Resolution
checks the captured original revision/hash, applies the selected draft
atomically, marks all candidates resolved, releases the project-wide Editor
lock, and leaves the result as a normal pending Git-backed change. Discard keeps
the original live manuscript. A running contest must be cancelled through an
application-owned confirmation first, and Discard remains available when every
candidate fails.

While a contest is running or awaiting resolution, the entire Editor is locked:
manual manuscript, layout, Figure, Designed Page, assistant, revision-worker,
and new-contest mutations are rejected by owning services. Read-only navigation
remains available with a persistent link back to the contested chapter's Review
page, and the user's chat and Assistant Memory pane state is preserved. Starting
or updating a contest only refreshes its lock and candidate state; it does not
open Review, change chapter or content target, collapse panes, or change the
current mode. The initiating Editor turn switches only its current mode to Edit
when it completes with an unresolved contest, leaving that Edit surface
read-only. Candidate editing and resolution use the explicit contest-authorized
path, and the completed contest is shown in the normal Review page only when the
user opens Review or follows the contest review/lock-notice action. Contest
configuration and provider controls remain unavailable while candidates exist.
The lock is restored at startup whenever an unresolved contest exists.

New contests persist a version-3 immutable context envelope containing the
coordinator's explicit task/target fence, captured candidate system prompt, and
text/read-result evidence. Typed context sections preserve every enabled working
context item and user direction while replacing coordinator identity and tool
workflows with contestant instructions and canon precedence. Candidate execution
does not reread live Project Guidance or Book Brief. Captured user, assistant, and
read-result material is quoted as evidence; tool calls and reasoning are omitted.
Each candidate also receives the exact
batch-source `agent-manuscript-v4` projection once, generated from the canonical
manuscript stored on the batch. Canonical `OriginalManuscriptJson` remains the
durable validation/audit source. Legacy context snapshots remain inert audit data
for already persisted contests and are not replayed through the new runner path.

Editor revision agents are same-turn, prose-only worker sessions assigned to
specific chapters. For three or more verified semantic prose chapters, the
coordinator makes one call containing the complete set; one or two chapters use
direct manuscript tools by default unless the user explicitly requests one
two-chapter worker call. The coordinator validates assignments, persists the job
and session records, runs bounded parallel workers, and receives only compact
IDs, statuses, summaries, errors, and live-mutation summaries. Full prompts,
operations, proposals, raw responses, and worker transcripts remain in durable
session detail and never inflate the parent model result. This classification
happens before any manuscript mutation, so the coordinator can assign verified
targets without depending on a review overlay.

Each session captures the active Editor turn's exact provider/model row before
workers start. A worker resolves that explicit provider ID through normal chat
model selection and fails closed if it is unavailable or its captured model has
changed; it never falls back to the global default. Job setup disposes its write
operation before launching parallel scoped workers, and finalization reloads
the job in a separate tracked write operation so no worker shares an ambient
database context or duplicates its tracked job graph. A worker that returns
completed prose without a tool call receives its existing single corrective retry,
with the original reasoning protocol and an explicit terminal-apply instruction;
it may still perform needed read/search grounding. If its second response also
omits tools, the session is Invalid. Empty, reasoning-only, transport-failed,
cancelled, and output-truncated rounds fail through the shared engine before
tools or corrective retries, retaining the partial response. A partially successful job remains Completed
when valid edits succeeded, but returns an error summary for every incomplete
session alongside the full session details. Completed worker mutations are
reviewed as part of the Git HEAD-to-live comparison rather than adopted through
a pending-worker query. Cancellation durably
finalizes the job and sessions, returns that Cancelled result to the shared tool
boundary, and lets the invocation layer stop the parent turn without a second
service-level cancellation exception.

Each worker uses paginated grounding and filtered source reads, then terminates
through the semantic manuscript operation boundary. Workers receive semantic
manuscript tools only, may edit text and Figures, preserve Designed Page
references, and do not perform composition, layout, or page-scene work; the
coordinator owns those operations. Figures are a semantic exception only within
an assigned prose revision and do not independently trigger delegation. Its
automatic manuscript context plus read/inspect tools use the same sparse
projection and preserve absolute indexes, revision, source hash, and stable IDs.
With Review Edits enabled, its live mutation remains uncheckpointed; with the
preference disabled, the runner checkpoints the complete project. Core and
release workers build automatic context, refresh, validate staleness, and apply
against the same protected `EditorContentTarget` captured by the job; Core
chapter JSON is never used as the concurrency check for a release worker.
Because the worker mutation is terminal, the worker audits source-block
disposition before submission and the parent Editor rereads the affected live
manuscript before reporting completion. The coordinator
cancels and awaits any outstanding progress read
before disposing the async enumerator. Completion, cancellation, and failure
must leave durable terminal state and no concurrent-disposal error.

Publish preparation results include the persisted image-preparation summary:
active threshold, created and reused derivatives, replaced references, and
actionable failures. The assistant reports this existing job evidence; it does
not choose alternate DPI rules, perform provider generation, or reproduce the
managed publication model's layout math. Permanent replacements are system-owned publication mutations and
invalidate Review Edits/manual history through their content owners just like
other direct assistant-visible changes.

### Current M2-M5 assistant contract

The M2-M4 Designed Page, mutation-fence, and durable source-evidence contracts
are current. Assistant reads and mutations of Designed Pages use
page identity plus protected Core/release content/variant revisions; a placement
does not grant write ownership of shared page content. Assistant state-consuming
operations use the same authoring mutation fence as manual consumers and must
stop on a dirty client that cannot flush. Assistant mutations are never manual
Undo actions and invalidate affected authoring generations only after a
successful committed batch.

Source links in assistant-visible output carry validated durable `SourceLocation`
data and preserve unavailable/outdated/ambiguous status rather than guessing.
Current `agent-manuscript-v4` projections and read tools preserve canonical
UTF-16 `ManuscriptPosition` values plus recursive table, row, cell, note, and
note-reference identities, citation clusters, and Designed Page citation/note
atoms. Bounded citation and bibliography operations use the shared ownership,
revision, mutation-fence, and invalidation services. An
assistant evidence link never silently creates a manuscript citation.

## Key files and file families

| File or family | Architectural role |
|---|---|
| [`Lorekeeper/ChatTurns/`](../../Lorekeeper/ChatTurns/) | Shared surface identity, active-turn lifetime, protocol engine, provenance-bound replay, compaction, message-store boundary, and image attachments. |
| [`Lorekeeper/Components/Chat/`](../../Lorekeeper/Components/Chat/) | Shared chat shell, model picker, transcript models/token projection, inert Markdown rendering, tool chips, composer behavior, and the loaded-context inspector modal. |
| [`Lorekeeper/Llm/SystemPromptComposer.cs`](../../Lorekeeper/Llm/SystemPromptComposer.cs) and [`AssistantWorkflowInstructions.cs`](../../Lorekeeper/Llm/AssistantWorkflowInstructions.cs) | Typed prompt composition, semantic lifetimes (`ChatPrompt.cs`), and code-owned cross-surface workflow/tool rules. |
| [`Lorekeeper/Outline/OutlineCollaborationService.cs`](../../Lorekeeper/Outline/OutlineCollaborationService.cs), [`OutlineCollaborationTools.cs`](../../Lorekeeper/Outline/OutlineCollaborationTools.cs), and [`OutlineChatTurnRunner.cs`](../../Lorekeeper/Outline/OutlineChatTurnRunner.cs) | Outline assistant adapter, automatic context, direct structural/canon mutations, and turn updates. |
| [`Lorekeeper/EditorChat/`](../../Lorekeeper/EditorChat/) | Editor adapter/tools, one-step revision-safe manuscript apply, Git-backed Review page, contests, revision jobs/workers, and active-turn updates. |
| [`Lorekeeper/Writing/`](../../Lorekeeper/Writing/) | Voice service, sample/profile tool catalog, runner, and writing-sample application boundary. |
| [`Lorekeeper/Research/WorldService.cs`](../../Lorekeeper/Research/WorldService.cs), [`WorldTools.cs`](../../Lorekeeper/Research/WorldTools.cs), [`WorldChatTurnRunner.cs`](../../Lorekeeper/Research/WorldChatTurnRunner.cs), and [`WorldTurnUpdate.cs`](../../Lorekeeper/Research/WorldTurnUpdate.cs) | World chat adapter/tools, streaming, and turn lifetime; guarded fetch and cached-source ownership remain in providers and narrative context. |
| [`Lorekeeper/ImagesChat/`](../../Lorekeeper/ImagesChat/) | Images assistant, turn context, visual-canon tools, job reconnection, and streaming updates. |
| [`Lorekeeper/Publish/PublishChatService.cs`](../../Lorekeeper/Publish/PublishChatService.cs), [`PublishChatTurnRunner.cs`](../../Lorekeeper/Publish/PublishChatTurnRunner.cs), and [`PublishTurnUpdate.cs`](../../Lorekeeper/Publish/PublishTurnUpdate.cs) | Publish conversation, protected visible-target context, turn lifetime, and refresh updates; the publication chapter owns its domain tool catalog. |
| Conversation/message, `Contest*`, and `EditorRevision*` models and repositories | Durable transcript, model-selection, independent contest drafts, and worker audit boundaries; Git owns approved and pending creative review state. |
| Assistant `*ChatPanel.razor` components under `Lorekeeper/Components/Pages/Projects/` | Thin adapters that hydrate transcripts, subscribe to active turns, render review/progress state, and route mutation notices to owning workspaces. |

## Related chapters

- [narrative-context.md](narrative-context.md) owns Project Guidance, Book
  Brief, canon, outline, graph, retrieval, direct references, ingest evidence,
  and automatic context projections.
- [manuscript-authoring.md](manuscript-authoring.md) owns manuscript operations,
  editor targets, annotations, Book Text Styles, process-lifetime manual
  Undo/Redo, and Git-backed Review Edits. Successful assistant mutations
  invalidate affected manual history and are not themselves undoable.
- [providers-background.md](providers-background.md) owns provider resolution,
  OAuth, wire compatibility, request limits, and non-chat background queues.
- [composition-media.md](composition-media.md) owns project images, generation
  jobs, Figures' assets, Designed Page/canvas semantics, and visual previews.
- [publishing-model.md](publishing-model.md) and
  [press-production.md](press-production.md) own the publication state and
  truthful validation/rendering claims exposed through Publish tools.
- [version-history-sync.md](version-history-sync.md) owns deterministic
  creative snapshots and assistant checkpoint capture; chat transcripts,
  messages, and composer state remain outside those snapshots.

## Relevant verification

- Search all six adapters, their repositories/models, turn runners, panel
  components, prompt composer, shared engine, and affected domain services when
  changing a shared contract.
- Confirm active turns survive component disposal, Stop cancels explicitly,
  reset acquires maintenance ownership, and no DB context or write lease spans a
  provider stream or background wait.
- Verify provider/model snapshots remain stable for the entire turn and that an
  unavailable explicit selection fails closed without erasing the transcript.
- Exercise token accounting and result tombstoning at complete tool-batch
  boundaries; confirm reasoning is counted, oldest results trim first, pairing
  and audit rows remain intact, replay omits historical tools, and exhausted eligible
  results fail closed before another provider request.
- For tool changes, inspect schemas, prompt guidance, result shapes, mutation
  notices, owning-service revision checks, persistence, UI refresh consumers, and the
  owning manual service path together.
- For manuscript text/structure mutations, confirm insertion-only work warns
  without being rejected, returned readback ranges include adjacent context and
  stay within the 100-block read limit, live reads match the returned
  revision/hash, and corrections use a fresh operation batch.
- For Review/Contest/revision changes, confirm Git HEAD-to-live and historical
  modes, semantic grouping, stale-token rejection, exact target ownership,
  durable candidate drafts, project-wide Editor locking, terminal state,
  resolution/discard behavior, and cancellation cleanup.
- Automated tests are limited to the data-safety core and Press conformance
  matrix defined by the validation chapter. Do not add assistant, UI, editor,
  or ordinary service suites outside those scopes. Use compilation, static
  inspection, and explicitly authorized manual integration checks for other
  assistant behavior; no test may substitute a simulated provider or browser
  for integration evidence.
- Run `dotnet build Lorekeeper.sln` and permitted data-safety tests for normal
  source changes; the HTTP startup smoke check requires explicit authorization.
  Provider calls, model-specific tool behavior, browser UI,
  image generation, and publishing flows require explicit integration exercise
  before claiming they work.
