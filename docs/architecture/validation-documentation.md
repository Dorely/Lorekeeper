# Validation and documentation

## What to test

Keep a regression test when **all three** conditions hold.

1. The guarantee should survive a change of UI, implementation or product workflow.
2. A plausible failure would have serious consequences or be difficult to detect
   or repair, such as lost edits, unauthorized access or an incorrect printed book.
3. A small, repeatable check at the owning boundary can distinguish success from
   failure using an independent expectation.

Use this rule when deciding whether to add, keep or replace a test. For a new
case, explain the failure it prevents in the test name or change description.
There is no coverage quota, test-per-feature rule or requirement to reproduce
every bug in a fixture.

| Usually worth protecting | What the test should prove |
|---|---|
| Data safety | A failed migration leaves a usable recovery copy. A round trip preserves text, asset references and annotations. |
| Authority and integrity | A revoked grant cannot change another project. An asset path cannot escape its root. |
| Durable protocols | Replaying an acknowledged save cannot apply it twice. An interrupted save leaves the rich draft recoverable. |
| Typesetting and PDF | A shaped run retains its glyph positions and selectable text in the PDF. A cancelled job cannot promote a partial artifact. |

Do not automate UI behavior, component trees, clicks, markup, screenshots or
visual snapshots. Layout coordinates and PDF structure are output contracts.
Keep changing domain rules, prompts, ranking, defaults and ordinary orchestration
out of the suite by default. For example, a test can protect lossless style
round trips while leaving the preferred heading size free to change.

Prefer a focused case through production code with synthetic data. Keep
application cases in [Lorekeeper.Tests](../../Lorekeeper.Tests/) and renderer
evidence with Press. Introduce a separate suite only for a distinct runtime or
contract that existing tooling cannot exercise. Avoid duplicate matrices and
fixtures that calculate their expectations with the implementation under test.
Retire obsolete expectations with the contract change and explain why. Preserve
coverage for supported historical inputs and recovery.

## Selecting verification

Check the final state. Combine rows for changes that cross boundaries. Broaden
to the full affected suite when a change touches shared infrastructure, migration
or recovery, or when a narrower selection cannot establish safety.

| Change | Checks |
|---|---|
| Documentation and instructions only | Static review. Check links, paths, commands and claims against source, search for conflicting guidance, inspect the diff and run `git diff --check`. No builds or test runs. |
| .NET or Razor | `dotnet build Lorekeeper.sln` and relevant existing tests. For example, isolate restore cases with `dotnet test Lorekeeper.Tests/Lorekeeper.Tests.csproj --filter "FullyQualifiedName~ProjectVersionRestoreTests"`. If no durable contract is affected, build and source review suffice. |
| JavaScript or client assets | Syntax-check changed scripts in the correct module mode, inspect callers and generated assets, and run the owning build where applicable. Follow the semantic editor instructions below for its bundle. |
| Native Press | Format, lint and run the relevant locked conformance cases. Run the full suite for protocol, shared layout or PDF changes. Build the solution for integration or packaged runtime changes. |
| Configuration, dependencies or delivery | Check bindings and consumers, parse changed scripts, inspect workflow permissions, verify affected builds, locks, notices and packaging inputs. Use the release checks below for the affected targets. |
| Phase completion and release | Run all suites against the integrated result, including the client build and static checks. Report unresolved acceptance gaps before advancing. |

For the current full run, use `dotnet build Lorekeeper.sln`, run
`dotnet test Lorekeeper.Tests/Lorekeeper.Tests.csproj`, and run the semantic
editor and Press commands below. For changes to the interactive study also
follow its [locked builds and revision checks](../../tools/typesetting/README.md).
The solution build also compiles the pinned wasm32-unknown-unknown target.
For compositor, adapter or screen protocol changes run `node prepare.mjs`
from `tools/typesetting` after building Debug. This compares the shipped
worker with independent native composition and exercises PDF fixtures.
Keep browser exercises manual and separately authorized. Include any new runtime's checks when adopted.
For a release, use the driver's single preflight on the exact version commit.
It runs the solution build, application tests,
`tools/distribution/Export-ThirdPartyNotices.ps1 -CheckOnly` and locked Press
tests. Count those results once. Complete remaining checks and target-specific
packaging verification separately. Never publish to test the workflow.

