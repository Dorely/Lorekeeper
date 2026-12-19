import { draw } from "../../Lorekeeper/wwwroot/js/press-draw.js";
import { Schema } from "prosemirror-model";
import { EditorState, TextSelection } from "prosemirror-state";
import { EditorView } from "prosemirror-view";
import { baseKeymap, toggleMark } from "prosemirror-commands";
import { history, undo, redo } from "prosemirror-history";
import { keymap } from "prosemirror-keymap";

const $ = (id) => document.getElementById(id);
const plain = new URLSearchParams(location.search).has("plain");
const source = $("source"),
    sheet = $("sheet"),
    echo = $("echo");
const sample = [
    [{ text: "The last crossing", bold: true }],
    [
        { text: "At the ferry office, the clock had stopped at seven. " },
        { text: "Again.", italic: true },
        {
            text: " Flora watched the rain move across the channel and fold the far shore into the mist.",
        },
    ],
    [{ text: "“If we miss the light,” said the ferryman, “we’ll have to go by sound.”" }],
    [
        {
            text: "She put down her coffee. For the first time in thirty years, the harbour was quiet enough to hear the water against the stone.",
        },
    ],
    [
        {
            text: "A brass key lay in the open ledger. Under it, in a careful hand, someone had written her name twice. Flora. Flora.",
        },
    ],
    [
        {
            text: "She held it up to the window. The old signal box, perhaps, or a locker at the station. But the ferryman shook his head.",
        },
    ],
    [{ text: "“Try the door behind the clock.”", italic: true }],
    [
        {
            text: "Behind the clock there was a little cupboard, and behind the cupboard there was a staircase. It went down a very long way.",
        },
    ],
    [
        {
            text: "At the bottom she could see a line of light. No wider than a piece of thread, it ran across the floor and disappeared beneath a door.",
        },
    ],
    [{ text: "She turned the key. The sound of rain fell away." }],
    [
        {
            text: "Morning sunlight filled a kitchen she remembered. Someone had put a blue bowl on the table and opened the windows to the sea.",
        },
    ],
    [{ text: "“You’re early,” said her sister, without turning round." }],
];
if (new URLSearchParams(location.search).has("long")) {
    const vocabulary = sample
        .flat()
        .map((span) => span.text)
        .join(" ")
        .split(/\s+/);
    sample.length = 0;
    for (let i = 0; i < 3200; i++)
        sample.push([
            {
                text: Array.from(
                    { length: 25 },
                    (_, k) => vocabulary[(i * 25 + k) % vocabulary.length],
                ).join(" "),
            },
        ]);
}
const text = (block) => block.map((span) => span.text).join("");
const schema = new Schema({
    nodes: {
        doc: { content: "paragraph+" },
        paragraph: { content: "text*", group: "block", toDOM: () => ["p", 0], parseDOM: [{ tag: "p" }] },
        text: { group: "inline" },
    },
    marks: {
        bold: { toDOM: () => ["strong", 0], parseDOM: [{ tag: "strong" }, { tag: "b" }] },
        italic: { toDOM: () => ["em", 0], parseDOM: [{ tag: "em" }, { tag: "i" }] },
    },
});
const mark = (name) => toggleMark(schema.marks[name]);
const worker = new Worker("./worker.mjs", { type: "module" });
let editor,
    area,
    blocks,
    offsets,
    typeset = false,
    composing = false,
    drag = null;
let applied = [],
    queued = null,
    busy = false,
    revision = 0,
    complete = false,
    pages = 0,
    page = 0;
let current,
    rows = [],
    requestPage = false,
    follow = false,
    exporting = false,
    active = false;
const paths = new Map();
const metrics = new URLSearchParams(location.search).has("metrics");
let lastReport = 0;
const timings = { feedback: [], page: [], frame: [] };
let pendingInput = 0,
    lastFrame = 0;
