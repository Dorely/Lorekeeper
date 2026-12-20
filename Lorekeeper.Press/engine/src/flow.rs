//! Run measurement, line breaking and page flow shared by all callers.
use crate::font::measure_text;
use crate::model::*;
use hypher::{Lang, hyphenate};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use unicode_linebreak::linebreaks;
#[derive(Clone, Default)]
pub struct FootnotePlan {
    pub heights: HashMap<usize, f32>,
    pub earliest_references: HashMap<String, usize>,
    pub chunks: HashMap<usize, Vec<FootnoteChunk>>,
}

#[derive(Clone)]
pub struct FootnoteChunk {
    pub note_id: String,
    pub number: usize,
    pub reference_page: usize,
    pub offset: usize,
    pub units: Vec<FootnoteUnit>,
}

#[derive(Clone)]
pub struct FootnoteUnit {
    pub lines: Vec<LayoutLine>,
    pub images: Vec<LayoutImage>,
    pub shapes: Vec<LayoutShape>,
    pub height: f32,
}

/// Owns flow-page creation so every page receives its reserved note region.
#[derive(Default)]
pub struct FlowPages {
    pub cancelled: Option<Box<dyn Fn() -> bool>>,
    pub pages: Vec<LayoutPage>,
    pub next_flow_id: usize,
    pub plan: Arc<FootnotePlan>,
    pub footnotes: Vec<NumberedNote>,
}

impl FlowPages {
    pub fn push(&mut self, mut page: LayoutPage) {
        let index = self.next_flow_id;
        self.next_flow_id += 1;
        page.flow_page_id = Some(index);
        page.footnote_height = self.plan.heights.get(&index).copied().unwrap_or(0.0);
        self.pages.push(page);
    }

    pub fn extend(&mut self, pages: impl IntoIterator<Item = LayoutPage>) {
        for page in pages {
            self.push(page);
        }
    }
}

impl From<Vec<LayoutPage>> for FlowPages {
    fn from(pages: Vec<LayoutPage>) -> Self {
        let mut result = Self::default();
        result.extend(pages);
        result
    }
}

impl Deref for FlowPages {
    type Target = Vec<LayoutPage>;
    fn deref(&self) -> &Self::Target {
        &self.pages
    }
}

impl DerefMut for FlowPages {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.pages
    }
}

impl<'a> IntoIterator for &'a mut FlowPages {
    type Item = &'a mut LayoutPage;
    type IntoIter = std::slice::IterMut<'a, LayoutPage>;
    fn into_iter(self) -> Self::IntoIter {
        self.pages.iter_mut()
    }
}

impl<'a> IntoIterator for &'a FlowPages {
    type Item = &'a LayoutPage;
    type IntoIter = std::slice::Iter<'a, LayoutPage>;
    fn into_iter(self) -> Self::IntoIter {
        self.pages.iter()
    }
}

pub fn flow_spacer_line(trim: &PageGeometry, y: f32) -> LayoutLine {
    LayoutLine {
        text: String::new(),
        runs: Vec::new(),
        size: trim.body_font_size_points,
        x: trim.margin_inches * 72.0,
        y,
        baseline_offset_points: line_baseline_offset_points(
            trim.body_font_size_points,
            FontFace::SerifRegular,
            &[],
        ),
        word_spacing: 0.0,
        character_spacing: 0.0,
        rotation_degrees: 0.0,
        rotation_origin_x: None,
        rotation_origin_y: None,
        opacity: 1.0,
        light_text: false,
        fill_rgb: None,
        semantic_role: LayoutSemanticRole::Paragraph,
        artifact: true,
        language: None,
        reading_order: None,
        semantic_id: None,
        semantic_parent_id: None,
        source_start_utf16: None,
        source_end_utf16: None,
        link_page: None,
    }
}

