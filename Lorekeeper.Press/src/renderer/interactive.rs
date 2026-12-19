//! One book per dedicated Web Worker. No filesystem, publication or inspection.
use super::{
    FlowPages, LayoutLine, LayoutSemanticRole, LayoutTolerance, PageKind, RenderRequest, hex_hash,
    paginate_with_cancellation,
};
use press_engine::{font, model::LayoutPage, resolved, screen};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeMap};

thread_local! {
    static BUFFER: RefCell<Vec<u8>> = RefCell::default();
    static SOURCES: RefCell<Vec<Vec<u8>>> = RefCell::default();
    static BOOK: RefCell<Option<Book>> = const { RefCell::new(None) };
}

// The caller owns the instance. No borrowed memory survives the next call.
#[unsafe(no_mangle)]
pub extern "C" fn reserve(len: usize) -> *mut u8 {
    BUFFER.with_borrow_mut(|bytes| {
        bytes.resize(len, 0);
        bytes.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn stage_font() {
    BUFFER.with_borrow_mut(|bytes| {
        SOURCES.with_borrow_mut(|fonts| fonts.push(std::mem::take(bytes)))
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn execute() -> *const u8 {
    BUFFER.with_borrow_mut(|bytes| {
        let reply = serde_json::from_slice(bytes)
            .map_err(|_| "Press could not read this edition.".to_owned())
            .and_then(process)
            .unwrap_or_else(|error| json!({"error":error}));
        *bytes = serde_json::to_vec(&reply).unwrap();
        bytes.as_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn length() -> usize {
    BUFFER.with_borrow(Vec::len)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Command {
    request: Option<RenderRequest>,
    chapter_id: Option<String>,
    // A single contiguous change in the active chapter, already projected
    // into the same block vocabulary as the original job.
    change: Option<Change>,
    page: Option<usize>,
    focus: Option<(String, usize)>,
}
#[derive(Deserialize)]
struct Change {
    start: usize,
    remove: usize,
    blocks: Vec<Value>,
}

struct Book {
    request: RenderRequest,
    _scope: font::FontScope,
    chapter_id: String,
    pages: Vec<LayoutPage>,
    first: usize,
    last: usize,
}

fn process(cmd: Command) -> Result<Value, String> {
    BOOK.with_borrow_mut(|slot| {
        let loading = cmd.request.is_some();
        if let Some(request) = cmd.request {
            *slot = None;
            PROSE.with_borrow_mut(|cache| cache.clear());
            let bytes = SOURCES.take();
            if request.protocol_version != 15 || bytes.len() != request.fonts.len() {
                return Err("The book and Press versions do not match.".into());
            }
            let mut sources = BTreeMap::new();
            for (face, data) in request.fonts.iter().zip(bytes) {
                if data.len() as u64 != face.byte_length
                    || hex_hash(&data) != face.sha256.to_ascii_lowercase()
                {
                    return Err("The book font has changed. Reopen Typeset.".into());
                }
                sources.insert(face.id.clone(), data);
            }
            let scope = font::configure_custom_fonts(&request.fonts, &sources)
                .map_err(|d| d.message.into_string())?;
            *slot = Some(Book {
                request,
                _scope: scope,
                chapter_id: cmd.chapter_id.ok_or("Missing chapter.")?,
                pages: vec![],
                first: 0,
                last: 0,
            });
        }
        let book = slot
            .as_mut()
            .ok_or("Reopen Typeset to load this chapter.")?;
        if loading || cmd.change.is_some() {
            let chapter = book.request.document["sections"]
                .as_array_mut()
                .ok_or("Missing book sections.")?
                .iter_mut()
                .filter_map(|section| section["chapters"].as_array_mut())
                .flatten()
                .find(|c| c["id"] == book.chapter_id)
                .ok_or("This chapter is outside the current book.")?;
            let blocks = chapter["blocks"]
                .as_array_mut()
                .ok_or("Missing chapter text.")?;
            if let Some(edit) = cmd.change {
                let end = edit
                    .start
                    .checked_add(edit.remove)
                    .filter(|end| *end <= blocks.len())
                    .ok_or("Chapter changed. Reopen Typeset.")?;
                blocks.splice(edit.start..end, edit.blocks);
            }
            PROSE.with_borrow_mut(|cache| {
                for entry in cache.values_mut() {
                    entry.used = false;
                }
            });
            let mut layout = paginate_with_cancellation(
                &book.request,
                None,
                LayoutTolerance::authoring_preview(),
            )
            .map_err(|error| {
                error
                    .diagnostics
                    .into_iter()
                    .next()
                    .map(|d| d.message.into_string())
                    .unwrap_or_else(|| "Press could not place this text.".into())
            })?;
            PROSE.with_borrow_mut(|cache| cache.retain(|_, entry| entry.used));
            if layout.pages.is_empty() || !layout.toc_converged {
                return Err("No stable pages yet. Continue editing in Manuscript.".into());
            }
            super::pad_print_interior(&book.request, &mut layout);
            // The chapter navigator excludes the front cover, but physical
            // page numbers and destinations include it just like a reading PDF.
            if book.request.profile == "generic-digital-pdf-v1" && book.request.cover.is_some() {
                layout.pages.insert(0, super::empty_body_page());
                super::offset_interior_references(&mut layout);
            }
            let mut map = layout
                .page_map
                .iter()
                .filter(|entry| entry.chapter_id == book.chapter_id);
            let start = map
                .next()
                .ok_or("Add text to this chapter before opening Typeset.")?;
            book.first = start
                .page_number
                .saturating_sub(1)
                .min(layout.pages.len() - 1);
            let last = map.next_back().unwrap_or(start);
            book.last = last
                .page_number
                .saturating_sub(1)
                .min(layout.pages.len() - 1);
            while layout.pages.get(book.last + 1).is_some_and(|p| {
                p.lines
                    .iter()
                    .any(|l| l.semantic_id.as_ref() == Some(&last.block_id))
            }) {
                book.last += 1;
            }
            book.pages = layout.pages;
        }
        book.view(cmd.page, cmd.focus)
    })
}

impl Book {
    fn view(&self, page: Option<usize>, focus: Option<(String, usize)>) -> Result<Value, String> {
        let mut index = page
            .unwrap_or(self.first)
            .clamp(self.first, self.last.max(self.first));
        if let Some((block, offset)) = focus {
            for i in self.first..=self.last {
                let mut found = false;
                for line in &self.pages[i].lines {
                    if line.semantic_id.as_ref() != Some(&block) {
                        continue;
                    }
                    index = i;
                    if line.source_end_utf16.is_some_and(|end| end >= offset) {
                        found = true;
                        break;
                    }
                }
                if found {
                    break;
                }
            }
        }
        let trim = &self.request.trim;
        let page = resolved::Page::resolve(
            self.pages[index].clone(),
            trim.width_inches * 72. + trim.bleed_inches * 72.,
            trim.height_inches * 72. + 2. * (trim.bleed_inches * 72.),
        )
        .map_err(|d| d.message.into_string())?;
        let matrices = page
            .layout()
            .images
            .iter()
            .map(|image| {
                let src = self
                    .request
                    .assets
                    .iter()
                    .find(|a| a.id == image.asset_id)
                    .ok_or("Image unavailable.")?;
                Ok(resolved::image_matrix(
                    image,
                    src.width_pixels.ok_or("Missing image width.")?,
                    src.height_pixels.ok_or("Missing image height.")?,
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(
            json!({"page":page,"paths":screen::paths([&page])?,"matrices":matrices,
            "number":index,"first":self.first,"last":self.last,"count":self.pages.len()}),
        )
    }
}

// The worker owns one immutable edition, font scope and set of styles. Reuse
// only the unnumbered output of the ordinary prose flow operation, before
// semantic ordering, running matter, contents and page labels are assigned.
// Restoring via FlowPages::push allocates fresh flow IDs on shifted pages.
thread_local! {
    static PROSE: RefCell<BTreeMap<(usize, String), Placement>> = const { RefCell::new(BTreeMap::new()) };
}

#[derive(PartialEq)]
struct FlowState {
    previous: Option<(f32, f32)>,
    has_content: bool,
    gap: f32,
}

struct Placement {
    block: Value,
    state: FlowState,
    first: usize,
    lines: Vec<LayoutLine>,
    added: Vec<LayoutPage>,
    used: bool,
}

pub(super) fn place_prose(
    pages: &mut FlowPages,
    chapter: usize,
    block: &Value,
    gap: f32,
    place: impl FnOnce(&mut FlowPages) -> usize,
) -> usize {
    let Some(page) = pages.last() else {
        return place(pages);
    };
    // Wrapped art and note plans change the measure or available height.
    // Leave them entirely to the full compositor.
    if page.kind != PageKind::Body
        || !page.images.is_empty()
        || !pages.plan.heights.is_empty()
        || !pages.plan.earliest_references.is_empty()
        || page.footnote_height != 0.0
        || block["type"] != "Paragraph"
        || !block["content"]
            .as_array()
            .is_some_and(|items| items.iter().all(|i| i["type"] == "Text"))
        || page
            .lines
            .iter()
            .any(|line| line.semantic_role == LayoutSemanticRole::Caption)
    {
        return place(pages);
    }
    let Some(id) = block["id"].as_str() else {
        return place(pages);
    };
    // Same inputs read by next_flow_baseline_with_gap and remaining_line_capacity.
    let state = FlowState {
        previous: page.lines.last().map(|line| (line.y, line.size)),
        has_content: page.lines.iter().any(|line| !line.artifact),
        gap,
    };
    let count = pages.len();
    let lines = page.lines.len();
    let key = (chapter, id.to_owned());
    PROSE.with_borrow_mut(|cache| {
        if let Some(entry) = cache.get_mut(&key)
            && entry.state == state
            && entry.block == *block
        {
            entry.used = true;
            pages[count - 1].lines.extend_from_slice(&entry.lines);
            pages.extend(entry.added.iter().cloned());
            return count + entry.first;
        }
        let first = place(pages);
        cache.insert(
            key,
            Placement {
                block: block.clone(),
                state,
                first: first - count,
                lines: pages[count - 1].lines[lines..].to_vec(),
                added: pages[count..].to_vec(),
                used: true,
            },
        );
        first
    })
}
