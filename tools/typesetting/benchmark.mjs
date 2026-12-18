import { Worker, isMainThread, parentPort } from "node:worker_threads";
import { spawn, execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { once } from "node:events";
import assert from "node:assert/strict";
import { runtime } from "./runtime.mjs";

if (!isMainThread) {
    const run = await runtime(
        readFileSync("target/wasm32-unknown-unknown/release/typesetting_lab.wasm"),
    );
    parentPort.on("message", (data) => parentPort.postMessage(run(data)));
} else {
    const native = await benchmark(false);
    const wasm = await benchmark(true);
    assert.equal(native, wasm, "different native and worker pages");
}

function transport(wasm) {
    if (wasm) {
        const worker = new Worker(new URL(import.meta.url));
        return {
            async send(data) {
                worker.postMessage(data);
                return (await once(worker, "message"))[0];
            },
            close: () => worker.terminate(),
        };
    }
    const proc = spawn("./target/release/typesetting-lab", [], { windowsHide: true });
    const lines = createInterface({ input: proc.stdout });
    proc.stderr.pipe(process.stderr);
    return {
        pid: proc.pid,
        async send(data) {
            proc.stdin.write(JSON.stringify(data) + "\n");
            return JSON.parse((await once(lines, "line"))[0]);
        },
        close: () => proc.stdin.end(),
    };
}

async function benchmark(wasm) {
    const transportLayer = transport(wasm);
    const { send, pid, close } = transportLayer;
    const n = Number(process.argv[2] || 20);
    assert(Number.isSafeInteger(n) && n > 0, "Expected a positive trial count");
    const samples = {};
    const record = (key, t) => (samples[key] ??= []).push(performance.now() - t);
    const rss = () =>
        wasm
            ? process.memoryUsage().rss
            : process.platform === "win32"
              ? Number(
                    execFileSync(
                        "powershell.exe",
                        ["-NoProfile", "-Command", "(Get-Process -Id " + pid + ").WorkingSet64"],
                        { windowsHide: true },
                    ),
                )
              : Number(execFileSync("ps", ["-o", "rss=", "-p", String(pid)])) * 1024;
    let seed = 117;
    const words =
        "Quiet rain fell across the railway station in autumn after midnight near our office where a lantern burned long before dawn coffee arrived early from town in a basket".split(
            " ",
        );
    const blocks = Array.from({ length: 3200 }, (_, i) => [
        {
            text:
                Array.from(
                    { length: 25 },
                    () => words[(seed = (seed * 16807) % 2147483647) % words.length],
                ).join(" ") + ".",
            italic: i % 7 === 1,
        },
    ]);
    let state;
    async function apply(input) {
        state = await send({ ...input, revision: state?.revision });
        assert(!state.error, state.error);
    }
    async function settle() {
        while (!state.complete) await apply({ op: "step" });
    }
    async function view() {
        const result = await send({ op: "view", revision: state.revision, page: state.first });
        assert(result.page, result.error);
        return result;
    }
    const digest = async () => (await send({ op: "digest", revision: state.revision })).digest;
    try {
        await apply({ op: "open", blocks: blocks.slice(0, 10) });
        await view();
        const baseline = rss();
        let extra, heap;
        for (let i = 0; i < n; i++) {
            let t = performance.now();
            await apply({ op: "open", blocks });
            await view();
            record("first", t);
            await settle();
            record("book", t);
            if (!i) {
                extra = (rss() - baseline) / 1048576;
                heap = wasm ? state.heap / 1048576 : undefined;
                console.log({ wasm, pages: state.pages, extra, heap });
            }
            t = performance.now();
            await view();
            record("view", t);
            for (const [name, at, count] of [
                ["local", 1600, 1],
                ["several", 1600, 22],
            ]) {
                const change = structuredClone(blocks.slice(at, at + count));
                // Change ink and preserve paragraph metrics in the local case.
                for (const [k, block] of change.entries()) {
                    block[0].text = block[0].text.slice(0, -1) + (i % 2 ? "," : "!");
                    blocks[at + k] = block;
                }
                t = performance.now();
                await apply({ op: "change", at, remove: count, blocks: change });
                await view();
                record(name, t);
                await settle();
                record(name + "Settled", t);
            }
            if (i === 0) {
                const local = await digest();
                await apply({ op: "open", blocks });
                await settle();
                assert.equal(await digest(), local, "local resumption vs full layout");
            }
            const insert = blocks.slice(123, 147);
            t = performance.now();
            await apply({ op: "change", at: 0, remove: 0, blocks: insert });
            await view();
            record("earlyVisible", t);
            await settle();
            record("earlySettled", t);
        }
        const actual = await digest();
        assert(actual);
        await apply({ op: "open", blocks: [...blocks.slice(123, 147), ...blocks] });
        await settle();
        assert.equal(await digest(), actual, "incremental vs full layout");
        for (const value of Object.values(samples)) value.sort((a, b) => a - b);
        console.table(
            Object.fromEntries(
                Object.entries(samples).map(([key, s]) => [
                    key,
                    {
                        median: +((s[Math.floor((n - 1) / 2)] + s[Math.floor(n / 2)]) / 2).toFixed(2),
                        p95: +s[Math.ceil(n * 0.95) - 1].toFixed(2),
                    },
                ]),
            ),
        );
        console.log(actual);
        return actual;
    } finally {
        await close();
    }
}
