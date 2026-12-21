//! One book per dedicated Web Worker. No filesystem, publication or inspection.
use super::{
    Diagnostic, FlowPages, LayoutLine, LayoutTolerance, PageMapEntry, RenderRequest, hex_hash,
    paginate_with_cancellation,
};
use press_engine::{
    flow::{BlockStyle, place_measured_paragraph},
    font,
    model::{LayoutPage, PageGeometry},
    resolved, screen,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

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
            .and_then(process);
        bytes.clear();
        match reply {
            Ok(sheet) => serde_json::to_writer(&mut *bytes, &sheet),
            Err(error) => serde_json::to_writer(&mut *bytes, &json!({"error":error})),
        }
        .expect("writing to memory");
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
    empty_block_id: Option<String>,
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
    outlines: screen::PathStream,
    chapter_id: String,
    pages: Vec<LayoutPage>,
    first: usize,
    last: usize,
}

// Serialize the page directly, without building a JSON tree for every
// coordinate of every glyph on every keystroke.
#[derive(Serialize)]
struct Sheet {
    page: resolved::Page,
    monochrome: bool,
    paths: BTreeMap<String, String>,
    matrices: Vec<[f32; 6]>,
    number: usize,
    first: usize,
    last: usize,
    count: usize,
}

fn process(cmd: Command) -> Result<Sheet, String> {
    BOOK.with_borrow_mut(|slot| {
        let loading = cmd.request.is_some();
        if let Some(request) = cmd.request {
            *slot = None;
            REUSE.set(Reuse::default());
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
                outlines: screen::PathStream::default(),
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
            let (chapter_index, chapter) = book.request.document["sections"]
                .as_array_mut()
                .ok_or("Missing book sections.")?
                .iter_mut()
                .filter_map(|section| section["chapters"].as_array_mut())
                .flatten()
                .enumerate()
                .find(|(_, c)| c["id"] == book.chapter_id)
                .ok_or("This chapter is outside the current book.")?;
            let ordinal = chapter_index + 1;
            if loading {
                REUSE.with_borrow_mut(|cache| cache.editing = ordinal);
            }
            let blocks = chapter["blocks"]
                .as_array_mut()
                .ok_or("Missing chapter text.")?;
            // An untouched empty manuscript has no block on disk. Its editor
            // already has one paragraph. Project it only into this session.
            if loading
                && blocks.is_empty()
                && let Some(id) = cmd.empty_block_id
            {
                blocks.push(json!({"id":id,"type":"Paragraph","styleRole":"body","content":[]}));
            }
            if let Some(edit) = cmd.change {
                let end = edit
                    .start
                    .checked_add(edit.remove)
                    .filter(|end| *end <= blocks.len())
                    .ok_or("Chapter changed. Reopen Typeset.")?;
                // Keep one slot per input block. A single replacement can rewrap
                // in place, but must vacate its old slot even when rewrap fails.
                let rewrap = cmd.page.filter(|_| {
                    edit.remove == 1
                        && edit.blocks.len() == 1
                        && blocks[edit.start]["id"] == edit.blocks[0]["id"]
                });
                if rewrap.is_none() {
                    REUSE.with_borrow_mut(|cache| {
                        if let Some(slots) = cache.prose.get_mut(&ordinal) {
                            slots.resize_with(blocks.len(), Default::default);
                            slots.splice(
                                edit.start..end,
                                std::iter::repeat_with(|| None).take(edit.blocks.len()),
                            );
                        }
                    });
                }
                blocks.splice(edit.start..end, edit.blocks);
                if let Some(page) = rewrap {
                    let changed = blocks[edit.start].clone();
                    if book.update_paragraph(ordinal, edit.start, page, changed) {
                        return book.view(Some(page), cmd.focus);
                    }
                }
            }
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
    // Rewrap with the real compositor. A paragraph may cross pages, but
    // every line must still occupy its previous vertical slot. Otherwise
    // let full pagination handle widows, orphans and all later content.
    fn update_paragraph(
        &mut self,
        chapter: usize,
        position: usize,
        index: usize,
        block: Value,
    ) -> bool {
        REUSE.with_borrow_mut(|cache| {
            let Some(slot) = cache
                .prose
                .get_mut(&chapter)
                .and_then(|slots| slots.get_mut(position))
            else {
                return false;
            };
            let Some(mut entry) = slot.take() else {
                return false;
            };
            if !(self.first..=self.last).contains(&index)
                || block["type"] != "Paragraph"
                || block["styleRole"] != "body"
                || !super::is_prose(&block)
            {
                return false;
            }
            let Some(id) = block["id"].as_str() else {
                return false;
            };
            if entry.settings.each_ref() != rewrap_settings(&block) {
                return false;
            }
            // Look only at contiguous leaves of the active chapter. Running
            // matter and labels are outside the paragraph's measurements.
            let contains = |i: usize| {
                self.pages.get(i).is_some_and(|page| {
                    page.lines
                        .iter()
                        .any(|line| line.semantic_id.as_deref() == Some(id))
                })
            };
            if !contains(index) {
                return false;
            }
            let (mut first, mut last) = (index, index);
            while first > self.first && contains(first - 1) {
                first -= 1;
            }
            while last < self.last && contains(last + 1) {
                last += 1;
            }
            let leaves = &mut self.pages[first..=last];
            if leaves
                .iter()
                .any(|p| !p.images.is_empty() || !p.shapes.is_empty())
            {
                return false;
            }
            let current = leaves
                .iter_mut()
                .flat_map(|p| &mut p.lines)
                .filter(|line| line.semantic_id.as_deref() == Some(id))
                .collect::<Vec<_>>();
            if current.len() != entry.lines.len()
                || current.iter().zip(&entry.lines).any(|(line, measured)| {
                    line.source_start_utf16 != measured.source_start_utf16
                        || line.source_end_utf16 != measured.source_end_utf16
                })
            {
                return false;
            }
            let document = &self.request.document;
            let trim = &self.request.trim;
            let Some(_sheet) = super::typography::enter(document, trim) else {
                return false;
            };
            let style = super::block_style(document, &block, trim);
            let text = super::display_block_text(&block);
            let runs = super::display_block_runs(document, &block, &style, &text);
            let mut measured = FlowPages::default();
            super::append_styled_runs_with_gap(
                &mut measured,
                &text,
                &runs,
                trim,
                &style,
                block["language"].as_str(),
                0.,
            );
            // A wrap can force repagination. Let it reuse the new lines.
            entry.style = style;
            entry.lines = measured
                .pages
                .into_iter()
                .flat_map(|page| page.lines)
                .collect();
            let entry = slot.insert(entry);
            if entry.lines.len() != current.len()
                || entry.lines.iter().zip(current.iter()).any(|(new, old)| {
                    new.size != old.size || new.baseline_offset_points != old.baseline_offset_points
                })
            {
                return false;
            }
            for (line, new) in current.into_iter().zip(&entry.lines) {
                line.text.clone_from(&new.text);
                line.runs.clone_from(&new.runs);
                line.x = new.x;
                line.word_spacing = new.word_spacing;
                line.source_start_utf16 = new.source_start_utf16;
                line.source_end_utf16 = new.source_end_utf16;
            }
            true
        })
    }

    fn view(
        &mut self,
        page: Option<usize>,
        focus: Option<(String, usize)>,
    ) -> Result<Sheet, String> {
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
        let page = super::resolve_leaf(self.pages[index].clone(), index, &self.request.trim)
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
        Ok(Sheet {
            monochrome: self.request.monochrome_interior(),
            paths: self.outlines.additional([&page])?,
            page,
            matrices,
            number: index,
            first: self.first,
            last: self.last,
            count: self.pages.len(),
        })
    }
}

// A worker opens one immutable book and accepts splices in one chapter only.
// Keep independent, unedited chapters before running heads, folios, contents
// expansion and physical sheet offsets. Those still belong to the book pass.
thread_local! {
    static REUSE: RefCell<Reuse> = RefCell::default();
}

#[derive(Default)]
struct Reuse {
    editing: usize,
    // Box measurements so a leading edit shifts only pointers.
    prose: BTreeMap<usize, Vec<Option<Box<Measurement>>>>,
    chapters: BTreeMap<usize, FixedChapter>,
    contents: Vec<Contents>,
}

struct FixedChapter {
    pages: Vec<LayoutPage>,
    entries: Vec<PageMapEntry>,
    features: BTreeSet<String>,
    first_page: usize,
    previous_order: i32,
}

struct Contents {
    entries: Vec<(String, usize)>,
    body_start: usize,
    pages: Vec<LayoutPage>,
}

// One worker owns an immutable stylesheet, font scope and trim. Cache the
// resolved style and measured lines before semantic ordering, footnotes,
// headers and labels. A vertical shift needs placement but no new shaping.
struct Measurement {
    settings: [Value; 4],
    style: BlockStyle,
    lines: Vec<LayoutLine>,
}

// Only the in-place body paragraph path needs to compare presentation.
// Keep these fields without retaining a second copy of the inline content.
fn rewrap_settings(block: &Value) -> [&Value; 4] {
    ["type", "styleRole", "language", "paragraphPresentation"].map(|key| &block[key])
}

pub(super) fn place_prose(
    pages: &mut FlowPages,
    chapter: usize,
    position: usize,
    block: &Value,
    trim: &PageGeometry,
    previous_space_after: f32,
    place: impl FnOnce(&mut FlowPages) -> (usize, BlockStyle),
) -> (usize, BlockStyle) {
    REUSE.with_borrow_mut(|cache| {
        let slots = cache.prose.entry(chapter).or_default();
        if slots.len() <= position {
            slots.resize_with(position + 1, Default::default);
        }
        let slot = &mut slots[position];
        // Image wrapping depends on earlier blocks. Numbered atoms can
        // acquire new content from the book, so never cache those either.
        if pages.last().is_some_and(|page| !page.images.is_empty()) {
            *slot = None;
            return place(pages);
        }
        // Only the active chapter can change. Its source and measurement
        // slots receive the same splice, including replacements with reused IDs.
        if let Some(entry) = slot {
            let gap = super::paragraph_gap(pages, &entry.style, previous_space_after);
            let first = place_measured_paragraph(pages, trim, &entry.style, gap, &entry.lines);
            return (first, entry.style.clone());
        }
        if !block["id"].is_string() || !super::is_prose(block) {
            return place(pages);
        }
        let count = pages.len();
        let old_lines = pages.last().map_or(0, |page| page.lines.len());
        let (first, style) = place(pages);
        let lines = pages[count.saturating_sub(1)..]
            .iter()
            .flat_map(|page| &page.lines)
            .skip(old_lines)
            .cloned()
            .collect();
        *slot = Some(Box::new(Measurement {
            settings: rewrap_settings(block).map(Value::clone),
            style: style.clone(),
            lines,
        }));
        (first, style)
    })
}

pub(super) fn remember(
    ordinal: usize,
    source: &[Value],
    pages: &FlowPages,
    start: usize,
    map: &[PageMapEntry],
    previous_order: i32,
) {
    REUSE.with_borrow_mut(|cache| {
        if cache.editing == ordinal
            || cache.chapters.contains_key(&ordinal)
            || !pages.plan.heights.is_empty()
            || map.len() != source.len()
        {
            return;
        }
        let mut features = BTreeSet::new();
        for block in source {
            super::record_block_features(
                block,
                block["type"].as_str().unwrap_or_default(),
                &mut features,
            );
        }
        // Keep a single copy of these lines. Individual measurements are
        // useful only for chapters which might need to be placed again.
        cache.prose.remove(&ordinal);
        cache.chapters.insert(
            ordinal,
            FixedChapter {
                pages: pages[start..].to_vec(),
                entries: map.to_vec(),
                features,
                first_page: start + 1,
                previous_order,
            },
        );
    });
}

// Only prose with a chapter heading starts on a known fresh leaf and
// has one map entry per block. Never replay across footnote reservations.
pub(super) fn replay(
    ordinal: usize,
    pages: &mut FlowPages,
    map: &mut Vec<PageMapEntry>,
    order: &mut i32,
    features: &mut BTreeSet<String>,
) -> bool {
    REUSE.with_borrow(|cache| {
        let Some(chapter) = cache.chapters.get(&ordinal) else {
            return false;
        };
        let mut range = pages.next_flow_id..pages.next_flow_id + chapter.pages.len();
        if !pages.plan.heights.is_empty() && range.any(|id| pages.plan.heights.contains_key(&id)) {
            return false;
        }
        let first = pages.len() + 1;
        let shift = (*order - chapter.previous_order) * super::BLOCK_ORDER_STRIDE;
        for mut page in chapter.pages.iter().cloned() {
            if shift != 0 {
                for line in &mut page.lines {
                    if let Some(value) = &mut line.reading_order {
                        *value += shift;
                    }
                }
            }
            pages.push(page);
        }
        map.extend(chapter.entries.iter().cloned().map(|mut entry| {
            entry.page_number = first + (entry.page_number - chapter.first_page);
            entry
        }));
        *order += chapter.entries.len() as i32;
        features.extend(chapter.features.iter().cloned());
        true
    })
}

pub(super) fn contents(
    entries: &[(String, usize)],
    body_start: usize,
    compose: impl FnOnce() -> Result<(Vec<LayoutPage>, bool), Diagnostic>,
) -> Result<(Vec<LayoutPage>, bool), Diagnostic> {
    REUSE.with_borrow_mut(|cache| {
        if let Some(index) = cache
            .contents
            .iter()
            .position(|toc| toc.body_start == body_start && toc.entries == entries)
        {
            cache.contents.swap(0, index);
            let toc = &cache.contents[0];
            return Ok((toc.pages.clone(), true));
        }
        let (pages, converged) = compose()?;
        if converged {
            // Keep the current and previous configurations for edits
            // that move the following chapters back and forth by a leaf.
            cache.contents.truncate(1);
            cache.contents.insert(
                0,
                Contents {
                    entries: entries.to_vec(),
                    body_start,
                    pages: pages.clone(),
                },
            );
        }
        Ok((pages, converged))
    })
}
