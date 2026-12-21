# Interactive typesetting

Budget recorded before the runtime comparison on Windows 10 Pro, Ryzen 7
9700X (8 cores, 16 logical processors), 32 GiB installed class, Rust 1.97.1,
Node 22.18.0. Use synthetic inputs and report median and p95 separately.
Decide against p95. Distinguish the input echo, first corrected visible
page, complete document convergence and export. Never count a stale result.

| Operation | Target |
|---|---:|
| Input to visible feedback | 16 ms |
| Local paragraph to corrected layout | 50 ms |
| Local edit spanning several pages | 100 ms |
| First viewport from a warm process | 500 ms |
| 80,000 words fully repaginated | 3 s |
| Additional working memory for that book | 250 MiB |
| Scrolling and zoom | 60 frames/s |

Require exact line and page breaks. Compare decoded PDF glyph origins in
points within 0.001 pt of the resolved positions after applying page and
text transforms. Compare source text, mapped glyphs, asset identity and
placement separately. A smaller benchmark or a synthetic command timing
cannot stand in for editing with assistive technology.

## Recommendation

Use the [interactive study](../../tools/typesetting/README.md) as the reference
for the next client decision. Keep one semantic input in both modes.
ProseMirror preserves inline marks, clipboard structure, selection and undo.
The plain textarea was usable for prose, but loses those marks and would
need its own editing rules. Keep the semantic DOM focusable in Typeset.
Draw Press outlines and independent caret and selection overlays. Manuscript
stays free-flowing and remains available after a layout error.

Prefer the Wasm worker for interactive prose. It fits the measured budgets
and keeps unpublished keystrokes in the client. Keep native Press for the
complete production job, platform I/O, inspection and print profiles. Either
transport must retain the same engine version and exact font and asset
bytes. A production client must bind a revision to its resolved result and
reject stale output. Neither prototype is a new storage format or a reason
to discard the current editor.

## Runtime comparison

Twenty warm trials per transport on the machine above. Run
`node benchmark.mjs 20` after the locked release builds. The fixed seed
produces 3,200 paragraphs of 25 words, 417 pages, regular and italic text,
repeated words and ligatures. The two local changes replace punctuation in
one and 22 paragraphs halfway through the book. The early change inserts
24 paragraphs (600 words) at the beginning. Times include the command,
transport and returned page with paths where applicable. Settled means all
pages of that revision are available. Values are milliseconds.

| Work | Native median | Native p95 | Wasm median | Wasm p95 |
|---|---:|---:|---:|---:|
| First page including open | 17.62 | 18.24 | 19.70 | 20.78 |
| Initial book settled | 831.16 | 895.22 | 1133.50 | 1169.55 |
| Existing page with outlines | 2.43 | 2.67 | 2.99 | 3.45 |
| One paragraph visible | 2.92 | 3.24 | 3.84 | 4.35 |
| One paragraph settled | 2.93 | 3.25 | 3.84 | 4.36 |
| Several pages visible and settled | 8.04 | 8.21 | 10.60 | 11.53 |
| Early insertion visible | 13.88 | 15.40 | 14.80 | 15.23 |
| Early insertion settled | 830.71 | 891.97 | 1139.64 | 1156.33 |

The native child used about 24.9 MiB more working set at the first settled
book than after warming ten paragraphs. Node RSS grew 8.7 MiB and Wasm
linear memory was 28.5 MiB. These are point samples with different process
boundaries. They do not bound peak memory during export or desktop startup.
The Windows executable measured 8,686,592 bytes and the uncompressed Wasm
module 8,599,537 bytes on this build. Native needs a packaged child and
transport. The worker needs local Wasm loading, worker support and a policy
allowing Wasm compilation. Neither needs a network service.

Both transports matched all serialized page bytes by SHA-256, including
their glyphs, line and page boundaries and clusters. The script checks the
first pair of local changes and the final insertion against fresh layout.
[Revision conformance](../../tools/typesetting/tests/revisions.rs) also
covers interruption, stale export, resumption, middle and end changes,
a multi-page paragraph, an empty paragraph and recovery from a missing glyph.

## Independent PDF comparison

The adapter's [conformance cases](../../Lorekeeper.Press/tests/conformance_v12.rs)
decode PDF operators independently of the writer. They check glyph counts,
nonzero subset codes, origins, image counts and image matrices for digital
jobs. Project font identity is checked by SHA-256. The study additionally
compared MuPDF text traces and extracted text against the five matching
snapshots from [prepare.mjs](../../tools/typesetting/prepare.mjs). Compare
glyph origins after converting top-left PDF reader coordinates to bottom-left
points. Count only real glyphs in a multi-character mapping. Compare extracted
text in line order ignoring reader-inserted line separators. Verify the page
sizes, image transforms, decoded red pixel and declared asset digest.

