use crate::model::{Diagnostic, RenderRequest};
pub use press_engine::image::{DecodedImage, EmbeddedImage, decode_declared_image};
use std::collections::BTreeMap;
pub fn prepare_images<F>(
    request: &RenderRequest,
    decoded_assets: &BTreeMap<String, DecodedImage>,
    selected_ids: &std::collections::BTreeSet<String>,
    pdf_x: bool,
    black_and_white: bool,
    progress: F,
) -> Result<BTreeMap<String, EmbeddedImage>, Diagnostic>
where
    F: FnMut(usize, usize),
{
    let preserve_alpha = matches!(
        request.profile.as_str(),
        "kdp-paperback-v2"
            | "kdp-hardcover-v1"
            | "ingram-print-pdfx1a-v2"
            | "bn-print-pdfa1b-v1"
            | "lulu-print-v1"
    );

    press_engine::image::prepare_images(
        &request.assets,
        decoded_assets,
        selected_ids,
        pdf_x,
        black_and_white,
        preserve_alpha,
        progress,
    )
}
