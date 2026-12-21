// Measure the production layout module directly. No browser, storage or painting.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { configureWorkerRequest, createLayoutSession } from "./compare-worker.mjs";

function paragraph(id, text) {
    const content = text ? [{ type: "Text", text, marks: [] }] : [];
    return { id, type: "Paragraph", styleRole: "body", content };
}

function book(count) {
    const request = JSON.parse(
        readFileSync(new URL("../../Lorekeeper.Press/fixtures/rich-content-v14.json", import.meta.url)),
    );
    configureWorkerRequest(request);
    request.layoutTraceMode = "browser-preview";
    request.assets = [];
    request.cover = null;
    const perChapter = 3200 / count;
    const section = request.document.sections[0];
    section.chapters = Array.from({ length: count }, (_, i) => ({
        id: "chapter" + i,
        title: "The harbour at dusk " + (i + 1),
        includeHeading: true,
        blocks: Array.from({ length: perChapter }, (_, j) => {
            const n = perChapter * i + j;
            return paragraph(
                "p" + n,
                "The last train had gone. A lantern still burned by the old station door, " +
                    "where the night porter waited for a letter from platform " + n + ".",
            );
        }),
    }));
    return request;
}

const results = [];
for (const count of [1, 32]) {
    const request = book(count);
    const chapters = request.document.sections[0].chapters;
    for (const position of ["opening", "middle"]) {
        const chapter = chapters[position === "opening" ? 0 : Math.floor(count / 2)];
        const at = position === "opening" ? 0 : chapter.blocks.length / 2;
        const original = chapter.blocks[at];
        const focus = [original.id, 0];
        const execute = createLayoutSession();
        const initial = execute({ request, chapterId: chapter.id, focus });
        const text = original.content[0].text;
        const cut = text.indexOf(" gone");
        const split = [paragraph(original.id, text.slice(0, cut)), paragraph("suffix", text.slice(cut))];
        const blanks = Array.from({ length: 20 }, (_, i) => paragraph("blank" + i, ""));
        const samples = new Map();
        let current = initial;
        function restored() {
            assert.equal(current.count, initial.count);
            assert.equal(current.number, initial.number);
            assert.deepEqual(current.page, initial.page);
        }

        for (const record of [false, true, true]) {
            function edit(name, start, remove, blocks, target) {
                const command = { page: current.number, change: { start, remove, blocks }, focus: target };
                const begin = performance.now();
                current = execute(command);
                const ms = performance.now() - begin;
                if (!record) {
                    assert(current.page.layout.lines.some((line) => line.semanticId === target[0]), name);
                    return;
                }
                if (!samples.has(name)) samples.set(name, []);
                samples.get(name).push(ms);
            }

            for (const forward of [false, true]) {
                for (const [i, blank] of blanks.entries()) edit("Enter", at + i, 0, [blank], focus);
                if (forward) {
                    current = execute({ focus: [blanks[0].id, 0] });
                    assert(current.page.layout.lines.some((line) => line.semanticId === blanks[0].id));
                }
                for (let i = 0; i < blanks.length; i++) {
                    if (forward) edit("Delete", at, 1, [], [blanks[i + 1]?.id ?? original.id, 0]);
                    else edit("Backspace", at + blanks.length - i - 1, 1, [], focus);
                }
                restored();
            }
            for (let i = 0; i < 20; i++) {
                edit("Split", at, 1, split, [split[1].id, 0]);
                edit("Join", at, 2, [original], [original.id, cut]);
                restored();
            }
        }
        for (const [operation, times] of samples) {
            times.sort((a, b) => a - b);
            const ms = (p) => +times[Math.floor(p * times.length)].toFixed(2);
            results.push({
                chapters: count,
                position,
                operation,
                n: times.length,
                medianMs: ms(0.5),
                p95Ms: ms(0.95),
            });
        }
    }
}
console.table(results);
