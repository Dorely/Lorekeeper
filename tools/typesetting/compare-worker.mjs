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
    let compared = 0;
    for (const block of [null, longer, original]) {
        if (block) chapter.blocks[start] = block;
        const native = resolve(job);
        const result = block ? run({ change: { start, remove: 1, blocks: [block] } }) : open();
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
