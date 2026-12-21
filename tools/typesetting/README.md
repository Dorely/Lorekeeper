# Press interactive study

This is a disposable local editor and a whole-book proof viewer. Both use
[the shared canvas renderer](../../Lorekeeper/wwwroot/js/press-draw.js). The study never opens a Lorekeeper project. It keeps
edits only in the tab. Use synthetic text. Reloading discards it. There is no
storage, save acknowledgement or recovery path here.

## Measure line edits without launching Lorekeeper

From the repository root, build the app's Wasm module and run the
[edit benchmark](measure-edits.mjs) with Node 22. A normal solution build
also builds the module. The benchmark needs no server or project.

```powershell
Push-Location Lorekeeper.Press
cargo rustc --locked -p lorekeeper-press --lib --release --target wasm32-unknown-unknown --crate-type cdylib
Pop-Location
node tools/typesetting/measure-edits.mjs
```

The same 3,200 paragraphs (80,000 words) form one long chapter and a
32-chapter book. Each run starts at the opening or in the middle. After
warmup the script times two rounds of inserting 20 blanks, removing
them with Backspace, repeating with forward Delete, and splitting and
rejoining a paragraph 20 times. Each reversal must restore the original
page and page count. Compare the median and p95 on the same machine.
The timer covers encoding, layout and decoding. It excludes drawing,
input handling, display and saving. The [measurements](../../docs/evidence/interactive-typesetting.md#measuring-line-edits-with-the-integrated-worker)
include a separate replay with drawing.

## Reproduce the full study

From the repository root on Windows with Node 22, rustup and the pinned Rust
toolchain, run the following commands. The editor supplies the existing locked
ProseMirror and esbuild packages. Install them before starting the server.

```powershell
npm ci --prefix tools/semantic-editor
Push-Location Lorekeeper.Press
cargo build --locked
cargo rustc --locked --lib --release --target wasm32-unknown-unknown --crate-type cdylib
Pop-Location
Set-Location tools/typesetting
cargo build --locked --release
cargo build --locked --release --lib --target wasm32-unknown-unknown
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release
node benchmark.mjs 20
node prepare.mjs
```

The benchmark uses a persistent native child and a Node worker running the
browser's Wasm module. It asserts identical digests across runtimes and
against fresh composition. The preparation script writes scratch jobs,
snapshots and PDFs for three repository fixtures, two edits and a
black-and-white paperback under ignored `dist/`. It checks that the note and
figure move, that recomposing the original job returns the original result,
and that full-bleed art covers the physical sheet.
[Worker conformance](compare-worker.mjs) compares the app adapter against
fresh native composition for leading blanks, reordered blocks with
changed text, initial text in an empty chapter,
mark changes, wrapping, paragraph sizing, edits at opposite ends of a
multi-page paragraph and undoing edits. It also shifts surrounding chapters
and reopens a shorter book in the same worker. The comparison checks
page counts, resolved chapter pages, image matrices and offsets on both
binding sides.
It accumulates the worker's outlines per book, rejects
duplicates and checks every referenced glyph against a fresh native
snapshot. Both commands use only synthetic data.

With authorization for manual checks, run `node serve.mjs`. Open
[the study](http://127.0.0.1:47631/) on the same computer. Stop with Ctrl+C
before reinstalling editor dependencies. The server accepts GET for a fixed
list of local assets. It has no draft endpoint.

| Path | Exercise |
|---|---|
| `/` | Edit paragraphs with ProseMirror. Switch between free flow and Press, drag a selection, use Ctrl+B, Ctrl+I, undo, redo and export. |
| `/?plain` | Compare a plain textarea with the same hit testing, caret and Press worker. This separate sample has no marks. |
| `/?long&metrics` | Exercise 80,000 words. The header shows sample count and median/p95 milliseconds for feedback, corrected pages and animation frame intervals. |
| `/proof?sample=rich#p2` | Inspect the table, note marker and linked footnote. |
| `/proof?sample=book#p11` | Inspect the wrapped figure, rule, links, mixed text, generated matter and page breaks. |
| `/proof?sample=custom#p11` | Inspect the same styles with a declared project face. The red square is the conformance fixture's single pixel. |
| `/proof?sample=print#p9` | Compare the wrapped figure and mixed faces to the matching PDF. Check page 14 for full bleed and pages 18 and 19 for the spread. |

## Boundaries

The input adapters send transient paragraph spans, including bold and italic.
They are a projection for this experiment. They do not change the v7 writer or
the proposed XHTML/CSS contract. Indices are local to one revision. A change
replaces an interval of paragraphs and invalidates continued work for older
revisions. One request runs at a time. Newer input coalesces before the next
batch. The session can return a page containing a given UTF-16 position. It
requires the current complete revision before encoding its tagged PDF.

[Session](src/lib.rs) resumes on the page containing the previous paragraph
end. For equal-length replacements with fixed page geometry and text metrics,
a matching page, line count and baseline after the changed interval permits
suffix reuse. Structural edits conservatively rebuild the rest. Work yields
between batches of 24 paragraphs. A single unusually long paragraph can
still occupy a batch. The editable study has no floats, notes, running matter
or global numbering. Those dependencies go through complete native book
composition in the read-only proof. Avoid applying the simple reuse rule to
them.

See [evidence and remaining checks](../../docs/evidence/interactive-typesetting.md).
