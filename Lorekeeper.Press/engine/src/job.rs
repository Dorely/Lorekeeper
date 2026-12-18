//! Version 1 flow jobs. No project lookup, system fonts, network or filesystem access.
use crate::{flow::*, font, image, model::*, pdf};
use pdf_writer::Rect;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_INPUT: u64 = 8 * 1024 * 1024;
pub const MAX_RESOURCE: u64 = 32 * 1024 * 1024;
pub const MAX_PAGES: usize = 10_000;
type Result<T> = std::result::Result<T, Diagnostic>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Job {
    version: u32,
    #[serde(default)]
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    grayscale: bool,
    masters: BTreeMap<String, Master>,
    styles: BTreeMap<String, Style>,
    #[serde(default)]
    images: Vec<AssetDeclaration>,
    #[serde(default)]
    fonts: Vec<FontDeclaration>,
    sections: Vec<Section>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Master {
    width: f32,
    height: f32,
    margin: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Style {
    family: String,
    size: f32,
    line_height: f32,
    #[serde(default)]
    align: Alignment,
    #[serde(default)]
    space_before: f32,
    #[serde(default)]
    first_line_indent: f32,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Alignment {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    master: String,
    #[serde(default)]
    start: Side,
    blocks: Vec<Block>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum Side {
    #[default]
    Next,
    Odd,
    Even,
}

#[derive(Deserialize)]
#[serde(
    deny_unknown_fields,
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Block {
    Paragraph {
        style: String,
        runs: Vec<Span>,
        #[serde(default)]
        break_before: bool,
        #[serde(default)]
        keep_with_next: bool,
    },
    ImagePage {
        asset: String,
        #[serde(default)]
        alt: Option<String>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Span {
    text: String,
    #[serde(default)]
    bold: bool,
    #[serde(default)]
    italic: bool,
    #[serde(default)]
    underline: bool,
}

pub struct Output {
    pub bytes: Vec<u8>,
    pub pages: usize,
    pub options: pdf::PdfOptions,
    pub page_sizes: Vec<(f32, f32)>,
}

fn invalid(path: &str, message: &str) -> Diagnostic {
    Diagnostic::error("PRESS_JOB_INVALID", message).with_source("json-pointer", path)
}
pub fn check_cancel(cancel: &impl Fn() -> bool) -> Result<()> {
    if cancel() {
        return Err(Diagnostic::error(
            "PRESS_RENDER_CANCELLED",
            "Rendering cancelled.",
        ));
    }
    Ok(())
}

pub fn parse(bytes: &[u8]) -> Result<Job> {
    if bytes.len() as u64 > MAX_INPUT {
        return Err(invalid("", "Job exceeds the input limit."));
    }
    let job: Job = serde_json::from_slice(bytes).map_err(|e| {
        Diagnostic::error(
            "PRESS_JSON_INVALID",
            "Invalid JSON or unsupported job field.",
        )
        .with_source("line:column", format!("{}:{}", e.line(), e.column()))
    })?;
    if job.version != 1 {
        return Err(invalid("/version", "Expected job version 1."));
    }
    Ok(job)
}

fn valid_name(s: &str) -> bool {
    (1..=96).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
        && !s.ends_with('.')
}

fn valid_file(name: &str) -> bool {
    if !valid_name(name) {
        return false;
    }
    // Reserve device names even when followed by an extension, on every OS.
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit())
}

impl Job {
    /// The loader is called only with verified flat file names. All resources
    /// must match their declared length and digest before use.
    pub fn render(
        &self,
        load: impl Fn(&str) -> std::io::Result<Vec<u8>>,
        cancel: impl Fn() -> bool,
    ) -> Result<Output> {
        check_cancel(&cancel)?;
        if self.images.len() + self.fonts.len() > 128
            || self.fonts.len() > 64
            || self.sections.is_empty()
            || self.sections.len() > MAX_PAGES
        {
            return Err(invalid(
                "",
                "Expected 1–10000 sections, at most 128 resources and 64 fonts.",
            ));
        }
        let mut total = 0;
        let mut ids = BTreeSet::new();
        let mut resource =
            |id: &str, name: &str, len: u64, hash: &str, path: &str| -> Result<Vec<u8>> {
                check_cancel(&cancel)?;
                if !valid_name(id)
                    || !ids.insert(id.to_owned())
                    || !valid_file(name)
                    || !(1..=MAX_RESOURCE).contains(&len)
                    || total + len > 128 * 1024 * 1024
                {
                    return Err(invalid(
                        path,
                        "Invalid or duplicate resource, unsafe file name or byte limit exceeded.",
                    ));
                }
                total += len;
                let data =
                    load(name).map_err(|_| invalid(path, "Cannot read this job resource."))?;
                if data.len() as u64 != len || !hash.eq_ignore_ascii_case(&sha256(&data)) {
                    return Err(invalid(path, "Resource size or SHA-256 mismatch."));
                }
                Ok(data)
            };
        let mut sources = BTreeMap::new();
        let mut faces = BTreeSet::new();
        for (i, f) in self.fonts.iter().enumerate() {
            let path = format!("/fonts/{i}");
            if !f.embedding_rights_confirmed
                || !matches!(f.media_type.as_str(), "font/otf" | "font/ttf")
                || !valid_name(&f.family_key)
                || !(1..=1000).contains(&f.weight)
                || matches!(
                    f.family_key.to_ascii_lowercase().as_str(),
                    "serif" | "sans" | "mono"
                )
                || !faces.insert((f.family_key.to_ascii_lowercase(), f.weight, f.italic))
            {
                return Err(invalid(
                    &path,
                    "Expected a distinct, licensed OpenType face and a custom family.",
                ));
            }
            let data = resource(&f.id, &f.relative_path, f.byte_length, &f.sha256, &path)?;
            font::validate_font_embedding(f, &data)
                .map_err(|d| d.with_source("json-pointer", &path))?;
            sources.insert(f.id.clone(), data);
        }
        let _scope = font::configure_custom_fonts(&self.fonts, &sources)?;
        drop(sources);
        let mut decoded = BTreeMap::new();
        let mut pixels = 0u64;
        for (i, a) in self.images.iter().enumerate() {
            let path = format!("/images/{i}");
            let (w, h) = (
                a.width_pixels.unwrap_or_default(),
                a.height_pixels.unwrap_or_default(),
            );
            if !(1..=16000).contains(&w) || !(1..=16000).contains(&h) {
                return Err(invalid(
                    &path,
                    "Expected image dimensions from 1 to 16000 pixels.",
                ));
            }
            pixels += u64::from(w) * u64::from(h);
            if pixels > 32_000_000 {
                return Err(invalid(&path, "Too many decoded pixels."));
            }
            let data = resource(&a.id, &a.relative_path, a.byte_length, &a.sha256, &path)?;
            decoded.insert(
                a.id.clone(),
                image::decode_declared_image(a, &data)
                    .map_err(|d| d.with_source("json-pointer", &path))?,
            );
        }
        let pages = self.layout(&decoded, &cancel)?;
        check_cancel(&cancel)?;
        let first = &self.masters[&self.sections[0].master];
        let sheets = crate::resolved::resolve(&pages, first.width, first.height)?;
        let fonts = font::subset_for_resolved(&sheets)?;
        let used = pages
            .iter()
            .flat_map(|p| p.images.iter().map(|i| i.asset_id.clone()))
            .collect();
        let images = image::prepare_images(
            &self.images,
            &decoded,
            &used,
            false,
            self.grayscale,
            false,
            |_, _| {},
        )?;
        drop(decoded);
        let (width, height) = (first.width, first.height);
        let options = pdf::PdfOptions {
            pdf_x: false,
            pdf_a: false,
            flatten_transparency: false,
            width,
            height,
            trim: Rect::new(0., 0., width, height),
            bleed: Rect::new(0., 0., width, height),
            title: self.title.clone(),
            author: self.author.clone(),
            background_rgb: None,
            expected_image_color_space: if self.grayscale {
                pdf::ImageColorSpace::Gray
            } else {
                pdf::ImageColorSpace::Rgb
            },
            tagged: false,
            language: "en".into(),
            allow_mixed_page_boxes: true,
            trim_width: width,
            trim_height: height,
            interior_bleed: 0.,
        };
        let bytes = pdf::render_resolved(&sheets, &fonts, &images, &options, &cancel, |_, _| {})?;
        check_cancel(&cancel)?;
        Ok(Output {
            bytes,
            pages: pages.len(),
            page_sizes: pages
                .iter()
                .map(|p| {
                    (
                        p.width_points.unwrap_or(width),
                        p.height_points.unwrap_or(height),
                    )
                })
                .collect(),
            options,
        })
    }

    fn layout(
        &self,
        assets: &BTreeMap<String, image::DecodedImage>,
        cancel: &impl Fn() -> bool,
    ) -> Result<Vec<LayoutPage>> {
        let mut pages = Vec::new();
        for (index, section) in self.sections.iter().enumerate() {
            let path = format!("/sections/{index}");
            let master = self
                .masters
                .get(&section.master)
                .ok_or_else(|| invalid(&format!("{path}/master"), "Unknown page master."))?;
            let Master {
                width,
                height,
                margin,
            } = *master;
            if !(1.0..=14400.).contains(&width)
                || !(1.0..=14400.).contains(&height)
                || margin < 0.
                || margin * 2. >= width.min(height)
                || section.blocks.is_empty()
            {
                return Err(invalid(
                    &path,
                    "Expected a positive page and content area with at least one block.",
                ));
            }
            let mut flow = FlowPages::default();
            if matches!(
                (&section.start, pages.len() % 2),
                (Side::Odd, 1) | (Side::Even, 0)
            ) {
                flow.push(LayoutPage {
                    kind: PageKind::Blank,
                    ..empty_body_page()
                });
            }
            for (i, block) in section.blocks.iter().enumerate() {
                check_cancel(cancel)?;
                let location = format!("{path}/blocks/{i}");
                match block {
                    Block::ImagePage { asset, alt } => {
                        if !assets.contains_key(asset) {
                            return Err(invalid(&location, "Missing image reference."));
                        }
                        let mut page = empty_body_page();
                        page.kind = PageKind::Designed;
                        page.images.push(LayoutImage {
                            asset_id: asset.clone(),
                            x: margin,
                            y: margin,
                            width: width - 2. * margin,
                            height: height - 2. * margin,
                            focal_x: 50.,
                            focal_y: 50.,
                            source_left_fraction: 0.,
                            source_width_fraction: 1.,
                            rotation_degrees: 0.,
                            opacity: 1.,
                            fit: LayoutImageFit::Contain,
                            alt_text: alt.clone(),
                            decorative: alt.is_none(),
                            language: None,
                            reading_order: None,
                            semantic_id: None,
                            semantic_parent_id: None,
                            text_wrap: None,
                            accessibility_role: None,
                            wrap_band: None,
                            wrap_constraints: (0., 0.),
                        });
                        flow.push(page);
                    }
                    Block::Paragraph {
                        style,
                        runs,
                        break_before,
                        keep_with_next,
                    } => {
                        let style = self
                            .styles
                            .get(style)
                            .ok_or_else(|| invalid(&location, "Unknown paragraph style."))?;
                        style.append(
                            master,
                            &mut flow,
                            runs,
                            *break_before,
                            *keep_with_next,
                            &location,
                        )?;
                    }
                }
                if pages.len() + flow.len() > MAX_PAGES {
                    return Err(invalid(&location, "Page limit exceeded."));
                }
            }
            for mut page in flow.pages {
                page.width_points = Some(width);
                page.height_points = Some(height);
                pages.push(page);
            }
        }
        Ok(pages)
    }
}

impl Style {
    fn append(
        &self,
        master: &Master,
        pages: &mut FlowPages,
        runs: &[Span],
        page_break_before: bool,
        keep_with_next: bool,
        path: &str,
    ) -> Result<()> {
        let Master {
            width,
            height,
            margin,
        } = *master;
        let size = self.size;
        if !(0.1..=14400.).contains(&size)
            || !(1.0..=10.).contains(&self.line_height)
            || self.space_before < 0.
            || self.first_line_indent < 0.
            || self.first_line_indent >= width - 2. * margin
            || runs.is_empty()
            || runs.len() > 256
            || runs.iter().map(|r| r.text.len()).sum::<usize>() > 16_384
        {
            return Err(invalid(
                path,
                "Invalid style, empty paragraph or run limit exceeded.",
            ));
        }
        let face = match self.family.as_str() {
            "serif" => FontFace::SerifRegular,
            "sans" => FontFace::SansRegular,
            "mono" => FontFace::MonoRegular,
            name => FontFace::Custom(
                font::custom_family(name).ok_or_else(|| invalid(path, "Unknown font family."))?,
            ),
        };
        let trim = PageGeometry {
            width_inches: width / 72.,
            height_inches: height / 72.,
            margin_inches: margin / 72.,
            body_font_size_points: size,
            body_line_height: self.line_height,
            bleed_inches: 0.,
            minimum_widow_lines: 1,
            minimum_orphan_lines: 1,
        };
        let style = BlockStyle {
            size,
            line_height: self.line_height,
            indent: 0.,
            right_indent: 0.,
            first_line_indent: self.first_line_indent,
            page_break_before,
            keep_with_next,
            alignment: match self.align {
                Alignment::Left => "left",
                Alignment::Right => "right",
                Alignment::Center => "center",
                Alignment::Justify => "justify",
            }
            .into(),
            face,
            font_weight: 400,
            small_caps: false,
            space_before: self.space_before,
            space_after: 0.,
            semantic_role: LayoutSemanticRole::Paragraph,
        };
        if remaining_line_capacity(&empty_body_page(), &trim, &style) == 0 {
            return Err(invalid(
                path,
                "The first line cannot fit inside this master.",
            ));
        }
        let mut text = String::new();
        let mut spans = Vec::new();
        for run in runs {
            if run.text.is_empty() || run.text.chars().any(|c| c.is_control() && c != '\n') {
                return Err(invalid(
                    path,
                    "Runs require text with LF as the only control character.",
                ));
            }
            text.push_str(&run.text);
            spans.push(LayoutRun {
                text: run.text.clone(),
                face: face.with_emphasis(run.bold, run.italic),
                underline: run.underline,
                strikethrough: false,
                baseline_shift_em: 0.,
                size_scale: 1.,
                language: None,
                note_reference_id: None,
            });
        }
        let start = pages.len().saturating_sub(1);
        let old_lines = pages.last().map_or(0, |p| p.lines.len());
        append_styled_runs_with_gap(pages, &text, &spans, &trim, &style, None, 0.);
        for (i, page) in pages[start..].iter().enumerate() {
            for line in page.lines.iter().skip(if i == 0 { old_lines } else { 0 }) {
                if line.x + measured_run_width(&line.runs, line.size) > width - margin + 0.02 {
                    return Err(invalid(path, "A line exceeds the available width."));
                }
            }
        }
        Ok(())
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect()
}