function measure(name, ms) {
    if (!metrics) return;
    const times = timings[name];
    times.push(ms);
    if (lastReport) clearTimeout(lastReport);
    lastReport = setTimeout(report, 90);
}
function report() {
    const summary = Object.entries(timings).map(([name, values]) => {
        const sorted = [...values].sort((a, b) => a - b);
        const pct = (q) => sorted[Math.ceil(sorted.length * q) - 1]?.toFixed(1) ?? "–";
        return name + " (" + values.length + ") " + pct(0.5) + "/" + pct(0.95);
    });
    $("engine").textContent = summary.join(" · ") + " ms";
}
function frame(t) {
    if (lastFrame) measure("frame", t - lastFrame);
    lastFrame = t;
    if (performance.now() - t < 50 && lastFrame < until) requestAnimationFrame(frame);
    else lastFrame = 0;
}
let until = 0;
function motion() {
    if (!metrics) return;
    if (!lastFrame && performance.now() >= until) requestAnimationFrame(frame);
    until = performance.now() + 250;
}

const fragments = new WeakMap(),
    stats = new WeakMap();
function read() {
    if (plain) return area.value.split("\n").map((text) => [{ text }]);
    return editor.state.doc.content.content.map((p) => {
        if (!fragments.has(p))
            fragments.set(
                p,
                p.content.content.map((node) => ({
                    text: node.text,
                    bold: !!schema.marks.bold.isInSet(node.marks),
                    italic: !!schema.marks.italic.isInSet(node.marks),
                })),
            );
        return fragments.get(p);
    });
}

// Both inputs expose half-open UTF-16 offsets in paragraphs joined by LF.
function range() {
    if (plain)
        return area.selectionDirection === "backward"
            ? [area.selectionEnd, area.selectionStart]
            : [area.selectionStart, area.selectionEnd];
    const pos = (p) => {
        // Select All can point at the document edges outside any paragraph.
        if (!p.depth) return p.pos === 0 ? 0 : offsets.at(-1) + text(blocks.at(-1)).length;
        return offsets[p.index(0)] + p.parentOffset;
    };
    const s = editor.state.selection;
    return [pos(s.$anchor), pos(s.$head)];
}
function select(a, b) {
    if (plain) area.setSelectionRange(Math.min(a, b), Math.max(a, b), a > b ? "backward" : "forward");
    else {
        const pos = (n) => n + 1 + offsets.findLastIndex((v) => v <= n);
        const tr = editor.state.tr;
        editor.dispatch(tr.setSelection(TextSelection.create(tr.doc, pos(a), pos(b))));
    }
    overlay();
}
function focusInput() {
    (plain ? area : editor.dom).focus({ preventScroll: true });
}
function fail(message) {
    $("typeset").disabled = true;
    $("message").textContent = message + " Your text remains in Manuscript.";
    $("status").textContent = "Layout paused";
    $("export").disabled = true;
    complete = false;
    current = null;
    rows = [];
    if (typeset) mode(false);
}
function changed() {
    delayed.length = 0;
    blocks = read();
    let offset = 0,
        words = 0;
    offsets = blocks.map((block) => {
        if (!stats.has(block)) {
            const value = text(block);
            stats.set(block, { length: value.length, words: value.match(/\S+/g)?.length ?? 0 });
        }
        const start = offset,
            info = stats.get(block);
        offset += info.length + 1;
        words += info.words;
        return start;
    });
    const count = words + " words";
    if ($("words").textContent !== count) $("words").textContent = count;
    if ($("message").textContent) $("message").textContent = "";
    $("export").disabled = true;
    queued = blocks;
    exporting = false;
    requestPage = follow = true;
    pump();
}
function send(request) {
    busy = request;
    worker.postMessage({ ...request, revision });
}
function pump() {
    if (busy) return;
    if (queued) {
        const next = queued;
        queued = null;
        let at = 0,
            end = 0;
        const common = Math.min(applied.length, next.length);
        const same = (a, b) => a === b || (plain && a[0].text === b[0].text);
        while (at < common && same(applied[at], next[at])) at++;
        while (at + end < common && same(applied.at(-1 - end), next.at(-1 - end))) end++;
        const remove = applied.length - at - end;
        applied = next;
        complete = false;
        if (!revision) return send({ op: "open", blocks: next });
        return send({ op: "change", at, remove, blocks: next.slice(at, next.length - end) });
    }
    if (requestPage && pages) {
        requestPage = false;
        page = Math.min(page, pages - 1);
        const head = range()[1],
            block = offsets.findLastIndex((start) => start <= head);
        return send({ op: "view", page, focus: follow ? [block, head - offsets[block]] : null });
    }
    if (!complete && revision && !$("message").textContent) return send({ op: "step" });
    if (exporting) return send({ op: "export" });
    $("export").disabled = !complete || composing;
}
worker.onerror = () => fail("Worker stopped. Reload the sample to retry.");
worker.onmessage = ({ data }) => {
    const command = busy;
    busy = false;
    if (data.revision) revision = data.revision;
    if (data.error) {
        exporting = false;
        if (queued) return pump();
        return fail(data.error);
    }
    if (command.op === "export") {
        exporting = false;
        if (!queued && complete && !composing) {
            const link = document.createElement("a");
            link.href = URL.createObjectURL(new Blob([data.pdf], { type: "application/pdf" }));
            link.download = "crossing.pdf";
            link.click();
            setTimeout(() => URL.revokeObjectURL(link.href), 5000);
        }
    } else if (command.op === "view") {
        if (!queued && !requestPage && !data.pending && command.page === page) {
            const reveal = follow;
            $("typeset").disabled = false;
            page = data.number;
            follow = false;
            current = data.page;
            for (const [key, path] of Object.entries(data.paths)) {
                if (!paths.has(key)) paths.set(key, new Path2D(path));
            }
            paint();
            if (reveal) revealCaret();
            while (!busy && delayed.length) navigate(delayed.shift());
            if (pendingInput) {
                measure("page", performance.now() - pendingInput);
                pendingInput = 0;
            }
            if (!composing) echo.textContent = "";
        }
    } else {
        complete = data.complete;
        pages = data.pages;
        if (command.op === "step" && (follow || page >= data.first)) requestPage = true;
        if (!queued) {
            $("status").textContent = complete ? "Ready · revision " + revision : "Setting pages…";
            $("page").textContent = page + 1 + " / " + pages;
        }
    }
    pump();
};

