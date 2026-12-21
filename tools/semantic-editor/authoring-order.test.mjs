import assert from "node:assert/strict";
import test from "node:test";
import {authoringOperations, addAuthoringPreconditions} from "./src/semantic-editor.js";

test("a paste after the last block replays in draft order", () => {
    const block = id => ({id, type: "paragraph", content: [{type: "text", text: id, marks: []}]});
    const before = {content: [block("opening")]};
    const after = {content: [...before.content, block("first"), block("second"), block("third")]};
    const batch = authoringOperations(before, after);
    addAuthoringPreconditions(batch, before, after, new Map([["opening", "base"]]), "document");

    // Replay the wire anchors independently. Repeated insertions immediately
    // after the same block must not silently reverse the appended paragraphs.
    let ids = ["opening"];
    for (const operation of batch) {
        if (operation.kind === "replaceRichDocument") {
            assert.equal(operation.expectedDocumentFingerprint, "document");
            ids = operation.richDocument.content.map(item => item.id);
        } else {
            assert.equal(operation.kind, "insertBlock");
            const anchor = operation.insertAt;
            const index = operation.index ?? (anchor.beforeBlockId
                ? ids.indexOf(anchor.beforeBlockId)
                : ids.indexOf(anchor.afterBlockId) + 1);
            ids.splice(index, 0, operation.blockId);
        }
    }
    assert.deepEqual(ids, ["opening", "first", "second", "third"]);
});

test("editing a marked run saves exact text and removed marks in both directions", () => {
    const run = (text, marks = []) => ({type: "text", text, marks});
    const italic = [{type: "emphasis", value: null}];
    const doc = (...content) => ({manuscriptId: "book", content: [{id: "a", type: "paragraph", content}]});
    const marked = doc(run("The tide", italic));
    const mixed = doc(run("The tide", italic), run(" returned."));
    const plain = doc(run("The tide returned."));
    for (const [before, after] of [[marked, mixed], [mixed, plain], [plain, mixed], [mixed, marked]]) {
        const batch = authoringOperations(before, after);
        addAuthoringPreconditions(batch, before, after, new Map([["a", "base"]]));
        assert.deepEqual(batch, [{
            kind: "replaceInlineContent", blockId: "a", expectedElementFingerprint: "base",
            position: {documentId: "book", containerPath: ["document"], blockOrAtomId: "a", offset: 0, affinity: "after"},
            inlineContent: after.content[0].content
        }]);
    }
});

test("a leading blank does not reanchor unchanged paragraphs on save or Undo", () => {
    const block = id => ({id, type: "paragraph", content: []});
    const before = {content: [block("one"), block("two")]};
    const after = {content: [block("blank"), ...before.content]};
    const batch = authoringOperations(before, after);
    addAuthoringPreconditions(batch, before, after, new Map([["one", "base"]]));
    assert.equal(batch.length, 1);
    assert.equal(batch[0].kind, "insertBlock");
    assert.deepEqual(batch[0].insertAt, {beforeBlockId: "one"});
    assert.deepEqual(authoringOperations(after, before), [{kind: "deleteBlock", blockId: "blank"}]);
});

test("editing a neighbour leaves stored empty runs and separated hard breaks intact", () => {
    const italic = [{type: "emphasis"}];
    const text = (text, marks = []) => ({type: "text", text, marks});
    const block = (id, ...content) => ({id, type: "paragraph", content});
    const doc = (...content) => ({manuscriptId: "book", content});
    const stored = doc(block("blank", text("")), block("verse", text("One\n", italic), text("\nTwo", italic)));
    const edited = doc(block("blank"), block("verse", text("One\n\nTwo", italic)));
    const original = structuredClone(stored);
    assert.deepEqual(authoringOperations(stored, edited), []);
    edited.content[0].content = [text("Now")];
    assert.deepEqual(authoringOperations(stored, edited).map(op => op.blockId), ["blank"]);
    edited.content[1].content = [text("One\n", italic), text("\nTwo")];
    assert.deepEqual(authoringOperations(stored, edited).map(op => op.blockId), ["blank", "verse"]);
    assert.deepEqual(stored, original);
});
