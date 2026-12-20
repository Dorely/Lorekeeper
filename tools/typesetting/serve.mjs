import { build } from "../semantic-editor/node_modules/esbuild/lib/main.js";
import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const bundle = () =>
    build({
        entryPoints: ["editor.mjs"],
        bundle: true,
        write: false,
        format: "esm",
        target: "es2022",
        nodePaths: [resolve("../semantic-editor/node_modules")],
    });
const assets = new Map([
    ["/proof", ["text/html", () => readFileSync("proof.html")]],
    ["/draw.mjs", ["text/javascript", () => readFileSync("../../Lorekeeper/wwwroot/js/press-draw.js")]],
    ["/proof.mjs", ["text/javascript", () => readFileSync("proof.mjs")]],
    ["/pixel.png", ["image/png", readFileSync("dist/pixel.png")]],
    ...["rich", "book", "custom", "print"].flatMap((name) => [
        ["/" + name + ".pdf", ["application/pdf", readFileSync("dist/" + name + ".pdf")]],
        ["/" + name + ".json", ["application/json", readFileSync("dist/" + name + ".json")]],
    ]),
    ["/", ["text/html", () => readFileSync("index.html")]],
    ["/editor.mjs", ["text/javascript", async () => (await bundle()).outputFiles[0].contents]],
    ["/worker.mjs", ["text/javascript", () => readFileSync("worker.mjs")]],
    ["/runtime.mjs", ["text/javascript", readFileSync("runtime.mjs")]],
    [
        "/lab.wasm",
        ["application/wasm", readFileSync("target/wasm32-unknown-unknown/release/typesetting_lab.wasm")],
    ],
    [
        "/body.ttf",
        ["font/ttf", readFileSync("../../Lorekeeper.Press/engine/assets/fonts/lora/Lora-Regular.ttf")],
    ],
]);

createServer(async (req, res) => {
    const file = assets.get(req.url.split("?")[0]);
    if (req.headers.host !== "127.0.0.1:47631" || req.method !== "GET" || !file) {
        res.writeHead(404).end();
        return;
    }
    let body;
    try {
        body = typeof file[1] === "function" ? await file[1]() : file[1];
    } catch {
        res.writeHead(500).end("Unable to build the local sample");
        return;
    }
    res.writeHead(200, {
        "Content-Type": file[0],
        "Cache-Control": "no-store",
        "Content-Security-Policy":
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; object-src 'none'; base-uri 'none'",
    }).end(body);
}).listen(47631, "127.0.0.1", () => console.log("http://127.0.0.1:47631/"));
