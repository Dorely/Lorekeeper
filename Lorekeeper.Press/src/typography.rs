use std::collections::BTreeMap;
use std::{cell::RefCell, rc::Rc};

use serde::Deserialize;

const DEFAULTS_JSON: &str = include_str!("../../Lorekeeper/Fonts/manuscript-typography-v2.json");

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypographyDefaults {
    pub schema_version: u32,
    pub font_family_keys: FontFamilyKeys,
    pub body: BlockDefaults,
    pub chapter_heading: BlockDefaults,
    pub headings: BTreeMap<String, BlockDefaults>,
    pub blockquote: BlockDefaults,
    pub list_item: ListItemDefaults,
    pub scene_break: SceneBreakDefaults,
    pub caption: BlockDefaults,
    pub figure: FigureDefaults,
    pub inline: InlineDefaults,
}

#[derive(Debug, Deserialize)]
pub struct FontFamilyKeys {
    pub serif: String,
    pub sans: String,
    pub mono: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockDefaults {
    pub font_family_key: String,
    pub font_size_points: f32,
    pub line_height: f32,
    pub font_weight: u16,
    pub italic: bool,
    pub text_align: String,
    pub space_before_points: f32,
    pub space_after_points: f32,
    #[serde(default)]
    pub left_indent_em: Option<f32>,
    #[serde(default)]
    pub text_color_rgb: Option<[f32; 3]>,
    #[serde(default)]
    pub decoration: Option<BlockquoteDecoration>,
    #[serde(default)]
    pub overlay: Option<CaptionOverlayDefaults>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockquoteDecoration {
    pub rule_width_em: f32,
    pub rule_gap_em: f32,
    pub rule_color_rgb: [f32; 3],
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionOverlayDefaults {
    pub background_color_rgb: [f32; 3],
    pub background_opacity: f32,
    pub padding_vertical_em: f32,
    pub padding_horizontal_em: f32,
    pub text_color_rgb: [f32; 3],
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListItemDefaults {
    pub bullet: String,
    pub left_indent_em: f32,
    pub hanging_indent_em: f32,
    pub text_align: String,
    pub space_before_points: f32,
    pub space_after_points: f32,
}

#[derive(Debug, Deserialize)]
pub struct SceneBreakDefaults {
    pub text: String,
    #[serde(rename = "textAlign")]
    pub text_align: String,
    #[serde(rename = "spaceBeforePoints")]
    pub space_before_points: f32,
    #[serde(rename = "spaceAfterPoints")]
    pub space_after_points: f32,
}

/// Figure frame and wrap geometry shared with the editor, expressed relative to
/// the text area so the editor reproduces it at its own line width.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FigureDefaults {
    pub minimum_width_percent: f32,
    pub flow_frame_max_text_area_height_fraction: f32,
    pub flow_frame_max_height_to_width: f32,
    pub dedicated_frame_text_area_height_fraction: f32,
    pub wrap_gutter_points: f32,
    pub minimum_wrap_side_fraction: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineDefaults {
    pub superscript: InlineMarkDefaults,
    pub subscript: InlineMarkDefaults,
    pub small_caps: SmallCapsDefaults,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineMarkDefaults {
    pub size_scale: f32,
    pub baseline_shift_em: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmallCapsDefaults {
    pub lowercase_scale: f32,
}

impl TypographyDefaults {
    fn valid(&self) -> bool {
        fn color(c: [f32; 3]) -> bool {
            c.into_iter().all(|v| (0.0..=1.0).contains(&v))
        }
        fn spacing(before: f32, after: f32) -> bool {
            (0.0..=288.0).contains(&before) && (0.0..=288.0).contains(&after)
        }
        fn alignment(value: &str) -> bool {
            matches!(value, "left" | "right" | "center" | "justify")
        }
        self.schema_version == 2
            && self.headings.len() == 6
            && (1..=6).all(|n| self.headings.contains_key(&n.to_string()))
            && self
                .headings
                .values()
                .chain([
                    &self.body,
                    &self.caption,
                    &self.chapter_heading,
                    &self.blockquote,
                ])
                .all(|s| {
                    !s.font_family_key.trim().is_empty()
                        && (1.0..=288.0).contains(&s.font_size_points)
                        && (0.1..=5.0).contains(&s.line_height)
                        && (100..=900).contains(&s.font_weight)
                        && alignment(&s.text_align)
                        && spacing(s.space_before_points, s.space_after_points)
                        && s.left_indent_em.is_none_or(|v| (0.0..=12.0).contains(&v))
                        && s.text_color_rgb.is_none_or(color)
                })
            && self.blockquote.decoration.as_ref().is_some_and(|d| {
                (0.01..=12.0).contains(&d.rule_width_em)
                    && (0.0..=12.0).contains(&d.rule_gap_em)
                    && color(d.rule_color_rgb)
            })
            && self.caption.overlay.as_ref().is_some_and(|o| {
                color(o.background_color_rgb)
                    && color(o.text_color_rgb)
                    && (0.0..=1.0).contains(&o.background_opacity)
                    && (0.0..=12.0).contains(&o.padding_vertical_em)
                    && (0.0..=12.0).contains(&o.padding_horizontal_em)
            })
            && (0.01..=100.0).contains(&self.figure.minimum_width_percent)
            && (0.01..=1.0).contains(&self.figure.flow_frame_max_text_area_height_fraction)
            && (0.01..=10.0).contains(&self.figure.flow_frame_max_height_to_width)
            && (0.01..=1.0).contains(&self.figure.dedicated_frame_text_area_height_fraction)
            && (0.0..=288.0).contains(&self.figure.wrap_gutter_points)
            && (0.0..1.0).contains(&self.figure.minimum_wrap_side_fraction)
            && [&self.inline.superscript, &self.inline.subscript]
                .iter()
                .all(|m| (0.01..=2.0).contains(&m.size_scale) && m.baseline_shift_em.abs() <= 2.0)
            && (0.01..=1.0).contains(&self.inline.small_caps.lowercase_scale)
            && (1..=64).contains(&self.list_item.bullet.len())
            && (0.0..=12.0).contains(&self.list_item.left_indent_em)
            && (0.0..=12.0).contains(&self.list_item.hanging_indent_em)
            && alignment(&self.list_item.text_align)
            && spacing(
                self.list_item.space_before_points,
                self.list_item.space_after_points,
            )
            && (1..=256).contains(&self.scene_break.text.len())
            && alignment(&self.scene_break.text_align)
            && spacing(
                self.scene_break.space_before_points,
                self.scene_break.space_after_points,
            )
    }
}

// Like the font registry, the immutable sheet is scoped to one synchronous
// composition. Nested calls and failures must restore the previous book.
thread_local! {
    static SHEET: RefCell<Rc<TypographyDefaults>> = RefCell::new(legacy());
}

fn legacy() -> Rc<TypographyDefaults> {
    let sheet: TypographyDefaults =
        serde_json::from_str(DEFAULTS_JSON).expect("valid compatibility stylesheet");
    assert!(sheet.valid());
    Rc::new(sheet)
}

pub struct DocumentScope(Rc<TypographyDefaults>);

impl Drop for DocumentScope {
    fn drop(&mut self) {
        SHEET.set(Rc::clone(&self.0));
    }
}

pub fn enter(document: &serde_json::Value, trim: &crate::model::Trim) -> Option<DocumentScope> {
    let sheet: TypographyDefaults = match document.get("typography") {
        Some(value) => serde_json::from_value(value.clone()).ok()?,
        None => {
            // Earlier v15 jobs and the v12–14 readers have only the trim settings.
            let mut sheet: TypographyDefaults = serde_json::from_str(DEFAULTS_JSON).ok()?;
            for rule in [&mut sheet.body, &mut sheet.blockquote] {
                rule.font_size_points = trim.body_font_size_points;
                rule.line_height = trim.body_line_height;
            }
            sheet
        }
    };
    if !sheet.valid()
        || sheet.body.font_size_points != trim.body_font_size_points
        || sheet.body.line_height != trim.body_line_height
    {
        return None;
    }
    Some(DocumentScope(SHEET.replace(Rc::new(sheet))))
}

pub fn defaults() -> Rc<TypographyDefaults> {
    SHEET.with_borrow(Rc::clone)
}
