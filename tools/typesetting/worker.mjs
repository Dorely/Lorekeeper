import { runtime } from "./runtime.mjs";

const run = fetch("./lab.wasm")
    .then((response) => response.arrayBuffer())
    .then(runtime);
self.onmessage = async ({ data }) => {
    try {
        const result = (await run)(data);
        self.postMessage(result, result.pdf ? [result.pdf.buffer] : []);
    } catch (error) {
        self.postMessage({ error: error.message });
    }
};