function canvas(id) {
    const el = $(id),
        ratio = 3;
    if (el.width !== current.width * ratio || el.height !== current.height * ratio) {
        el.width = current.width * ratio;
        el.height = current.height * ratio;
    }
    const ctx = el.getContext("2d");
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, current.width, current.height);
    return ctx;
}
function zoom() {
    if (!current) return;
    sheet.style.width = current.width * Number($("zoom").value) + "px";
    sheet.style.height = current.height * Number($("zoom").value) + "px";
    overlay();
}
function paint() {
    const ctx = canvas("ink");
    canvas("selection");
    draw(ctx, current, paths);
    rows = current.lines.map((runs, index) => {
        const line = current.layout.lines[index];
        const start = offsets[Number(line.semanticId)] + line.sourceStartUtf16;
        const block = Number(line.semanticId);
        const end = offsets[block] + line.sourceEndUtf16;
        const stops = new Map([[start, line.x]]);
        if (!line.text) for (let i = start; i <= end; i++) stops.set(i, line.x);
        for (const run of runs)
            for (const g of run.glyphs) {
                if (g.end - g.start === 1) {
                    stops.set(Math.min(start + g.start, end), g.x);
                    stops.set(Math.min(start + g.end, end), g.x + g.advance);
                    continue;
                }
                // Caret stops may divide a ligature, but never a surrogate pair
                // or a combining sequence.
                const cluster = line.text.slice(g.start, g.end);
                const boundaries = [...segmenter.segment(cluster)].map((s) => s.index);
                boundaries.forEach((i, k) =>
                    stops.set(
                        Math.min(start + g.start + i, end),
                        g.x + (g.advance * k) / boundaries.length,
                    ),
                );
                stops.set(Math.min(start + g.end, end), g.x + g.advance);
            }
        // A wrap may trim several spaces. Keep keyboard positions in those
        // gaps addressable without advancing the printed measure.
        const previous = current.layout.lines[index - 1],
            next = current.layout.lines[index + 1];
        const first =
            previous?.semanticId === line.semanticId || (!previous && page > 0) ? start : offsets[block];
        const last =
            next?.semanticId === line.semanticId
                ? offsets[block] + next.sourceStartUtf16 - 1
                : next || page + 1 === pages
                  ? offsets[block] + text(blocks[block]).length
                  : end;
        for (let i = first; i < start; i++) stops.set(i, line.x);
        for (let i = end + 1; i <= last; i++) stops.set(i, stops.get(end));
        return { start: first, end: Math.max(end, last), stops, y: current.height - line.y };
    });
    $("page").textContent = page + 1 + " / " + pages;
    $("prev").disabled = !page;
    $("next").disabled = page + 1 >= pages;
    zoom();
}
const segmenter = new Intl.Segmenter("en", { granularity: "grapheme" });
const nearest = (row, x) =>
    [...row.stops].reduce((a, b) => (Math.abs(a[1] - x) <= Math.abs(b[1] - x) ? a : b))[0];