| Synthetic job | Pages | Glyphs | Images | Maximum origin error, pt |
|---|---:|---:|---:|---:|
| Table and footnote | 2 | 94 | 1 | 0.000004 |
| Full book | 14 | 689 | 5 | 0.000012 |
| Project font | 14 | 689 | 5 | 0.000012 |
| Edited table and footnote | 4 | 4,198 | 1 | 0.000031 |
| Edited full book | 16 | 4,823 | 5 | 0.000031 |

All 50 pages matched logical text after correcting small caps with PDF
`ActualText`. A separate Wasm export of repeated “office”, a combining
acute on x, an ordinary x and a blank paragraph caught a duplicate accent
cluster. Extraction matched after the correction. These digital fixtures
exercise image cropping and wrapping, page labels, contents, links, notes,
tables and mixed runs. They do not establish physical print color fidelity,
rotated bleed transforms or cross-platform antialiasing.

### Changes with nonlocal effects

Adding 90 copies of a nine-word sentence before the note moved it from page
2 to 4. In the full book a similar edit on page 11 moved the float to page
13. Pages 11–16 changed, as did the contents on page 5. Chapter 2 now
starts at numbered page 4 instead of 2. Reverting either change in a new
scratch job reproduced the original snapshot including its key and links.
An edit can therefore invalidate a page before the caret. The safe starting
point for these cases is the whole job.

## Authorized browser exercise

Used the isolated Chromium-based in-app browser with synthetic drafts.
Inspected the accessible multiline input, focus, text and screenshots in
both modes. Exercised pointer and keyboard selection, arrows, Home and End,
copy and paste, italic input, paragraph splits, accented text,
select-all, repeated spaces, a blank line, combining marks, undo and redo.
The plain input supported navigation and clipboard text. An uncovered
character paused output and exposed the preserved rich draft. Correcting it
restored export. Inspected the read-only table and project-font proofs.

An initial long-draft trial exceeded the feedback budget at 18.0 ms p95.
Isolating layout of the input DOM and reducing per-edit work brought the
400-page trial to 6.4/15.5 ms median/p95 over 75 input events and
11.6/24.7 ms over 30 corrected pages. Rapid changes coalesce. Feedback is
measured from beforeinput to the next animation-frame callback, a proxy for
presentation. Corrected time ends when the canvas drawing calls return.
Zoom and scroll sampled 16.7/16.8 ms between callbacks over 51 intervals,
consistent with a 60 Hz display. The browser workload cycles the study
story, so it has different breaks from the runtime benchmark. Reopened
the exported 400-page PDF independently and found the first and last edits
and a structure tree. No production app or author project was opened.

## Study limitations

The lab proves editable paragraph flow with marks. Complex books are
composed in full and viewed read-only. Incremental reuse for a change that
moves a footnote, a float, contents or page references needs separate
dependency evidence before enabling it. Keep full composition as the safe
path for such changes.

The browser exposes a named editable text control in Typeset and hides the
duplicate painted layer from the accessibility tree. Actual IME candidate
placement, composition commit and cancellation, and screen-reader speech
and selection announcements require a platform session with those inputs.
Accented keystrokes and the accessibility tree alone cannot establish that.
Repeat these on a synthetic draft in both modes, including correction of
a missing glyph, and verify focus and selection after a page boundary.
Keep Phase 4 on hold until these results support the choice.

## First development build

The [adapter comparison](../../tools/typesetting/compare-worker.mjs)
runs the browser ABI on three synthetic v15 jobs derived from the chapter,
rich-content and custom-font fixtures with a multi-page prose suffix.
In the initial run native composition and the persistent worker matched on all 50
chapter pages across the initial, changed and restored states. The
comparison checks page counts, layout, resolved glyphs and labels, source
ranges, used outlines and image matrices. The earlier PDF inspection above
is separate evidence. No screen pixel match is implied.

Used a separate Debug output directory and a loopback development host
with a disposable profile, database and synthetic project. In Chromium,
verified free-flow and paginated editing, clicking into a line, typing in
italics, paragraph splits, page navigation, immediate Undo before receipt,
Redo, autosave, reopening, and selectable text on single and facing Read
pages. A large append exposed repeated insertion after the same anchor.
After the fix, four differently named paragraphs retained their order on
disk and on reopen. The wire regression runs independently of the UI.

