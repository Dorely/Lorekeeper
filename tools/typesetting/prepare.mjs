// Use only the checked-in synthetic fixtures and a unique scratch job.
import { compareWorker } from "./compare-worker.mjs";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { createHash } from "node:crypto";

const press = resolve("../../Lorekeeper.Press");
const pixel = Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVQI12P4z8AAAAMBAQAY3Y2wAAAAAElFTkSuQmCC",
    "base64",
);
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
mkdirSync("dist", { recursive: true });
writeFileSync("dist/pixel.png", pixel);

function freshJob() {
    const root = mkdtempSync(resolve("dist/job-"));
    mkdirSync(root + "/input/assets", { recursive: true });
    writeFileSync(root + "/input/assets/pixel.png", pixel);
    return root;
}

function paperback(source) {
    const job = structuredClone(source);
    const bytes = readFileSync(press + "/assets/print-artifact-profiles-v1.json");
    const registry = JSON.parse(bytes);
    const { key, pdfProfile, coverModes, trimSizes, allowsCustomTrim, ...product } = registry.profiles.find(
        (p) => p.key === "kdp-pb-bw-50-2252",
    );
    job.profile = pdfProfile;
    job.ink = product.interiorProcess;
    job.trim.bleedInches = 0.125;
    job.cover.barcodeMode = "LorekeeperBarcode";
    job.cover.surfaces = ["perfect-bound-outside"];
    job.printArtifactProfile = {
        ...product,
        registryVersion: registry.registryVersion,
        registrySha256: sha(bytes),
        artifactProfileKey: key,
        coverMode: "Simplex",
        requiredCoverSurfaces: job.cover.surfaces,
    };
    const blocks = job.document.sections[0].chapters[0].blocks;
    const figure = blocks.find((block) => block.type === "Figure");
    blocks.push({
        ...figure,
        id: "edge-art",
        caption: "",
        content: [],
        presentation: {
            ...figure.presentation,
            placement: "FullBleed",
            widthPercent: 100,
            alignment: "Center",
            textWrap: "None",
            startOnNewPage: true,
            captionPlacement: "Hidden",
        },
    });
    return job;
}

for (const [name, fixture] of [
    ["rich", "rich-content-v14"],
    ["book", "full-model-v13"],
    ["custom", "full-model-v12"],
]) {
    let root = freshJob();
    const run = (op) =>
        JSON.parse(
            execFileSync(press + "/target/debug/lorekeeper-press", [op, "--job-root", root], {
                windowsHide: true,
                maxBuffer: 16 * 1024 * 1024,
            }),
        );
    function save(snapshot, name, kind = "book-pdf") {
        const result = run("render");
        const artifact = result.artifacts.find((a) => a.kind === kind);
        const bytes = readFileSync(root + "/" + artifact.relativePath);
        writeFileSync("dist/" + name + ".json", JSON.stringify(snapshot));
        writeFileSync("dist/" + name + ".pdf", bytes);
        console.log(name, snapshot.pages.length, sha(bytes));
    }
    const job = JSON.parse(readFileSync(press + "/fixtures/" + fixture + ".json"));
    job.profile = "generic-digital-pdf-v1";
    job.printArtifactProfile = null;
    job.ink = "Color";
    job.cover.barcodeMode = "None";
    job.cover.surfaces = [];
    Object.assign(job.assets[0], { byteLength: pixel.length, sha256: sha(pixel) });
    if (name === "custom") {
        const font = readFileSync(press + "/engine/assets/fonts/nunito/Nunito-Regular.ttf");
        mkdirSync(root + "/input/fonts");
        writeFileSync(root + "/input/fonts/project.ttf", font);
        job.fonts = [
            {
                id: "project-regular",
                familyKey: "project:fixture",
                weight: 400,
                italic: false,
                relativePath: "fonts/project.ttf",
                mediaType: "font/ttf",
                byteLength: font.length,
                sha256: sha(font),
                embeddingRightsConfirmed: true,
            },
        ];
        job.document.styles[0].definition.fontFamilyKey = "project:fixture";
    }
    // Current protocol, including an ordinary multi-page prose suffix
    // that must invalidate on change and converge again on reversal.
    const current = structuredClone(job);
    current.protocolVersion = 15;
    if (name === "custom") {
        current.document = JSON.parse(readFileSync(press + "/fixtures/full-model-v13.json")).document;
        current.document.styles[0].definition.fontFamilyKey = "project:fixture";
    }
    const sheet = JSON.parse(readFileSync("../../Lorekeeper/Fonts/manuscript-typography-v2.json"));
    for (const rule of [sheet.body, sheet.blockquote]) {
        rule.fontSizePoints = current.trim.bodyFontSizePoints;
        rule.lineHeight = current.trim.bodyLineHeight;
    }
    current.document.typography = sheet;
    const blocks = current.document.sections[0].chapters[0].blocks;
    for (let i = 0; i < 18; i++)
        blocks.push({
            id: "prose" + i,
            type: "Paragraph",
            styleRole: "body",
            content: [{ type: "Text", text: "This light was once a star. ".repeat(15), marks: [] }],
        });
    function resolveJob(request) {
        writeFileSync(root + "/input/request.json", JSON.stringify(request));
        return run("resolve");
    }
    compareWorker(current, root, resolveJob);
    writeFileSync(root + "/input/request.json", JSON.stringify(job));
    const original = structuredClone(job);
    const before = run("resolve");
    // Global dependencies need a complete new book. Insert text before a
    // note reference or a wrapped image and examine the actual invalidation.
    if (name !== "custom") {
        const blocks = job.document.sections[0].chapters[0].blocks;
        const paragraph = blocks.find((b) => b.type === "Paragraph");
        paragraph.content[0].text += " A lamp in the office burned through the night.".repeat(90);
        writeFileSync(root + "/input/request.json", JSON.stringify(job));
        const after = run("resolve");
        assert.notEqual(before.key, after.key);
        const changed = after.pages.flatMap((page, i) =>
            JSON.stringify(page) === JSON.stringify(before.pages[i]) ? [] : [i + 1],
        );
        const placements = (snapshot) =>
            snapshot.pages.flatMap(({ layout }, i) => {
                const found =
                    name === "rich"
                        ? layout.lines.some((l) => l.semanticParentId === "footnotes")
                        : layout.images.some((img) => img.textWrap === "Start");
                return found ? [i + 1] : [];
            });
        assert(placements(before).length > 0);
        assert(placements(after).length > 0);
        assert.notDeepEqual(placements(before), placements(after));
        console.log(
            name,
            "changed pages",
            changed,
            "dependency moved",
            placements(before),
            placements(after),
        );
        save(after, name + "-edited");
        root = freshJob();
        writeFileSync(root + "/input/request.json", JSON.stringify(original));
    }
    const proof = run("resolve");
    assert.deepEqual(proof, before);
    save(proof, name);
    if (name === "book") {
        root = freshJob();
        const print = paperback(current);
        compareWorker(print, root, resolveJob);
        const interior = resolveJob(print);
        assert(interior.monochrome);
        const edge = interior.pageMap.find((entry) => entry.blockId === "edge-art");
        const leaf = interior.pages[edge.pageNumber - 1];
        const [dx, dy] = leaf.contentOffset;
        assert(
            leaf.layout.images.some(
                ({ x, y, width, height }) =>
                    x + dx <= 0 &&
                    y + dy <= 0 &&
                    x + dx + width >= leaf.width &&
                    y + dy + height >= leaf.height,
            ),
        );
        save(interior, "print", "interior-pdf");
    }
}
