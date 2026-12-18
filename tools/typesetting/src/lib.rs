use press_engine::screen;
#[cfg(target_arch = "wasm32")]
mod worker;

use pdf_writer::Rect;
use press_engine::{
    flow::{self, BlockStyle, FlowPages},
    font,
    model::*,
    pdf,
    resolved::Page,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize)]
struct Span {
    text: String,
    #[serde(default)]
    bold: bool,
    #[serde(default)]
    italic: bool,
}
type Paragraph = Vec<Span>;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
enum Request {
    Open {
        blocks: Vec<Paragraph>,
    },
    Change {
        revision: usize,
        at: usize,
        remove: usize,
        blocks: Vec<Paragraph>,
    },
    Step {
        revision: usize,
    },
    View {
        revision: usize,
        page: usize,
        focus: Option<(usize, usize)>,
    },
    Digest {
        revision: usize,
    },
    Export {
        revision: usize,
    },
}

#[derive(Default)]
pub struct Session {
    revision: usize,
    blocks: Vec<Paragraph>,
    // End of each composed paragraph in page and line coordinates.
    ends: Vec<(usize, usize)>,
    pages: Vec<Page>,
    failed: bool,
    #[cfg(target_arch = "wasm32")]
    output: Vec<u8>,
}

const W: f32 = 396.;
const H: f32 = 612.;
const BATCH: usize = 24;

fn append(flow: &mut FlowPages, index: usize, block: &Paragraph) {
    let trim = PageGeometry {
        width_inches: W / 72.,
        height_inches: H / 72.,
        margin_inches: 0.75,
        body_font_size_points: 12.,
        body_line_height: 1.45,
        bleed_inches: 0.,
        minimum_widow_lines: 2,
        minimum_orphan_lines: 2,
    };
    let style = BlockStyle {
        size: 12.,
        line_height: 1.45,
        indent: 0.,
        right_indent: 0.,
        first_line_indent: 0.,
        page_break_before: false,
        keep_with_next: false,
        alignment: "justify".into(),
        face: FontFace::SerifRegular,
        font_weight: 400,
        small_caps: false,
        space_before: 6.,
        space_after: 0.,
        semantic_role: LayoutSemanticRole::Paragraph,
    };
    let mut text = String::new();
    let mut runs = Vec::new();
    for span in block {
        let face = match (span.bold, span.italic) {
            (true, true) => FontFace::SerifBoldItalic,
            (false, true) => FontFace::SerifItalic,
            (true, false) => FontFace::SerifBold,
            _ => FontFace::SerifRegular,
        };
        text.push_str(&span.text);
        runs.extend(flow::single_run(&span.text, face));
    }
    // A blank paragraph needs a baseline for the caret. No placeholder is saved.
    if text.trim().is_empty() {
        if flow
            .pages
            .last()
            .is_none_or(|page| flow::remaining_line_capacity(page, &trim, &style) == 0)
        {
            flow.push(flow::empty_body_page());
        }
        let page = flow.pages.last_mut().unwrap();
        let y = flow::next_flow_baseline(page, &trim, &style, true);
        let mut line = flow::flow_spacer_line(&trim, y);
        line.artifact = false;
        line.semantic_id = Some(index.to_string());
        line.source_start_utf16 = Some(0);
        line.source_end_utf16 = Some(text.encode_utf16().count());
        page.lines.push(line);
        return;
    }
    let start = flow.pages.len().saturating_sub(1);
    let count = flow.pages.last().map_or(0, |p| p.lines.len());
    flow::append_styled_runs_with_gap(flow, &text, &runs, &trim, &style, Some("en"), 0.);
    for (i, p) in flow.pages[start..].iter_mut().enumerate() {
        let from = if i == 0 { count } else { 0 };
        for line in &mut p.lines[from..] {
            line.semantic_id = Some(index.to_string());
        }
    }
}

impl Session {
    fn check(&self, revision: usize) -> Result<()> {
        if revision != self.revision || revision == 0 {
            return Err("Superseded revision".into());
        }
        Ok(())
    }
    fn ready(&self, revision: usize) -> Result<()> {
        self.check(revision)?;
        if self.failed || self.ends.len() != self.blocks.len() {
            return Err("Layout incomplete".into());
        }
        Ok(())
    }