/// Moves the flow cursor below every wrapped Figure band on the page, so content
/// that cannot share a band starts beneath the image, caption, and after-spacing.
pub fn clear_wrapped_figures(page: &mut LayoutPage, trim: &PageGeometry) {
    let Some(band_bottom) = page
        .images
        .iter()
        .filter_map(|image| image.wrap_band.map(|(_, bottom)| bottom))
        .reduce(f32::min)
    else {
        return;
    };
    // The next line's ascent stays above neither the band nor its caption.
    let size = trim.body_font_size_points;
    let spacer_y = band_bottom + size * trim.body_line_height.max(1.0) - size * 0.82;
    let cursor = page
        .lines
        .iter()
        .rev()
        .find(|line| line.semantic_role != LayoutSemanticRole::Caption)
        .map_or(f32::INFINITY, |line| line.y);
    if spacer_y < cursor {
        page.lines.push(flow_spacer_line(trim, spacer_y));
    }
}

pub fn wrap_layout_runs(
    text: &str,
    source_runs: &[LayoutRun],
    size: f32,
    available_width: f32,
) -> Vec<(String, Vec<LayoutRun>)> {
    wrap_layout_runs_with_breaks(text, source_runs, size, available_width)
        .into_iter()
        .map(|(line, runs, _)| (line, runs))
        .collect()
}

pub fn wrap_layout_runs_with_breaks(
    text: &str,
    source_runs: &[LayoutRun],
    size: f32,
    available_width: f32,
) -> Vec<(String, Vec<LayoutRun>, bool)> {
    wrap_interruptible(text, source_runs, size, available_width, &|| false)
}

fn wrap_interruptible(
    text: &str,
    source_runs: &[LayoutRun],
    size: f32,
    available_width: f32,
    cancelled: &dyn Fn() -> bool,
) -> Vec<(String, Vec<LayoutRun>, bool)> {
    let mut lines = Vec::new();
    let paragraph_count = text.split('\n').count();
    let mut paragraph_offset = 0usize;
    for (paragraph_index, paragraph) in text.split('\n').enumerate() {
        if paragraph.trim().is_empty() {
            lines.push((paragraph.to_owned(), paragraph_index + 1 < paragraph_count));
            paragraph_offset = paragraph_offset.saturating_add(paragraph.len() + 1);
            continue;
        }

        let maximum = paragraph.chars().count().max(4);
        let mut minimum = 4usize;
        let mut maximum_candidate = maximum;
        let mut fitted = wrap(paragraph, minimum);
        // Character averages are too conservative for the display fonts used by
        // Designed Pages. Find the widest Unicode-safe wrapping whose shaped
        // runs actually fit the authored frame instead.
        while minimum <= maximum_candidate {
            if cancelled() {
                return vec![];
            }
            let candidate_limit = minimum + (maximum_candidate - minimum) / 2;
            let candidate = wrap(paragraph, candidate_limit);
            let mut candidate_offset = paragraph_offset;
            let fits = candidate.iter().enumerate().all(|(i, line)| {
                if i.is_multiple_of(128) && cancelled() {
                    return false;
                }
                let runs = runs_for_line(text, source_runs, line, &mut candidate_offset);
                measured_run_width(&runs, size) <= available_width + 0.01
            });
            if fits {
                fitted = candidate;
                minimum = candidate_limit.saturating_add(1);
            } else {
                maximum_candidate = candidate_limit - 1;
            }
        }
        let fitted_count = fitted.len();
        lines.extend(fitted.into_iter().enumerate().map(|(line_index, line)| {
            (
                line,
                line_index + 1 == fitted_count && paragraph_index + 1 < paragraph_count,
            )
        }));
        paragraph_offset = paragraph_offset.saturating_add(paragraph.len() + 1);
    }

    let mut search_offset = 0;
    let runs = lines
        .iter()
        .map(|(line, _)| runs_for_line(text, source_runs, line, &mut search_offset))
        .collect::<Vec<_>>();
    lines
        .into_iter()
        .zip(runs)
        .map(|((line, ends_paragraph), runs)| (line, runs, ends_paragraph))
        .collect()
}

