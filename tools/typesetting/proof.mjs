import { draw } from "./draw.mjs";
const name = new URLSearchParams(location.search).get("sample") ?? "rich";
if (!["rich", "book", "custom", "print"].includes(name)) throw Error("Unknown sample");
const book = await (await fetch("/" + name + ".json")).json();
const paths = new Map(Object.entries(book.paths).map(([key, path]) => [key, new Path2D(path)]));
const pixel = await (await fetch("/pixel.png")).arrayBuffer();
const digest = [...new Uint8Array(await crypto.subtle.digest("SHA-256", pixel))]
    .map((n) => n.toString(16).padStart(2, "0"))
    .join("");
const assets = new Map();
for (const [id, expected] of Object.entries(book.assets)) {
    if (digest !== expected) throw Error("Asset mismatch");
    assets.set(id, await createImageBitmap(new Blob([pixel], { type: "image/png" })));
}
document.querySelector("a[download]").href = "/" + name + ".pdf";
document.querySelector("output").textContent =
    book.pages.length + " pages · " + Object.keys(book.faces).length + " font faces";
for (const [i, page] of book.pages.entries()) {
    const section = document.createElement("section");
    section.id = "p" + (i + 1);
    section.setAttribute("aria-label", "Page " + (i + 1));
    const canvas = document.createElement("canvas");
    canvas.width = page.width * 2;
    canvas.height = page.height * 2;
    canvas.style.width = (page.width * 4) / 3 + "px";
    if (book.monochrome) canvas.style.filter = "grayscale(1)";
    canvas.setAttribute("aria-hidden", "true");
    const ctx = canvas.getContext("2d");
    ctx.scale(2, 2);
    draw(ctx, page, paths, book.imageMatrices[i], assets);
    section.append(canvas);
    for (const item of [...page.layout.lines, ...page.layout.images].sort(
        (a, b) => a.readingOrder - b.readingOrder,
    )) {
        if (item.artifact || item.decorative) continue;
        const description = document.createElement(item.linkPage ? "a" : "span");
        description.textContent = item.text ?? item.altText;
        if (item.linkPage) description.href = "#p" + item.linkPage;
        section.append(description);
    }
    document.querySelector("main").append(section);
}
document.querySelector(location.hash.match(/^#p\d+$/)?.[0] ?? "#p1")?.scrollIntoView();
