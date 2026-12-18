use std::collections::BTreeMap;
use std::{cell::RefCell, rc::Rc, sync::Arc};

use harfrust::{FontRef, ShapeOptions, ShaperData, UnicodeBuffer};
use skrifa::{
    FontRef as OutlineFontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
};
use subsetter::GlyphRemapper;

use crate::model::{Diagnostic, FontDeclaration, FontFace, LayoutPage};

pub const BODY_FONT: &[u8] = include_bytes!("../assets/fonts/lora/Lora-Regular.ttf");
const LORA_ITALIC: &[u8] = include_bytes!("../assets/fonts/lora/Lora-Italic.ttf");
const LORA_BOLD: &[u8] = include_bytes!("../assets/fonts/lora/Lora-Bold.ttf");
const LORA_BOLD_ITALIC: &[u8] = include_bytes!("../assets/fonts/lora/Lora-BoldItalic.ttf");
const NUNITO_REGULAR: &[u8] = include_bytes!("../assets/fonts/nunito/Nunito-Regular.ttf");
pub const HEADING_FONT: &[u8] = include_bytes!("../assets/fonts/nunito/Nunito-Bold.ttf");
const NUNITO_ITALIC: &[u8] = include_bytes!("../assets/fonts/nunito/Nunito-Italic.ttf");
const NUNITO_BOLD_ITALIC: &[u8] = include_bytes!("../assets/fonts/nunito/Nunito-BoldItalic.ttf");
pub const MONO_FONT: &[u8] = include_bytes!("../assets/fonts/roboto-mono/RobotoMono-Regular.ttf");
const MONO_ITALIC: &[u8] = include_bytes!("../assets/fonts/roboto-mono/RobotoMono-Italic.ttf");
const MONO_BOLD: &[u8] = include_bytes!("../assets/fonts/roboto-mono/RobotoMono-Bold.ttf");
const MONO_BOLD_ITALIC: &[u8] =
    include_bytes!("../assets/fonts/roboto-mono/RobotoMono-BoldItalic.ttf");

#[derive(Debug, Clone)]
pub struct EmbeddedFont {
    pub face: FontFace,
    pub postscript_name: String,
    pub open_type: bool,
    pub bytes: Vec<u8>,
    pub character_ids: BTreeMap<char, u16>,
    pub unicode_sequences: BTreeMap<u16, Vec<char>>,
    pub widths: BTreeMap<u16, f32>,
    glyph_ids: BTreeMap<u16, u16>,
    source: FontBytes,
    units_per_em: f32,
}

#[derive(Debug, Clone)]
struct CustomFont {
    family_key: String,
    weight: u16,
    italic: bool,
    source: FontBytes,
    postscript_name: String,
    open_type: bool,
}

#[derive(Debug, Clone)]
enum FontBytes {
    Bundled(&'static [u8]),
    Supplied(Arc<[u8]>),
}
impl std::ops::Deref for FontBytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Self::Bundled(data) => data,
            Self::Supplied(data) => data,
        }
    }
}

// Synchronous shaping callbacks share a stack on this thread. A scope is
// deliberately !Send and its buffers survive only while a job uses them.
thread_local! {
    static CUSTOM_FONTS: RefCell<Rc<Vec<CustomFont>>> = RefCell::default();
}

fn custom_fonts() -> Rc<Vec<CustomFont>> {
    CUSTOM_FONTS.with_borrow(Rc::clone)
}

#[must_use]
pub struct FontScope(Rc<Vec<CustomFont>>);
impl Drop for FontScope {
    fn drop(&mut self) {
        CUSTOM_FONTS.set(Rc::clone(&self.0));
    }
}

