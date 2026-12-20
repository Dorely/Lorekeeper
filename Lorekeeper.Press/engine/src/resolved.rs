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
    // Translation of all marks from trim space to the physical sheet.
    content_offset: [f32; 2],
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
    /// Translation in points from the trim origin to the physical sheet.
    pub fn content_offset(&self) -> [f32; 2] {
        self.content_offset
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
            content_offset: [0.; 2],
        })
    }

    /// Resolve an interior leaf in physical page order, including bleed.
    pub fn resolve_interior(
        mut layout: LayoutPage,
        index: usize,
        trim_width: f32,
        trim_height: f32,
        bleed: f32,
    ) -> Result<Self, Diagnostic> {
        let offset = position_interior(&mut layout, index, trim_width, trim_height, bleed);
        let mut page = Self::resolve(layout, trim_width + bleed, trim_height + 2. * bleed)?;
        page.content_offset = offset;
        Ok(page)
    }

    /// Raw positioned-page jobs can supply bleed at PDF encoding time.
    /// A prepositioned interior already has its final artwork geometry.
    pub(crate) fn output_layout(
        &self,
        index: usize,
        trim_width: f32,
        trim_height: f32,
        bleed: f32,
    ) -> Result<(LayoutPage, [f32; 2]), Diagnostic> {
        let mut layout = self.layout.clone();
        let offset = if self.content_offset == [0.; 2] {
            position_interior(&mut layout, index, trim_width, trim_height, bleed)
        } else {
            if self.content_offset != origin(index, bleed)
                || self.width != trim_width + bleed
                || self.height != trim_height + 2. * bleed
            {
                return Err(Diagnostic::error(
                    "PRESS_PAGE_GEOMETRY_MISMATCH",
                    "Resolved interior pages must retain their trim, bleed and binding side.",
                ));
            }
            self.content_offset
        };
        Ok((layout, offset))
    }
}

fn origin(index: usize, bleed: f32) -> [f32; 2] {
    [if index % 2 == 1 { bleed } else { 0. }, bleed]
}

fn position_interior(
    page: &mut LayoutPage,
    index: usize,
    trim_width: f32,
    trim_height: f32,
    bleed: f32,
) -> [f32; 2] {
    if bleed <= 0. || page.width_points.is_some() || page.kind == PageKind::Cover {
        return [0.; 2];
    }
    let offset = origin(index, bleed);
    let extend = |x: &mut f32, y: &mut f32, width: &mut f32, height: &mut f32, rotation: f32| {
        const EDGE_EPSILON: f32 = 0.25;
        if rotation.abs() > f32::EPSILON || bleed <= f32::EPSILON {
            return;
        }
        if offset[0] > 0. && *x <= EDGE_EPSILON {
            *x -= bleed;
            *width += bleed;
        } else if offset[0] == 0. && *x + *width >= trim_width - EDGE_EPSILON {
            *width += bleed;
        }
        if *y <= EDGE_EPSILON {
            *y -= bleed;
            *height += bleed;
        }
        if *y + *height >= trim_height - EDGE_EPSILON {
            *height += bleed;
        }
    };
    for image in &mut page.images {
        extend(
            &mut image.x,
            &mut image.y,
            &mut image.width,
            &mut image.height,
            image.rotation_degrees,
        );
    }
    for shape in &mut page.shapes {
        extend(
            &mut shape.x,
            &mut shape.y,
            &mut shape.width,
            &mut shape.height,
            shape.rotation_degrees,
        );
    }
    offset
}

pub fn resolve_line(line: &LayoutLine) -> Result<Vec<Run>, Diagnostic> {
    if line.text.is_empty() && line.runs.is_empty() {
        return Ok(Vec::new());
    }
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

/// Unit image placement in the frame's local coordinates, after centering
/// and rotating the frame and clipping to its width and height.
pub fn image_matrix(image: &LayoutImage, width: u32, height: u32) -> [f32; 6] {
    let (width, height) = (width as f32, height as f32);
    let source_width = width * image.source_width_fraction.clamp(0.01, 1.0);
    let source_fraction = image.source_width_fraction.clamp(0.01, 1.0);
    let source_left = image.source_left_fraction.clamp(0.0, 1.0);
    let width_scale = image.width / source_width;
    let height_scale = image.height / height;
    let (drawn_width, drawn_height, visible_width) = match image.fit {
        LayoutImageFit::Contain => {
            let scale = width_scale.min(height_scale);
            (width * scale, height * scale, source_width * scale)
        }
        LayoutImageFit::Cover => {
            let scale = width_scale.max(height_scale);
            (width * scale, height * scale, source_width * scale)
        }
        LayoutImageFit::Stretch => (image.width / source_fraction, image.height, image.width),
    };
    let drawn_x = if source_fraction < 1.0 {
        -image.width / 2.0 - drawn_width * source_left
    } else {
        -image.width / 2.0 + (image.width - visible_width) * image.focal_x.clamp(0.0, 1.0)
    };
    let drawn_y =
        -image.height / 2.0 + (image.height - drawn_height) * (1.0 - image.focal_y.clamp(0.0, 1.0));

    [drawn_width, 0., 0., drawn_height, drawn_x, drawn_y]
}
