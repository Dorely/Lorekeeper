pub use press_engine::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub document_typography: bool,
    pub designed_pages: bool,
    pub flow_figures: bool,
    pub digital_book_pdf: bool,
    pub tagged_pdf: bool,
    pub mixed_page_geometry: bool,
    pub publication_sections: bool,
    pub dedicated_full_wrap_cover: bool,
    pub english_hyphenation: bool,
    pub font_shaping: bool,
    pub project_fonts: bool,
    pub pdf_x_1a_2001: bool,
}

impl Capabilities {
    pub fn all() -> Self {
        Self {
            document_typography: true,
            designed_pages: true,
            flow_figures: true,
            digital_book_pdf: true,
            tagged_pdf: true,
            mixed_page_geometry: true,
            publication_sections: true,
            dedicated_full_wrap_cover: true,
            english_hyphenation: true,
            font_shaping: true,
            project_fonts: true,
            pdf_x_1a_2001: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderRequest {
    pub protocol_version: u32,
    pub job_id: String,
    pub profile: String,
    #[serde(default)]
    pub render_scope: RenderScope,
    #[serde(default)]
    pub render_mode: RenderMode,
    #[serde(default)]
    pub interior_page_count: Option<usize>,
    pub ink: String,
    pub print_artifact_profile: Option<PrintArtifactProfile>,
    #[serde(default)]
    pub output_purpose: OutputPurpose,
    #[serde(default)]
    pub layout_trace_mode: Option<String>,
    pub document: Value,
    pub trim: Trim,
    pub cover: Option<Cover>,
    #[serde(default)]
    pub assets: Vec<AssetDeclaration>,
    #[serde(default)]
    pub fonts: Vec<FontDeclaration>,
}

impl RenderRequest {
    pub fn monochrome_interior(&self) -> bool {
        self.ink == "BlackAndWhite"
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum OutputPurpose {
    #[default]
    Publication,
    ReadingCopy,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cover {
    pub bleed_inches: f32,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub spine_text: String,
    #[serde(default = "default_spine_reading_direction")]
    pub spine_reading_direction: String,
    #[serde(default)]
    pub background_color: String,
    pub isbn: Option<String>,
    #[serde(default)]
    pub barcode_mode: String,
    pub asset_id: Option<String>,
    #[serde(default = "default_focal")]
    pub image_crop_x_percent: f32,
    #[serde(default = "default_focal")]
    pub image_crop_y_percent: f32,
    pub scene: Option<Value>,
    #[serde(default)]
    pub scenes: BTreeMap<String, Value>,
    #[serde(default)]
    pub surfaces: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintArtifactProfile {
    pub registry_version: String,
    pub registry_sha256: String,
    pub artifact_profile_key: String,
    pub vendor: String,
    pub format: String,
    pub binding: String,
    pub interior_process: String,
    pub basis_weight_pounds: Option<u32>,
    pub gsm: Option<u32>,
    pub cover_material: String,
    pub cover_mode: String,
    #[serde(default = "default_project_use")]
    pub project_use: String,
    #[serde(default = "default_identifier_mode")]
    pub identifier_mode: String,
    #[serde(default = "default_cover_submission_mode")]
    pub cover_submission_mode: String,
    pub minimum_pages: usize,
    pub maximum_pages: usize,
    #[serde(default)]
    pub minimum_submitted_pages: Option<usize>,
    #[serde(default)]
    pub maximum_submitted_pages: Option<usize>,
    pub spine_model: PhysicalSpineModel,
    #[serde(default)]
    pub printer_dimensions: Option<PrinterDimensions>,
    #[serde(default = "default_cover_safety_inches")]
    pub cover_safety_inches: f32,
    #[serde(default = "default_barcode_width_inches")]
    pub barcode_width_inches: f32,
    #[serde(default = "default_barcode_height_inches")]
    pub barcode_height_inches: f32,
    #[serde(default = "default_barcode_inset_inches")]
    pub barcode_inset_inches: f32,
    #[serde(default)]
    pub required_cover_surfaces: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum RenderScope {
    #[default]
    Book,
    Interior,
    Cover,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum RenderMode {
    #[default]
    Production,
    Preview,
}

/// Cover measurements an other-printer release takes from the user's printer, in inches.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterDimensions {
    #[serde(default)]
    pub paper_thickness_inches: Option<f32>,
    #[serde(default)]
    pub spine_allowance_inches: f32,
    #[serde(default)]
    pub case_wrap_inches: Option<f32>,
    #[serde(default)]
    pub case_hinge_inches: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalSpineModel {
    pub kind: String,
    pub inches_per_page: Option<f32>,
    #[serde(default)]
    pub anchors: Vec<PhysicalSpineAnchor>,
    #[serde(default)]
    pub base_inches: f32,
    pub round_to_increment_inches: Option<f32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalSpineAnchor {
    pub pages: usize,
    pub inches: f32,
}

fn default_focal() -> f32 {
    50.0
}

fn default_cover_safety_inches() -> f32 {
    0.25
}

fn default_barcode_width_inches() -> f32 {
    2.0
}

fn default_barcode_height_inches() -> f32 {
    1.2
}

fn default_barcode_inset_inches() -> f32 {
    0.25
}

fn default_project_use() -> String {
    "ForSale".to_owned()
}

fn default_identifier_mode() -> String {
    "UserSuppliedIsbn".to_owned()
}

fn default_cover_submission_mode() -> String {
    "FullWrapMeasured".to_owned()
}

fn default_spine_reading_direction() -> String {
    "TopToBottom".to_owned()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderResponse {
    pub protocol_version: u32,
    pub renderer_version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    pub status: String,
    pub artifacts: Vec<Artifact>,
    pub page_map: Vec<PageMapEntry>,
    pub diagnostics: Vec<Diagnostic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<ValidationEvidence>,
}

impl RenderResponse {
    pub fn failed(status: &str, diagnostic: Diagnostic) -> Self {
        Self {
            protocol_version: 15,
            renderer_version: env!("CARGO_PKG_VERSION"),
            job_id: None,
            status: status.to_owned(),
            artifacts: Vec::new(),
            page_map: Vec::new(),
            diagnostics: vec![diagnostic],
            evidence: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub kind: String,
    pub relative_path: String,
    pub filename: String,
    pub media_type: String,
    pub byte_length: u64,
    pub sha256: String,
    pub page_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageMapEntry {
    pub chapter_id: String,
    pub block_id: String,
    pub page_number: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationEvidence {
    pub validation_status: String,
    pub claimed_standard: Option<String>,
    pub declared_standard: Option<String>,
    pub pdf_version: String,
    pub toc_converged: bool,
    pub has_encryption: bool,
    pub has_transparency: bool,
    pub has_forbidden_actions: bool,
    pub annotation_count: usize,
    pub fonts_embedded: bool,
    pub to_unicode_maps_present: bool,
    pub output_intent_count: usize,
    pub maximum_total_ink_percent: f32,
    pub rendered_features: Vec<String>,
    pub cover_width_points: f32,
    pub spine_width_points: f32,
    pub interior_width_points: f32,
    pub interior_height_points: f32,
    pub cover_height_points: f32,
    pub cover_surfaces: Vec<CoverSurfaceEvidence>,
    pub interior_page_boxes_consistent: bool,
    pub cover_page_boxes_consistent: bool,
    pub fonts: Vec<FontEvidence>,
    pub color_spaces: Vec<String>,
    pub interior_image_color_space: Option<String>,
    pub cover_image_color_space: Option<String>,
    pub interior_image_count: usize,
    pub cover_image_count: usize,
    pub image_count: usize,
    pub minimum_effective_dpi: Option<f32>,
    pub images: Vec<ImageEvidence>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverSurfaceEvidence {
    pub role: String,
    pub width_points: f32,
    pub height_points: f32,
    pub page_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageEvidence {
    pub asset_id: String,
    pub page_number: usize,
    pub effective_dpi: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontEvidence {
    pub name: String,
    pub embedded: bool,
    pub subset: bool,
    pub to_unicode: bool,
}

#[derive(Debug, Clone)]
pub struct LayoutDocument {
    pub pages: Vec<LayoutPage>,
    pub page_map: Vec<PageMapEntry>,
    pub features: Vec<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub toc_converged: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trim {
    #[serde(flatten)]
    pub geometry: PageGeometry,
    #[serde(default)]
    pub mirror_margins: bool,
    #[serde(default)]
    pub recto_chapter_starts: bool,
}
impl std::ops::Deref for Trim {
    type Target = PageGeometry;
    fn deref(&self) -> &PageGeometry {
        &self.geometry
    }
}