#[derive(Debug, Clone)]
pub struct BlockStyle {
    pub size: f32,
    pub line_height: f32,
    pub indent: f32,
    pub right_indent: f32,
    pub first_line_indent: f32,
    pub page_break_before: bool,
    pub keep_with_next: bool,
    pub alignment: String,
    pub face: FontFace,
    pub font_weight: u16,
    pub small_caps: bool,
    pub space_before: f32,
    pub space_after: f32,
    pub semantic_role: LayoutSemanticRole,
}

#[derive(Clone)]
pub struct NumberedNote {
    pub id: String,
    pub kind: String,
    pub number: usize,
    pub reference_block_id: String,
    pub reference_page: Option<usize>,
    pub content: Vec<Value>,
}

pub fn line_baseline_offset_points(size: f32, fallback_face: FontFace, runs: &[LayoutRun]) -> f32 {
    if runs.is_empty() {
        return crate::font::descent_points(fallback_face, size);
    }
    runs.iter().fold(0.0, |maximum, run| {
        let effective_size = size * run.size_scale;
        let effective_descent = crate::font::descent_points(run.face, effective_size)
            - effective_size * run.baseline_shift_em;
        maximum.max(effective_descent)
    })
}

pub fn append_styled_runs_with_gap(
    pages: &mut FlowPages,
    text: &str,
    source_runs: &[LayoutRun],
    trim: &PageGeometry,
    style: &BlockStyle,
    language: Option<&str>,
    previous_space_after: f32,
) -> usize {
    // An authored empty paragraph still has a baseline. The wrapper emits
    // one empty line for it, just as it does between two hard breaks.
    let default_x = trim.margin_inches * 72.0 + style.indent;
    let default_width =
        (trim.width_inches - 2.0 * trim.margin_inches) * 72.0 - style.indent - style.right_indent;
    let flow_region = match pages
        .last()
        .map(|page| active_float_region(page, trim, style, previous_space_after))
    {
        Some(FloatFlow::Beside(x, width, bottom)) => Some((x, width, bottom)),
        Some(FloatFlow::Blocked) => {
            if let Some(page) = pages.last_mut() {
                clear_wrapped_figures(page, trim);
            }
            None
        }
        Some(FloatFlow::Clear) | None => None,
    };
    let float_page = pages.len();
    let available_width = flow_region.map_or(default_width, |region| region.1);
    let flow_x = flow_region.map_or(default_x, |region| region.0);
    // A positive first-line indent shortens the opening line's measure; the
    // rest of the block keeps the full measure. Float-wrapped lines carry no
    // first-line indent, so their measure is the float region alone.
    let opening_indent = if flow_region.is_none() {
        style.first_line_indent.max(0.0)
    } else {
        0.0
    };
    let cancelled = || text.len() > 4096 && pages.cancelled.as_ref().is_some_and(|f| f());
    let wrap_layout_runs = |text: &str, runs: &[LayoutRun], size, width| {
        wrap_interruptible(text, runs, size, width, &cancelled)
            .into_iter()
            .map(|(t, r, _)| (t, r))
            .collect::<Vec<_>>()
    };
    let mut wrapped = wrap_layout_runs(
        text,
        source_runs,
        style.size,
        (available_width - opening_indent).max(0.0),
    );
    if opening_indent > 0.0 && wrapped.len() > 1 {
        let mut consumed = consumed_text_offset(text, 0, &wrapped[0].0);
        let tail = text.get(consumed..).unwrap_or("");
        let after_spaces = tail.trim_start_matches(' ');
        consumed += tail.len() - after_spaces.len();
        if after_spaces.starts_with('\n') {
            consumed += 1;
        }
        let remainder = text.get(consumed..).unwrap_or("");
        let remainder_runs = slice_layout_runs(source_runs, consumed);
        wrapped.truncate(1);
        wrapped.extend(wrap_layout_runs(
            remainder,
            &remainder_runs,
            style.size,
            available_width,
        ));
    }
    let mut float_line_count = 0usize;
    if let Some((_, _, float_bottom)) = flow_region {
        let baseline = pages.last().map_or(0.0, |page| {
            next_flow_baseline_with_gap(page, trim, style, true, previous_space_after)
        });
        let step = style.size * style.line_height.max(1.0);
        // A line returns to the full measure only once its ascent clears the band.
        let capacity = (((baseline + style.size * 0.82 - float_bottom) / step)
            .ceil()
            .max(0.0) as usize)
            .min(wrapped.len());
        if capacity < wrapped.len() {
            let mut consumed = 0usize;
            for (line, _) in wrapped.iter().take(capacity) {
                consumed = consumed_text_offset(text, consumed, line);
            }
            let remainder = text.get(consumed..).unwrap_or("").trim_start();
            let skipped = text
                .get(consumed..)
                .map_or(0, |tail| tail.len() - tail.trim_start().len());
            consumed += skipped;
            let remainder_runs = slice_layout_runs(source_runs, consumed);
            let mut full_width =
                wrap_layout_runs(remainder, &remainder_runs, style.size, default_width);
            wrapped.truncate(capacity);
            wrapped.append(&mut full_width);
        }
        float_line_count = capacity;
    }
    let (lines, wrapped_runs): (Vec<_>, Vec<_>) = wrapped.into_iter().unzip();
    let mut source = SourceCursor::new(text);
    place_lines(
        pages,
        trim,
        style,
        previous_space_after,
        lines.len(),
        |i| &wrapped_runs[i],
        |index, page_number| {
            let line = &lines[index];
            let line_runs = wrapped_runs[index].clone();
            let uses_float = index < float_line_count && page_number == float_page;
            let mut line_width = if uses_float {
                available_width
            } else {
                default_width
            };
            let mut line_x = if uses_float { flow_x } else { default_x };
            if index == 0 && !uses_float {
                line_x += style.first_line_indent;
                line_width = (line_width - style.first_line_indent.max(0.0)).max(0.0);
            }
            let estimated_width = measured_run_width(&line_runs, style.size);
            let spaces = line.chars().filter(|character| *character == ' ').count();
            let is_final_line = index + 1 == lines.len();
            let word_spacing = justified_word_spacing(
                style.alignment == "justify",
                is_final_line,
                false,
                spaces,
                estimated_width,
                line_width,
            );
            let alignment_offset = match style.alignment.as_str() {
                "center" => ((line_width - estimated_width) / 2.0).max(0.0),
                "right" => (line_width - estimated_width).max(0.0),
                _ => 0.0,
            };
            let baseline_offset_points =
                line_baseline_offset_points(style.size, style.face, &line_runs);
            let span = source.next_line(line);
            LayoutLine {
                text: line.clone(),
                runs: line_runs,
                size: style.size,
                x: line_x + alignment_offset,
                y: 0.0,
                baseline_offset_points,
                word_spacing,
                character_spacing: 0.0,
                rotation_degrees: 0.0,
                rotation_origin_x: None,
                rotation_origin_y: None,
                opacity: 1.0,
                light_text: false,
                fill_rgb: None,
                semantic_role: style.semantic_role,
                artifact: false,
                language: language.map(str::to_owned),
                reading_order: None,
                semantic_id: None,
                semantic_parent_id: None,
                source_start_utf16: span.map(|s| s.0),
                source_end_utf16: span.map(|s| s.1),
                link_page: None,
            }
        },
    )
}