pub fn validate_font_embedding(
    font: &crate::model::FontDeclaration,
    bytes: &[u8],
) -> Result<(), Diagnostic> {
    if bytes.len() < 12 || !matches!(&bytes[..4], b"\0\x01\0\0" | b"OTTO") {
        return Err(Diagnostic::error(
            "PRESS_FONT_INVALID",
            format!("Font '{}' is not a supported OpenType font.", font.id),
        ));
    }
    let table_count = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
    let os2 = (0..table_count).find_map(|index| {
        let start = 12 + index * 16;
        if bytes.get(start..start + 4)? != b"OS/2" {
            return None;
        }
        let offset =
            u32::from_be_bytes(bytes.get(start + 8..start + 12)?.try_into().ok()?) as usize;
        let length =
            u32::from_be_bytes(bytes.get(start + 12..start + 16)?.try_into().ok()?) as usize;
        bytes.get(offset..offset.checked_add(length)?)
    });
    let Some(os2) = os2 else {
        return Err(Diagnostic::error(
            "PRESS_FONT_EMBEDDING_UNKNOWN",
            format!("Font '{}' does not declare embedding permissions.", font.id),
        ));
    };
    let fs_type = os2
        .get(8..10)
        .map(|value| u16::from_be_bytes([value[0], value[1]]))
        .unwrap_or(0x0002);
    if fs_type & (0x0002 | 0x0100 | 0x0200) != 0 {
        return Err(Diagnostic::error(
            "PRESS_FONT_EMBEDDING_RESTRICTED",
            format!(
                "Font '{}' prohibits embedding, subsetting, or outline use.",
                font.id
            ),
        ));
    }
    Ok(())
}

pub fn configure_custom_fonts(
    declarations: &[FontDeclaration],
    sources: &BTreeMap<String, Vec<u8>>,
) -> Result<FontScope, Diagnostic> {
    let mut configured = Vec::with_capacity(declarations.len());
    for declaration in declarations {
        let bytes = sources.get(&declaration.id).ok_or_else(|| {
            Diagnostic::error(
                "PRESS_FONT_MISSING",
                format!("Declared font '{}' was not staged.", declaration.id),
            )
        })?;
        FontRef::new(bytes)
            .map_err(|_| Diagnostic::error("PRESS_FONT_INVALID", "Invalid OpenType data."))?;
        let safe_family = declaration
            .family_key
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() {
                    character
                } else {
                    '-'
                }
            })
            .collect::<String>();
        let style = if declaration.italic {
            "Italic"
        } else {
            "Roman"
        };
        let name = format!(
            "LorekeeperCustom-{safe_family}-{}-{style}",
            declaration.weight
        );

        configured.push(CustomFont {
            family_key: declaration.family_key.clone(),
            weight: declaration.weight,
            italic: declaration.italic,
            source: FontBytes::Supplied(Arc::from(bytes.as_slice())),
            postscript_name: name,
            open_type: declaration.media_type == "font/otf",
        });
    }
    Ok(FontScope(CUSTOM_FONTS.replace(Rc::new(configured))))
}

pub fn custom_family(value: &str) -> Option<u16> {
    custom_fonts()
        .iter()
        .position(|font| font.family_key.eq_ignore_ascii_case(value))
        .map(|index| index as u16)
}

pub fn custom_face(index: u16, weight: u16, italic: bool) -> FontFace {
    let fonts = custom_fonts();
    let Some(base) = fonts.get(index as usize) else {
        return FontFace::SerifRegular;
    };
    fonts
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate.family_key.eq_ignore_ascii_case(&base.family_key))
        .min_by_key(|(_, candidate)| {
            (
                candidate.italic != italic,
                candidate.weight.abs_diff(weight),
                candidate.weight,
            )
        })
        .map_or(FontFace::Custom(index), |(candidate, _)| {
            FontFace::Custom(candidate as u16)
        })
}

pub fn is_italic(face: FontFace) -> bool {
    match face {
        FontFace::SerifItalic
        | FontFace::SerifBoldItalic
        | FontFace::SansItalic
        | FontFace::SansBoldItalic
        | FontFace::MonoItalic
        | FontFace::MonoBoldItalic => true,
        FontFace::Custom(index) => custom_fonts()
            .get(index as usize)
            .is_some_and(|font| font.italic),
        _ => false,
    }
}

