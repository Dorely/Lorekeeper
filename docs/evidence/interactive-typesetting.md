# Interactive typesetting prototype

Budget recorded before the runtime comparison on Windows 10 Pro, Ryzen 7
9700X (8 cores, 16 logical processors), 32 GiB installed class, Rust 1.97.1,
Node 22.18.0. Use synthetic inputs and report median and p95 separately.
Decide against p95. Distinguish the input echo, first corrected visible
page, complete document convergence and export. Never count a stale result.

| Operation | Target |
|---|---:|
| Input to visible feedback | 16 ms |
| Local paragraph to corrected layout | 50 ms |
| Local edit spanning several pages | 100 ms |
| First viewport from a warm process | 500 ms |
| 80,000 words fully repaginated | 3 s |
| Additional working memory for that book | 250 MiB |
| Scrolling and zoom | 60 frames/s |

Require exact line and page breaks. Compare decoded PDF glyph origins in
points within 0.001 pt of the resolved positions after applying page and
text transforms. Compare source text, mapped glyphs, asset identity and
placement separately. A smaller benchmark or a synthetic command timing
cannot stand in for editing with assistive technology.