/// Reuse the horizontal measurements of one unnumbered paragraph in an
/// unchanged font scope, style and measure. Never replay a float exclusion
/// at a new origin. Page breaks and baselines always use the current page.
pub fn place_measured_paragraph(
    pages: &mut FlowPages,
    trim: &PageGeometry,
    style: &BlockStyle,
    previous_space_after: f32,
    lines: &[LayoutLine],
) -> usize {
    place_lines(
        pages,
        trim,
        style,
        previous_space_after,
        lines.len(),
        |i| &lines[i].runs,
        |i, _| lines[i].clone(),
    )
}

fn place_lines<'a>(
    pages: &mut FlowPages,
    trim: &PageGeometry,
    style: &BlockStyle,
    previous_space_after: f32,
    count: usize,
    runs_at: impl Fn(usize) -> &'a [LayoutRun],
    mut measure: impl FnMut(usize, usize) -> LayoutLine,
) -> usize {
    let mut offset = 0;
    let mut first_page = None;
    if style.page_break_before
        && pages
            .last()
            .is_some_and(|page| page.kind == PageKind::Body && !page.lines.is_empty())
    {
        pages.push(empty_body_page());
    }
    if style.keep_with_next
        && pages.last().is_some_and(|page| {
            page.kind == PageKind::Body && remaining_line_capacity(page, trim, style) < 3
        })
    {
        pages.push(empty_body_page());
    }
    while offset < count {
        let gap_for_first = if offset == 0 {
            previous_space_after
        } else {
            0.0
        };
        let remaining_capacity = pages.last().map_or(0, |page| {
            if page.kind == PageKind::Body {
                remaining_line_capacity_with_gap(page, trim, style, gap_for_first)
            } else {
                0
            }
        });
        let remaining_lines = count - offset;
        if remaining_capacity == 0
            || (remaining_lines > remaining_capacity
                && remaining_capacity < trim.minimum_orphan_lines)
        {
            pages.push(empty_body_page());
        }
        let page_capacity = remaining_line_capacity_with_gap(
            pages.last().expect("body page"),
            trim,
            style,
            gap_for_first,
        );
        let mut take = remaining_lines.min(page_capacity);
        let following = remaining_lines - take;
        if following > 0 && following < trim.minimum_widow_lines {
            let move_to_next = trim.minimum_widow_lines - following;
            if take.saturating_sub(move_to_next) >= trim.minimum_orphan_lines {
                take -= move_to_next;
            } else {
                pages.push(empty_body_page());
                take = remaining_line_capacity_with_gap(
                    pages.last().expect("body page"),
                    trim,
                    style,
                    gap_for_first,
                )
                .min(remaining_lines);
            }
        }
        if let Some(permitted) = (offset..offset + take).position(|index| {
            runs_at(index)
                .iter()
                .filter_map(|run| run.note_reference_id.as_ref())
                .any(|id| {
                    pages
                        .plan
                        .earliest_references
                        .get(id)
                        .is_some_and(|earliest| *earliest >= pages.next_flow_id)
                })
        }) {
            if permitted < trim.minimum_orphan_lines {
                pages.push(empty_body_page());
                continue;
            }
            take = permitted;
        }
        let page_number = pages.len();
        let page = pages.last_mut().expect("body page");
        first_page.get_or_insert(page_number);
        for index in offset..offset + take {
            let mut line = measure(index, page_number);
            line.y = if index == 0 {
                next_flow_baseline_with_gap(page, trim, style, true, previous_space_after)
            } else {
                next_baseline(page, trim, style, false)
            };
            page.lines.push(line);
        }
        offset += take;
    }
    // Paragraph after-spacing is applied as baseline advance on the next block
    // via next_flow_baseline/space_before, not as a synthetic artifact line.

    first_page.unwrap_or_else(|| pages.len().max(1))
}

