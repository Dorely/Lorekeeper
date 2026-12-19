import { Selection, TextSelection } from "prosemirror-state";

const segmenter = new Intl.Segmenter(undefined, { granularity: "grapheme" });
const pascal = (name) => name[0].toUpperCase() + name.slice(1);

// Only ordinary text has a one-to-one local projection. Occurrence IDs,
// numbering, citations, tables and art belong to the publication service.
function simple(node) {
    if (!["paragraph", "heading", "blockquote"].includes(node.type.name)) return false;
    for (let i = 0; i < node.childCount; i++) {
        const child = node.child(i);
        if (!child.isText && child.type.name !== "hard_break") return false;
    }
    return true;
}

function delta(before, after, convert) {
    if (before.attrs.notes !== after.attrs.notes) return null;
    let start = 0,
        a = before.childCount,
        b = after.childCount;
    while (start < a && start < b && before.child(start) === after.child(start)) start++;
    while (start < a && start < b && before.child(a - 1) === after.child(b - 1)) {
        a--;
        b--;
    }
    for (let i = start; i < a; i++) if (!simple(before.child(i))) return null;
    const blocks = [];
    for (let i = start; i < b; i++) {
        const node = after.child(i);
        if (!simple(node)) return null;
        const block = convert(node);
        blocks.push({
            ...block,
            type: pascal(block.type),
            caption: node.textContent,
            content: block.content.map((item) => ({
                ...item,
                type: "Text",
                marks: item.marks.map((mark) => ({ ...mark, type: pascal(mark.type) })),
            })),
        });
    }
    return { start, remove: a - start, blocks };
}

function pageRows(doc, page) {
    const offsets = new Map();
    doc.forEach((node, pos) => {
        if (
            node.isTextblock &&
            node.type.name !== "figure" &&
            !node.content.content.some((n) => n.isAtom && !n.isText && n.type.name !== "hard_break")
        )
            offsets.set(node.attrs.id, { pos: pos + 1, node });
    });
    const rows = [];
    page.lines.forEach((line, index) => {
        const source = offsets.get(line.semanticId);
        if (
            !source ||
            line.sourceStartUtf16 == null ||
            line.sourceEndUtf16 == null ||
            line.sourceEndUtf16 > source.node.content.size ||
            line.rotationDegrees
        )
            return;
        const start = source.pos + line.sourceStartUtf16,
            end = source.pos + line.sourceEndUtf16;
        const stops = new Map([[start, line.x]]);
        for (const run of page.runs[index])
            for (const g of run.glyphs) {
                const from = start + g.start;
                if (from > end) continue;
                if (g.end - g.start <= 1) stops.set(from, g.x);
                else {
                    // Split a ligature only at actual grapheme boundaries.
                    const parts = [...segmenter.segment(line.text.slice(g.start, g.end))];
                    parts.forEach((part, i) =>
                        stops.set(from + part.index, g.x + (g.advance * i) / parts.length),
                    );
                }
                stops.set(Math.min(start + g.end, end), g.x + g.advance);
            }
        const prev = rows.at(-1);
        if (prev?.source === source) {
            for (let p = prev.end + 1; p < start; p++) prev.stops.set(p, prev.stops.get(prev.end));
            prev.end = start - 1;
        }
        const tail = source.node.textBetween(line.sourceEndUtf16, source.node.content.size, "", " ");
        let last = end;
        if (tail && !tail.trim()) {
            last += tail.length;
            stops.set(last, stops.get(end) ?? line.x);
        }
        rows.push({ source, start, end: last, stops, y: page.height - line.y, size: line.size });
    });
    return rows;
}

function closest(items, distance) {
    let best,
        min = Infinity;
    for (const item of items) {
        const d = Math.abs(distance(item));
        if (d < min) {
            best = item;
            min = d;
        }
    }
    return best;
}