On the same Windows machine, the development app used Release Wasm and
a single synthetic chapter of 80,116 to 80,159 words in a 290-page book.
Typed at both ends of the chapter, including bursts and individual keys.
These are Chromium results, outside packaged Electron.

| Measurement | Samples | Median | p95 |
|---|---:|---:|---:|
| Manuscript input to next frame | 87 | 7.5 ms | 14.4 ms |
| Typeset input to next frame | 144 | 7.95 ms | 14.6 ms |
| Typeset transaction to corrected page frame | 31 | 24.4 ms | 37.6 ms |
| Background save to acknowledgement | 6 | 2.06 s | 2.76 s |

Input timing starts at the accepted insertText event timestamp and ends
at the next animation frame callback. It estimates responsiveness without
measuring physical display latency. Both aggregate samples met the 16 ms
target. The final 28 paced Typeset keystrokes reached 17.2 ms p95 and
17.4 ms maximum. Page timing starts at the latest edit in each coalesced
group and counts only current worker results. Save timing excludes the
500 ms debounce. Typing continued during saves. After revision 25 was
saved, reopening confirmed the text at both ends.

Cold Read preview took roughly 30 to 40 seconds for this unusually long
single chapter in native Debug composition. Read shows a loading indicator
during that step. Once the trace arrives, selectable text is available
while the worker paints. The initial delay and the outstanding platform
input checks above still need attention before extending the client.

## Revisiting layout ownership

The first development editor failed hands-on testing. A temporary unstyled
line was visible between keypresses and layout completion, and the compositor
skipped leading blank paragraphs. The frame timing above counted temporary
feedback. It cannot establish stable, styled typing.

Compared three paths on Windows in December 2026. The local Chromium 159
probe used two 6 × 9 inch sheets with 0.75 inch padding, a 22 pt title,
an empty opening paragraph, 12 pt Lora at 1.55 leading, mixed italics, a
link, a ligature and a combining acute. Fonts came from the engine package.
With the fonts ready, the second sheet recorded the first sheet's DOM
measurements in points. Printed headlessly with header/footer disabled and
checked the resulting objects and glyph origins with Poppler and MuPDF.