/// How the next flowing line relates to the latest wrapped Figure band it meets.
pub enum FloatFlow {
    /// No wrapped band shares the line's vertical extent.
    Clear,
    /// The line wraps beside the band at `(x, width)` until the band's bottom.
    Beside(f32, f32, f32),
    /// The band leaves this style no readable measure, so the line starts below it.
    Blocked,
}

/// The text measure `(x, width)` on a Figure's requested wrap side, or `None`
/// when that side, less any start indent, holds less than the minimum fraction
/// of the text measure. The rule is relative so the editor reaches the same
/// decision at its own line width.
pub fn float_text_measure(
    wrap: &str,
    image_x: f32,
    image_width: f32,
    trim: &PageGeometry,
    indent: f32,
    (gutter, minimum): (f32, f32),
) -> Option<(f32, f32)> {
    let margin = trim.margin_inches * 72.0;
    let available_width = trim.width_inches * 72.0 - margin * 2.0;
    let right = margin + available_width;
    let (x, side) = match wrap {
        "Start" => (margin + indent, image_x - margin - indent),
        "End" => (
            image_x + image_width + gutter,
            right - image_x - image_width,
        ),
        _ => return None,
    };
    // A small tolerance keeps exact boundary widths, such as a centered half-width
    // Figure, on the same side of the rule as the editor's arithmetic.
    let readable = side >= available_width * minimum - 0.01;
    (readable && side > gutter).then_some((x, side - gutter))
}

