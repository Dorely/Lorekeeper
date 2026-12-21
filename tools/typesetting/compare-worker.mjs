// Exercise the shipped Wasm ABI against the native PDF compositor. No UI.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const module = new WebAssembly.Module(
    readFileSync("../../Lorekeeper.Press/target/wasm32-unknown-unknown/release/lorekeeper_press.wasm"),
);

export function compareWorker(job, root, resolve) {
    const wasm = new WebAssembly.Instance(module).exports;
    const outlines = new Map();
    function stage(bytes) {
        const address = wasm.reserve(bytes.length);
        new Uint8Array(wasm.memory.buffer, address, bytes.length).set(bytes);
    }
    function run(command) {
        stage(Buffer.from(JSON.stringify(command)));
        const address = wasm.execute();
        const result = JSON.parse(Buffer.from(wasm.memory.buffer, address, wasm.length()));
        assert.equal(result.error, undefined);
        if (command.request) outlines.clear();
        for (const [key, path] of Object.entries(result.paths)) {
            assert(!outlines.has(key), "Duplicate outline in this book");
            outlines.set(key, path);
        }
        return result;
    }
    function open(emptyBlockId) {
        for (const font of job.fonts ?? []) stageFont(font);
        return run({ request: job, chapterId: chapter.id, emptyBlockId });
    }
    function stageFont(font) {
        stage(readFileSync(root + "/input/" + font.relativePath));
        wasm.stage_font();
    }
    const chapter = job.document.sections[0].chapters[0];
    const start = chapter.blocks.findIndex((b) => b.type === "Paragraph");
    const original = chapter.blocks[start];
    const longer = structuredClone(original);
    longer.content[0].text += " The harbour lamps came on at dusk.".repeat(100);
    const leading = ["blank1", "blank2"].map((id) => ({
        id,
        type: "Paragraph",
        styleRole: "body",
        content: [],
    }));
    let compared = 0;
    function compare(result) {
        const native = resolve(job);
        assert.equal(result.count, native.pages.length);
        for (let i = result.first; i <= result.last; i++) {
            const sheet = run({ page: i });
            assert.equal(sheet.number, i);
            assert.equal(sheet.monochrome, native.monochrome);
            const bleed = (job.trim.bleedInches ?? 0) * 72;
            assert.deepEqual(sheet.page.contentOffset, [i % 2 ? bleed : 0, bleed]);
            assert.deepEqual(sheet.page, native.pages[i]);
            assert.deepEqual(sheet.matrices, native.imageMatrices[i]);
            for (const run of [...sheet.page.lines.flat(), sheet.page.label]) {
                if (!run) continue;
                for (const glyph of run.glyphs) {
                    const key = run.face + "-" + glyph.id;
                    assert(outlines.has(key), "Missing " + key);
                    assert.equal(outlines.get(key), native.paths[key]);
                }
            }
            compared++;
        }
    }
    for (const change of [
        null,
        { start: 0, remove: 0, blocks: leading },
        // A same-length splice can move both IDs and change their text.
        {
            start: 0,
            remove: 2,
            blocks: [
                { ...leading[1], content: [{ type: "Text", text: "A different opening.", marks: [] }] },
                leading[0],
            ],
        },
        { start: 0, remove: 2, blocks: [] },
        { start, remove: 1, blocks: [longer] },
        { start, remove: 1, blocks: [original] },
    ]) {
        if (change) chapter.blocks.splice(change.start, change.remove, ...change.blocks);
        const result = change ? run({ change }) : open();
        if (change?.blocks === leading) {
            const first = run({ focus: ["blank1", 0] });
            const blanks = first.page.layout.lines.filter((l) => ["blank1", "blank2"].includes(l.semanticId));
            assert.equal(blanks.length, 2);
            assert(blanks[0].y > blanks[1].y);
        }
        compare(result);
    }

    // An empty saved chapter has no blocks. The editor already has one
    // identified paragraph. Exercise first input, in-place remeasurement,
    // wrapping, an explicit break, a size change and reversal.
    if (job.fonts?.length) {
        chapter.blocks = [];
        chapter.designedPages = [];
        const draft = { id: "draft", type: "Paragraph", styleRole: "body", content: [] };
        let result = open(draft.id);
        chapter.blocks.push(draft);
        compare(result);
        const text = (text, ...marks) => ({ type: "Text", text, marks: marks.map((type) => ({ type })) });
        const italic = text(" The office ", "Emphasis");
        for (const [content, paragraphPresentation] of [
            [[text(" ")]],
            [[italic]],
            [[italic, text("x́")]],
            [[italic, text("x́", "Strong")]],
            [[italic, text("was open. ".repeat(65))]],
            [[italic, text("was open. ".repeat(65) + "Late.")]],
            [[italic, text("\n\n open ")]],
            [[italic], { fontSizePoints: 18 }],
            [[]],
        ]) {
            const revised = { ...draft, content, paragraphPresentation };
            chapter.blocks[0] = revised;
            result = run({
                page: result.number,
                focus: [draft.id, 0],
                change: { start: 0, remove: 1, blocks: [revised] },
            });
            compare(result);
        }
        // A single paragraph can span several pages. Edit its first and
        // last lines while focused on the other end, then force a reflow.
        const middle = "One short line.\n".repeat(90);
        for (const [first, last, focusEnd] of [
            ["First", "Last", true],
            ["Early", "Last", false],
            ["Early", "Late", true],
            ["Early", "A longer ending. ".repeat(30), false],
        ]) {
            const value = first + "\n" + middle + last;
            const revised = { ...draft, content: [text(value)] };
            chapter.blocks[0] = revised;
            result = run({
                page: result.number,
                focus: [draft.id, focusEnd ? value.length : 0],
                change: { start: 0, remove: 1, blocks: [revised] },
            });
            assert(result.last - result.first >= 2);
            assert.equal(result.number, focusEnd ? result.last : result.first);
            compare(result);
        }

        // The same worker can open another book. Place an independent
        // chapter on each side, change the page count, then restore it.
        // Reopening with a shorter first chapter must also move the editor.
        const chapters = job.document.sections[0].chapters;
        function prose(id, title) {
            return {
                id,
                title,
                includeHeading: true,
                synopsis: "At sea.",
                blocks: [{ ...draft, id: id + "-body", content: [italic, text(middle)] }],
            };
        }
        chapters.unshift(prose("before", "Departure"));
        chapters.push(prose("after", "Homecoming"));
        const opened = open();
        compare(opened);
        const inserted = { ...draft, id: "added", content: [text(middle)] };
        for (const change of [
            { start: 0, remove: 0, blocks: [inserted] },
            { start: 0, remove: 1, blocks: [] },
        ]) {
            chapter.blocks.splice(change.start, change.remove, ...change.blocks);
            const shifted = run({ change });
            if (change.remove) assert.equal(shifted.count, opened.count);
            else assert(shifted.count > opened.count);
            compare(shifted);
        }
        chapters[0].blocks[0].content = [italic];
        const reopened = open();
        assert(reopened.first < opened.first);
        compare(reopened);
    }
    console.log("Matched", compared, "chapter pages before, during and after reflow.");
}
