import { draw } from "./press-draw.js";

const encoder = new TextEncoder();
const decoder = new TextDecoder();
let wasm, project, assets, families;
const images = new Map();
const outlines = new Map();
let canvas;

function stage(bytes) {
    const address = wasm.reserve(bytes.length);
    new Uint8Array(wasm.memory.buffer, address, bytes.length).set(bytes);
}

async function image(id) {
    if (images.has(id)) return;
    const asset = assets.find((a) => a.id === id);
    if (!asset || !/^[0-9a-f-]{36}$/i.test(id)) throw Error();
    const url = "/projects/" + project.replaceAll("-", "") + "/images/" + id.replaceAll("-", "") + "/content";
    const response = await fetch(url);
    if (!response.ok) throw Error();
    const bytes = await response.arrayBuffer();
    const hash = await crypto.subtle.digest("SHA-256", bytes);
    const hex = Array.from(new Uint8Array(hash), (b) => b.toString(16).padStart(2, "0")).join("");
    if (hex !== asset.sha256.toLowerCase()) throw Error();
    images.set(id, await createImageBitmap(new Blob([bytes], { type: asset.mediaType })));
}

// Only the caret map needs to cross the worker boundary. Read doesn't
// need even that. Leave faces, outlines and shaped glyphs in the worker.
const segmenter = new Intl.Segmenter(undefined, { granularity: "grapheme" });
function caretRows(page) {
    const rows = [];
    const [dx, dy] = page.contentOffset;
    page.layout.lines.forEach((line, index) => {
        const { semanticId: id, sourceStartUtf16: start, sourceEndUtf16: end, size } = line;
        if (!id || start == null || end == null || line.rotationDegrees) return;
        const stops = [0, line.x + dx];
        for (const run of page.lines[index]) {
            // Pen advances define insertion positions. Combining glyphs
            // can have independent drawing offsets in the same cluster.
            let pen = run.x + dx;
            for (let i = 0; i < run.glyphs.length; ) {
                const g = run.glyphs[i];
                const origin = pen;
                do {
                    pen += run.glyphs[i++].advance;
                } while (i < run.glyphs.length && run.glyphs[i].start === g.start);
                if (g.end - g.start > 1) {
                    // Ligatures have internal stops only between graphemes.
                    const parts = [...segmenter.segment(line.text.slice(g.start, g.end))];
                    for (let k = 1; k < parts.length; k++)
                        stops.push(g.start + parts[k].index, origin + ((pen - origin) * k) / parts.length);
                }
                stops.push(Math.min(g.end, end - start), pen);
            }
        }
        rows.push({ id, start, end, size, y: page.height - line.y - dy, stops: new Float32Array(stops) });
    });
    return rows;
}

// One outstanding message per editor. Keep the book, font bytes and all
// rasterization off the input thread. Only one visible page crosses back.
self.onmessage = async ({ data: { context, projectId, command, density } }) => {
    try {
        if (context) {
            if (wasm) throw Error("A layout worker can only open one book.");
            const response = await fetch("./press-layout.wasm", { cache: "no-store" });
            if (!response.ok) throw Error();
            wasm = (await WebAssembly.instantiateStreaming(response)).instance.exports;
            const book = JSON.parse(decoder.decode(context));
            project = projectId;
            assets = book.request.assets;
            families = new Set([
                ...Object.keys(book.request.document.typography?.fontFamilyKeys ?? {}),
                ...(book.request.fonts ?? []).map((f) => f.familyKey.toLowerCase()),
            ]);
            for (const url of book.fontUrls ?? []) {
                const source = new URL(url, self.location.origin);
                if (
                    source.origin !== self.location.origin ||
                    !/^\/(fonts\/|projects\/[a-f0-9]+\/fonts\/)/i.test(source.pathname)
                )
                    throw Error();
                const face = await fetch(source, { redirect: "error" });
                if (!face.ok) throw Error();
                stage(new Uint8Array(await face.arrayBuffer()));
                wasm.stage_font();
            }
            for (const font of book.fontData ?? []) {
                stage(Uint8Array.from(atob(font), (c) => c.charCodeAt(0)));
                wasm.stage_font();
            }
            command.request = book.request;
            command.chapterId = book.chapterId;
        }
        // A newly chosen family may need additional faces from the project.
        // Ask for a new saved context before rendering any substitute glyphs.
        if (
            command.change?.blocks.some((b) => {
                const key = b.paragraphPresentation?.fontFamilyKey;
                return key && !families.has(key.toLowerCase());
            })
        ) {
            postMessage({ reload: true });
            return;
        }
        stage(encoder.encode(JSON.stringify(command)));
        const address = wasm.execute();
        const result = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, address, wasm.length())));
        if (result.error) {
            postMessage({ error: result.error });
            return;
        }
        const { page, matrices, paths, ...paging } = result;
        for (const item of page.layout.images) await image(item.assetId);
        const width = Math.ceil(page.width * (density ?? 3));
        const height = Math.ceil(page.height * (density ?? 3));
        if (canvas?.width !== width || canvas.height !== height) canvas = new OffscreenCanvas(width, height);
        const ctx = canvas.getContext("2d", { alpha: false });
        ctx.resetTransform();
        ctx.fillStyle = "white";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.scale(canvas.width / page.width, canvas.height / page.height);
        for (const [key, path] of Object.entries(paths)) {
            if (!outlines.has(key)) outlines.set(key, new Path2D(path));
        }
        draw(ctx, page, outlines, matrices, images);
        const bitmap = canvas.transferToImageBitmap();
        postMessage(
            {
                ...paging,
                bitmap,
                width: page.width,
                height: page.height,
                rows: density ? caretRows(page) : undefined,
            },
            [bitmap],
        );
    } catch {
        postMessage({ error: "Press couldn't load this page. Continue in Manuscript or retry Typeset." });
    }
};