pub fn active_float_region(
    page: &LayoutPage,
    trim: &PageGeometry,
    style: &BlockStyle,
    previous_space_after: f32,
) -> FloatFlow {
    let baseline = next_flow_baseline_with_gap(page, trim, style, true, previous_space_after);
    let line_top = baseline + style.size * 0.82;
    let line_bottom = baseline - style.size * 0.30;
    page.images
        .iter()
        .rev()
        .find_map(|image| {
            let wrap = image.text_wrap.as_deref()?;
            let (band_top, band_bottom) = image.wrap_band?;
            if line_top <= band_bottom || line_bottom >= band_top {
                return None;
            }
            Some(
                float_text_measure(
                    wrap,
                    image.x,
                    image.width,
                    trim,
                    style.indent,
                    image.wrap_constraints,
                )
                .map_or(FloatFlow::Blocked, |(x, width)| {
                    FloatFlow::Beside(x, width, band_bottom)
                }),
            )
        })
        .unwrap_or(FloatFlow::Clear)
}

// Wrapping can trim boundary space and append a discretionary hyphen.
// Match only the next prefix so repeated words cannot move a mark.
fn source_span(tail: &str, line: &str) -> Option<(usize, usize)> {
    let trimmed = if tail.starts_with(line) {
        tail
    } else {
        tail.trim_start()
    };
    let skip = tail.len() - trimmed.len();
    let source = if trimmed.starts_with(line) {
        line
    } else {
        line.strip_suffix('-')?
    };
    trimmed
        .starts_with(source)
        .then_some((skip, skip + source.len()))
}

pub fn consumed_text_offset(full_text: &str, search_offset: usize, line: &str) -> usize {
    full_text
        .get(search_offset..)
        .and_then(|tail| source_span(tail, line))
        .map_or(search_offset, |(_, end)| search_offset + end)
}

pub fn slice_layout_runs(source_runs: &[LayoutRun], offset: usize) -> Vec<LayoutRun> {
    let mut cursor = 0usize;
    let mut output = Vec::new();
    for run in source_runs {
        let end = cursor + run.text.len();
        if end > offset {
            let start = offset.saturating_sub(cursor);
            if let Some(text) = run.text.get(start..) {
                output.push(LayoutRun {
                    text: text.to_owned(),
                    ..run.clone()
                });
            }
        }
        cursor = end;
    }
    output
}

pub fn next_flow_baseline(
    page: &LayoutPage,
    trim: &PageGeometry,
    style: &BlockStyle,
    first_block_line: bool,
) -> f32 {
    next_flow_baseline_with_gap(page, trim, style, first_block_line, 0.0)
}

pub fn next_flow_baseline_with_gap(
    page: &LayoutPage,
    trim: &PageGeometry,
    style: &BlockStyle,
    first_block_line: bool,
    previous_space_after: f32,
) -> f32 {
    let has_content = page
        .lines
        .iter()
        .any(|line| !line.artifact && line.semantic_role != LayoutSemanticRole::Caption);
    let gap = if first_block_line && has_content {
        previous_space_after.max(style.space_before)
    } else {
        0.0
    };
    let previous = page
        .lines
        .iter()
        .rev()
        .find(|line| line.semantic_role != LayoutSemanticRole::Caption);
    previous.map_or(
        trim.height_inches * 72.0 - trim.margin_inches * 72.0 - style.size * 0.82 - gap,
        |line| {
            let step = (line.size * style.line_height.max(1.0))
                .max(style.size * style.line_height.max(1.0));
            line.y - step - gap
        },
    )
}

pub fn next_baseline(
    page: &LayoutPage,
    trim: &PageGeometry,
    style: &BlockStyle,
    first_block_line: bool,
) -> f32 {
    next_flow_baseline(page, trim, style, first_block_line)
}

