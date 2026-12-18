use crate::{font, resolved::Page};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
};
use std::{collections::BTreeMap, fmt::Write};

#[derive(Default)]
struct Path(String);
impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        write!(self.0, "M{x} {y}").unwrap();
    }
    fn line_to(&mut self, x: f32, y: f32) {
        write!(self.0, "L{x} {y}").unwrap();
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        write!(self.0, "Q{a} {b} {x} {y}").unwrap();
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        write!(self.0, "C{a} {b} {c} {d} {x} {y}").unwrap();
    }
    fn close(&mut self) {
        self.0.push('Z');
    }
}

/// SVG glyph outlines in 1000-unit, y-up coordinates, keyed by face and source ID.
pub fn paths<'a>(
    pages: impl IntoIterator<Item = &'a Page>,
) -> Result<BTreeMap<String, String>, String> {
    let mut paths = BTreeMap::new();
    for run in pages
        .into_iter()
        .flat_map(|sheet| sheet.lines().iter().flatten().chain(sheet.label()))
    {
        font::with_face(run.face, |bytes| -> Result<(), String> {
            let font = FontRef::new(bytes).map_err(|_| "Invalid font")?;
            let outlines = font.outline_glyphs();
            for glyph in &run.glyphs {
                let key = match run.face {
                    crate::model::FontFace::Custom(index) => format!("Custom{index}-{}", glyph.id),
                    face => format!("{face:?}-{}", glyph.id),
                };
                if let std::collections::btree_map::Entry::Vacant(entry) = paths.entry(key) {
                    let mut path = Path::default();
                    let outline = outlines
                        .get(GlyphId::new(glyph.id.into()))
                        .ok_or("No outline")?;
                    outline
                        .draw(
                            DrawSettings::unhinted(Size::new(1000.), LocationRef::default()),
                            &mut path,
                        )
                        .map_err(|_| "Cannot draw glyph")?;
                    entry.insert(path.0);
                }
            }
            Ok(())
        })?;
    }
    Ok(paths)
}
