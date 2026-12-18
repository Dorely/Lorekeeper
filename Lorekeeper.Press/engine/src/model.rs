use serde::{Deserialize, Serialize, Serializer};
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageGeometry {
    pub width_inches: f32,
    pub height_inches: f32,
    pub margin_inches: f32,
    pub body_font_size_points: f32,
    pub body_line_height: f32,
    #[serde(default)]
    pub bleed_inches: f32,
    #[serde(default = "default_two")]
    pub minimum_widow_lines: usize,
    #[serde(default = "default_two")]
    pub minimum_orphan_lines: usize,
}

fn default_two() -> usize {
    2
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetDeclaration {
    pub id: String,
    pub relative_path: String,
    pub media_type: String,
    pub byte_length: u64,
    pub sha256: String,
    pub width_pixels: Option<u32>,
    pub height_pixels: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontDeclaration {
    pub id: String,
    pub family_key: String,
    pub weight: u16,
    pub italic: bool,
    pub relative_path: String,
    pub media_type: String,
    pub byte_length: u64,
    pub sha256: String,
    pub embedding_rights_confirmed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub severity: Box<str>,
    pub code: Box<str>,
    pub message: Box<str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_kind: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_id: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<usize>,
}

impl Diagnostic {
    pub fn error(code: &str, message: impl Into<String>) -> Self {
        Self {
            severity: "error".into(),
            code: code.into(),
            message: message.into().into_boxed_str(),
            source_kind: None,
            source_id: None,
            page: None,
        }
    }

    pub fn warning(code: &str, message: impl Into<String>) -> Self {
        Self {
            severity: "warning".into(),
            code: code.into(),
            message: message.into().into_boxed_str(),
            source_kind: None,
            source_id: None,
            page: None,
        }
    }

    pub fn with_source(mut self, kind: &str, id: impl Into<String>) -> Self {
        self.source_kind = Some(kind.into());
        self.source_id = Some(id.into().into_boxed_str());
        self
    }

    pub fn with_page(mut self, page: usize) -> Self {
        self.page = Some(page);
        self
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutPage {
    pub kind: PageKind,
    #[serde(skip)]
    pub flow_page_id: Option<usize>,
    #[serde(skip)]
    pub footnote_height: f32,
    pub width_points: Option<f32>,
    pub height_points: Option<f32>,
    pub lines: Vec<LayoutLine>,
    pub images: Vec<LayoutImage>,
    pub shapes: Vec<LayoutShape>,
    pub paint_order: Vec<LayoutPaint>,
    pub barcode_modules: Option<Vec<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub barcode_bounds: Option<[f32; 4]>,
    pub page_label: Option<String>,
    pub bookmark: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LayoutPaint {
    Shape(usize),
    Image(usize),
    Line(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LayoutShapeKind {
    Rectangle,
    Ellipse,
    Line,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutShape {
    pub kind: LayoutShapeKind,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub fill_rgb: Option<[f32; 3]>,
    pub stroke_rgb: Option<[f32; 3]>,
    pub stroke_width: f32,
    pub opacity: f32,
    pub rotation_degrees: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semantic_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semantic_parent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutImage {
    pub asset_id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(rename = "cropX")]
    pub focal_x: f32,
    #[serde(rename = "cropY")]
    pub focal_y: f32,
    pub source_left_fraction: f32,
    pub source_width_fraction: f32,
    pub rotation_degrees: f32,
    pub opacity: f32,
    pub fit: LayoutImageFit,
    pub alt_text: Option<String>,
    pub decorative: bool,
    pub language: Option<String>,
    pub reading_order: Option<i32>,
    pub semantic_id: Option<String>,
    pub semantic_parent_id: Option<String>,
    pub text_wrap: Option<String>,
    pub accessibility_role: Option<String>,
    /// Vertical band (top, bottom) that a wrapped flowing Figure reserves for its
    /// image, caption, and declared spacing. Following prose wraps beside this band
    /// and content that cannot wrap starts below it.
    #[serde(skip)]
    pub wrap_constraints: (f32, f32),
    #[serde(skip)]
    pub wrap_band: Option<(f32, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PageKind {
    Body,
    Designed,
    Blank,
    Cover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LayoutImageFit {
    Contain,
    Cover,
    Stretch,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutLine {
    pub text: String,
    pub runs: Vec<LayoutRun>,
    pub size: f32,
    pub x: f32,
    pub y: f32,
    pub baseline_offset_points: f32,
    pub word_spacing: f32,
    pub character_spacing: f32,
    pub rotation_degrees: f32,
    pub rotation_origin_x: Option<f32>,
    pub rotation_origin_y: Option<f32>,
    pub opacity: f32,
    pub light_text: bool,
    pub fill_rgb: Option<[f32; 3]>,
    pub semantic_role: LayoutSemanticRole,
    pub artifact: bool,
    pub language: Option<String>,
    pub reading_order: Option<i32>,
    pub semantic_id: Option<String>,
    pub semantic_parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_start_utf16: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_end_utf16: Option<usize>,
    pub link_page: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LayoutSemanticRole {
    Paragraph,
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
    ListItem,
    Caption,
    Credit,
    Toc,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutRun {
    pub text: String,
    pub face: FontFace,
    pub underline: bool,
    pub strikethrough: bool,
    pub baseline_shift_em: f32,
    pub size_scale: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_reference_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FontFace {
    SerifRegular,
    SerifItalic,
    SerifBold,
    SerifBoldItalic,
    SansRegular,
    SansItalic,
    SansBold,
    SansBoldItalic,
    MonoRegular,
    MonoItalic,
    MonoBold,
    MonoBoldItalic,
    Custom(u16),
}

impl Serialize for FontFace {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let name = match self {
            Self::SerifRegular => "SerifRegular".to_owned(),
            Self::SerifItalic => "SerifItalic".to_owned(),
            Self::SerifBold => "SerifBold".to_owned(),
            Self::SerifBoldItalic => "SerifBoldItalic".to_owned(),
            Self::SansRegular => "SansRegular".to_owned(),
            Self::SansItalic => "SansItalic".to_owned(),
            Self::SansBold => "SansBold".to_owned(),
            Self::SansBoldItalic => "SansBoldItalic".to_owned(),
            Self::MonoRegular => "MonoRegular".to_owned(),
            Self::MonoItalic => "MonoItalic".to_owned(),
            Self::MonoBold => "MonoBold".to_owned(),
            Self::MonoBoldItalic => "MonoBoldItalic".to_owned(),
            Self::Custom(index) => format!("Custom{index}"),
        };
        serializer.serialize_str(&name)
    }
}

impl FontFace {
    pub fn with_weight(self, weight: u16, italic: bool) -> Self {
        match self.family() {
            FontFamily::Custom(index) => crate::font::custom_face(index, weight, italic),
            _ => self.with_emphasis(weight >= 600, italic),
        }
    }

    pub fn with_emphasis(self, bold: bool, italic: bool) -> Self {
        match (self.family(), bold, italic) {
            (FontFamily::Serif, false, false) => Self::SerifRegular,
            (FontFamily::Serif, false, true) => Self::SerifItalic,
            (FontFamily::Serif, true, false) => Self::SerifBold,
            (FontFamily::Serif, true, true) => Self::SerifBoldItalic,
            (FontFamily::Sans, false, false) => Self::SansRegular,
            (FontFamily::Sans, false, true) => Self::SansItalic,
            (FontFamily::Sans, true, false) => Self::SansBold,
            (FontFamily::Sans, true, true) => Self::SansBoldItalic,
            (FontFamily::Mono, false, false) => Self::MonoRegular,
            (FontFamily::Mono, false, true) => Self::MonoItalic,
            (FontFamily::Mono, true, false) => Self::MonoBold,
            (FontFamily::Mono, true, true) => Self::MonoBoldItalic,
            (FontFamily::Custom(index), bold, italic) => {
                crate::font::custom_face(index, if bold { 700 } else { 400 }, italic)
            }
        }
    }

    pub fn family(self) -> FontFamily {
        match self {
            Self::SerifRegular | Self::SerifItalic | Self::SerifBold | Self::SerifBoldItalic => {
                FontFamily::Serif
            }
            Self::SansRegular | Self::SansItalic | Self::SansBold | Self::SansBoldItalic => {
                FontFamily::Sans
            }
            Self::MonoRegular | Self::MonoItalic | Self::MonoBold | Self::MonoBoldItalic => {
                FontFamily::Mono
            }
            Self::Custom(index) => FontFamily::Custom(index),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontFamily {
    Serif,
    Sans,
    Mono,
    Custom(u16),
}
