# Interactive typesetting prototype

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

## Acceptance still open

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
