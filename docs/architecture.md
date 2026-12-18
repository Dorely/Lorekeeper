# Lorekeeper Architecture Map

## Status and purpose

Lorekeeper is a desktop-first, local AI-assisted bookmaking workbench. Its
implemented foundation spans narrative planning and retrieval, semantic
manuscript authoring, assistant collaboration, images and page composition, and
publication production through the owned Lorekeeper Press renderer. Normal use
is through an Electron.NET shell backed by a local ASP.NET Core host; an explicit
browser profile exists for development and validation.

Use this map to find owners under [architecture/](architecture/). Consult
the relevant sections for the task and its downstream effects. Check callers
and stored forms in source as the scope becomes clear.

The [six-phase roadmap](roadmap.md) describes planned changes. This map
tracks the shipping implementation as each phase lands.

Product direction lives in [`../VISION.md`](../VISION.md). User-facing
capabilities and setup live in [`../README.md`](../README.md). Research and
decisions explain the evidence behind current requirements; the routed chapters
describe the current runtime. Source inspection remains the proof of what is
implemented.

## Global invariants

- Reconcile recoverable errors automatically when safe. Preserve conflicting
  versions and unknown content. Pause unsafe operations, keep unrelated work
  available and report failures truthfully. Authorization, containment and
  explicit publication consent remain strict.
- Razor components own interaction and presentation state. Domain behavior,
  persistence, provider access, indexing, assistant mutations, media workflows,
  publishing, and background work belong to injected owning services.
- SQLite and the current domain models are authoritative durable state. Runtime
  code uses short operation-owned database contexts and the documented lock
  order; it does not retain a circuit-scoped `AppDbContext`.
- Version history is a deterministic, app-managed Git snapshot of selected
  canonical creative state, not a SQLite mirror. Secrets, chats, jobs,
  projections, render artifacts, and other operational state stay outside the
  snapshot; restore rebuilds derived projections through their owning services.
  Remote attachment is explicit opt-in. After attachment, successful local
  checkpoints create durable automatic push intents for every attached remote;
  fetch, checkout, and manual push remain explicit operations, while checkout
  and every push require a clean workspace and fast-forward-only history.
  Divergence is preserved rather than silently
  merged or overwritten, and local checkpoint success never waits for network.
- Manuscripts persist as semantic manuscript v7 documents. Older v1-v6 forms
  survive only at immutable migration history and versioned import boundaries.
- The graph, FTS5, and sqlite-vec projections are maintained through owning
  services. Changes to retrievable content must trace both lexical and semantic
  indexing effects.
- The six user-facing assistants share the application service boundaries used
  by manual UI actions. Their tool, prompt, persistence, review, and visible
  workspace contracts evolve together.
- Project images, fonts, Designed Pages, covers, and publication artifacts keep
  explicit ownership and revision boundaries. Generated artwork is stored as a
  reusable asset before a separate revision-checked placement mutation.
- Core Book owns shared publication intent. Optional releases inherit it and
  store only explicit product or content differences.
- The Lorekeeper Press adapter uses the [independent Press engine](../Lorekeeper.Press/engine/README.md)
  for all PDF production. Publication claims are
  limited to the exact contained renderer, profile, validation, and target
  platform evidence actually exercised.
- Credentials stay within provider and OAuth persistence boundaries. Secrets,
  authorization codes, and tokens are never copied into feature entities, tool
  payloads, or logs.
- Product dialogs are application-owned Razor/HTML/CSS. Browser, Electron, and
  operating-system dialogs are not product UI except for browser-mediated local
  file selection at explicit import/upload boundaries and the explicit final
  printer handoff from the application-owned print preview.
- Keep one authoritative writer per change. A staged replacement needs an
  explicit transition boundary, rollback and removal condition. Retire the
  superseded runtime at cutover. Preserve historical readers for supported
  inputs and leave applied EF migrations immutable.

## Routing table

Use the task and its consumers to select the relevant sections.

| Task area or path signal | Owner | Common companion chapters |
|---|---|---|
| Local MCP, external agents, grants, client/skill setup, workspaces, binary transfer and external-project baselines, `ExternalAccess/` | [`external-access.md`](architecture/external-access.md) | Runtime, persistence, assistants, version history and every exposed domain |
| Host startup, DI, middleware, shared layout, dialogs, theme, Electron/browser behavior, `Program.cs`, `Startup/`, shared `Components/` | [`runtime-host.md`](architecture/runtime-host.md) | Providers for client wiring; persistence for startup database work; validation for packaging |
| Projects, outline, canon, graph, retrieval, indexing, direct references, provenance, ingest corpus, `Graph/`, `Knowledge/`, `Context/`, `Outline/` | [`narrative-context.md`](architecture/narrative-context.md) | Assistants for tool/prompt changes; persistence for stored forms |
| User-facing chat, turn runtime, prompt composition, tools, compaction, review, contests, revision workers, `ChatTurns/`, `EditorChat/`, chat components | [`assistants-chat.md`](architecture/assistants-chat.md) | The owning narrative, manuscript, composition, publishing, or provider chapter |
| LLM/search/image providers, OAuth, wire compatibility, embeddings, guarded web fetching, queues and workers, `Llm/`, provider adapters | [`providers-background.md`](architecture/providers-background.md) | Runtime for registration/configuration; assistants for conversational use; persistence for credentials/jobs |
| Manuscript schema, chapters, Core/release editing targets, ProseMirror, styles, annotations, Review, Undo/Redo, `Manuscripts/`, `Authoring/` | [`manuscript-authoring.md`](architecture/manuscript-authoring.md) | Persistence for migrations/import; assistants for tools; composition for visual blocks |
| Project images, entity visuals, Figures, fonts, page setup, Designed Pages, canvases, visual previews, `Images/`, `Composition/`, `Fonts/` | [`composition-media.md`](architecture/composition-media.md) | Manuscript for semantic ownership; publishing for sections/covers; providers for generation |
| Core Book, releases, inheritance, publication sections, edition content, Publish UI/tools, TXT/Markdown/EPUB projections, `Publish/` | [`publishing-model.md`](architecture/publishing-model.md) | Manuscript and composition for authored content; Press for production artifacts |
| Product registry, physical geometry, covers, renderer protocol, PDF/EPUB validation, artifacts, packages, previews, `Lorekeeper.Press/` | [`press-production.md`](architecture/press-production.md) | Publishing for effective inputs; composition for scenes; validation for release evidence |
| EF model, repositories, write coordination, migrations, recovery, import/export, local data and credential storage, `Persistence/`, `ImportExport/` | [`persistence-migrations-import.md`](architecture/persistence-migrations-import.md) | Every domain whose stored contract changes |
| Deterministic snapshots, local Git history, checkpoints, compare/restore, remote sync, clone import, GitHub version-control connections, `VersionHistory/`, History and Version control surfaces | [`version-history-sync.md`](architecture/version-history-sync.md) | Persistence for SQLite/identity; narrative, manuscript, composition, publishing, assistants, providers, and runtime for captured or excluded state |
| Build, tests, startup smoke checks, native validation, documentation hierarchy, release scripts, research, decisions, evidence | [`validation-documentation.md`](architecture/validation-documentation.md) | Every changed implementation chapter |

## Maintaining the map

Each contract and key file family has one owning chapter. Link to that owner
from other chapters. Update this map when global invariants or routing change.

Follow [AGENTS.md](../AGENTS.md) for workflow and the
[verification policy](architecture/validation-documentation.md) for test
selection, authorization, commands and release evidence.
