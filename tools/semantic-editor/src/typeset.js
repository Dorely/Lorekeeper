import { Selection, TextSelection } from "prosemirror-state";

const pascal = (name) => name[0].toUpperCase() + name.slice(1);
export const isLongDraft = (doc) => doc.childCount >= 200;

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
        if (simple(node)) offsets.set(node.attrs.id, { pos: pos + 1, node });
    });
    const rows = [];
    for (const line of page.rows) {
        const source = offsets.get(line.id);
        if (!source || line.end > source.node.content.size) continue;
        const start = source.pos + line.start,
            end = source.pos + line.end;
        const stops = new Map();
        for (let i = 0; i < line.stops.length; i += 2) stops.set(start + line.stops[i], line.stops[i + 1]);
        const prev = rows.at(-1);
        if (prev?.source === source) {
            for (let p = prev.end + 1; p < start; p++) prev.stops.set(p, prev.stops.get(prev.end));
            prev.end = start - 1;
        }
        rows.push({ source, start, end, stops, y: line.y, size: line.size });
    }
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
    const events = new AbortController();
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
    paper.hidden = true;
    paper.setAttribute("aria-hidden", "true");
    const ink = document.createElement("canvas"),
        overlay = document.createElement("canvas");
    const painter = ink.getContext("bitmaprenderer");
    paper.append(ink, overlay);
    surface.after(paper);
    let active = false,
        worker = null,
        busy = false,
        refresh = false,
        composing = false;
    let page = null,
        rows = [],
        sent = null,
        visible = null,
        pending = null,
        changedAt = null;
    let requestedFocus = null,
        typing = null;
    let lastSelection = null,
        scale = 1.5,
        anchor = null,
        cursor = null;

    function sync() {
        manuscript.setAttribute("aria-pressed", String(!active));
        typeset.setAttribute("aria-pressed", String(active));
        const show = active && !!page;
        surface.classList.toggle("press-input", show);
        if (view.dom.spellcheck === show) view.dom.spellcheck = !show;
        const wasShowing = !paper.hidden;
        paper.hidden = !show;
        // Refresh the active paragraph decoration on a mode change, including
        // automatic fallback. The document and selection stay untouched.
        if (wasShowing !== show && !events.signal.aborted && !view.composing && isLongDraft(view.state.doc))
            view.updateState(view.state);
        for (const el of [prev, position, next, smaller, larger]) el.hidden = !show;
        if (!show) return;
        position.textContent = "Page " + (page.number + 1) + " of " + page.count;
        prev.disabled = page.number <= page.first;
        next.disabled = page.number >= page.last;
        smaller.disabled = scale <= 0.75;
        larger.disabled = scale >= 3;
        paper.style.width =
            scale === 1.5
                ? "min(calc(100% - 1.5rem), " + page.width * scale + "px)"
                : page.width * scale + "px";
        paper.style.aspectRatio = page.width + "/" + page.height;
    }
    const density = () => Math.max(2, Math.min(3, scale * window.devicePixelRatio));
    function zoom(by) {
        const previous = density();
        const actual = paper.getBoundingClientRect().width / page.width;
        scale = Math.max(0.75, Math.min(3, actual + by));
        sync();
        if (density() !== previous && !busy) schedule();
    }
    function close(reason = "") {
        active = false;
        worker?.terminate();
        worker = null;
        busy = refresh = false;
        page = visible = sent = pending = changedAt = cursor = anchor = typing = null;
        rows = [];
        message.textContent = reason;
        sync();
    }
    async function open() {
        worker?.terminate();
        active = busy = true;
        refresh = false;
        pending = typing = null;
        message.textContent = "Preparing pages…";
        sync();
        let current;
        worker = null;
        try {
            current = worker = new Worker("/js/press-layout-worker.js", { type: "module" });
            current.onerror = () => {
                if (current === worker)
                    close("The page renderer could not start. Reload the app or continue in Manuscript.");
            };
            current.onmessage = ({ data }) => {
                if (current !== worker) {
                    data.bitmap?.close();
                    return;
                }
                busy = false;
                if (data.reload) return waitForSave(true);
                if (data.error) {
                    if (sent !== view.state.doc) waitForSave();
                    else close(data.error);
                    return;
                }
                // Under key repeat the next input can arrive before every reply.
                // Advance through complete, ordered snapshots instead of freezing
                // until typing stops. Only consecutive local text edits qualify.
                const batch = typing;
                typing = null;
                const following =
                    batch?.queuedAt != null && !refresh && sent !== view.state.doc
                        ? delta(sent, view.state.doc, domainBlockFromNode)
                        : null;
                const staleFocus = !pending && requestedFocus !== view.state.selection.head;
                if (!following && (sent !== view.state.doc || staleFocus || refresh)) {
                    data.bitmap.close();
                    schedule();
                    return;
                }
                const sizeChanged = ink.width !== data.bitmap.width || ink.height !== data.bitmap.height;
                if (sizeChanged) {
                    ink.width = overlay.width = data.bitmap.width;
                    ink.height = overlay.height = data.bitmap.height;
                }
                const updateControls =
                    sizeChanged ||
                    !page ||
                    page.number !== data.number ||
                    page.count !== data.count ||
                    page.first !== data.first ||
                    page.last !== data.last;
                // Replace the previous complete frame atomically. The caret is
                // drawn over the same revision, with no substitute text layer.
                // Print ink applies to the complete artwork, never to selection or caret.
                if (page?.monochrome !== data.monochrome)
                    ink.style.filter = data.monochrome ? "grayscale(1)" : "";
                visible = sent;
                page = data;
                painter.transferFromImageBitmap(data.bitmap);
                rows = pageRows(visible, page);
                if (updateControls) sync();
                if (message.textContent) message.textContent = "";
                if (pending?.navigate) {
                    const { navigate, x, extend } = pending;
                    const row = navigate > 0 ? rows[0] : rows.at(-1);
                    pending = null;
                    if (row) {
                        const at = x == null ? row.start : closest(row.stops, ([, px]) => px - x)[0];
                        select(extend ? view.state.selection.anchor : at, at);
                    } else paper.scrollIntoView({ block: "nearest" });
                }
                highlight(true, following ? batch.selection : view.state.selection);
                if (changedAt != null) recordVisibleFrame("typeset-page-frame", changedAt);
                changedAt = following ? batch.queuedAt : null;
                if (following) send(view.state, following, true);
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
            // Loading can overlap typing. Start with the captured revision
            // and let the normal coalescing path apply intervening text.
            requestedFocus = view.state.selection.head;
            const command = { focus: focus() };
            const first = sent.firstChild;
            if (sent.childCount === 1 && first.type.name === "paragraph" && !first.content.size)
                command.emptyBlockId = first.attrs.id;
            current.postMessage({ context: bytes, projectId, command, density: density() }, [bytes]);
        } catch {
            if (active && (!worker || current === worker))
                close("Unable to load the saved book for Typeset. Check the chapter save, then retry.");
        }
    }
    function waitForSave(loadFont = false) {
        refresh = true;
        message.textContent = loadFont ? "Loading the selected font…" : "Refreshing after save…";
        if (!isWriterDirty()) schedule();
        else if (loadFont) void saveNow();
    }
    function focus(selection = view.state.selection) {
        const head = selection.$head;
        return head.parent.attrs.id ? [head.parent.attrs.id, head.parentOffset] : null;
    }
    function send({ doc, selection }, change, input = false) {
        const command = {
            change,
            page: pending?.page ?? page?.number,
            focus: pending ? null : focus(selection),
        };
        sent = doc;
        busy = true;
        requestedFocus = selection.head;
        typing = input ? { selection, queuedAt: null } : null;
        worker.postMessage({ command, density: density() });
    }
    // The transaction is accepted. Let the worker compose while the browser
    // updates the native textbox. Navigation, history and composition end a
    // burst and return to requiring the latest document and focus.
    function beforeUpdate(next, typedAt) {
        if (
            typedAt == null ||
            !page ||
            refresh ||
            pending ||
            composing ||
            !(next.selection instanceof TextSelection)
        ) {
            typing = null;
            return;
        }
        if (busy) {
            if (typing) typing.queuedAt ??= typedAt;
            return;
        }
        // A failed preview must not prevent installing or saving the edit.
        try {
            const change = delta(sent, next.doc, domainBlockFromNode);
            if (change) send(next, change, true);
        } catch {
            close("The page renderer stopped. Continue in Manuscript or reopen Typeset.");
        }
    }
    function schedule() {
        if (!active || busy) return;
        if (refresh) {
            if (!isWriterDirty()) open();
            return;
        }
        const doc = view.state.doc;
        const change = doc === sent ? undefined : delta(sent, doc, domainBlockFromNode);
        if (change === null) return waitForSave();
        send(view.state, change);
    }
    function navigate(direction, x = null, extend = false) {
        if (!page || busy || visible !== view.state.doc) return;
        const target = page.number + direction;
        if (target < page.first || target > page.last) return;
        pending = { page: target, navigate: direction, x, extend };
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
        if (e.button || composing) return;
        e.preventDefault();
        if (visible !== view.state.doc) return;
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

    function highlight(reveal = false, selection = view.state.selection) {
        const ctx = overlay.getContext("2d");
        ctx.setTransform(overlay.width / page.width, 0, 0, overlay.height / page.height, 0, 0);
        ctx.clearRect(0, 0, page.width, page.height);
        const { head, from, to } = selection;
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
            if (!rows.length || !selection.$head.parent.isTextblock)
                message.textContent = "Use Manuscript for structured content.";
            return;
        }
        if (message.textContent && !refresh) message.textContent = "";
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

    function update(inputStartedAt) {
        if (!active) return;
        const { doc, selection } = view.state;
        if (visible !== doc) {
            pending = null;
            // Measure from the oldest outstanding edit through a real styled
            // page. A later keystroke cannot shorten the reported duration.
            changedAt ??= inputStartedAt ?? performance.now();
            schedule();
        } else if (page && lastSelection !== selection) {
            highlight(true);
            if (!cursor && !busy) schedule();
        }
        lastSelection = selection;
    }
    function key(event) {
        if (
            (active || isLongDraft(view.state.doc)) &&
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
                if (!other) {
                    navigate(direction, x, event.shiftKey);
                    return true;
                }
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
            typing = null;
            composing = true;
        },
        { signal: events.signal },
    );
    view.dom.addEventListener(
        "compositionend",
        () => {
            composing = false;
            update();
        },
        { signal: events.signal },
    );
    sync();
    return {
        beforeUpdate,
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
