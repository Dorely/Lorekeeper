//! Final text placement in unrotated page coordinates, in PDF points.
//! The page also retains transforms, clips, semantic order, links and art.
//! Source glyphs belong to a face, never to a particular PDF subset.
use crate::{font, model::*};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Glyph {
    pub id: u16,
    pub x: f32,
    pub y: f32,
    pub advance: f32,
    /// Half-open UTF-16 range in this line. Ligatures can span several units.
    pub start: u32,
    pub end: u32,
    pub byte_start: u32,
    pub byte_end: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub face: FontFace,
    pub size: f32,
    pub x: f32,
    pub baseline: f32,
    pub width: f32,
    pub underline: bool,
    pub strikethrough: bool,
    pub glyphs: Vec<Glyph>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub(crate) layout: LayoutPage,
    pub(crate) lines: Vec<Vec<Run>>,
    pub(crate) label: Option<Run>,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl Page {
    pub fn layout(&self) -> &LayoutPage {
        &self.layout
    }
    pub fn lines(&self) -> &[Vec<Run>] {
        &self.lines
    }
    pub fn label(&self) -> Option<&Run> {
        self.label.as_ref()
    }
    pub fn size(&self) -> (f32, f32) {
        (self.width, self.height)
    }
    pub fn resolve(layout: LayoutPage, width: f32, height: f32) -> Result<Self, Diagnostic> {
        let width = layout.width_points.unwrap_or(width);
        let height = layout.height_points.unwrap_or(height);
        let lines = layout
            .lines
            .iter()
            .map(resolve_line)
            .collect::<Result<_, _>>()?;
        let label = layout
            .page_label
            .as_ref()
            .map(|text| font::place(FontFace::SerifRegular, text, 8., width / 2., 18., (0., 0.)))
            .transpose()?;
        Ok(Self {
            layout,
            lines,
            label,
            width,
            height,
        })
    }
}

pub fn resolve_line(line: &LayoutLine) -> Result<Vec<Run>, Diagnostic> {
    if line.runs.is_empty() {
        return Ok(vec![font::place(
            FontFace::SerifRegular,
            &line.text,
            line.size,
            line.x,
            line.y,
            (line.character_spacing, line.word_spacing),
        )?]);
    }
    let mut x = line.x;
    let mut offset = 0;
    line.runs
        .iter()
        .map(|r| {
            let size = line.size * r.size_scale;
            let mut run = font::place(
                r.face,
                &r.text,
                size,
                x,
                line.y + size * r.baseline_shift_em,
                (line.character_spacing, line.word_spacing),
            )?;
            for g in &mut run.glyphs {
                g.start += offset;
                g.end += offset;
            }
            run.underline = r.underline;
            run.strikethrough = r.strikethrough;
            x += run.width;
            offset += r.text.encode_utf16().count() as u32;
            Ok(run)
        })
        .collect()
}

pub fn resolve(pages: &[LayoutPage], width: f32, height: f32) -> Result<Vec<Page>, Diagnostic> {
    pages
        .iter()
        .cloned()
        .map(|p| Page::resolve(p, width, height))
        .collect()
}