1. **Browser printing.** The result had two 432 × 648 pt pages, tagged text,
   embedded Lora faces and a working link. A 0.125 inch CSS bleed request
   produced no BleedBox or TrimBox. The catalog lacked an output intent.
   A baseline measured at 129.2813 pt using a zero-height inline marker
   appeared at 129 pt. The PDF was version 1.4. This path alone did not
   meet the existing physical profiles or the 0.001 pt placement tolerance.
   [Electron's print options](https://www.electronjs.org/docs/latest/api/web-contents#contentsprinttopdfoptions)
   do not expose the production color and inspection pipeline.
2. **Shared pagination.** Use the document's own typography and the same
   portable layout code in the browser and the native publication process.
   The browser can edit without an export request. Native output still
   recomposes a fenced revision and passes resolved pages to the PDF writer,
   preserving the existing font, tagging, color, cover and preflight stages.
   Free-flow writing remains a separate view.
3. **Extracting browser geometry.** The two UTF-16 positions in “fi” produced
   two partial rectangles and a single PDF ligature. The x and combining
   acute shared the 117.2578–123.6328 pt rectangle but had separate glyph
   origins. [Range geometry](https://www.w3.org/TR/cssom-view-1/#dom-range-getclientrects)
   cannot supply source glyph IDs or a dependable placement for every mark.
   Use resolved glyphs and image matrices at the PDF boundary. Passing DOM
   rectangles alone would require another shaping pass.

Keep the v7 writer. The typed stylesheet is a projection of the existing
editor configuration. This change does not enable unrestricted CSS or a
new authoring format. Geometry parity only applies to matching document
revisions, page settings, fonts, assets and publication context. Display
antialiasing, print color conversion and physical output can differ.

The expanded [worker comparison](../../tools/typesetting/compare-worker.mjs)
uses the document sheet and now also inserts and removes two leading blank
paragraphs. The initial five-state run matched 80 chapter pages across the
three fixtures. A separate native conformance case changes the body face,
italic setting and paragraph spacing, checks the two blank baselines and
hard-break offsets and compares the encoded PDF origins.

## Styled page and saved manuscript

The development editor now keeps one complete page visible while the
next is composed. The worker returns only ink and caret positions. The
editor never paints temporary text with a substitute font. The baseline
comparison above has been extended to 90 chapter pages, including the
transition from a new empty chapter, mixed marks, spaces, hard breaks,
line wrapping and a direct paragraph size change. A whole body paragraph
with unchanged vertical geometry can reuse the previous line positions.
The native compositor starts from the request every time.

Reproduced two additional failures with a disposable Windows development
profile. Appending ordinary text after an italic run could turn the new
text italic on save. Replacing the full runs fixed this across reload,
Undo and Redo. A direct Monospace selection used the embedded family in the
worker but failed font staging on reopen and export. The same saved revision
now reopens and exports using Roboto Mono, including the italic face.
Changing the font to one absent from the open job also loaded the correct
face after saving. Previously persisted unintended marks cannot be inferred
from the text alone.

An isolated local browser session exercised repeated Enter at the start,
typing between consecutive hard breaks, mixed roman and italic text,
changing a paragraph's font, jumping to the end, save and reload. The
single long chapter began with 80,080 synthetic words. An opt-in timing run
included a leading Enter, typing at the beginning and end, inline marks
and a paragraph font change. It recorded the oldest pending edit through
a matching styled page, including the caret. Times are milliseconds.

| Event | Samples | Median | p95 | Maximum |
|---|---:|---:|---:|---:|
| Page applied in the client | 217 | 5.1 | 17.4 | 84.3 |
| Next animation-frame callback | 217 | 19.1 | 33.0 | 84.7 |
| Save acknowledgment in Debug | 5 | 1681.8 | 2223.3 | 2223.3 |

This meets the 50 ms p95 local layout budget. The 16 ms feedback goal
remains open. Frame callbacks and bitmap transfers cannot measure physical
display latency. The small save sample includes structural changes and
is independent of the typing path. The separate load of a new font can
require saving, rereading the book and opening a new worker. Native IME
candidate placement and screen reader behavior still need platform checks.

The resulting Core reading copy contained 298 tagged PDF pages. Replayed
its staged synthetic request and font bytes through the shipped Wasm ABI.
For both chapters (pages 4–298), matched page dimensions and 403,462
glyph origins across 8,232 layout lines and page labels. Compared every
text matrix with resolved coordinates, checked the glyph counts and
excluded missing-glyph codes. This document had no additional content
transform. Maximum coordinate difference was zero at the serialized
precision. The first three pages were outside the chapter navigators.
Poppler and MuPDF checks also confirmed line breaks, the mixed faces and
inter-paragraph space on the opening pages. This establishes matching
geometry for that request. It makes no claim about display smoothing,
print color conversion, or other revisions.

## Paperback comparison

The proof originally included bleed in the paper size while the PDF writer
alone translated content and extended edge art. A 6 by 9 inch paperback
with 0.125 inch bleed exposed a missing 9 pt translation at the bottom
of every leaf and at the left of even leaves. The shared resolved page
now supplies both the offset and final art bounds. The paint and caret
layers consume the same position.

The [print fixture](../../tools/typesetting/prepare.mjs) uses the checked-in
KDP black-and-white profile, wrapped art, a full-bleed figure and a spread.
The browser worker matched 32 more chapter pages as leading paragraphs
and longer text were inserted and reversed, bringing the comparison to
122 chapter pages across four cases. Rendered the identical print input
with the native executable before and after moving sheet placement into
resolution. Both the 24-page interior and the full-wrap cover matched
byte for byte. In the browser and Poppler, the red test image was gray,
text wrapped around the same frame on page 9 and page 14 had no white rim.

In a disposable development profile, selected a draft black-and-white
paperback in Editor. Inserted two returns above the first line of the long
chapter, typed a new opening in the first paragraph and italicized it.
The caret and selection remained visible on the grayscale sheet. Turned
to the facing side and back, saved and prepared the local package. Both
the interior and the cover passed the app's validation. The in-app PDF
preview preserved the opening, blank paragraph and mixed faces.

Replayed the saved production request through the shipped Wasm module
and compared the 298-page interior with MuPDF. For pages 4 through 298,
the physical boxes, alternating translations and all 403,498 glyph
positions across 8,234 lines and page labels matched at serialized
precision. These counts are specific to the synthetic draft. No files
were submitted to a printer. Grayscale display approximates the output
intent. Proofs cannot predict printer color or rasterization.

### Font outlines and timing

The worker already kept decoded paths but requested the same outlines
on every edit. It now receives each outline once per font scope. The
[comparison](../../tools/typesetting/compare-worker.mjs) fails on a
duplicate, missing or changed outline, including after a new book opens.

Checked the two 298-page documents above with MuPDF text traces and
FontTools. Matched each chapter glyph's face, size and physical origin to
the worker, taking the binding offset into account. Compared the embedded
subset glyph to its source by units per em, contour endpoints, coordinates
and on-curve flags. All seven faces matched. The reading PDF used 136
distinct face and glyph pairs, the paperback 138. Including MuPDF's
coordinate transform, the maximum difference in position or size was
less than 0.00004 pt. Neither document had rotated chapter text.

In Node, alternated the original and optimized Wasm builds against the
same saved paperback. Replaced one character and restored it, throwing
away 20 warmup requests and measuring the next 150 per case per build
in each order. Median request through decoded response on page 5 fell
from 2.2 to 0.76 ms. On page 6 it went from 2.3 to 1.8 ms. The responses
previously repeated 117 and 43 outlines respectively. These times exclude
input handling, drawing and presentation.

A separate rapid typing run in the development app included the opening,
a hard break, a dense page, a paragraph crossing a page boundary and
the end of the chapter. It produced 233 matching page updates. Median
application time was 9.7 ms, p95 30.2 ms, maximum 132.2 ms. The five
updates over 50 ms all occurred during the page-crossing edit. That run
used a different input cadence and document from the earlier digital run.

### Editing across a page break

Previously, an edit to a paragraph continued on the next page required
repeating book placement even with unchanged line count and metrics.
The worker can now retain the baselines across a contiguous run of pages.
A change to the number of lines, relevant style, heights or baseline
offsets still goes through the whole book. Pages with images or shapes
are excluded from reuse.

Added a multi-page paragraph to the isolated project-font case. Changed
the first and last lines with the caret initially on the other page and
then added enough text to move lines to another page. The worker and
fresh native composition matched on all 135 page comparisons. A second
replay used the synthetic paperback with an expanded opening (300 pages).
On pages 6 and 299 inserted and deleted 58 characters one at a time.
Compared the earlier full pagination path with the updated worker on
each edit, checked both ends every fourth character and revisited the
whole chapter. All 646 responses matched, including paths and positions.

With the same Node timing method and the test suites idle, replacing
one character in the split paragraph and reversing it took a median
4.8–4.9 ms on the previous build and 1.83 ms with reuse on page 6.
For page 299 the corresponding medians were 3.85–3.96 ms and 0.89 ms.

Recreated the same starting revision in a second local draft and repeated
the rapid typing sequence after the build and test processes finished.
Both runs used two leading Returns, mixed ordinary and italic text, a
hard break, a page turn, typing into the paragraph crossing onto page 6,
the next paragraph, then the end of the chapter. Excluded setup and
navigation before the first Return. A matching update may contain several
keystrokes. Counts vary with coalescing. These are local samples, in ms.

| Measurement | Samples | Median | p95 | Maximum |
|---|---:|---:|---:|---:|
| Styled page and caret applied | 260 | 7.45 | 23.2 | 40.8 |
| Next animation-frame callback | 260 | 22.5 | 34.7 | 52.1 |
| Save acknowledgment in Debug | 5 | 308.4 | 393.5 | 393.5 |

No applied page exceeded 50 ms on the repeat. The 16 ms feedback target
remains open. A frame callback measures scheduling. It cannot measure
physical display latency. Other systems may differ.

The local package passed interior and cover validation. Replayed the two
insertions and 363 characters in the worker using the saved marks and
aligning generated block IDs between drafts. Compared the resulting
295 edited-chapter pages with a fresh load of the saved request. The
pages, matrices and 140 used outlines matched. Reopened the app editor
and checked pages 6 and 299 against Poppler at 108 dpi. Across both
chapters of the final PDF (pages 4 through 299), all 403,865 glyph
positions across 8,245 lines and labels matched at serialized precision.
All 144 distinct face and glyph pairs matched the embedded subset shapes.
The last sheet was blank padding. The three opening pages were outside
the chapter comparison.

### Splits, joins and key repeat

The previous typing samples had only two leading Returns. On a fresh copy
of the 80,255-word, 300-page paperback, sent 16 Returns at the start and
removed them with Backspace. Added 24 paragraphs, returned to the start
and removed them with Delete. Added and removed 12 hard breaks in the first
paragraph and 16 paragraphs at the end. Search and Assistant Memory were
open. All 136 changes used the normal development app and keyboard path.

Temporary timings put about 17 ms of a leading Return inside the browser
editor update. A CSS sibling count used to enable offscreen paragraphs in
Manuscript also invalidated styles in the Typeset input. Replacing it with
a class from the immutable document count reduced this step to about 3 ms.
That allowed faster repeat, sometimes outrunning the worker. Waiting for
the latest edit on every reply could then discard an entire run of pages.

The following comparison uses the same keystrokes and starting content.
The second run includes the Search change, overlaps composition with
the textbox update, and shows complete ordered pages during repeat.
It starts timing synchronous line commands at keydown. The earlier run
started at dispatch. Durations go back to the first edit included in each
update, even when several edits appear together. The development browser
determines the input cadence. Values are milliseconds.

| Version | Applied updates | Median | p95 | Maximum | Over 50 ms | Next frame p95 |
|---|---:|---:|---:|---:|---:|---:|
| Before | 136 | 26.6 | 52.7 | 59.1 | 16 | 59.1 |
| Input and Search changes | 118 | 16.55 | 42.1 | 53.9 | 2 | 48.8 |

Both slower updates in the latter run occurred during forward Delete.
Verified the caret and styling after moving the opening onto the next
page. A multiline edit survived save, Undo, Redo and reload. Search kept
a manual chapter result during saves and removed it on Add to context.
No external embedding service was enabled.

A later exploratory build ran with animation callbacks arriving in
one-second batches, even after bringing the browser forward. One run
produced only 13 page updates for 184 inputs, with a 251 ms median and
546 ms maximum. Those conditions were unsuitable for comparing interactive
frame rates. The additional styling experiment was discarded. These
measurements do not establish latency in Electron or on other machines.

### Line breaks through storage

The earlier timing run removed its hard breaks before a durable save.
A separate command-line check caught a rejection when a single run
contained two hard breaks. The save service now preserves them in
adjacent v7 text runs in the same block.

Replayed 11 changes to an isolated copy of the 889-block edition chapter.
The production editor model supplied the operations and request bytes.
The .NET batch and chapter services committed to SQLite, with post-commit
indexing disabled. Checked one, two and six hard breaks, whole-document
retry, marks, breaks at the start, whitespace between breaks, a split
before and after adding breaks, an ordinary insertion and a group of
paragraph edits. Every retry returned the original receipt. After a
fresh session, Undo and Redo, the reconstructed ProseMirror documents
matched the intended edits with no further operations pending. This
check exercises storage independently of layout and browser timing.

### Paragraph identity and editor work

On December 21, 2026, replayed the same synthetic chapter through the
editor model in Node 22.18.0. In 336 comparisons, text, formatting and
selection agreed with the standard split command. At a paragraph edge
the original paragraph kept its ID. Starting at blocks 1, 10, 45 and 889,
inserted 16 blanks and reversed them with Backspace, inserted 24 and
removed them with forward Delete, then appended and removed five at the
paragraph end. All 372 Wasm responses agreed with the original path
after mapping the intentionally different IDs to their current block
ordinals. Each sequence restored the exact original document.

A separate run used the editor model, a detached DOM implementation
(jsdom 26.1.0), the shipped Wasm and caret mapping. Measured five
rounds after warmup with 24 opening blanks per direction. The original
path used the default split and the active paragraph decoration.
Times are median / p95 in milliseconds. The steps ran sequentially.
This isolates CPU work and excludes browser layout, painting, message
delivery and saving. It cannot measure time to a visible frame.

| Operation | Samples | Median DOM mutations before / after | Before | After |
|---|---:|---:|---:|---:|
| Enter | 240 | 8 / 1 | 3.68 / 4.38 | 3.33 / 3.98 |
| Backspace | 120 | 1 / 1 | 3.15 / 3.69 | 3.16 / 3.57 |
| Forward Delete | 120 | 4 / 1 | 3.16 / 3.92 | 3.02 / 4.23 |

The reduction in mutations was consistent. Tail times for Delete varied.
The count cache agreed with the earlier text projection in 452 comparisons
including tables, figures, mixed scripts, empty paragraphs and repeated
edits. Across 120 edits after warmup, recounting the 80,255 words took
0.02 / 0.04 ms, down from 2.24 / 4.34 ms.

Expanded the storage replay to 17 cases including leading and trailing
blanks and a split in a later paragraph. All 51 local inverse, Undo and
Redo projections matched the service documents and target caret positions.
Also exercised a canceled group against empty, Undo and Redo history,
with and without a concurrent edit. A concurrent edit stayed pending.

### Repeatable worker checks for edits spanning chapters

On December 21, 2026, used Node 22.18.0 to call the Wasm adapter directly.
The worker agreed with fresh native composition on all 153 chapter pages
checked by [the conformance script](../../tools/typesetting/compare-worker.mjs).
The added case inserts and removes a multi-page paragraph between two
independent chapters, then opens a shorter book with the same IDs. A
separate diagnostic build allowed reading pages outside the active chapter.
All 607 interior page comparisons matched, including contents links, running
matter and reading order. The shipped navigator still stays in its chapter.

Redistributed the long synthetic paperback across 31 chapters and split
much of its prose into shorter paragraphs, giving 3,249 blocks. Replayed
95 changes per configuration with recto starts, ordinary flow, headings
hidden, mixed heading visibility, a changed book and a later footnote.
The previous and current workers agreed on all 887 responses across
six opens, 570 edits and 311 page reads.

For timings, warmed up with eight pairs of changes, then measured 40 pairs
per operation including request encoding, composition and response decoding.
Each split was at character 18 of the tenth paragraph and each join restored
the original. The early split moved later chapters and changed the page
count from 358 to 360. Repeated reversals can reuse both contents layouts.
The middle split kept the page count unchanged. Times in milliseconds are
upper median / p95 (sorted indices 20 and 38, counting from zero). They
exclude drawing, input handling and storage.

| Book and operation | Before | With reuse |
|---|---:|---:|
| 31 chapters, early split | 15.68 / 18.33 | 3.33 / 3.46 |
| 31 chapters, early join | 15.36 / 18.00 | 2.78 / 3.16 |
| 31 chapters, middle split | 15.87 / 21.07 | 3.52 / 4.68 |
| 31 chapters, middle join | 15.85 / 20.50 | 3.45 / 4.42 |
| Original 889-block chapter, split | 4.86 / 5.15 | 4.14 / 4.42 |
| Original 889-block chapter, join | 4.24 / 4.58 | 3.51 / 3.77 |

The smaller gain in the original chapter reflects the cost of placing
the edited chapter itself. A new contents layout, a footnote reservation
or chapters that share a page can also require more work.

### Drawing during line edits

On December 21, 2026, replayed ProseMirror edits against the previous
and updated worker in Node 22.18.0 using the same release Wasm module.
A temporary adapter backed the 2D drawing calls with Skia
(`@napi-rs/canvas` 1.0.10). Each transfer switched to a blank surface.
The harness compared the two raw pixel buffers in memory, along with
page metadata and every caret stop. It did not start the app.

All 1,237 responses agreed, including 1,216 edits in the original
889-block chapter. The worker built eight layers and reused them
504 times. A separate check covered all 74 prepared pages at
1×, 2×, 2.25× and 3×. Further comparisons covered altered glyph positions
with unchanged block IDs, rotations, offsets, overlapping text, paint
order, images, shapes, zoom, a changed folio, bitmap creation and copy
failures, and 100 randomized pages before and after an edit. Combining
translation and scaling in one transform changed some rotated glyphs.
The final path preserves the operation order. All comparisons matched.

An early continuous run held native pixel buffers while the harness
copied the outputs. Both versions slowed together, reaching 78.74 / 76.40 ms
p95 for 3× Enter in the middle of the chapter. For the comparison below,
ran each size and position in its own process, alternated which version
ran first, compared buffers directly and released them between commands.
The harness yielded to Node and requested garbage collection every 24
pairs of responses outside the timer. Resident memory sampled every
60 pairs stayed below 300 MiB.

Measured the first and 445th blocks. After six warmups, alternated Enter
and Backspace for 40 pairs. Also inserted 20 blanks in succession, moved
back to the beginning of the new group and removed them with forward
Delete. Measured two such sequences after one warmup, and 40 text
insertions after six warmups. Times include command encoding,
composition, drawing, caret mapping and reading the raster.
They exclude keyboard handling, message delivery, display and storage.
Each cell is median / p95 in ms for 40 samples, sorted indices 20 and 38.

| Position and operation | Reuses per 40 | 2× before | 2× after | 3× before | 3× after |
|---|---:|---:|---:|---:|---:|
| Opening, Enter | 0 | 13.14 / 15.32 | 12.98 / 15.55 | 15.62 / 18.90 | 14.87 / 22.26 |
| Opening, Backspace | 0 | 14.21 / 15.77 | 13.96 / 16.95 | 15.89 / 25.55 | 15.16 / 21.73 |
| Opening, 20 successive Enters | 0 | 11.92 / 16.39 | 11.59 / 15.95 | 13.53 / 19.10 | 13.05 / 18.10 |
| Opening, forward Delete | 0 | 10.61 / 14.75 | 10.22 / 14.27 | 12.45 / 16.17 | 12.14 / 15.62 |
| Opening, typing | 0 | 7.84 / 10.22 | 7.39 / 10.31 | 9.48 / 13.88 | 8.90 / 11.30 |
| Middle, Enter | 40 | 19.65 / 21.51 | 13.38 / 15.34 | 21.54 / 24.41 | 15.29 / 18.22 |
| Middle, Backspace | 40 | 19.76 / 22.46 | 13.07 / 15.34 | 21.58 / 27.54 | 14.88 / 18.14 |
| Middle, 20 successive Enters | 8 | 17.03 / 20.99 | 14.84 / 19.57 | 19.39 / 23.22 | 16.95 / 22.93 |
| Middle, forward Delete | 38 | 17.87 / 20.91 | 11.42 / 15.73 | 19.44 / 22.43 | 13.21 / 18.11 |
| Middle, typing | 40 | 14.60 / 24.36 | 8.10 / 16.38 | 17.03 / 26.10 | 10.32 / 17.89 |

The gain depends on how much remains fixed above the edit. A new page
or a change near the first line usually leaves little to reuse.
These measurements cannot establish latency in Electron.

### Measuring line edits with the integrated worker

A sampling profile of 620 opening changes in the 889-block chapter
attributed about a fifth of the work to JSON equality. Paragraph
measurement slots now move with the unchanged blocks on either side of
a splice. Replacing a block invalidates its measurement even when the
ID stays the same. Only the four settings used for in-place rewrapping
need to be retained from its JSON.

The expanded [worker comparison](../../tools/typesetting/compare-worker.mjs)
now swaps two blocks and changes the text under an existing ID. The
shipping adapter agreed with independent native composition on 174
chapter pages. The separate whole-interior diagnostic matched 670
pages. All 887 responses in the six-book replay still agreed. Another
600 randomized changes used different heading and recto settings,
reordering, inline marks, hard breaks, a footnote, varied presentation
and requests with or without a page hint. The new and previous adapters
agreed on all 904 responses. All 300 pages sampled against newly opened
books matched, excluding the already streamed outline data.

Repeated the bounded drawing run above with the full worker from
`7687c56b` and the integrated changes. Both received identical editor
commands. Across four runs, 1,240 results matched, including 1,216 edits.
The following numbers include layout and rasterization on the synthetic
paperback. Each cell is median / p95 in milliseconds for 40 edits.

| Position and operation | 2× before | 2× after | 3× before | 3× after |
|---|---:|---:|---:|---:|
| Opening, Enter | 13.81 / 17.38 | 10.15 / 13.70 | 15.69 / 18.77 | 12.71 / 14.19 |
| Opening, Backspace | 14.73 / 16.85 | 11.72 / 14.31 | 16.61 / 19.27 | 13.26 / 15.96 |
| Opening, 20 successive Enters | 12.25 / 18.74 | 9.12 / 14.90 | 14.51 / 20.76 | 11.78 / 16.90 |
| Opening, forward Delete | 11.48 / 15.09 | 8.62 / 11.61 | 12.67 / 16.96 | 9.90 / 13.98 |
| Opening, typing | 7.78 / 10.94 | 7.28 / 10.45 | 9.45 / 14.14 | 8.98 / 12.90 |
| Opening, one character removed | 7.91 / 11.01 | 7.33 / 13.21 | 8.85 / 11.45 | 8.46 / 11.07 |
| Middle, Enter | 19.54 / 21.77 | 10.65 / 12.52 | 22.55 / 28.38 | 13.61 / 16.57 |
| Middle, Backspace | 20.15 / 22.45 | 10.71 / 12.14 | 22.93 / 29.33 | 13.70 / 16.86 |
| Middle, 20 successive Enters | 17.88 / 22.95 | 13.15 / 15.96 | 18.40 / 23.48 | 14.57 / 19.23 |
| Middle, forward Delete | 18.04 / 20.91 | 8.95 / 14.46 | 19.06 / 24.40 | 10.30 / 16.13 |
| Middle, typing | 13.44 / 21.94 | 7.65 / 13.43 | 17.15 / 26.47 | 10.35 / 15.56 |
| Middle, one character removed | 13.48 / 22.50 | 7.25 / 12.04 | 16.19 / 27.94 | 9.34 / 16.98 |

The opening has no reusable text layer. It benefits from cheaper
placement of untouched blocks. Farther down the page the drawing cost
also falls. A repeated Enter can cross pages and require a full repaint.
The measurements exclude display, input handling and saving. They do
not measure keyboard-to-screen latency.
