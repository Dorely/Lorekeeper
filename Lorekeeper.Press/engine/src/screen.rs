use crate::{font, model::FontFace, resolved::Page};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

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
    PathStream::default().additional(pages)
}

/// Send each outline once to a single consumer in a single font scope.
/// The consumer keeps the paths. Start a fresh stream when either changes.
#[derive(Default)]
pub struct PathStream {
    sent: BTreeSet<(FontFace, u16)>,
}

impl PathStream {
    pub fn additional<'a>(
        &mut self,
        pages: impl IntoIterator<Item = &'a Page>,
    ) -> Result<BTreeMap<String, String>, String> {
        let mut pending = BTreeMap::<FontFace, BTreeSet<u16>>::new();
        for run in pages
            .into_iter()
            .flat_map(|sheet| sheet.lines().iter().flatten().chain(sheet.label()))
        {
            for glyph in &run.glyphs {
                if !self.sent.contains(&(run.face, glyph.id)) {
                    pending.entry(run.face).or_default().insert(glyph.id);
                }
            }
        }
        let mut paths = BTreeMap::new();
        for (&face, ids) in &pending {
            let prefix = match face {
                FontFace::Custom(index) => format!("Custom{index}"),
                _ => format!("{face:?}"),
            };
            font::with_face(face, |bytes| -> Result<(), String> {
                let font = FontRef::new(bytes).map_err(|_| "Invalid font")?;
                let outlines = font.outline_glyphs();
                for &id in ids {
                    let mut path = Path::default();
                    let outline = outlines.get(GlyphId::new(id.into())).ok_or("No outline")?;
                    outline
                        .draw(
                            DrawSettings::unhinted(Size::new(1000.), LocationRef::default()),
                            &mut path,
                        )
                        .map_err(|_| "Cannot draw glyph")?;
                    paths.insert(format!("{prefix}-{id}"), path.0);
                }
                Ok(())
            })?;
        }
        // An error must leave every requested outline available for retry.
        for (face, ids) in pending {
            self.sent.extend(ids.into_iter().map(|id| (face, id)));
        }
        Ok(paths)
    }
}
