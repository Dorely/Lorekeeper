use crate::model::RenderRequest;
use pdf_writer::Rect;
pub use press_engine::pdf::*;

pub fn interior(request: &RenderRequest, pdf_x: bool, pdf_a: bool) -> PdfOptions {
    let trim_width = request.trim.width_inches * 72.0;
    let trim_height = request.trim.height_inches * 72.0;
    let interior_bleed = request.trim.bleed_inches * 72.0;
    let width = trim_width + interior_bleed;
    let height = trim_height + interior_bleed * 2.0;
    PdfOptions {
        pdf_x,
        pdf_a,
        flatten_transparency: pdf_x
            || pdf_a
            || request.profile.starts_with("kdp-")
            || request.profile == "lulu-print-v1",
        width,
        height,
        trim: Rect::new(0.0, 0.0, width, height),
        bleed: Rect::new(0.0, 0.0, width, height),
        title: request
            .document
            .get("title")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        author: request
            .document
            .get("author")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        background_rgb: (request.profile == "generic-digital-pdf-v1")
            .then_some(request.cover.as_ref())
            .flatten()
            .and_then(|cover| parse_hex_color(&cover.background_color)),
        expected_image_color_space: if request.ink == "BlackAndWhite" {
            ImageColorSpace::Gray
        } else if pdf_x {
            ImageColorSpace::Cmyk
        } else {
            ImageColorSpace::Rgb
        },
        tagged: request.profile == "generic-digital-pdf-v1",
        language: request
            .document
            .get("language")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("en")
            .to_owned(),
        allow_mixed_page_boxes: request.profile == "generic-digital-pdf-v1"
            && request
                .document
                .get("allowDesignedPageOverrides")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        trim_width,
        trim_height,
        interior_bleed,
    }
}

pub fn cover(
    request: &RenderRequest,
    pdf_x: bool,
    pdf_a: bool,
    width: f32,
    height: f32,
    _spine_width: f32,
) -> PdfOptions {
    let bleed_points = request
        .cover
        .as_ref()
        .map_or(0.0, |cover| cover.bleed_inches * 72.0);
    PdfOptions {
        pdf_x,
        pdf_a,
        flatten_transparency: pdf_x
            || pdf_a
            || request.profile.starts_with("kdp-")
            || request.profile == "lulu-print-v1",
        width,
        height,
        trim: Rect::new(
            bleed_points,
            bleed_points,
            width - bleed_points,
            height - bleed_points,
        ),
        bleed: Rect::new(0.0, 0.0, width, height),
        title: request
            .cover
            .as_ref()
            .map_or_else(String::new, |cover| cover.title.clone()),
        author: request
            .cover
            .as_ref()
            .map_or_else(String::new, |cover| cover.author.clone()),
        background_rgb: request
            .cover
            .as_ref()
            .and_then(|cover| parse_hex_color(&cover.background_color)),
        expected_image_color_space: if pdf_x {
            ImageColorSpace::Cmyk
        } else {
            ImageColorSpace::Rgb
        },
        tagged: false,
        language: request
            .document
            .get("language")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("en")
            .to_owned(),
        allow_mixed_page_boxes: false,
        trim_width: width,
        trim_height: height,
        interior_bleed: 0.0,
    }
}
