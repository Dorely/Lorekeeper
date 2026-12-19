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
