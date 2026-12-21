import { draw } from "./press-draw.js";

const encoder = new TextEncoder();
const decoder = new TextDecoder();
let wasm, project, assets, families;
const images = new Map();
const outlines = new Map();
let canvas, prefix;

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

// During repeated edits, only keep ink painted before the focused line.
// Never crop a line to a guessed bounding box. Glyphs can overlap.
function prefixLength({ layout, lines }, [id, offset]) {
    const { shapes, images, paintOrder } = layout;
    if (shapes.length || images.length) return 0;
    if (paintOrder.length && paintOrder.length !== lines.length) return 0;
    if (paintOrder.some((entry, i) => entry.Line !== i)) return 0;
    let end = layout.lines.findIndex(
        (line) =>
            line.semanticId === id &&
            line.sourceStartUtf16 != null &&
            line.sourceEndUtf16 != null &&
            line.sourceStartUtf16 <= offset &&
            offset <= line.sourceEndUtf16,
    );
    while (end > 0 && !layout.lines[end - 1].text) end--;
    // A bitmap copy costs more than repainting a few short lines.
    let glyphs = 0;
    for (let i = 0; i < end; i++) {
        for (const run of lines[i]) glyphs += run.glyphs.length;
        if (glyphs >= 320) return end;
    }
    return 0;
}

function textSlice(page, start, end) {
    return {
        ...page,
        layout: { ...page.layout, lines: page.layout.lines.slice(start, end), paintOrder: [] },
        lines: page.lines.slice(start, end),
        label: start ? page.label : null,
    };
}

function discardPrefix() {
    prefix?.bitmap.close();
    prefix = null;
}

function paint(page, matrices, density, focus) {
    const width = Math.ceil(page.width * (density ?? 3));
    const height = Math.ceil(page.height * (density ?? 3));
    if (canvas?.width !== width || canvas.height !== height) {
        discardPrefix();
        canvas = new OffscreenCanvas(width, height);
    }
    const ctx = canvas.getContext("2d", { alpha: false });
    const scale = () => ctx.scale(width / page.width, height / page.height);
    function clear() {
        ctx.resetTransform();
        ctx.fillStyle = "white";
        ctx.fillRect(0, 0, width, height);
        scale();
    }
    // At most one extra opaque surface (16 MiB at four bytes per pixel).
    const end = density && focus && width * height <= 4 * 1024 * 1024 ? prefixLength(page, focus) : 0;
    if (end) {
        const top = textSlice(page, 0, end);
        // Compare the actual geometry, paint and positioned glyphs, never just IDs.
        const key = JSON.stringify([density, top]);
        if (prefix?.key !== key) {
            discardPrefix();
            clear();
            draw(ctx, top, outlines);
        }
        try {
            prefix ??= { key, bitmap: canvas.transferToImageBitmap() };
            ctx.resetTransform();
            ctx.drawImage(prefix.bitmap, 0, 0);
        } catch {
            // An extra bitmap is optional. Fall through to a complete repaint.
            discardPrefix();
        }
        if (prefix) {
            scale();
            draw(ctx, textSlice(page, end), outlines);
            return canvas.transferToImageBitmap();
        }
    }
    discardPrefix();
    clear();
    draw(ctx, page, outlines, matrices, images);
    return canvas.transferToImageBitmap();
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
        for (const [key, path] of Object.entries(paths)) {
            if (!outlines.has(key)) outlines.set(key, path === "" ? null : new Path2D(path));
        }
        const bitmap = paint(page, matrices, density, command.change && command.focus);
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
