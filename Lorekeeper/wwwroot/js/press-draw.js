// Press uses points with an upward y axis, including within each outline.
export function draw(ctx, sheet, paths, matrices = [], assets = new Map()) {
    const { layout } = sheet;
    const color = (rgb) => "rgb(" + rgb.map((c) => c * 255).join(",") + ")";
    const rotate = (x, y, degrees) => {
        if (!degrees) return;
        ctx.translate(x, y);
        ctx.rotate((-degrees * Math.PI) / 180);
        ctx.translate(-x, -y);
    };
    function run(r, transform) {
        const scale = r.size / 1000;
        const face = r.face + "-";
        const { a, b, c, d, e, f } = transform;
        for (const g of r.glyphs) {
            const outline = paths.get(face + g.id);
            if (outline === null) continue; // No ink. Advances and rules still apply.
            ctx.translate(g.x, g.y);
            ctx.scale(scale, scale);
            ctx.fill(outline);
            ctx.setTransform(a, b, c, d, e, f);
        }
        const rule = (y) => ctx.fillRect(r.x, y, r.width, Math.max(0.4, r.size * 0.045));
        if (r.underline) rule(r.baseline - r.size * 0.12);
        if (r.strikethrough) rule(r.baseline + r.size * 0.28);
    }
    function line(i) {
        const l = layout.lines[i];
        ctx.save();
        ctx.globalAlpha = l.opacity;
        ctx.fillStyle = l.fillRgb ? color(l.fillRgb) : l.lightText ? "white" : "black";
        rotate(l.rotationOriginX ?? l.x, l.rotationOriginY ?? l.y, l.rotationDegrees);
        const transform = l.rotationDegrees ? ctx.getTransform() : pageTransform;
        for (const r of sheet.lines[i]) run(r, transform);
        ctx.restore();
    }
    function shape(i) {
        const s = layout.shapes[i];
        ctx.save();
        ctx.globalAlpha = s.opacity;
        const cx = s.x + s.width / 2,
            cy = s.y + s.height / 2;
        rotate(cx, cy, s.rotationDegrees);
        ctx.beginPath();
        if (s.kind === "Ellipse") ctx.ellipse(cx, cy, s.width / 2, s.height / 2, 0, 0, Math.PI * 2);
        else if (s.kind === "Line") {
            ctx.moveTo(s.x, cy);
            ctx.lineTo(s.x + s.width, cy);
        } else ctx.rect(s.x, s.y, s.width, s.height);
        if (s.fillRgb) {
            ctx.fillStyle = color(s.fillRgb);
            ctx.fill();
        }
        if (s.strokeRgb) {
            ctx.lineWidth = s.strokeWidth;
            ctx.strokeStyle = color(s.strokeRgb);
            ctx.stroke();
        }
        ctx.restore();
    }
    function image(i) {
        const box = layout.images[i];
        ctx.save();
        ctx.globalAlpha = box.opacity;
        ctx.translate(box.x + box.width / 2, box.y + box.height / 2);
        ctx.rotate((-box.rotationDegrees * Math.PI) / 180);
        ctx.beginPath();
        ctx.rect(-box.width / 2, -box.height / 2, box.width, box.height);
        ctx.clip();
        ctx.transform(...matrices[i]);
        ctx.scale(1, -1);
        ctx.drawImage(assets.get(box.assetId), 0, -1, 1, 1);
        ctx.restore();
    }
    ctx.save();
    ctx.translate(0, sheet.height);
    ctx.scale(1, -1);
    if (sheet.contentOffset) ctx.translate(...sheet.contentOffset);
    const pageTransform = ctx.getTransform();
    if (layout.paintOrder.length) {
        for (const entry of layout.paintOrder) {
            if ("Shape" in entry) shape(entry.Shape);
            if ("Image" in entry) image(entry.Image);
            if ("Line" in entry) line(entry.Line);
        }
    } else {
        layout.shapes.forEach((_, i) => shape(i));
        layout.images.forEach((_, i) => image(i));
        layout.lines.forEach((_, i) => line(i));
    }
    if (sheet.label) {
        ctx.fillStyle = "black";
        run(sheet.label, pageTransform);
    }
    ctx.restore();
}