function overlay() {
    if (!current || !typeset || queued || busy?.op === "change") return;
    const ctx = $("selection").getContext("2d");
    ctx.clearRect(0, 0, current.width, current.height);
    const [anchor, head] = range(),
        lo = Math.min(anchor, head),
        hi = Math.max(anchor, head);
    const rect = sheet.getBoundingClientRect(),
        scale = rect.width / current.width;
    for (const row of rows) {
        const { start, end, y, stops } = row;
        if (end < lo || start > hi) continue;
        const x = stops.get(Math.max(start, lo)),
            right = stops.get(Math.min(end, hi));
        if (lo !== hi) {
            ctx.fillStyle = "rgba(48,138,163,.27)";
            ctx.fillRect(x, y - 11, right - x, 15);
        }
        if (stops.has(head)) {
            const cx = stops.get(head);
            const position =
                "translate(" + (rect.left + cx * scale) + "px," + (rect.top + (y - 11) * scale) + "px)";
            source.style.transform = echo.style.transform = position;
            if (active && lo === hi) {
                ctx.fillStyle = "#147765";
                ctx.fillRect(cx, y - 11, 1.1, 15);
            }
        }
    }
}

function hit(event) {
    const rect = sheet.getBoundingClientRect(),
        scale = rect.width / current.width;
    const y = (event.clientY - rect.top) / scale - 4;
    const row = rows.reduce((a, b) => (Math.abs(a.y - y) < Math.abs(b.y - y) ? a : b));
    return nearest(row, (event.clientX - rect.left) / scale);
}
sheet.onpointerdown = (event) => {
    if (!rows.length || composing || queued || busy?.op === "change" || event.button !== 0) return;
    event.preventDefault();
    sheet.setPointerCapture(event.pointerId);
    const at = hit(event);
    drag = event.shiftKey ? range()[0] : at;
    focusInput();
    select(drag, at);
};
sheet.onpointermove = (event) => {
    if (drag !== null && rows.length) select(drag, hit(event));
};
sheet.onlostpointercapture = () => {
    drag = null;
};
// Key events can arrive before the destination page. Never navigate by
// the collapsed DOM's wrap width while waiting for the real lines.
const delayed = [];
function navigate(event) {
    if (event.defaultPrevented) return;
    if (!typeset || composing || event.isComposing || event.ctrlKey || event.metaKey || event.altKey)
        return;
    const [a, b] = range(),
        i = rows.findIndex((r) => r.stops.has(b));
    if (i < 0 || busy?.op === "change" || queued) {
        if (["Home", "End", "ArrowUp", "ArrowDown"].includes(event.key) && (busy || queued)) {
            event.preventDefault();
            event.stopPropagation();
            delayed.push({
                key: event.key,
                shiftKey: event.shiftKey,
                preventDefault() {},
                stopPropagation() {},
            });
        }
        return;
    }
    const row = rows[i];
    let target;
    if (event.key === "Home") target = row.start;
    if (event.key === "End") target = row.end;
    if (["ArrowUp", "ArrowDown"].includes(event.key)) {
        const dir = event.key === "ArrowUp" ? -1 : 1;
        const other = rows[i + dir];
        if (other) target = nearest(other, row.stops.get(b));
        else if (page + dir >= 0 && page + dir < pages) target = dir > 0 ? row.end + 1 : row.start - 1;
        else target = dir > 0 ? row.end : row.start;
    }
    if (target !== undefined) {
        event.preventDefault();
        event.stopPropagation();
        select(event.shiftKey ? a : target, target);
    }
}
function revealCaret() {
    if (!active || !typeset || !current) return;
    const [, head] = range(),
        row = rows.find((r) => r.stops.has(head));
    if (!row) return;
    const rect = sheet.getBoundingClientRect(),
        y = rect.top + (row.y * rect.width) / current.width;
    const top = document.querySelector("header").offsetHeight + 36;
    const bottom = innerHeight - document.querySelector("footer").offsetHeight - 24;
    if (y < top || y > bottom) window.scrollBy(0, y - (y < top ? top : bottom));
}
function selectionChanged() {
    if (!typeset || composing || !rows.length || queued || busy?.op === "change" || drag !== null)
        return;
    const [, head] = range();
    if (head < rows[0].start || head > rows.at(-1).end) {
        requestPage = follow = true;
        pump();
    }
    overlay();
    revealCaret();
}
function showPage(delta) {
    page = Math.min(pages - 1, Math.max(0, page + delta));
    requestPage = true;
    follow = false;
    pump();
    window.scrollTo(0, 0);
}
function mode(value) {
    typeset = value;
    document.body.classList.toggle("typeset", value);
    delayed.length = 0;
    $("typeset").setAttribute("aria-pressed", String(value));
    $("manuscript").setAttribute("aria-pressed", String(!value));
    source.style.transform = echo.style.transform = "";
    echo.textContent = "";
    focusInput();
    selectionChanged();
    overlay();
}