pub fn remaining_line_capacity(
    page: &LayoutPage,
    trim: &PageGeometry,
    style: &BlockStyle,
) -> usize {
    remaining_line_capacity_with_gap(page, trim, style, 0.0)
}

pub fn remaining_line_capacity_with_gap(
    page: &LayoutPage,
    trim: &PageGeometry,
    style: &BlockStyle,
    previous_space_after: f32,
) -> usize {
    let bottom = trim.margin_inches * 72.0 + page.footnote_height;
    let step = style.size * style.line_height.max(1.0);
    let first = next_flow_baseline_with_gap(page, trim, style, true, previous_space_after);
    if first - style.size * 0.30 < bottom {
        return 0;
    }
    (((first - style.size * 0.30 - bottom) / step).floor() as usize).saturating_add(1)
}

pub fn measured_run_width(runs: &[LayoutRun], size: f32) -> f32 {
    runs.iter()
        .map(|run| measure_text(run.face, &run.text, size * run.size_scale))
        .sum()
}

pub fn justified_word_spacing(
    is_justified: bool,
    is_final_line: bool,
    ends_paragraph: bool,
    whitespace_count: usize,
    measured_width: f32,
    available_width: f32,
) -> f32 {
    if is_justified
        && !is_final_line
        && !ends_paragraph
        && whitespace_count > 0
        && measured_width < available_width
    {
        (available_width - measured_width) / whitespace_count as f32
    } else {
        0.0
    }
}

pub fn clip_layout_runs_to_width(
    runs: &[LayoutRun],
    size: f32,
    character_spacing: f32,
    maximum_width: f32,
) -> (String, Vec<LayoutRun>) {
    let mut output = Vec::new();
    'runs: for source in runs {
        let mut clipped = source.clone();
        clipped.text.clear();
        for character in source.text.chars() {
            clipped.text.push(character);
            let character_count = output
                .iter()
                .map(|run: &LayoutRun| run.text.chars().count())
                .sum::<usize>()
                + clipped.text.chars().count();
            let width = measured_run_width(&output, size)
                + measure_text(clipped.face, &clipped.text, size * clipped.size_scale)
                + character_spacing * character_count.saturating_sub(1) as f32;
            if width > maximum_width + 0.01 {
                clipped.text.pop();
                if !clipped.text.is_empty() {
                    output.push(clipped);
                }
                break 'runs;
            }
        }
        if !clipped.text.is_empty() {
            output.push(clipped);
        }
    }
    let text = output.iter().map(|run| run.text.as_str()).collect();
    (text, output)
}

pub fn runs_for_line(
    full_text: &str,
    source_runs: &[LayoutRun],
    line: &str,
    search_offset: &mut usize,
) -> Vec<LayoutRun> {
    let Some((start, end)) = full_text
        .get(*search_offset..)
        .and_then(|tail| source_span(tail, line))
    else {
        return single_run(line, FontFace::SerifRegular);
    };
    let inserted_hyphen = end - start < line.len();
    let line_start = *search_offset + start;
    let line_end = *search_offset + end;
    // Consume a source break exactly once, just like SourceCursor. The
    // following line can begin with intentional, styled whitespace.
    *search_offset = line_end + usize::from(full_text.as_bytes().get(line_end) == Some(&b'\n'));
    let mut output = Vec::new();
    let mut run_start = 0;
    for run in source_runs {
        let run_end = run_start + run.text.len();
        let start = line_start.max(run_start);
        let end = line_end.min(run_end);
        if start < end
            && let Some(fragment) = run.text.get(start - run_start..end - run_start)
        {
            let mut fragment = fragment.to_owned();
            if inserted_hyphen && end == line_end {
                fragment.push('-');
            }
            output.push(LayoutRun {
                text: fragment,
                ..run.clone()
            });
        }
        run_start = run_end;
    }
    if output.is_empty() && !line.is_empty() {
        output.push(LayoutRun {
            note_reference_id: None,
            text: line.to_owned(),
            face: FontFace::SerifRegular,
            underline: false,
            strikethrough: false,
            baseline_shift_em: 0.0,
            size_scale: 1.0,
            language: None,
        });
    }
    output
}