export function createTypesetView({
    view,
    editorChrome,
    surface,
    domainBlockFromNode,
    projectId,
    isWriterDirty,
    saveNow,
    recordVisibleFrame,
    context,
}) {
    const controls = document.createElement("div");
    controls.className = "press-controls";
    controls.setAttribute("role", "group");
    controls.setAttribute("aria-label", "Writing view");
    const button = (label, action, title = label) => {
        const el = document.createElement("button");
        el.type = "button";
        el.textContent = label;
        el.title = title;
        el.setAttribute("aria-label", title);
        el.addEventListener("mousedown", (e) => e.preventDefault());
        el.onclick = action;
        controls.append(el);
        return el;
    };
    const manuscript = button("Manuscript", () => {
        close();
        view.focus();
        view.dispatch(view.state.tr.scrollIntoView());
    });
    const typeset = button("Typeset", () => {
        if (!active) open();
        view.focus();
    });
    const message = document.createElement("span");
    message.setAttribute("role", "status");
    controls.append(message);
    const prev = button("‹", () => navigate(-1), "Previous page");
    const position = document.createElement("span");
    controls.append(position);
    const next = button("›", () => navigate(1), "Next page");
    const smaller = button("−", () => zoom(-0.25), "Zoom out");
    const larger = button("+", () => zoom(0.25), "Zoom in");
    editorChrome.prepend(controls);
    const paper = document.createElement("div");
    paper.className = "press-paper";
    paper.setAttribute("aria-hidden", "true");
    const ink = document.createElement("canvas"),
        overlay = document.createElement("canvas");
    const draft = document.createElement("span");
    draft.className = "press-draft";
    paper.append(ink, overlay, draft);
    surface.after(paper);
    let active = false,
        worker = null,
        busy = false,
        refresh = false,
        frame = 0,
        composing = false;
    let page = null,
        rows = [],
        sent = null,
        visible = null,
        pending = null,
        changedAt = null;
    let requestedFocus = null;
    let lastSelection = null,
        scale = 1.5,
        anchor = null,
        cursor = null;

    function sync() {
        manuscript.setAttribute("aria-pressed", String(!active));
        typeset.setAttribute("aria-pressed", String(active));
        const show = active && !!page && !composing;
        surface.classList.toggle("press-input", show);
        if (view.dom.spellcheck === show) view.dom.spellcheck = !show;
        paper.hidden = !show;
        for (const el of [prev, position, next, smaller, larger]) el.hidden = !show;
        if (!show) return;
        position.textContent = "Page " + (page.number + 1) + " of " + page.count;
        prev.disabled = busy || page.number <= page.first;
        next.disabled = busy || page.number >= page.last;
        smaller.disabled = scale <= 0.75;
        larger.disabled = scale >= 3;
        paper.style.width =
            scale === 1.5
                ? "min(calc(100% - 1.5rem), " + page.width * scale + "px)"
                : page.width * scale + "px";
        paper.style.aspectRatio = page.width + "/" + page.height;
    }
    function zoom(by) {
        const actual = paper.getBoundingClientRect().width / page.width;
        scale = Math.max(0.75, Math.min(3, actual + by));
        sync();
    }
    function close(reason = "") {
        active = false;
        worker?.terminate();
        worker = null;
        cancelAnimationFrame(frame);
        frame = 0;
        busy = refresh = false;
        page = visible = sent = pending = changedAt = cursor = anchor = null;
        rows = [];
        draft.hidden = true;
        message.textContent = reason;
        sync();
    }
    function fail() {
        close("Press couldn't prepare this chapter. Continue in Manuscript or retry Typeset.");
    }
    async function open() {
        worker?.terminate();
        active = busy = true;
        refresh = false;
        pending = null;
        message.textContent = "Preparing pages…";
        sync();
        let current;
        try {
            current = worker = new Worker("/js/press-layout-worker.js", { type: "module" });
            current.onerror = () => {
                if (current === worker) fail();
            };
            current.onmessage = ({ data }) => {
                if (current !== worker) {
                    data.bitmap?.close();
                    return;
                }
                busy = false;
                if (data.error) {
                    if (sent !== view.state.doc) waitForSave();
                    else close(data.error);
                    return;
                }
                const staleFocus = !pending && requestedFocus !== view.state.selection.head;
                if (sent !== view.state.doc || staleFocus || refresh || composing) {
                    data.bitmap.close();
                    schedule();
                    return;
                }
                visible = sent;
                page = data;
                ink.width = overlay.width = data.bitmap.width;
                ink.height = overlay.height = data.bitmap.height;
                ink.getContext("bitmaprenderer").transferFromImageBitmap(data.bitmap);
                rows = pageRows(visible, page);
                sync();
                message.textContent = "";
                draft.hidden = true;
                if (pending?.navigate) {
                    const row = pending.navigate > 0 ? rows[0] : rows.at(-1);
                    pending = null;
                    if (row) select(row.start, row.start);
                    else paper.scrollIntoView({ block: "nearest" });
                }
                highlight(true);
                if (changedAt != null) {
                    recordVisibleFrame("typeset-page-frame", changedAt);
                    changedAt = null;
                }
            };
            if (isWriterDirty()) await saveNow();
            if (current !== worker) return;
            if (isWriterDirty()) {
                busy = false;
                return waitForSave();
            }
            sent = view.state.doc;
            const bytes = await context();
            if (current !== worker) return;
            if (sent !== view.state.doc) {
                busy = false;
                return waitForSave();
            }
            requestedFocus = view.state.selection.head;
            current.postMessage({ context: bytes, projectId, command: { focus: focus() } }, [bytes]);
        } catch {
            if (active && current === worker) fail();
        }
    }
    function waitForSave() {
        refresh = true;
        message.textContent = "Refreshing after save…";
        if (!isWriterDirty()) schedule();
    }
    function focus() {
        const head = view.state.selection.$head;
        return head.parent.attrs.id ? [head.parent.attrs.id, head.parentOffset] : null;
    }
    function schedule() {
        if (!active || frame || busy || composing) return;
        frame = requestAnimationFrame(() => {
            frame = 0;
            if (!active || busy || composing) return;
            if (refresh) {
                if (!isWriterDirty()) open();
                return;
            }
            const doc = view.state.doc;
            const change = doc === sent ? undefined : delta(sent, doc, domainBlockFromNode);
            if (change === null) return waitForSave();
            const command = { change, page: pending?.page ?? page?.number, focus: pending ? null : focus() };
            sent = doc;
            busy = true;
            requestedFocus = view.state.selection.head;
            worker.postMessage({ command });
            sync();
        });
    }
    function navigate(direction) {
        if (!page || busy || visible !== view.state.doc) return;
        pending = { page: page.number + direction, navigate: direction };
        schedule();
    }

    function select(from, to) {
        view.focus();
        view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, from, to)));
    }
    function hit(event) {
        const box = paper.getBoundingClientRect();
        const x = ((event.clientX - box.left) * page.width) / box.width;
        const y = ((event.clientY - box.top) * page.height) / box.height;
        const row = closest(rows, (r) => r.y - r.size * 0.35 - y);
        if (!row || (anchor === null && Math.abs(row.y - y) > row.size * 1.6)) return;
        return closest(row.stops, ([, px]) => px - x)?.[0];
    }
    paper.onpointerdown = (e) => {
        if (e.button || visible !== view.state.doc || composing) return;
        e.preventDefault();
        const pos = hit(e);
        if (pos === undefined) return;
        anchor = e.shiftKey ? view.state.selection.anchor : pos;
        paper.setPointerCapture(e.pointerId);
        select(anchor, pos);
    };
    paper.onpointermove = (e) => {
        if (anchor === null || visible !== view.state.doc) return;
        const pos = hit(e);
        if (pos !== undefined && pos !== view.state.selection.head) select(anchor, pos);
    };
    paper.onlostpointercapture = () => {
        anchor = null;
    };

    function highlight(reveal = false) {
        const ctx = overlay.getContext("2d");
        ctx.setTransform(overlay.width / page.width, 0, 0, overlay.height / page.height, 0, 0);
        ctx.clearRect(0, 0, page.width, page.height);
        const { head, from, to } = view.state.selection;
        const previous = cursor;
        cursor = null;
        for (const row of rows) {
            if (from > row.end || to < row.start) continue;
            const x = (pos) => row.stops.get(pos) ?? closest(row.stops, ([at]) => at - pos)?.[1];
            const top = row.y - row.size,
                height = row.size * 1.25;
            if (head >= row.start && head <= row.end) cursor = { x: x(head), top, height, row };
            ctx.fillStyle = from === to ? "#1961bb" : "rgba(60,130,255,.28)";
            const left = x(Math.max(row.start, from));
            ctx.fillRect(left, top, from === to ? 1 : Math.max(1, x(Math.min(to, row.end)) - left), height);
        }
        if (!cursor) {
            if (
                view.state.selection.$head.parent.isTextblock &&
                view.state.selection.$head.parent.content.size === 0
            ) {
                cursor = previous;
                echo();
            } else if (!rows.length || !view.state.selection.$head.parent.isTextblock) {
                message.textContent = "Use Manuscript for structured content.";
            }
            return;
        }
        draft.hidden = true;
        if (reveal) {
            const box = paper.getBoundingClientRect();
            const y = box.top + (cursor.top * box.height) / page.height;
            const scroller = surface.closest(".chapter-edit-surface");
            if (
                scroller &&
                (y < editorChrome.getBoundingClientRect().bottom ||
                    y + 36 > scroller.getBoundingClientRect().bottom)
            )
                scroller.scrollTop +=
                    y -
                    (editorChrome.getBoundingClientRect().bottom + scroller.getBoundingClientRect().bottom) /
                        2;
        }
    }

    // Immediate local feedback while Press is shaping. This is transient
    // input only. It never determines a line break or supplies a saved value.
    function echo() {
        const head = view.state.selection.$head;
        if (!head.parent.isTextblock) return;
        const at = head.parentOffset;
        const row = cursor?.row;
        const same = row?.source.node.attrs.id === head.parent.attrs.id;
        const start = same ? Math.max(0, Math.min(at, row.start - row.source.pos)) : 0;
        const end = Math.min(head.parent.content.size, Math.max(at, same ? row.end - row.source.pos : at));
        const left = head.parent.textBetween(Math.max(start, at - 80), at, "", " ");
        const right = head.parent.textBetween(at, end, "", " ");
        draft.replaceChildren(left, document.createElement("i"), right);
        const x = row?.stops.get(row.start) ?? page.width * 0.13;
        const top = (cursor?.top ?? page.height * 0.15) + (same ? 0 : (cursor?.height ?? 0) * 1.2);
        draft.style.left = (x * 100) / page.width + "%";
        draft.style.top = (top * 100) / page.height + "%";
        draft.style.fontSize = ((row?.size ?? 12) * 100) / page.width + "cqw";
        draft.hidden = false;
    }
    function update() {
        if (!active || composing) return;
        const { doc, selection } = view.state;
        if (visible !== doc) {
            pending = null;
            changedAt = performance.now();
            if (page) {
                if (!message.textContent) message.textContent = "Updating…";
                echo();
            }
            schedule();
        } else if (page && lastSelection !== selection) {
            highlight(true);
            if (!cursor && selection.$head.parent.content.size && !busy) schedule();
        }
        lastSelection = selection;
    }
    function key(event) {
        if (
            (active || view.state.doc.childCount >= 200) &&
            !composing &&
            !event.isComposing &&
            (event.ctrlKey || event.metaKey) &&
            ["Home", "End"].includes(event.key)
        ) {
            const { doc, selection } = view.state;
            const target = event.key === "Home" ? Selection.atStart(doc) : Selection.atEnd(doc);
            if (event.shiftKey && target instanceof TextSelection)
                view.dispatch(
                    view.state.tr
                        .setSelection(TextSelection.create(doc, selection.anchor, target.head))
                        .scrollIntoView(),
                );
            else view.dispatch(view.state.tr.setSelection(target).scrollIntoView());
            return true;
        }
        if (
            !active ||
            composing ||
            event.isComposing ||
            !page ||
            visible !== view.state.doc ||
            event.altKey ||
            event.metaKey ||
            event.ctrlKey ||
            !cursor
        )
            return false;
        const { row, x } = cursor;
        let pos;
        switch (event.key) {
            case "Home":
                pos = row.start;
                break;
            case "End":
                pos = row.end;
                break;
            case "ArrowDown":
            case "ArrowUp": {
                const direction = event.key === "ArrowDown" ? 1 : -1;
                const other = rows[rows.indexOf(row) + direction];
                if (!other) return false;
                pos = closest(other.stops, ([, px]) => px - x)[0];
                break;
            }
            default:
                return false;
        }
        select(event.shiftKey ? view.state.selection.anchor : pos, pos);
        return true;
    }
    let scrollFrame = 0;
    const events = new AbortController();
    // A structured page can carry no editable text stops. Reveal the real
    // selection before allowing the next edit instead of typing out of sight.
    view.dom.addEventListener(
        "beforeinput",
        () => {
            if (!paper.hidden && visible === view.state.doc && !cursor) {
                close("Editing structured content in Manuscript.");
                view.dispatch(view.state.tr.scrollIntoView());
            }
        },
        { signal: events.signal },
    );
    // Native DOM mutation in a book-length contenteditable can
    // force a synchronous relayout. Feed plain insertions straight to the
    // same transaction path. Composition and paste stay with ProseMirror.
    view.dom.addEventListener(
        "beforeinput",
        (event) => {
            if (
                !event.cancelable ||
                event.defaultPrevented ||
                !view.editable ||
                composing ||
                view.composing ||
                event.isComposing ||
                event.inputType !== "insertText" ||
                !event.data ||
                !(view.state.selection instanceof TextSelection)
            )
                return;
            event.preventDefault();
            const transaction = view.state.tr
                .insertText(event.data)
                .setMeta("inputStartedAt", event.timeStamp);
            view.dispatch(transaction);
            if (paper.hidden && !scrollFrame) {
                scrollFrame = requestAnimationFrame(() => {
                    scrollFrame = 0;
                    if (paper.hidden && view.hasFocus() && !view.composing)
                        view.dispatch(view.state.tr.scrollIntoView());
                });
            }
        },
        { signal: events.signal },
    );

    view.dom.addEventListener(
        "compositionstart",
        () => {
            composing = true;
            sync();
        },
        { signal: events.signal },
    );
    view.dom.addEventListener(
        "compositionend",
        () => {
            composing = false;
            sync();
            if (active) schedule();
        },
        { signal: events.signal },
    );
    sync();
    return {
        update,
        key,
        showing: () => !paper.hidden,
        saved() {
            if (refresh) schedule();
        },
        invalidate() {
            if (active) waitForSave();
        },
        dispose() {
            events.abort();
            cancelAnimationFrame(scrollFrame);
            close();
        },
    };
}