Use the [.NET 10 SDK](../../global.json), Node.js 22.12 or later for desktop
builds and [Rust 1.97.1](../../Lorekeeper.Press/rust-toolchain.toml) for Press.

### Manual and integration evidence

Get explicit user authorization before startup, manual or UI validation,
screenshots, or live integrations including provider, MCP client and Word
exercises. This also applies at phase and release boundaries. Use disposable
synthetic data and isolated storage, avoid occupied ports and stop only processes
you started. Electron is the default debug target. Use the explicit `http`
profile at `http://localhost:1455` for browser checks.

State which integrations, platforms and outputs were actually exercised and
which remain unverified. Local protocol checks cannot demonstrate a real client
session. For External Access, record fresh client sessions, skill discovery,
transfers and permission boundaries separately, as in the
[MCP acceptance record](../evidence/mcp-acceptance-2026-10-26.md).

## Documentation ownership

- [AGENTS.md](../../AGENTS.md) owns the working agreement. This chapter owns
  verification. Domain chapters identify risks and checks specific to their area.
- [VISION.md](../../VISION.md) owns direction. Keep the active roadmap separate
  from the [architecture map](../architecture.md) and its current contracts.
  Mark proposals and decisions clearly. Confirm implementation in source.
- Update the owning chapter for changed contracts, data flow, security, platform
  behavior or important entry points. Link to it from consumers. Update the map
  when routing or global invariants change and [README](../../README.md) for
  user-facing behavior, setup, packaging or data changes.
- Keep [research](../research/), [decisions](../decisions/) and
  [evidence](../evidence/) scoped to their inputs and date. Retain material
  needed to reproduce a decision or check a supported version. Retire stale
  instructions and completed planning detail once incorporated.

## Component and release procedures

### Semantic editor verification

The ProseMirror editor is an exact-pinned JavaScript build. When its source,
dependencies, schema adapter, shipped bundle, notices, or release integration
changes, run:

```powershell
npm ci --prefix tools/semantic-editor
npm run build --prefix tools/semantic-editor
node --test tools/semantic-editor/authoring-order.test.mjs
```

Inspect the resulting committed bundle and notice changes. Windows and macOS
release builders repeat a locked install, audit, and deterministic rebuild; they
fail if the committed bundle is stale or if anything other than one matching
bundle and notice reaches staging.
The generated bundle is checked out with LF through `.gitattributes`, matching
esbuild's exact output even when Windows Git enables `core.autocrlf`.

### Press conformance verification

`Lorekeeper.Press` owns the paperback/PDF production runtime and its evidence
suite. For new guarantees, define the requirement and failing case first.
Map conformance cases to the [evidence matrix](../research/lorekeeper-press-requirements.md).
Use a test filter for focused checks. For the full native run use the following
commands from the repository root.

```powershell
Push-Location Lorekeeper.Press
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
Pop-Location
```

For independent engine or package changes, also run
`pwsh -File eng/TestStandalonePress.ps1` with the locked dependencies cached.
Use `-AllowDirty` to check the current feature before committing. This permits
Cargo to package the reviewed changes. Keep the clean checkout rule at task
start. The script builds the source crate outside the app tree, verifies the
standalone package and renders both examples offline. Use `-Development` for
a debug binary. Nothing is published.

`dotnet build Lorekeeper.sln` also builds and packages the exact locked native
runtime through the MSBuild integration. The app verifies its owned manifest at
runtime. Press conformance establishes Lorekeeper's declared checks; it does not
by itself establish acceptance by a vendor or independent PDF/UA certification.
See [Press production](press-production.md) for artifact-level claims.

### Desktop packaging and release verification