    // Only plain flow with fixed metrics here. The next line depends on
    // the previous baseline and remaining capacity. Rich job dependencies
    // require whole-book resolution and never enter this shortcut.
    fn advance(&mut self, from: usize, converge: Option<usize>) -> Result<Value> {
        let (base, keep) = if from == 0 {
            (0, 0)
        } else {
            self.ends[from - 1]
        };
        let mut flow = FlowPages::default();
        if keep != 0 {
            let mut page = self.pages[base].layout().clone();
            page.lines.truncate(keep);
            flow.push(page);
        }
        let mut ends = Vec::new();
        let mut reuse = None;
        for i in from..self.blocks.len().min(from + BATCH) {
            append(&mut flow, i, &self.blocks[i]);
            let number = base + flow.pages.len() - 1;
            let last = flow.pages.last_mut().ok_or("Empty layout")?;
            let pos = (number, last.lines.len());
            ends.push(pos);
            if converge.is_some_and(|j| i >= j) && self.ends.get(i) == Some(&pos) {
                let old = &self.pages[pos.0].layout().lines;
                if old[pos.1 - 1].y == last.lines.last().unwrap().y {
                    last.lines.extend_from_slice(&old[pos.1..]);
                    reuse = Some(pos.0 + 1);
                    break;
                }
            }
        }
        let updated = flow
            .pages
            .into_iter()
            .map(|p| Page::resolve(p, W, H).map_err(|d| d.message.into_string()))
            .collect::<Result<Vec<_>>>()?;
        let stop = from + ends.len();
        self.pages
            .splice(base..reuse.unwrap_or(self.pages.len()), updated);
        self.ends.splice(
            from..if reuse.is_some() {
                stop
            } else {
                self.ends.len()
            },
            ends,
        );
        self.failed = false;
        Ok(
            json!({"revision":self.revision,"pages":self.pages.len(),"complete":self.ends.len()==self.blocks.len(),
            "first":base,"processed":stop-from,"reused":self.ends.len()-stop,"through":self.ends.len()}),
        )
    }
    fn execute(&mut self, request: Request) -> Result<Value> {
        match request {
            Request::Open { blocks } => {
                if blocks.is_empty() {
                    return Err("Expected paragraphs".into());
                }
                *self = Self {
                    blocks,
                    revision: self.revision + 1,
                    ..Self::default()
                };
                self.advance(0, None)
            }
            Request::Change {
                revision,
                at,
                remove,
                blocks,
            } => {
                self.check(revision)?;
                let end = at.checked_add(remove).ok_or("Invalid edit")?;
                if end > self.blocks.len() || (self.blocks.len() == remove && blocks.is_empty()) {
                    return Err("Invalid edit".into());
                }
                let converge =
                    (self.ready(revision).is_ok() && blocks.len() == remove && remove > 0)
                        .then_some(end.saturating_sub(1));
                let from = at
                    .min(self.ends.len())
                    .min(self.blocks.len() - remove + blocks.len() - 1);
                self.blocks.splice(at..end, blocks);
                self.revision += 1;
                self.advance(from, converge)
            }
            Request::Step { revision } => {
                self.check(revision)?;
                if self.failed || self.ends.len() == self.blocks.len() {
                    return Err("No pending work".into());
                }
                self.advance(self.ends.len(), None)
            }
            Request::View {
                revision,
                page,
                focus,
            } => {
                self.check(revision)?;
                if self.failed {
                    return Err("Layout unavailable".into());
                }
                let page = if let Some((block, offset)) = focus {
                    if let Some(&(end, _)) = self.ends.get(block) {
                        let start = if block == 0 {
                            0
                        } else {
                            self.ends[block - 1].0
                        };
                        let id = block.to_string();
                        (start..=end)
                            .find(|&i| {
                                self.pages[i].layout().lines.iter().any(|line| {
                                    line.semantic_id.as_ref() == Some(&id)
                                        && line.source_end_utf16.is_some_and(|v| v >= offset)
                                })
                            })
                            .unwrap_or(end)
                    } else {
                        return Ok(json!({"revision":revision,"pending":true}));
                    }
                } else {
                    page
                };
                let sheet = self.pages.get(page).ok_or("Page pending")?;
                Ok(
                    json!({"revision":revision,"number":page,"page":sheet,"paths":screen::paths([sheet])?}),
                )
            }
            Request::Digest { revision } => {
                self.ready(revision)?;
                let mut hash = Sha256::new();
                for page in &self.pages {
                    hash.update(serde_json::to_vec(page).unwrap());
                }
                Ok(json!({"digest":format!("{:02x?}",hash.finalize())}))
            }
            Request::Export { revision } => {
                self.ready(revision)?;
                let fonts =
                    font::subset_for_resolved(&self.pages).map_err(|d| d.message.into_string())?;
                let options = pdf::PdfOptions {
                    pdf_x: false,
                    pdf_a: false,
                    flatten_transparency: false,
                    width: W,
                    height: H,
                    trim: Rect::new(0., 0., W, H),
                    bleed: Rect::new(0., 0., W, H),
                    title: "Typesetting study".into(),
                    author: String::new(),
                    background_rgb: None,
                    expected_image_color_space: pdf::ImageColorSpace::Rgb,
                    tagged: true,
                    language: "en".into(),
                    allow_mixed_page_boxes: false,
                    trim_width: W,
                    trim_height: H,
                    interior_bleed: 0.,
                };
                let bytes = pdf::render_resolved(
                    &self.pages,
                    &fonts,
                    &Default::default(),
                    &options,
                    || false,
                    |_, _| {},
                )
                .map_err(|d| d.message.into_string())?;
                #[cfg(target_arch = "wasm32")]
                {
                    self.output = bytes;
                    Ok(json!({"revision":revision,"size":self.output.len()}))
                }
                #[cfg(not(target_arch = "wasm32"))]
                Ok(json!({"revision":revision,"pdf":bytes}))
            }
        }
    }
    pub fn request(&mut self, bytes: &[u8]) -> Value {
        let before = self.revision;
        let result = serde_json::from_slice(bytes)
            .map_err(|e| e.to_string())
            .and_then(|request| self.execute(request));
        result.unwrap_or_else(|error| {
            if self.revision != before {
                self.failed = true;
                self.ends.clear();
                self.pages.clear();
            }
            json!({"error":error,"revision":self.revision})
        })
    }
}