pub fn is_bold(face: FontFace) -> bool {
    match face {
        FontFace::SerifBold
        | FontFace::SerifBoldItalic
        | FontFace::SansBold
        | FontFace::SansBoldItalic
        | FontFace::MonoBold
        | FontFace::MonoBoldItalic => true,
        FontFace::Custom(index) => custom_fonts()
            .get(index as usize)
            .is_some_and(|font| font.weight >= 600),
        _ => false,
    }
}

/// Returns the positive distance from a face's baseline to its descender edge.
/// The result is already scaled to the requested point size.
pub fn descent_points(face: FontFace, size: f32) -> f32 {
    let source = font_source(face);
    let Ok(font) = OutlineFontRef::new(&source) else {
        return size * 0.2;
    };
    (-font
        .metrics(Size::new(size), LocationRef::default())
        .descent)
        .max(0.0)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionedGlyph {
    pub cid: u16,
    pub cluster: usize,
    pub x_advance: f32,
    pub y_advance: f32,
    pub x_offset: f32,
    pub y_offset: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct OutlineEdge {
    pub start: [f32; 2],
    pub end: [f32; 2],
}

struct EdgePen {
    edges: Vec<OutlineEdge>,
    first: Option<[f32; 2]>,
    current: Option<[f32; 2]>,
    offset: [f32; 2],
}

impl EdgePen {
    fn new(offset: [f32; 2]) -> Self {
        Self {
            edges: Vec::new(),
            first: None,
            current: None,
            offset,
        }
    }

    fn point(&self, x: f32, y: f32) -> [f32; 2] {
        [x + self.offset[0], y + self.offset[1]]
    }

    fn add_edge(&mut self, end: [f32; 2]) {
        if let Some(start) = self.current {
            self.edges.push(OutlineEdge { start, end });
        }
        self.current = Some(end);
    }
}

impl OutlinePen for EdgePen {
    fn move_to(&mut self, x: f32, y: f32) {
        let point = self.point(x, y);
        self.first = Some(point);
        self.current = Some(point);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add_edge(self.point(x, y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let Some(start) = self.current else {
            return;
        };
        let control = self.point(cx, cy);
        let end = self.point(x, y);
        for step in 1..=8 {
            let t = step as f32 / 8.0;
            let inverse = 1.0 - t;
            self.add_edge([
                inverse * inverse * start[0] + 2.0 * inverse * t * control[0] + t * t * end[0],
                inverse * inverse * start[1] + 2.0 * inverse * t * control[1] + t * t * end[1],
            ]);
        }
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let Some(start) = self.current else {
            return;
        };
        let control0 = self.point(cx0, cy0);
        let control1 = self.point(cx1, cy1);
        let end = self.point(x, y);
        for step in 1..=12 {
            let t = step as f32 / 12.0;
            let inverse = 1.0 - t;
            self.add_edge([
                inverse.powi(3) * start[0]
                    + 3.0 * inverse * inverse * t * control0[0]
                    + 3.0 * inverse * t * t * control1[0]
                    + t.powi(3) * end[0],
                inverse.powi(3) * start[1]
                    + 3.0 * inverse * inverse * t * control0[1]
                    + 3.0 * inverse * t * t * control1[1]
                    + t.powi(3) * end[1],
            ]);
        }
    }

    fn close(&mut self) {
        if let Some(first) = self.first {
            self.add_edge(first);
        }
        self.first = None;
        self.current = None;
    }
}

impl EmbeddedFont {
    pub fn encode(&self, text: &str) -> Vec<u8> {
        let font = FontRef::new(&self.source).expect("bundled font was validated");
        let data = ShaperData::new(&font);
        let shaper = data.shaper(&font).build();
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        let shaped = shaper.shape(buffer, ShapeOptions::default());
        let mut output = Vec::with_capacity(shaped.glyph_infos().len() * 2);
        for info in shaped.glyph_infos() {
            let cid = self
                .glyph_ids
                .get(&(info.glyph_id as u16))
                .copied()
                .unwrap_or(0);
            output.extend_from_slice(&cid.to_be_bytes());
        }
        output
    }

    pub fn advance_width(&self, text: &str, size: f32) -> f32 {
        let font = FontRef::new(&self.source).expect("bundled font was validated");
        let data = ShaperData::new(&font);
        let shaper = data.shaper(&font).build();
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        let shaped = shaper.shape(buffer, ShapeOptions::default());
        shaped
            .glyph_positions()
            .iter()
            .map(|position| position.x_advance as f32 * size / self.units_per_em)
            .sum()
    }

    pub fn shape(&self, text: &str, size: f32) -> Vec<PositionedGlyph> {
        let font = FontRef::new(&self.source).expect("bundled font was validated");
        let data = ShaperData::new(&font);
        let shaper = data.shaper(&font).build();
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        let shaped = shaper.shape(buffer, ShapeOptions::default());
        shaped
            .glyph_infos()
            .iter()
            .zip(shaped.glyph_positions())
            .map(|(info, position)| {
                let scale = size / self.units_per_em;
                PositionedGlyph {
                    cid: self
                        .glyph_ids
                        .get(&(info.glyph_id as u16))
                        .copied()
                        .unwrap_or(0),
                    cluster: info.cluster as usize,
                    x_advance: position.x_advance as f32 * scale,
                    y_advance: position.y_advance as f32 * scale,
                    x_offset: position.x_offset as f32 * scale,
                    y_offset: position.y_offset as f32 * scale,
                }
            })
            .collect()
    }

    pub fn cid(&self, id: u16) -> Result<u16, Diagnostic> {
        self.glyph_ids.get(&id).copied().ok_or_else(|| {
            Diagnostic::error(
                "PRESS_FONT_SUBSET_FAILED",
                "Resolved glyph missing from subset.",
            )
        })
    }

    pub fn outline_edges(
        &self,
        run: &crate::resolved::Run,
    ) -> Result<Vec<OutlineEdge>, Diagnostic> {
        let outline_font = OutlineFontRef::new(&self.source).map_err(|_| {
            Diagnostic::error(
                "PRESS_FONT_INVALID",
                "A font outline could not be read for opacity flattening.",
            )
        })?;
        let outlines = outline_font.outline_glyphs();
        let mut edges = Vec::new();
        for item in &run.glyphs {
            if let Some(glyph) = outlines.get(GlyphId::new(u32::from(item.id))) {
                let mut pen = EdgePen::new([item.x, item.y]);
                glyph
                    .draw(
                        DrawSettings::unhinted(Size::new(run.size), LocationRef::default()),
                        &mut pen,
                    )
                    .map_err(|_| {
                        Diagnostic::error("PRESS_FONT_INVALID", "Unable to draw glyph outline.")
                    })?;
                edges.extend(pen.edges);
            }
        }
        Ok(edges)
    }
}

pub fn with_face<T>(face: FontFace, f: impl FnOnce(&[u8]) -> T) -> T {
    f(&font_source(face))
}

pub fn place(
    face: FontFace,
    text: &str,
    size: f32,
    x: f32,
    baseline: f32,
    spacing: (f32, f32),
) -> Result<crate::resolved::Run, Diagnostic> {
    use crate::resolved::{Glyph, Run};
    let source = font_source(face);
    let font = FontRef::new(&source)
        .map_err(|_| Diagnostic::error("PRESS_FONT_INVALID", "Invalid font."))?;
    let data = ShaperData::new(&font);
    let shaper = data.shaper(&font).build();
    let scale = size / shaper.units_per_em() as f32;
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    let shaped = shaper.shape(buffer, ShapeOptions::default());
    let infos = shaped.glyph_infos();
    let mut glyphs = Vec::with_capacity(infos.len());
    let mut advance = 0.;
    let mut utf16 = 0u32;
    let mut cursor = 0;
    for (i, (info, pos)) in infos.iter().zip(shaped.glyph_positions()).enumerate() {
        let start = info.cluster as usize;
        if start < cursor || !text.is_char_boundary(start) {
            return Err(Diagnostic::error(
                "PRESS_LANGUAGE_UNSUPPORTED",
                "Expected left-to-right clusters.",
            ));
        }
        utf16 += text[cursor..start].encode_utf16().count() as u32;
        cursor = start;
        let end = infos[i + 1..]
            .iter()
            .find(|next| next.cluster != info.cluster)
            .map_or(text.len(), |n| n.cluster as usize);
        let cluster = text.get(start..end).ok_or_else(|| {
            Diagnostic::error("PRESS_LANGUAGE_UNSUPPORTED", "Invalid cluster order.")
        })?;
        if info.glyph_id == 0 {
            return Err(Diagnostic::error(
                "PRESS_GLYPH_MISSING",
                format!(
                    "The selected font does not cover U+{:04X}.",
                    cluster.chars().next().unwrap_or_default() as u32
                ),
            ));
        }
        let origin = x + advance + pos.x_offset as f32 * scale;
        let before = advance;
        advance += pos.x_advance as f32 * scale;
        if i + 1 < infos.len() {
            advance += spacing.0;
        }
        if cluster.starts_with(char::is_whitespace) {
            advance += spacing.1;
        }
        glyphs.push(Glyph {
            id: info.glyph_id as u16,
            x: origin,
            y: baseline + pos.y_offset as f32 * scale,
            advance: advance - before,
            start: utf16,
            end: utf16 + cluster.encode_utf16().count() as u32,
            byte_start: start as u32,
            byte_end: end as u32,
        });
    }
    Ok(Run {
        face,
        size,
        x,
        baseline,
        width: advance,
        underline: false,
        strikethrough: false,
        glyphs,
    })
}

pub fn subset_for_text(text: &str) -> Result<EmbeddedFont, Diagnostic> {
    let mut uses = BTreeMap::new();
    for line in text.lines() {
        add_glyphs(
            &mut uses,
            &place(FontFace::SerifRegular, line, 1., 0., 0., (0., 0.))?,
            line,
        );
    }
    subset_for_face(FontFace::SerifRegular, uses)
}

pub fn measure_text(face: FontFace, text: &str, size: f32) -> f32 {
    let source = font_source(face);
    let font = FontRef::new(&source).expect("bundled font was validated");
    let data = ShaperData::new(&font);
    let shaper = data.shaper(&font).build();
    let units_per_em = shaper.units_per_em() as f32;
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    let shaped = shaper.shape(buffer, ShapeOptions::default());
    shaped
        .glyph_positions()
        .iter()
        .map(|position| position.x_advance as f32 * size / units_per_em)
        .sum()
}

pub fn subset_for_layout(
    pages: &[LayoutPage],
) -> Result<BTreeMap<FontFace, EmbeddedFont>, Diagnostic> {
    let resolved = crate::resolved::resolve(pages, 0., 0.)?;
    subset_for_resolved(resolved.iter())
}

fn add_glyphs(uses: &mut BTreeMap<u16, Vec<char>>, run: &crate::resolved::Run, text: &str) {
    for cluster in run.glyphs.chunk_by(|a, b| a.byte_start == b.byte_start) {
        let first = &cluster[0];
        let source = &text[first.byte_start as usize..first.byte_end as usize];
        if cluster.len() == 1 {
            uses.entry(first.id)
                .or_insert_with(|| source.chars().collect());
        } else {
            // Do not map the base letter to an entire combining sequence.
            // Non-bijective occurrences also carry ActualText in the PDF.
            let mut chars = source.chars();
            for glyph in cluster {
                let ch = chars.next();
                uses.entry(glyph.id)
                    .or_insert_with(|| ch.into_iter().collect());
            }
        }
    }
}

pub fn subset_for_resolved<'a>(
    pages: impl IntoIterator<Item = &'a crate::resolved::Page>,
) -> Result<BTreeMap<FontFace, EmbeddedFont>, Diagnostic> {
    let mut uses = BTreeMap::<FontFace, BTreeMap<u16, Vec<char>>>::new();
    for page in pages {
        for (line, runs) in page.layout.lines.iter().zip(&page.lines) {
            for (index, run) in runs.iter().enumerate() {
                let text = line.runs.get(index).map_or(&line.text, |r| &r.text);
                add_glyphs(uses.entry(run.face).or_default(), run, text);
            }
        }
        if let (Some(label), Some(text)) = (&page.label, &page.layout.page_label) {
            add_glyphs(uses.entry(label.face).or_default(), label, text);
        }
    }
    if uses.is_empty() {
        uses.entry(FontFace::SerifRegular).or_default();
    }
    uses.into_iter()
        .map(|(face, glyphs)| subset_for_face(face, glyphs).map(|font| (face, font)))
        .collect()
}

fn subset_for_face(
    face: FontFace,
    mut old_unicode: BTreeMap<u16, Vec<char>>,
) -> Result<EmbeddedFont, Diagnostic> {
    let source = font_source(face);
    let font = FontRef::new(&source)
        .map_err(|_| Diagnostic::error("PRESS_FONT_INVALID", "Invalid font data."))?;
    let data = ShaperData::new(&font);
    let shaper = data.shaper(&font).build();
    let units_per_em = shaper.units_per_em() as f32;
    add_glyphs(
        &mut old_unicode,
        &place(face, " ", 1., 0., 0., (0., 0.))?,
        " ",
    );
    let old_glyphs = old_unicode.keys().copied().collect::<Vec<_>>();
    let mapper = GlyphRemapper::new_from_glyphs_sorted(&old_glyphs);
    let subset = subsetter::subset(&source, 0, &mapper).map_err(|error| {
        Diagnostic::error(
            "PRESS_FONT_SUBSET_FAILED",
            format!("Font subsetting failed: {error:?}"),
        )
    })?;
    let mut character_ids = BTreeMap::new();
    let mut unicode_sequences = BTreeMap::new();
    let mut widths = BTreeMap::new();
    let mut glyph_ids = BTreeMap::new();
    for old_gid in old_glyphs {
        let cid = mapper.get(old_gid).ok_or_else(|| {
            Diagnostic::error(
                "PRESS_FONT_SUBSET_FAILED",
                "A shaped glyph was omitted from the subset.",
            )
        })?;
        glyph_ids.insert(old_gid, cid);
        let sequence = old_unicode.remove(&old_gid).unwrap_or_default();
        if sequence.len() == 1 {
            character_ids.insert(sequence[0], cid);
        }
        if !sequence.is_empty() {
            unicode_sequences.insert(cid, sequence);
        }
        let advance = nominal_advance(&source, old_gid).unwrap_or(units_per_em / 2.0);
        widths.insert(cid, advance * 1000.0 / units_per_em);
    }

    Ok(EmbeddedFont {
        face,
        postscript_name: postscript_name(face),
        open_type: matches!(face, FontFace::Custom(index) if custom_fonts()
            .get(index as usize)
            .is_some_and(|font| font.open_type)),
        bytes: subset,
        character_ids,
        unicode_sequences,
        widths,
        glyph_ids,
        source,
        units_per_em,
    })
}

fn nominal_advance(source: &[u8], glyph_id: u16) -> Option<f32> {
    let table_count = u16::from_be_bytes(source.get(4..6)?.try_into().ok()?) as usize;
    let table = |tag: &[u8; 4]| -> Option<&[u8]> {
        (0..table_count).find_map(|index| {
            let start = 12 + index * 16;
            (source.get(start..start + 4)? == tag).then(|| {
                let offset = u32::from_be_bytes(source.get(start + 8..start + 12)?.try_into().ok()?)
                    as usize;
                let length =
                    u32::from_be_bytes(source.get(start + 12..start + 16)?.try_into().ok()?)
                        as usize;
                source.get(offset..offset.checked_add(length)?)
            })?
        })
    };
    let hhea = table(b"hhea")?;
    let hmtx = table(b"hmtx")?;
    let metric_count = u16::from_be_bytes(hhea.get(34..36)?.try_into().ok()?) as usize;
    if metric_count == 0 {
        return None;
    }
    let metric_index = (glyph_id as usize).min(metric_count - 1);
    Some(u16::from_be_bytes(
        hmtx.get(metric_index * 4..metric_index * 4 + 2)?
            .try_into()
            .ok()?,
    ) as f32)
}

fn font_source(face: FontFace) -> FontBytes {
    match face {
        FontFace::SerifRegular => FontBytes::Bundled(BODY_FONT),
        FontFace::SerifItalic => FontBytes::Bundled(LORA_ITALIC),
        FontFace::SerifBold => FontBytes::Bundled(LORA_BOLD),
        FontFace::SerifBoldItalic => FontBytes::Bundled(LORA_BOLD_ITALIC),
        FontFace::SansRegular => FontBytes::Bundled(NUNITO_REGULAR),
        FontFace::SansItalic => FontBytes::Bundled(NUNITO_ITALIC),
        FontFace::SansBold => FontBytes::Bundled(HEADING_FONT),
        FontFace::SansBoldItalic => FontBytes::Bundled(NUNITO_BOLD_ITALIC),
        FontFace::MonoRegular => FontBytes::Bundled(MONO_FONT),
        FontFace::MonoItalic => FontBytes::Bundled(MONO_ITALIC),
        FontFace::MonoBold => FontBytes::Bundled(MONO_BOLD),
        FontFace::MonoBoldItalic => FontBytes::Bundled(MONO_BOLD_ITALIC),
        FontFace::Custom(index) => custom_fonts()
            .get(index as usize)
            .map_or(FontBytes::Bundled(BODY_FONT), |font| font.source.clone()),
    }
}

fn postscript_name(face: FontFace) -> String {
    match face {
        FontFace::SerifRegular => "LKLRAR+Lora-Regular".to_owned(),
        FontFace::SerifItalic => "LKLITA+Lora-Italic".to_owned(),
        FontFace::SerifBold => "LKLBOL+Lora-Bold".to_owned(),
        FontFace::SerifBoldItalic => "LKLZBI+Lora-BoldItalic".to_owned(),
        FontFace::SansRegular => "LKNRAR+Nunito-Regular".to_owned(),
        FontFace::SansItalic => "LKNITA+Nunito-Italic".to_owned(),
        FontFace::SansBold => "LKNBOL+Nunito-Bold".to_owned(),
        FontFace::SansBoldItalic => "LKNZBI+Nunito-BoldItalic".to_owned(),
        FontFace::MonoRegular => "LKMRAR+RobotoMono-Regular".to_owned(),
        FontFace::MonoItalic => "LKMITA+RobotoMono-Italic".to_owned(),
        FontFace::MonoBold => "LKMBOL+RobotoMono-Bold".to_owned(),
        FontFace::MonoBoldItalic => "LKMZBI+RobotoMono-BoldItalic".to_owned(),
        FontFace::Custom(index) => custom_fonts().get(index as usize).map_or_else(
            || "LKLRAR+Lora-Regular".into(),
            |font| font.postscript_name.clone(),
        ),
    }
}

pub fn assert_supported_language(language: &str) -> Result<(), Diagnostic> {
    if !matches!(
        language.to_ascii_lowercase().as_str(),
        "en" | "en-us" | "en-gb"
    ) {
        return Err(Diagnostic::error(
            "PRESS_LANGUAGE_UNSUPPORTED",
            format!(
                "Press currently supports English/Latin left-to-right text; '{language}' is unsupported."
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shaping_subsets_and_maps_latin_text() {
        let font = subset_for_text("Lantern—light office").expect("subset");
        assert!(font.bytes.len() < BODY_FONT.len());
        assert_eq!(font.encode("Lantern").len(), 14);
        assert!(
            font.encode("office").len() < 12,
            "the ffi ligature must be shaped as a run"
        );
        assert!(font.character_ids.values().all(|value| *value > 0));
    }

    #[test]
    fn staged_faces_inherit_requested_weight_and_italic_variant() {
        let declarations = [
            FontDeclaration {
                id: "regular".to_owned(),
                family_key: "Project:Fixture".to_owned(),
                weight: 400,
                italic: false,
                relative_path: "regular.ttf".to_owned(),
                media_type: "font/ttf".to_owned(),
                byte_length: BODY_FONT.len() as u64,
                sha256: String::new(),
                embedding_rights_confirmed: true,
            },
            FontDeclaration {
                id: "medium".to_owned(),
                family_key: "project:fixture".to_owned(),
                weight: 500,
                italic: false,
                relative_path: "medium.ttf".to_owned(),
                media_type: "font/ttf".to_owned(),
                byte_length: BODY_FONT.len() as u64,
                sha256: String::new(),
                embedding_rights_confirmed: true,
            },
            FontDeclaration {
                id: "extra-bold".to_owned(),
                family_key: "project:fixture".to_owned(),
                weight: 800,
                italic: false,
                relative_path: "extra-bold.ttf".to_owned(),
                media_type: "font/ttf".to_owned(),
                byte_length: BODY_FONT.len() as u64,
                sha256: String::new(),
                embedding_rights_confirmed: true,
            },
            FontDeclaration {
                id: "bold".to_owned(),
                family_key: "project:fixture".to_owned(),
                weight: 700,
                italic: false,
                relative_path: "bold.ttf".to_owned(),
                media_type: "font/ttf".to_owned(),
                byte_length: BODY_FONT.len() as u64,
                sha256: String::new(),
                embedding_rights_confirmed: true,
            },
            FontDeclaration {
                id: "italic".to_owned(),
                family_key: "PROJECT:FIXTURE".to_owned(),
                weight: 400,
                italic: true,
                relative_path: "italic.ttf".to_owned(),
                media_type: "font/ttf".to_owned(),
                byte_length: BODY_FONT.len() as u64,
                sha256: String::new(),
                embedding_rights_confirmed: true,
            },
        ];
        let sources = BTreeMap::from([
            ("regular".to_owned(), BODY_FONT.to_vec()),
            ("medium".to_owned(), BODY_FONT.to_vec()),
            ("extra-bold".to_owned(), BODY_FONT.to_vec()),
            ("bold".to_owned(), BODY_FONT.to_vec()),
            ("italic".to_owned(), BODY_FONT.to_vec()),
        ]);
        let _scope = configure_custom_fonts(&declarations, &sources).expect("staged faces");

        let regular = FontFace::Custom(custom_family("project:fixture").expect("family"));
        let medium = regular.with_weight(500, false);
        let extra_bold = regular.with_weight(800, false);
        let bold = regular.with_weight(700, false);
        let italic = regular.with_weight(400, true);
        assert_eq!(medium, FontFace::Custom(1));
        assert_eq!(extra_bold, FontFace::Custom(2));
        assert_eq!(bold, FontFace::Custom(3));
        assert!(!is_italic(bold));
        assert_eq!(italic, FontFace::Custom(4));
        assert!(is_italic(italic));
    }
}