if (plain) {
    $("engine").textContent = "Plain input study · Local draft";
    area = document.createElement("textarea");
    area.setAttribute("aria-label", "Manuscript");
    area.value = sample.map(text).join("\n");
    area.setSelectionRange(0, 0);
    source.append(area);
    area.oninput = changed;
    area.onselect = selectionChanged;
    $("bold").hidden = $("italic").hidden = true;
} else {
    editor = new EditorView(source, {
        state: EditorState.create({
            doc: schema.node(
                "doc",
                null,
                sample.map((block) =>
                    schema.node(
                        "paragraph",
                        null,
                        block.map((span) =>
                            schema.text(
                                span.text,
                                ["bold", "italic"].filter((m) => span[m]).map((m) => schema.mark(m)),
                            ),
                        ),
                    ),
                ),
            ),
            plugins: [
                history(),
                keymap({
                    "Mod-z": undo,
                    "Mod-y": redo,
                    "Mod-Shift-z": redo,
                    "Mod-b": mark("bold"),
                    "Mod-i": mark("italic"),
                }),
                keymap(baseKeymap),
            ],
        }),
        attributes: { role: "textbox", "aria-multiline": "true", "aria-label": "Manuscript" },
        handleScrollToSelection: () => typeset,
        dispatchTransaction(tr) {
            this.updateState(this.state.apply(tr));
            if (tr.docChanged) changed();
            else selectionChanged();
        },
    });
    for (const name of ["bold", "italic"]) {
        $(name).onmousedown = (e) => e.preventDefault();
        $(name).onclick = () => {
            mark(name)(editor.state, editor.dispatch);
            focusInput();
        };
    }
}
source.addEventListener("keydown", navigate, true);
source.addEventListener("keyup", selectionChanged);
source.addEventListener("focusin", () => {
    active = true;
    overlay();
});
source.addEventListener("focusout", () => {
    active = false;
    overlay();
});
source.addEventListener("compositionstart", () => {
    composing = true;
    $("export").disabled = true;
});
source.addEventListener("compositionupdate", (event) => {
    if (typeset) echo.textContent = event.data;
});
source.addEventListener("compositionend", () => {
    composing = false;
    echo.textContent = "";
    queueMicrotask(pump);
});
source.addEventListener("beforeinput", (event) => {
    if (typeset && !composing && event.data) echo.textContent += event.data;
    if (metrics && typeset) {
        const t = event.timeStamp;
        pendingInput = t;
        requestAnimationFrame(() => measure("feedback", performance.now() - t));
    }
});
window.addEventListener("resize", overlay);
window.addEventListener("scroll", motion);
window.addEventListener("scroll", overlay);
$("prev").onclick = () => showPage(-1);
$("next").onclick = () => showPage(1);
$("manuscript").onclick = () => mode(false);
$("typeset").onclick = () => mode(true);
$("zoom").onchange = () => {
    motion();
    zoom();
};
$("export").onclick = () => {
    if (!complete || composing || queued) return;
    exporting = true;
    $("export").disabled = true;
    pump();
};
changed();
