// Exercise the shipped Wasm ABI against the native PDF compositor. No UI.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const module = new WebAssembly.Module(
    readFileSync("../../Lorekeeper.Press/target/wasm32-unknown-unknown/release/lorekeeper_press.wasm"),
);

export function compareWorker(job, root, resolve) {
    const wasm = new WebAssembly.Instance(module).exports;
    function stage(bytes) {
        const address = wasm.reserve(bytes.length);
        new Uint8Array(wasm.memory.buffer, address, bytes.length).set(bytes);
    }
    function run(command) {
        stage(Buffer.from(JSON.stringify(command)));
        const address = wasm.execute();
        const result = JSON.parse(Buffer.from(wasm.memory.buffer, address, wasm.length()));
        assert.equal(result.error, undefined);
        return result;
    }
    function open() {
        for (const font of job.fonts ?? []) stageFont(font);
        return run({ request: job, chapterId: chapter.id });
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
    const leading = ["blank1", "blank2"].map((id) => ({ id, type: "Paragraph", styleRole: "body", content: [] }));
    let compared = 0;
    for (const change of [
        null,
        { start: 0, remove: 0, blocks: leading },
        { start: 0, remove: 2, blocks: [] },
        { start, remove: 1, blocks: [longer] },
        { start, remove: 1, blocks: [original] },
    ]) {
        if (change) chapter.blocks.splice(change.start, change.remove, ...change.blocks);
        const native = resolve(job);
        const result = change ? run({ change }) : open();
        if (change?.blocks === leading) {
            const first = run({ focus: ["blank1", 0] });
            const blanks = first.page.layout.lines.filter((l) => ["blank1", "blank2"].includes(l.semanticId));
            assert.equal(blanks.length, 2);
            assert(blanks[0].y > blanks[1].y);
        }
        assert.equal(result.count, native.pages.length);
        for (let i = result.first; i <= result.last; i++) {
            const sheet = run({ page: i });
            assert.equal(sheet.number, i);
            assert.deepEqual(sheet.page, native.pages[i]);
            assert.deepEqual(sheet.matrices, native.imageMatrices[i]);
            for (const [key, path] of Object.entries(sheet.paths)) assert.equal(path, native.paths[key]);
            compared++;
        }
    }
    console.log("Matched", compared, "chapter pages before, during and after reflow.");
}
