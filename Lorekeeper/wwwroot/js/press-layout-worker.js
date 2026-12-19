import { draw } from "./press-draw.js";

const encoder = new TextEncoder();
const decoder = new TextDecoder();
let wasm, project, assets;
const images = new Map();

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

// One outstanding message per editor. Keep the book, font bytes and all
// rasterization off the input thread. Only one visible page crosses back.
self.onmessage = async ({ data: { context, projectId, command } }) => {
    try {
        if (context) {
            const response = await fetch("./press-layout.wasm", { cache: "no-store" });
            if (!response.ok) throw Error();
            wasm = (await WebAssembly.instantiateStreaming(response)).instance.exports;
            const book = JSON.parse(decoder.decode(context));
            project = projectId;
            assets = book.request.assets;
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
        stage(encoder.encode(JSON.stringify(command)));
        const address = wasm.execute();
        const result = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, address, wasm.length())));
        if (result.error) {
            postMessage({ error: result.error });
            return;
        }
        const { page, matrices, paths, ...paging } = result;
        for (const item of page.layout.images) await image(item.assetId);
        const canvas = new OffscreenCanvas(Math.ceil(page.width * 3), Math.ceil(page.height * 3));
        const ctx = canvas.getContext("2d", { alpha: false });
        ctx.fillStyle = "white";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.scale(canvas.width / page.width, canvas.height / page.height);
        const outlines = new Map(Object.entries(paths).map(([key, d]) => [key, new Path2D(d)]));
        draw(ctx, page, outlines, matrices, images);
        const bitmap = canvas.transferToImageBitmap();
        postMessage(
            {
                ...paging,
                bitmap,
                width: page.width,
                height: page.height,
                lines: page.layout.lines,
                runs: page.lines,
            },
            [bitmap],
        );
    } catch {
        postMessage({ error: "Press couldn't load this page. Continue in Manuscript or retry Typeset." });
    }
};