pub fn empty_body_page() -> LayoutPage {
    LayoutPage {
        kind: PageKind::Body,
        flow_page_id: None,
        footnote_height: 0.0,
        width_points: None,
        height_points: None,
        lines: Vec::new(),
        images: Vec::new(),
        shapes: Vec::new(),
        paint_order: Vec::new(),
        barcode_modules: None,
        barcode_bounds: None,
        page_label: None,
        bookmark: None,
    }
}

pub fn single_run(text: &str, face: FontFace) -> Vec<LayoutRun> {
    (!text.is_empty())
        .then(|| LayoutRun {
            note_reference_id: None,
            text: text.to_owned(),
            face,
            underline: false,
            strikethrough: false,
            baseline_shift_em: 0.0,
            size_scale: 1.0,
            language: None,
        })
        .into_iter()
        .collect()
}

pub fn wrap(text: &str, limit: usize) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let opportunities: BTreeSet<usize> = linebreaks(text).map(|entry| entry.0).collect();
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let target = text[start..]
            .char_indices()
            .nth(limit)
            .map_or(text.len(), |(offset, _)| start + offset);
        let allowed = opportunities
            .range((start + 1)..=target)
            .next_back()
            .copied();
        let (end, line) = if let Some(end) = allowed {
            // Discard the separator at a soft wrap only. The author can
            // place a caret before, between and after actual edge spaces.
            let raw = &text[start..end];
            (
                end,
                if end == text.len() {
                    raw
                } else {
                    raw.trim_end()
                }
                .to_owned(),
            )
        } else {
            let natural_end = opportunities
                .range((target + 1)..)
                .next()
                .copied()
                .unwrap_or(text.len());
            let word = text[start..natural_end].trim_end();
            let syllables = hyphenate(word, Lang::English).collect::<Vec<_>>();
            let mut prefix = String::new();
            for syllable in syllables.iter().take(syllables.len().saturating_sub(1)) {
                if prefix.chars().count() + syllable.chars().count() + 1 > limit {
                    break;
                }
                prefix.push_str(syllable);
            }
            if prefix.is_empty() {
                (target, text[start..target].trim_end().to_owned())
            } else {
                (start + prefix.len(), format!("{prefix}-"))
            }
        };
        if !line.is_empty() {
            lines.push(line);
        }
        start = end;
        while start < text.len() && text.as_bytes()[start].is_ascii_whitespace() {
            start += 1;
        }
    }
    lines
}

/// Consume in source order. Never search forward for a later equal phrase.
/// Synthetic hyphens occupy no source units. Literal hyphens belong to the line.
pub struct SourceCursor<'a> {
    tail: &'a str,
    offset: usize,
}
impl<'a> SourceCursor<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            tail: text,
            offset: 0,
        }
    }
    pub fn next_line(&mut self, line: &str) -> Option<(usize, usize)> {
        let (from, to) = source_span(self.tail, line)?;
        self.offset += self.tail[..from].encode_utf16().count();
        let start = self.offset;
        self.offset += self.tail[from..to].encode_utf16().count();
        self.tail = &self.tail[to..];
        let end = self.offset;
        if let Some(rest) = self.tail.strip_prefix('\n') {
            self.offset += 1;
            self.tail = rest;
        }
        Some((start, end))
    }
}

#[test]
fn cluster_offsets_consume_only_adjacent_source_text() {
    let mut c = SourceCursor::new("a- a- \u{1f4d6} office\n\nagain");
    assert_eq!(c.next_line("again"), None);
    assert_eq!(c.next_line("a-"), Some((0, 2)));
    assert_eq!(c.next_line("a-"), Some((3, 5)));
    assert_eq!(c.next_line("\u{1f4d6} of-"), Some((6, 11)));
    assert_eq!(c.next_line("fice"), Some((11, 15)));
    assert_eq!(c.next_line(""), Some((16, 16)));
    assert_eq!(c.next_line("again"), Some((17, 22)));
}
