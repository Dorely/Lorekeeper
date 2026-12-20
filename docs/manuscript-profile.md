# Manuscript XHTML and CSS profile

**Phase 1 design, revision 1.** The [format decision](decisions/0004-manuscript-format.md)
records the measurements, migration plan and limits of the [test-only experiment](#isolated-conversion-experiment).
No reader, writer or migration for this profile has shipped.
[Manuscript v7](schemas/manuscript-v7.schema.json) remains authoritative.
This is a storage and editing design for Lorekeeper. A generic Press job is a
separate contract in [Phase 2](roadmap.md#2-independent-press).

## A chapter at a glance

The body carries words and meaning. A class selects a rule. Only the authoring
copy needs durable edit targets. Here is a complete input fragment before
Lorekeeper assigns identities.

```xml
<section xmlns="http://www.w3.org/1999/xhtml">
  <h1>The Arrival</h1>
  <p>The door was <em>blue</em>.</p>
  <p class="p-letter">Dear Jo,<br/>I found the key.</p>
  <p class="p-letter d-right">Mara</p>
  <hr/>
  <p>She turned the key.</p>
</section>
```

```css
p { font-family: "serif"; font-size: 11pt; text-indent: 1.5em; }
h1 { font-size: 22pt; break-before: page; }
.p-letter { font-style: italic; text-indent: 0em; }
.d-right { text-align: end; font-style: normal; }
```

The signature keeps the letter style and explicitly turns off italics.
Moving it carries both choices. Editing the letter rule changes the other
letters without rewriting the chapter. Inserting words before *blue* leaves
the emphasis attached to the word. Neither operation needs a formatting range.

## Identity decision

**Keep stable keys for addressable content in the working document. Make
them optional at intake and omit unreferenced keys in reading exports.**
Use classes even for a style applied to just one paragraph. Disallow ID
selectors. A class can change, repeat or disappear without changing the
identity of the content.

Consider two consecutive paragraphs that both say “No.” A reviewer comments
on the second. A writer moves it above the first and an assistant edits the
other one. Text hashes cannot distinguish the originals. Ordinal positions
now point to the wrong paragraphs. A key assigned when the comment is added
can protect the comment, but cannot recover which unmarked block moved
relative to a checkpoint taken yesterday.

| Existing operation | What the key buys | Could it be temporary? |
|---|---|---|
| [Edit batches and inverse operations](../Lorekeeper/Authoring/AuthoringBatchReducer.cs) | Identify the edited element and adjacent insertion anchors, check fingerprints, undo and replay after reconnect | Only with a replacement for durable draft and retry addressing |
| [Assistant edits](../Lorekeeper/Manuscripts/ManuscriptOperationCommand.cs), [contests](../Lorekeeper/EditorChat/EditorContestService.cs) and [external commands](../Lorekeeper/ExternalAccess/ExternalAccessCommands.Narrative.cs) | Target a previously read block, keep before/after boundaries and return bounded readback | A revision-bound handle works for a single unchanged read. Stale edits still need a safe resolution |
| [Annotations](../Lorekeeper/Manuscripts/ManuscriptAnnotationService.cs) and [text frames](../Lorekeeper/Manuscripts/ManuscriptRangeResolver.cs) | Keep start and end blocks through moves, with offsets inside them | On-demand anchors could work if assigned before the reference is saved |
| [Selective history](../Lorekeeper/VersionHistory/Services/ProjectVersionHistoryService.cs) and [release comparison](../Lorekeeper/Publish/EditionContentService.cs) | Approve, edit or restore selected blocks and distinguish a move from deletion followed by insertion | Both versions need the same identity before anyone asks for a comparison |
| [Page movement](../Lorekeeper/Publish/PublicationRenderService.cs) and [repeated page placements](../Lorekeeper/Publish/PublicationCitationTraversal.cs) | Compare the same block across renders and distinguish occurrences of one page asset | A single render can use local handles. Cross-render comparison needs a durable mapping |
| Styling, ordinary reading, shaping and PDF painting | No durable key required | Yes |

### Key rules

- The persistent document uses XHTML `id` on each semantic block, including
  empty paragraphs, list items, placements and blocks inside cells and notes.
  Notes, note references, citations, rows and cells also have IDs. The table
  object has its own key distinct from its placement. Text runs, marks,
  formatting spans and purely structural wrappers have none.
- Resolve within project, Core or release target, owning document and
  container path. Validate uniqueness throughout the document including
  nested content. List group identifiers live in a separate namespace and
  may recur. Never treat an ID as permission or as a revision check.
- For new identities use 11 ASCII characters, a letter followed by ten
  independent characters from letters, digits, hyphen and underscore.
  Generate randomly, check for collisions against active and reserved keys
  and retry before issuing. Never deliberately recycle deleted keys. Keep
  IDs stable across serialization and replay. On a collision between
  independent lineages, preserve both and explicitly remap references at
  import or reconciliation. Never infer shared ancestry from a matching ID.
- Preserve existing string IDs exactly, including their spelling. For a
  legacy key unsuitable for XHTML `id`, use a reserved `v7.` prefix and
  unpadded base64url of its UTF-8 bytes. Escape literal keys starting with
  that prefix too. Identify old GUID aliases by exact match first, then a
  unique normalized match. Ambiguity requires recovery. Map links and all
  dependent references consistently. Never truncate a GUID.
- Move, restyle and rewrite retain the key. Split keeps it on the leading
  block and assigns a new key to the trailing block. Join keeps the first
  key. Map affected anchors in the same transaction and retain enough
  information to undo. Copy/paste allocates fresh owned keys and rewrites
  internal references. Sharing an image or page retains its asset key.
  A release fork preserves common ancestry and existing block keys.
- Import missing keys once before publishing the first editable revision.
  Never generate keys during reads. Reject duplicates in a stored revision.
  A reading export can omit IDs except link and reference targets. A project
  archive or history snapshot must preserve all identities.

### Cost and alternatives

The following sizes count UTF-8 bytes of paragraph markup with LF separators
and exclude the common wrapper, style library and database. The synthetic
sample has 1,000 ASCII paragraphs, 120,001 text bytes and one ten-character
emphasis span every fifth paragraph. These are sizes of illustrative strings,
not timings or measurements of existing books.

| Key scheme | Bytes per attribute | Body bytes | Tradeoff |
|---|---:|---:|---|
| Omitted | 0 | 129,800 | Best for reading and ID-free input |
| Three-character local counter | 9 | 138,800 | Needs allocation history across restore, offline copies and release forks |
| Short independent key | 17 | 146,800 | Chosen for new editable blocks in the replacement format |
| Existing 32-character key | 38 | 167,800 | Safest for migrated references |

A separate ordered vector of keys can remove visible attributes, but would
have to stay aligned on every structural edit. On-demand keys also make the
first read that exposes a stable reference a potential write. Reconsider
short counters if measurements justify the extra allocator complexity.
Show clean markup without internal keys in a source view, retaining the
original tree behind it. Treat externally rewritten ID-free text as an
import requiring reconciliation, never a blind update.

## Document boundary

- Store one UTF-8 XML fragment per owned document and a separate typed CSS
  resource. The enclosing record holds format version, document ID, revision,
  ownership and the applicable stylesheet references. Keep Core chapters,
  release overrides, publication sections and Designed Page semantic content
  distinct. Preserve independent copy-on-write for chapters and pages.
- Bind a render to immutable content, effective stylesheet, page setup,
  font and asset revisions. A style-only edit invalidates layout without
  mutating the prose. Book Text Style ID, project, display name, immutable
  role, kind and revision stay in the style catalog. The CSS rule owns
  its declarations. Never maintain two editable copies of a definition.
- Follow the [XML syntax of HTML](https://html.spec.whatwg.org/multipage/xhtml.html)
  and [XML 1.0](https://www.w3.org/TR/xml/). Use one `section` root in the
  XHTML namespace. This is a private document profile with defined
  `data-*` attributes. It is not a standalone web page or an EPUB file.
- Outside text containers, ignore indentation between elements. Inside
  mixed content, preserve spaces, tabs, nonbreaking spaces and Unicode
  exactly. No automatic trimming, normalization or pretty printing inside
  text. Canonical hard line breaks are `br`, counting as one LF. Escape
  XML-sensitive text and encode attribute whitespace requiring preservation
  as numeric references. Preserve exceptional legacy CR sequences explicitly
  as character references. Distinguish an empty chapter from an empty paragraph.
- Parse as data with bounded depth, bytes, nodes, spans and expanded table
  area. Disable DTDs, external entities, XInclude and resource loading
  ([XML parser guidance](https://cheatsheetseries.owasp.org/cheatsheets/XML_External_Entity_Prevention_Cheat_Sheet.html)).
  Accept only the vocabulary below. No scripts, event attributes, foreign
  markup, inline CSS, remote assets or browser execution. Open
  unknown input in a preservation path with the original bytes and a precise
  diagnostic. Never write a partially understood tree over the source.
- For stable history use UTF-8 without BOM, LF separators, double-quoted
  attributes in ordinal name order and one top-level block per line.
  Put the namespace declaration first on the root. Use explicit end tags
  except for `hr`, `br` and `img`. Sort class tokens and stylesheet rules
  within each layer by ordinal key. Exclude presentation-only indentation
  from semantic fingerprints. Version these rules with the format.

## Content vocabulary

The root holds zero or more blocks followed by an optional final
`section data-notes="true"`. Default roles are implicit. A `p-` class
can override the role independently of block type, including `p-heading`.
Preserve any block language with `lang` and any bound field with `data-field`.
Empty text blocks are valid.

| v7 block | XHTML shape | Default role and constraints |
|---|---|---|
| Paragraph | `p` | `body` |
| Heading | `h1` … `h6` | `chapter-heading` for level 1, otherwise `subheading`. Style never changes the level |
| SceneBreak | `hr` | `scene-break`, no text. Literal asterisks in prose stay literal |
| BlockQuote | `blockquote` containing one wrapper `p` | `block-quote`. Only the outer element is addressable |
| ListItem | `li` inside `ol` or `ul` | `list-item`. Flatten to the ordered block sequence described below |
| Figure | `figure` with `img` then `figcaption` | `figure-caption`. Paragraph style applies to caption, figure settings to frame |
| DesignedPage | Empty `div data-page="…"` | `designed-page`. Each placement has its own ID and references a page UUID |
| Table | `table` with `tbody`, `tr` and `td` or `th` | `table`. The table ID attribute identifies the block, `data-table` the table object |

### Text and inline semantics

| v7 marks | Markup |
|---|---|
| Emphasis, Strong, Underline, Strikethrough, Code | `em`, `strong`, `u`, `s`, `code` |
| Link, Language | `a href="…"`, `span lang="…"` |
| SmallCaps, Superscript, Subscript | `span data-caps="small"`, `sup`, `sub` |
| CharacterStyle | `span class="c-role"` where role is the existing character style key |

One active mark per kind, no nested links and no simultaneous superscript and
subscript. Use the [codec's link and language rules](../Lorekeeper/Manuscripts/ManuscriptCodec.cs)
for fragments, HTTP(S), mailto, tel and compact language tags. A link is inert
until explicitly followed. No implicit fetch. Semantic marks survive even when
the stylesheet gives them the same appearance as surrounding text.

Represent crossing marks by closing and reopening wrappers. For bold “AB”
and italic “BC”, write `<strong>A<em>B</em></strong><em>C</em>`.
Canonicalize outer to inner as link, language, character style, then the
remaining marks in the table's order. Merge adjacent identical runs without
crossing an atom. Compare effective mark sets, not incidental run boundaries.
Preserve meaningful empty marked runs with empty wrappers. Unmarked empty
runs and empty wrapper text carry no distinct authored meaning.

### Lists, references and objects

- Group adjacent list items of the same container kind. Each `li` carries
  `data-list` for group ID and `data-level` for depth 0–8. An ordered
  item may carry `value` for an explicit restart from 1 to 1,000,000.
  A bare `li` in `ul` preserves absent legacy list metadata. Retain
  discontinuous groups, skipped levels and per-item restarts. Apply
  [current counter rules](../Lorekeeper/Manuscripts/ManuscriptLists.cs)
  independently inside body, notes and each cell. Store no derived ordinals.
- A note reference is an empty `span data-note="…"` with its own ID.
  Its target is an `aside` in the notes section with `data-kind` of
  `footnote` or `endnote`. Preserve note order and require exactly one
  reference per note. Do not store generated numbers.
- A citation is a `span data-citation="true"` with an ID and one or more
  ordered empty item spans. Each item has `data-record` for bibliography
  UUID, optional `data-source` for source-location UUID, and optional
  `data-prefix`, `data-suffix`, `data-label` and `data-locator` for
  exact strings, default empty. Retain the current 1,000/1,000/100/500
  character limits respectively. Resolve ownership before use. Keep the
  citation cluster distinct from rendered citation text.
- Note references and citation clusters are indivisible, unmarked and
  contribute zero source text units. Preserve their exact sibling order.
  Close formatting around them. Use the atom key and before/after affinity
  to distinguish adjacent objects at the same text offset.
- Table `data-weights` is a space-separated list of positive integer
  column weights. `data-headers` counts leading header rows, including zero.
  Use `th` for those rows. A span may cross that boundary within the same
  row group. Row and column spans default to one and must tile the grid
  exactly. Validate [table and note ownership](../Lorekeeper/Manuscripts/ManuscriptTraversal.cs).
  Cells and notes contain one or more paragraphs, list items or figures.
  No nested tables or page placements. Notes cannot reference other notes.
- In `img`, `src="asset:UUID"` is a local asset reference. Preserve
  absent versus empty alternative text via omitted versus empty `alt`.
  `data-decorative="true"` forbids meaningful alt text. Optional
  `data-role` retains figure, illustration, diagram, map, photograph or
  ornament. Keep caption content even when hidden. The figure has a
  separate frame style. A page placement points to independently stored
  design scenes, geometry variants and content bindings.
- `data-field` binds title, subtitle, author, publisher, copyright,
  description or isbn. Preserve the stored inline content independently.
  Lorekeeper resolves effective values for the requested edition, along
  with bibliography, notes, asset rights and page scenes before production.

### Worked complex fragment

The following uses illustrative existing IDs. It covers a repeated page,
an ordered restart, adjacent atoms, a merged header and a note with content.

```xml
<section xmlns="http://www.w3.org/1999/xhtml">
  <p id="b1" data-field="title" class="p-chapter-heading"></p>
  <p id="b2" lang="en">See <span lang="fr"><em>la mer</em></span><span id="r1" data-note="n1"></span><span id="c1" data-citation="true"><span data-record="10000000-0000-4000-8000-000000000001" data-label="page" data-locator="47"></span></span>.</p>
  <ol>
    <li id="b3" data-list="journey" data-level="0" value="3">Return home</li>
  </ol>
  <figure id="b4" class="f-map">
    <img src="asset:20000000-0000-4000-8000-000000000002" alt="A coastal route" data-role="map"/>
    <figcaption>The <strong>northern</strong> route</figcaption>
  </figure>
  <table id="b5" data-table="t1" data-weights="2 1" data-headers="1">
    <tbody>
      <tr id="row1"><th id="cell1" colspan="2"><p id="b6">Voyage</p></th></tr>
      <tr id="row2">
        <td id="cell2"><p id="b7">Distance</p></td>
        <td id="cell3"><p id="b8">42 km</p></td>
      </tr>
    </tbody>
  </table>
  <div id="b9" data-page="30000000-0000-4000-8000-000000000003"></div>
  <div id="b10" data-page="30000000-0000-4000-8000-000000000003"></div>
  <section data-notes="true">
    <aside id="n1" data-kind="footnote"><p id="b11">Surveyed in 1842.</p></aside>
  </section>
</section>
```

## Stylesheet contract

Use [CSS Syntax](https://www.w3.org/TR/css-syntax-3/) tokenization and a
small set of [class selectors](https://www.w3.org/TR/selectors-4/#class-html).
This profile defines its own property applicability and cascade, independent
of any browser. Reject duplicate declarations, duplicate selectors in a
layer, unknown units and unsupported rules with a source location. No
combinators, ID selectors, pseudo-classes, universal selectors, at-rules,
functions, external URLs, variables or `!important`.

| Selector | Meaning |
|---|---|
| `p`, `h1`–`h6`, `blockquote`, `li`, `figcaption` | Structural text defaults for each kind |
| `.p-ROLE` | Paragraph role, using the existing semantic key. Resolve implicit roles too |
| `.c-ROLE` | Named character style |
| `.d-KEY` | Direct paragraph exception, independent of named style. Changing one use creates a fresh rule |
| `.f-KEY` | Complete figure frame intent relative to versioned frame defaults |

Class tokens are unordered with at most one of each applicable kind. ROLE and
KEY follow the [semantic key grammar](../Lorekeeper/Manuscripts/ManuscriptSemanticRoles.cs).
Preserve all block roles, including non-text roles. Use paragraph declarations
only for text-bearing blocks. On figures `p-` refers to the caption and
`f-` to its frame. Retain catalog entries even when unused. Store reusable
rules in book CSS and isolated direct and frame rules in document CSS.
Canonicalize identical exceptions by value. Editing one occurrence must
never restyle another.

Resolve built-in typography and page setup, structural defaults, paragraph
role and direct paragraph exceptions in that order. For each text run apply
semantic inline effects and then explicit character style properties.
Small caps set by a semantic mark remain enabled. Validate precedence
against [current Press typography](../Lorekeeper.Press/src/renderer.rs)
before freezing the contract. Preserve shared Book Text Style ownership.
Lorekeeper supplies the effective edition and typed stylesheet. The shared
pagination layer applies those rules for both page display and PDF. Page dimensions, product
policy, imported font files, design canvases and artwork remain outside CSS.

| Current property | CSS spelling and values |
|---|---|
| FontFamilyKey | `font-family` with one quoted bundled, project or generic key, resolved against the supplied font catalog |
| FontSizePoints, FontWeight | `font-size` in pt (0, 288], `font-weight` in steps of 100 from 100 to 900 |
| Italic, SmallCaps | `font-style` normal or italic, `font-variant-caps` normal or small-caps |
| LineHeight | `line-height` unitless (0, 5] |
| Alignment or TextAlign | `text-align` start, center, end or justify. Adapt persisted left/right to start/end |
| LeftIndentEm, RightIndentEm, FirstLineIndentEm | `margin-left`, `margin-right` 0–12em, `text-indent` −12–12em |
| SpacingBeforePoints, SpacingAfterPoints or named SpaceBeforePoints, SpaceAfterPoints | `margin-top`, `margin-bottom` 0–288pt |
| KeepWithNext, StartOnNewPage | `break-after` avoid or auto, `break-before` page or auto |

Character styles accept only the first four rows. Keep direct false, zero
and omitted distinct. For example, missing `font-style` inherits and
`normal` disables inherited italic. Preserve persisted values before any
input normalization. All numbers must be finite and round-trip without
precision loss. Pagination hints retain their manuscript semantics.

```css
.f-map {
  --lk-placement: float;
  width: 45%;
  --lk-wrap: start;
  --lk-align: start;
  object-fit: cover;
  object-position: 25% 50%;
  --lk-caption: below;
}
```

For frame rules the following defaults reproduce
[FigurePresentation](../Lorekeeper/Manuscripts/ManuscriptModels.cs).
The five custom properties are typed keywords, never evaluated expressions.

| Frame property | Allowed values | Default |
|---|---|---|
| `--lk-placement` | inline, centered, float, full-width, full-bleed, dedicated-page | centered |
| `width` | (0, 100]% | 100% |
| `--lk-align` | start, center, end | center |
| `--lk-wrap` | none, start, end. Float requires a side | none |
| `object-fit` | contain, cover, fill (v7 stretch) | contain |
| `object-position` | Crop X and Y, each 0–100% | 50% 50% |
| `margin-top`, `margin-bottom` | 0–288pt | 6pt each |
| `break-before` | auto, page | auto |
| `--lk-keep-caption` | true, false | true |
| `--lk-caption` | below, above, overlay, hidden | below |

## Editing, conversion and evidence required

The editor edits a tree. It does not patch substrings of serialized XML.
Text selection, annotation endpoints and frame bindings still need block-local
UTF-16 offsets, never markup offsets. Reject surrogate splits. Map offsets on
edits, preserve quoted context on unresolved anchors and never silently retarget
a different occurrence. Keep review annotations, undo, selection, transient
layout and sync metadata out of the fragment.

- Load through the supported versioned readers and inventory every live,
  release, section, page, draft, import, history and recovery owner. Compare
  the [v7 model](../Lorekeeper/Manuscripts/ManuscriptModels.cs),
  [runtime validator](../Lorekeeper/Manuscripts/ManuscriptCodec.cs) and
  [style service](../Lorekeeper/Manuscripts/ManuscriptStyleService.cs).
  Decode to the same semantics and back on disposable copies. Preserve the
  exact original if conversion cannot be validated.
- Version the codec and operation protocol. Preserve expected revision,
  target, block and neighbor fingerprints, transaction boundaries, draft
  journal, request identity and receipt replay. Existing fingerprints depend
  on JSON bytes. Verify old hashes before conversion and never replay an old
  batch against new bytes by guesswork. Store content, references and rule
  changes atomically. Preserve both rich versions after a conflict.
- Keep old Git trees, verified manifests, signed-off artifacts and applied
  migrations immutable. Introduce explicit archive and snapshot versions.
  Read historical IDs through the same mapping for selective restore.
  Keep semantic comparisons and plain-text indexing independent of XML
  escaping, run splitting and class declaration order.
- Keep AI and MCP projections bounded and revision-checked. Preserve
  permissions, exact IDs and asset remapping. Adapt DOCX, EPUB, HTML,
  Markdown, plain text, search, history and Press from the semantic tree.
  Never pass raw untrusted XML through as a finished export.

### Differences found during static review

1. [Authoring guidance](architecture/manuscript-authoring.md) describes
   direct paragraph formatting on figure captions. The live codec rejects
   paragraph presentation on figures. Preserve caption roles and provide
   a place for direct caption rules, but do not claim direct caption
   round trips until the service and editor behavior is reconciled.
2. The published schema sets minimum figure width to 1%. The runtime accepts
   positive values below 1%. Preserve the wider runtime range. Legacy input
   with missing optional metadata, or a language or ID outside the preferred
   new grammar, must remain recoverable.
3. [Current named style normalization](../Lorekeeper/Manuscripts/ManuscriptStyleService.cs)
   collapses some false values to absent. Preserve the actual stored intent.
   A conversion cannot infer an explicit override that was already discarded.

### Acceptance checklist before production use

| Case | Evidence required before switching writers |
|---|---|
| Every block, mark and style property above | Semantically equivalent v7 → profile → v7, including explicit defaults, whitespace, links, emoji, XML-sensitive text, overlapping marks and empty blocks |
| Equal paragraphs, moves, splits, joins and pastes | Correct target after reopen, undo, annotation relocation, delayed assistant edit, release comparison and selective historical restore |
| Lists, spanned cells, references and repeated placements | Exact owner paths, counters, citation item order, source links, note numbering, frame bindings and asset closure |
| CSS changes and print | Equivalent resolved styles for supported inputs, verified font selection, geometry and pagination. Shared display/PDF fidelity is a separate [Phase 3 decision](roadmap.md#3-interactive-typesetting) |
| Interrupted conversion, stale receipt and conflicting edits | Original and pending rich work recoverable, no duplicate mutation, no history rewrite |
| Unknown input, malformed XML, unsafe links and excessive nesting | No execution or unintended access. Preserve original and diagnose the affected operation |
| Representative short and long works | Compare raw and compressed size, memory, save cost and edit latency against v7. Include ID allocation cost and recovery payloads |

## Isolated conversion experiment

Run the [round-trip cases](../Lorekeeper.Tests/ManuscriptProfile/ProfileRoundTripTests.cs)
with `dotnet test Lorekeeper.Tests/Lorekeeper.Tests.csproj --filter "FullyQualifiedName~ProfileRoundTripTests"`.
All prototype code lives in the test assembly. The codec cases operate in
memory. The separate [migration rehearsal](decisions/0004-manuscript-format.md#complex-chapter-and-recovery-rehearsal)
uses disposable SQLite, synthetic assets and a temporary snapshot directory.

1. Serialize a synthetic document using the production v7 codec and read it
   back with owner and revision checks. Validate style references.
2. The [writer](../Lorekeeper.Tests/ManuscriptProfile/ProfileWriter.cs) emits
   XHTML and [separate CSS](../Lorekeeper.Tests/ManuscriptProfile/ProfileCss.cs)
   for shared styles and local exceptions. The package holds only these
   strings, document identity and revision, and style headers. It contains
   no fallback v7 JSON, style definitions or copy of the input tree.
3. Serialize the package to bytes, reconstruct it and pass only that copy to
   the [reader](../Lorekeeper.Tests/ManuscriptProfile/ProfileReader.cs).
   Re-encode to reject unsupported content that would otherwise disappear.
4. Compare the resulting production v7 serialization exactly with the
   original and compare the style records by value. This checks authored
   data, including order, IDs, references, overrides, empty runs and Unicode.
   It does not require preserving whitespace in the original JSON file.

The passing cases cover all eight block kinds, eleven marks, bound publication
fields, both note kinds, nested citations, table spans, image settings, shared
styles, direct exceptions and repeated page references. Additional cases
exercise identical paragraphs, a frame boundary with adjacent atoms, internal
links, insertion, moving, splitting and joining. A representative paragraph
from each of v1–v6 first goes through the real upgrade reader. The exact
comparison starts at the upgraded v7 document.

In the 1,000-block sample, 120 ASCII characters per paragraph with emphasis
every fifth paragraph, v7 JSON used 541,311 bytes and XHTML used 145,856
bytes. Both sides used the same 11-character keys. No CSS was needed.
These are uncompressed UTF-8 sizes excluding the prototype package envelope.
They establish the size of this prose example only.

### What the experiment leaves open

- Its reader accepts only the writer's own XML and CSS dialect. Do not use
  it as an importer for untrusted files. It has no general CSS tokenizer,
  arbitrary XHTML support, stylesheet cascade or resource resolver.
- To check exact recovery it preserves mark order and uses a neutral `span`
  where adjacent or empty text runs would merge. It uses the XML library's
  output conventions. Final canonical formatting and run normalization
  still need a versioned decision before computing production fingerprints.
- The allocator checks the caller's reservation set. Durable reservations,
  cross-project remapping and independent history branches remain untested.
  Existing v7 identities survive conversion, including those produced by
  the current editing services.
- Synthetic archive import, annotation rebasing, linked image remapping,
  transaction rollback and receipt replay are covered. Production migration,
  restart recovery, document exports and rendered page fidelity still need
  separate rehearsals. Keep the existing writer authoritative until cutover.