Windows uses `scripts/build-windows-release.ps1`; Linux uses
`scripts/build-linux-release-wsl.ps1` on Windows or
`scripts/build-linux-release.ps1` natively on Ubuntu 24.04 x64.
The release, packaging, MSIX, and distribution scripts require PowerShell 7;
they use .NET APIs and operators that Windows PowerShell 5.1 lacks. Store
submission requires PowerShell 7.5 or later.
The builders use exact dependency/editor/Press inputs, check immutable channel
metadata and notice hashes, probe the packaged renderer contract, and verify
artifact checksums. Windows outputs NSIS/portable executables. Its publish
selects `Lorekeeper/Properties/electron-builder.windows-release.json`, which
extends the shared configuration with `electronDist` set to
`publish/win-x64-electron`. The builder fills that directory from the Release
build's `node_modules/electron/dist`. The Electron package installer extracted
that distribution after checking the release zip against the package checksums.
The builder first confirms that its version matches `ElectronVersion`, then
removes `default_app.asar` and `version`, as electron-builder's own unpack does.
electron-builder then copies the unpacked runtime in place. Its default extracts
to `win-unpacked.tmp` and renames the folder, which real-time antivirus scanning
can fail with `EPERM`. Linux outputs
`Lorekeeper-<version>-x86_64.AppImage` and
`Lorekeeper-<version>-amd64.deb` with source/archive provenance. macOS
electron-builder keeps only `Electron.app` from the runtime zip, so the builder
first extracts Electron's `LICENSE` and `LICENSES.chromium.html` from that release
zip and stages them as extra resources before signing and imaging. It then checks
the zip against the installed `electron` package checksums and the bundled copies.
Its isolated startup check runs the installed bundle's packaged .NET host, because
opening any Electron window stalls hosted macOS runners. WSL packaging
uses an exact committed Git archive in isolated ext4 storage and local compute.
Its archive command sets `core.autocrlf=false` and `core.eol=lf` only for that
invocation, so Windows Git cannot change committed text bytes before the native
build. The provenance records those archive settings; retained license evidence
keeps its `-text` attributes. The editor gate still requires an exact byte hash
match with the committed bundle.
Linux reads the npm lock as a dictionary, preserving its empty root-package key;
declared, locked and installed Electron versions must still match.
Linux verification passively reads the actual `resources/app.asar` manifest in
the unpacked payload and extracted AppImage/DEB through installed pinned
`@electron/asar` 3.4.1. The reader accepts only a regular packed `package.json`
of at most one MiB and parses JSON without executing packaged application code.
It checks application/version/desktop identity and identical ASAR/manifest hashes
across all three copies. Each package must contain exactly one expected desktop
entry with matching name, class, icon and executable command; existing launcher
hash/mode and sandbox checks remain. Required key spelling and duplicate-key
checks use ordinal comparison, as required by the
[Desktop Entry format](https://specifications.freedesktop.org/desktop-entry/latest/basic-format.html).
Provenance retains the actual manifest and
desktop-entry hashes. These static checks do not validate installed launch,
window/icon association, Wayland/X11 behavior, or AppArmor acceptance.
Release builds pin .NET/ASP.NET runtime 10.0.12 in the project. Builders restore
with the target Release publish profile and self-contained settings before
publishing without restore, so every platform selects the reviewed runtime.
Retained runtime notices cover the current Debug and Release dependency graphs;
the packaged runtime configuration must match an exact retained identity.
Ubuntu dependency metadata includes the official .NET self-contained prerequisites
as well as Electron/Skia dependencies. Native validation rejects unresolved
libraries except the exact CoreCLR 10.0.12 optional tracing provider's
`liblttng-ust.so.0` dependency: its managed-root path, runtime version and original
provider SHA-256 must all match, and every other missing library remains fatal.
The [pinned runtime source](https://github.com/dotnet/dotnet/blob/95017c711e6afc1085133d440e42b4bd78155701/src/runtime/src/coreclr/pal/src/misc/tracepointprovider.cpp#L55-L114)
tolerates that module's load failure. Ubuntu's newer LTTng ABI is not aliased;
provenance records optional LTTng tracing as unavailable rather than working.
The pinned Linux launcher in `eng/linux/AppRun.sh` must retain its exact source
hash and executable mode and never add `--no-sandbox`; native desktop/AppArmor
acceptance remains separate evidence.
The supported toolset override selects SHA-pinned AppImage tools 1.0.3 and the
official 20251108 static runtime, excludes old optional compatibility libraries,
and checks the final runtime prefix and empty compatibility-library directory.
The retained notice manifest supplies the download URL, hashes, release and
source commit; the builder checks field syntax, official supplier path families,
the pinned configuration, and matching runtime/libfuse component versions.
Seven exact AppImage component source/version records, full terms and per-file
musl copyright/license blocks are retained under `licenses/appimage-runtime/`,
with the original modified-libfuse patch/date notice. The notice generator checks
their hashes and every package retains that evidence. The static runtime's
modified LGPL libfuse is satisfied by publishing a corresponding-source archive
beside every AppImage: modified libfuse and runtime sources, build scripts,
recipient instructions, and a recorded modified-libfuse relink and AppImage
repack. The distribution inventory admits the runtime only while that record is
approved.

`eng/appimage-publication.json` is the explicit, approved public AppImage
boundary. The shared release helper binds its runtime/source/toolset
identity and notice-manifest hash to the selected evidence. An approved record
requires reviewed archive, source-manifest, recipient relink/repack log and output
hashes. The archive contains unique nonempty regular `sources.json`,
`recipient-validation/relink.log` and `recipient-validation/repack.log` members;
the helper reads and verifies them without extracting archive paths. Source
metadata is limited to one MiB and must bind the selected runtime release,
source commit and hash, toolset version and archive hash, and modified-libfuse
version and patch hash. Source review and approval remain manual attestations,
not proof created by the helper.
The normal driver checks before a version commit/push; the publisher checks
before builds/Actions and again against the staged archive and actual runtime
provenance before draft creation. That source archive is mandatory in both v1
Linux asset sets and their checksum/download verification. If the record is
set back to blocked, `-CheckOnly` reports blocked publication while validating
local build readiness; local builders do not require public clearance. No bypass
is provided.

The dependency audit permits only the two exact known
`image-size@1.2.1` advisories while Electron.NET's optional splash call is
unreachable. Changed package, call, splash configuration, or advisories fail
closed. `Export-ThirdPartyNotices.ps1 -CheckOnly` verifies the exact NuGet package
set/content identities, retained full upstream texts, and deterministic root
notice. Refresh evidence deliberately after package changes and review the
result. First-party dual PolyForm terms are an owner decision separate from the
permissive third-party gate. libgit2 is admitted only for the exact unchanged
compiled library linked into Lorekeeper under its full retained unlimited
linking exception; modified or standalone library distribution is not admitted.

For Store preparation:

```powershell
.\scripts\build-windows-release.ps1 -KeepUnpacked -DistributionChannel Store
.\tools\msix\Build-WindowsMsix.ps1 -IdentityPath .\tools\msix\store-identity.json
.\tools\msix\Build-WindowsMsix.ps1 -LocalValidation -CheckOnly
.\tools\msix\Submit-WindowsMsix.ps1 -ReleaseNotes '' -CheckOnly
```

The production identity comes from Partner Center and the production package is
unsigned for Store signing. `-LocalValidation` uses its separate identity and
an ephemeral signer, verifies CMS integrity, and deletes certificate and private
key without trusting or installing the package. `-CheckOnly` performs neither
package nor certificate operations. Output stays under ignored
`.artifacts/msix/store/` or `.artifacts/msix/local-validation/`.
Channel and informational-version inspection uses bounded passive PE metadata,
never loads the application assembly, and closes the reader and stream before
any later package build in the same PowerShell process. Malformed metadata or
unexpected framework attribute constructors fail closed.
MakeAppx runs semantic validation without `/nv`. Logos ship only as scale- and
target-size-qualified files (including unplated app-list icons, so the shell
does not shrink the self-backed icon onto an accent plate) resolved through an
Assets-only `resources.pri` whose resource names keep the `Assets\` path the
manifest references; Partner Center rejects a package whose manifest images do
not resolve, so the builder checks each one in the packed index. The manifest deliberately
uses the full-trust desktop model; it does not imply AppContainer confinement.
It declares no `unvirtualizedResources` capability (certification denied it on
2026-10-13), so standard MSIX redirection keeps `%LocalAppData%\Lorekeeper`
writes in package storage that survives updates and is removed on uninstall.
The Store privacy URL is the standalone `gh-pages` copy of `PRIVACY.md`; the
MSIX runbook owns that page's sync and public-access check.
Source SemVer maps to MSIX `major+1.minor.patch.0`.
Store certification passed on 2026-10-14 for package `2.0.1.0` (Store product
9N3QQPF401L5); Partner Center never accepts a reused package version. Install,
upgrade, data retention, Windows 11, and OAuth/print/file behavior on owner
hardware still require separately authorized target evidence.
The free price and BYO-provider charges are documented in the MSIX runbook.
`Submit-WindowsMsix.ps1` (PowerShell 7.5) is the only Partner Center writer. It
uses the `msstore` CLI, whose Entra application key lives only in Windows
Credential Manager. It requires a Store-channel report whose source version and
SHA-256 match, refuses while a submission is pending or when any live package is
not older, creates a draft with `--noCommit`, verifies the draft holds exactly
that package, replaces listing release notes, and re-reads them. It commits for
certification only with `-Submit`; `-CheckOnly` is read-only. A draft left behind
by a failure stays for owner inspection; the script never deletes one.

The native macOS arm64 builder performs dependency/editor/Press checks and
creates an ad-hoc-signed DMG. Its app startup exercise is disabled by default and
requires explicit authorization through `-RunStartupCheck`. The driver and
publisher forward `-RunMacStartupCheck` through the workflow's default-false
`run_startup_check` input. Without it, DMG mount/copy/signature, architecture,
renderer capability, and checksum checks still run, but no app host is started.
The startup check refuses an occupied TCP port 1455, gives only
its child process absolute temporary SQLite/history paths and separate Electron
user data, and captures stdout/stderr in private temporary files that are never
echoed or uploaded. It resolves the macOS temporary-directory symlink prefix,
terminates the owned process tree, and deletes the isolated files afterward.
These controls require native Mac validation before making platform claims.
The dispatch-only macOS workflow supplies native Mac compute;
general CI, hosted validation, and hosted Linux compute remain excluded.
Mac App Store feasibility still lacks a signed MAS runtime, entitlements,
publisher/profile inputs, and real-device acceptance. Direct-DMG evidence is not
MAS or notarization evidence.

The stable driver `scripts/release.ps1` owns clean-main version selection, the
version-only commit, one preflight on that exact committed source, the
normal push, native packaging, and publication. A failed preflight leaves the
unpushed version commit for the rerun to reuse. `-CheckOnly` previews without
editing, committing, pushing, packaging, or publishing. `-WindowsOnly` omits
Linux and macOS; `-LinuxDistribution` selects the local WSL distribution.
`-StoreSubmission Draft|Submit` is stable-only and requires the ignored identity
file. Preview and publisher start run the read-only Store check; the publisher
builds the Store closure and MSIX after staging Free artifacts (the Store build
replaces `publish/win-x64`) and uploads only after GitHub publication, so a Store
failure leaves a published GitHub release and a retained package to resubmit.
Store notes come only from `-Notes`/`-NotesFile`, never generated GitHub notes.
Completed feature files must already be committed. Divergence, unrelated dirty
work, altered verification source, staged/concurrent version changes, and
partial publication require inspection; no reset, force push, or tag overwrite
is performed.

The publisher requires clean source at fetched `origin/main`, matching project
version, and `-AllowDirectMainPush`. It runs the preflight itself unless the
driver passes `-VerifiedCommit` equal to that source commit. Exact v1.0.0 creates the final bridge in both
repositories; all later releases use `Dorely/Lorekeeper` only, and this is the sole
runtime update authority. At v1 launch, the additional explicit
`-MakeSourcePublicAfterV1` flag publishes the verified asset sets first, changes
source visibility second, then performs fresh credential-free metadata and full
asset-download/hash checks. Private main is allowed during v1 preview/preparation.
Failed publication retains all drafts, finalized releases and tags for manual
inspection against the staged assets. There is no automatic release/tag deletion,
so a concurrent draft-to-published transition cannot lose the old-feed bridge.
Preparation never runs this publishing path,
changes visibility, removes branches, rewrites history, or archives the old feed.
An installed v0.3.x handoff remains required before that feed becomes immutable.

Raw mirror/scanner/GitHub evidence remains ignored and private; only sanitized
scope, fingerprints, decisions, counts, and limits belong in
`docs/evidence/public-sharing-audit.md`. Recheck final exact refs before public
visibility and resolve contribution rights or content findings. A successful
build never substitutes for historical artifact, platform, UI, provider,
Store, or update evidence.

Static managed acceptance inspection covers flowing Figures, Designed Pages,
publication sections, selected covers, and structured physical cover scenes;
contain/cover/stretch geometry; 180/300-DPI thresholds; and aggregation to the
maximum required proportional raster. Press conformance remains unchanged because
the application passes the prepared assets through its existing request contract.
Approved migration/import fixtures cover historical
print-resample reclassification, preparation-job preservation, v31 full and
non-structural round trips, parent remapping/missing-parent rejection, legacy
cover-description adaptation, and snapshot-schema-v7 restore preservation. Actual package
and update behavior requires target-specific, user-authorized evidence.

## Key files and file families

| File or family | Architectural role |
|---|---|
| [`AGENTS.md`](../../AGENTS.md) and [Copilot instructions](../../.github/copilot-instructions.md) | Repository workflow and its Copilot entry point. |
| [`VISION.md`](../../VISION.md), [architecture index](../architecture.md), and [`README.md`](../../README.md) | Product direction, current technical routing/contracts, and user-facing behavior/setup respectively. |
| [`version-history-sync.md`](version-history-sync.md) | Current deterministic snapshot, local Git, restore/import, remote-sync, and version-control credential boundary. |
| [`docs/research/`](../research/), [`docs/decisions/`](../decisions/), and [`docs/evidence/`](../evidence/) | Current sourced requirements, the owned-renderer decision, and the trailer QA and sharing audit; none supersedes current code. |
| [`Lorekeeper.sln`](../../Lorekeeper.sln), [`global.json`](../../global.json), and [`.editorconfig`](../../.editorconfig) | Solution boundary, pinned .NET SDK, and source formatting/naming authority. |
| [`Lorekeeper.Tests/Lorekeeper.Tests.csproj`](../../Lorekeeper.Tests/Lorekeeper.Tests.csproj) and [`Usings.cs`](../../Lorekeeper.Tests/Usings.cs) | Application regression tests, primarily data preservation and recovery. |
| [`Lorekeeper.Tests/OpenAiAccountOwnershipMigrationTests.cs`](../../Lorekeeper.Tests/OpenAiAccountOwnershipMigrationTests.cs) | Account/token migration rollback and obsolete discovery-column removal without external OAuth/provider simulation. |
| [`eng/ReleaseDependencyAudit.ps1`](../../eng/ReleaseDependencyAudit.ps1) | Shared fail-closed shipped Electron dependency policy and its narrowly bounded dormant-splash advisory exception. |
| [`scripts/release.ps1`](../../scripts/release.ps1), [`eng/ReleaseWorkflow.ps1`](../../eng/ReleaseWorkflow.ps1), and [`.vscode/tasks.json`](../../.vscode/tasks.json) | Stable release preparation/preview driver, shared build-and-test preflight/version/tag checks, and explicit editor entry points. |
| [`scripts/build-windows-release.ps1`](../../scripts/build-windows-release.ps1), [`scripts/build-macos-release.ps1`](../../scripts/build-macos-release.ps1), and [`scripts/publish-release.ps1`](../../scripts/publish-release.ps1) | Target-native builders and the clean-tree main-repository publisher, with the final v1 old-feed handoff. |
| [`scripts/build-linux-release.ps1`](../../scripts/build-linux-release.ps1), [`scripts/build-linux-release-wsl.ps1`](../../scripts/build-linux-release-wsl.ps1), and [`eng/linux/AppRun.sh`](../../eng/linux/AppRun.sh) | Local native/WSL exact-source Linux package and provenance checks; source-owned launcher sandbox behavior is owned by runtime-host.md. |
| [`tools/msix/Build-WindowsMsix.ps1`](../../tools/msix/Build-WindowsMsix.ps1), [`tools/msix/Submit-WindowsMsix.ps1`](../../tools/msix/Submit-WindowsMsix.ps1), [runbook](../../tools/msix/README.md), and [listing inputs](../../tools/msix/store-listing.md) | Exact Partner Center identity, unsigned production MSIX, `msstore` draft/certification submission, separate ephemeral local validation, free listing, certified Store product 9N3QQPF401L5, and pending installed-behavior boundary. |
| [`.github/workflows/build-macos-release.yml`](../../.github/workflows/build-macos-release.yml) | Dispatch-only native macOS arm64 build used by the Windows release orchestrator. |
| [`tools/distribution/Export-ThirdPartyNotices.ps1`](../../tools/distribution/Export-ThirdPartyNotices.ps1), [`licenses/third-party/sources.json`](../../licenses/third-party/sources.json), [`licenses/appimage-runtime/sources.json`](../../licenses/appimage-runtime/sources.json), and [`THIRD-PARTY-NOTICES.txt`](../../THIRD-PARTY-NOTICES.txt) | Exact package/runtime source/full-text evidence retention and offline deterministic notice checks; dependency changes require deliberate refresh/review. AppImage source/relink clearance is separate from notice inclusion. |
| [`tools/distribution/Export-M0DistributionInventory.ps1`](../../tools/distribution/Export-M0DistributionInventory.ps1), [inventory](../research/m0.4-distribution-inventory.md), and [public-sharing audit](../evidence/public-sharing-audit.md) | Local dependency/notice and platform-prerequisite inventory plus sanitized all-ref/GitHub clearance; detailed findings stay ignored/private and no publication is performed. |
| [`.codex/config.toml`](../../.codex/config.toml) | Project-only optional Roslynk configuration with a read-only tool allowlist; not an application dependency or final-verification substitute. |
| [`.mcp.json`](../../.mcp.json) and [`.commandcode/settings.json`](../../.commandcode/settings.json) | Project-only optional Command Code Roslynk configuration mirroring the Codex allowlist: the same stdio server with permission rules that expose the read-only tools and deny the mutating tools plus `reload_solution`; not an application dependency or final-verification substitute. |

## Related chapters

- [Architecture index](../architecture.md) — global invariants and routing table.
- [Runtime and host architecture](runtime-host.md) — launch profiles, startup
  gating, Electron behavior, and shared UI validation boundary.
- [Providers and background work](providers-background.md) — integration checks
  that cannot be inferred from builds.
- [Persistence, migrations, and import](persistence-migrations-import.md) —
  data-safety boundaries and portable transformations.
- [Manuscript authoring](manuscript-authoring.md) — semantic-editor source and
  current manuscript contract.
- [Press production](press-production.md) — native conformance evidence and
  truthful artifact claims.
- [Version history and synchronization](version-history-sync.md) — deterministic
  snapshot, restore, clone, and remote-sync claim boundaries.

## Relevant verification

Report the checks run, results and unverified boundaries. For changes to this
workflow, compare the documented commands with the actual project files,
release preflight and workflow permissions.

For the M0.3 local performance baseline, build the unsigned Windows Release
package only after confirming `publish/win-x64-stage`, `publish/win-x64-electron`,
and `publish/win-x64` are disposable ignored outputs. Run the packaged Electron app only with the sampler's
isolated database/history directories and Development environment, which disables
desktop update behavior. The trace path is valid only below
`.artifacts/performance/` and records timestamp, metric, duration, and sequence
only—never manuscript text, credentials, or network traffic. Capture package
inputs, host configuration, process-tree working/private memory every 250 ms,
raw trace, five warm-ups plus 30 samples per metric, and nearest-rank p95. Obtain
explicit authorization for each such local UI session. Terminate the app and retain only the summarized committed evidence.

The dependency inventory began with M0.4 and now records the retained v1 license
and notice decisions. Confirm generated Windows directories are disposable before
building an unpacked closure. Run
`tools/distribution/Export-M0DistributionInventory.ps1` twice and compare the
JSON and Markdown SHA-256 hashes. Inspect resolved obligations and remaining
platform, rights, and account findings against actual evidence. Inventory generation
does not scan history or modify credentials or external distribution state;
the separately authorized sharing audit has its own scope and private evidence.

For printing changes, syntax-check the print browser modules and desktop hook,
then use explicitly authorized preview checks for source orientation, fit/crop,
margins, custom fonts, backgrounds/transparency, pending saves, PDF page/range
selection, errors, and cancellation. Check that the isolated document has one
sheet per selected surface and excludes editor chrome. Verify the custom host
hook is copied into `.electron/ElectronHostHook/index.js`. Open and cancel the
final printer dialog only when authorized; never infer physical output or
another operating system's driver behavior from a preview or successful build.
For the desktop spelling context menu, syntax-check the host hook; only when
authorized, right-click a misspelled word in an Electron editor and confirm a
suggestion replaces it through the editor's normal input and save path.
