export async function runtime(bytes) {
    const { instance } = await WebAssembly.instantiate(bytes);
    const wasm = instance.exports;
    const encoder = new TextEncoder(),
        decoder = new TextDecoder();
    return (input) => {
        const bytes = encoder.encode(JSON.stringify(input));
        const start = wasm.reserve(bytes.length);
        new Uint8Array(wasm.memory.buffer, start, bytes.length).set(bytes);
        const ptr = wasm.process();
        const output = new Uint8Array(wasm.memory.buffer, ptr, wasm.length());
        const response = JSON.parse(decoder.decode(output));
        if (response.size) {
            const offset = wasm.take_pdf();
            response.pdf = new Uint8Array(wasm.memory.buffer, offset, response.size).slice();
        }
        response.heap = wasm.memory.buffer.byteLength;
        return response;
    };
}
