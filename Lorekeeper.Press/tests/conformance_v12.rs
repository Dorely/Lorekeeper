#![recursion_limit = "256"]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use lopdf::{Document, Object};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const PIXEL_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 8, 215, 99, 248, 207, 192, 0, 0, 3, 1, 1,
    0, 24, 221, 141, 176, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const CUSTOM_FONT: &[u8] = include_bytes!("../engine/assets/fonts/nunito/Nunito-Regular.ttf");
const CUSTOM_CFF_FONT: &[u8] = include_bytes!("fixtures/lorekeeper-test-cff.otf");

#[test]
fn describe_exposes_the_owned_versioned_capability_contract() {
    let output = run(&["describe", "--json"]);
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let value: Value = serde_json::from_slice(&output.stdout).expect("describe JSON");

    assert_eq!(value["protocolVersion"], 15);
    assert_eq!(value["rendererVersion"], "2.4.0");
    assert_eq!(value["engineVersion"], press_engine::VERSION);
    assert_eq!(
        value["profiles"],
        json!([
            "generic-print-v2",
            "generic-digital-pdf-v1",
            "ingram-print-pdfx1a-v2",
            "kdp-paperback-v2",
            "kdp-hardcover-v1",
            "bn-print-pdfa1b-v1",
            "lulu-print-v1"
        ])
    );
    assert_eq!(value["machineRuntimeDependencies"], json!([]));
    assert_eq!(value["capabilities"]["documentTypography"], true);
    assert_eq!(value["capabilities"]["designedPages"], true);
    assert_eq!(value["capabilities"]["flowFigures"], true);
    assert_eq!(value["capabilities"]["digitalBookPdf"], true);
    assert_eq!(value["capabilities"]["taggedPdf"], true);
    assert_eq!(value["capabilities"]["mixedPageGeometry"], true);
    assert_eq!(value["capabilities"]["publicationSections"], true);
    assert_eq!(value["capabilities"]["dedicatedFullWrapCover"], true);
}

#[test]
fn v12_fixture_is_read_at_the_boundary_and_returns_the_current_protocol() {
    let job = PreparedJob::from_fixture("full-model-v12.json");
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    assert_eq!(response(&output)["protocolVersion"], 15);
}

#[test]
fn v13_fixture_uses_current_designed_page_names() {
    let job = PreparedJob::from_fixture("full-model-v13.json");
    assert!(
        job.request["document"]["sections"][0]["chapters"][1]
            .get("designedPages")
            .is_some()
    );
    let output = job.render();
    assert!(output.status.success(), "stderr={}", stderr(&output));
    assert_eq!(response(&output)["protocolVersion"], 15);
}

fn proof(job: &PreparedJob) -> Value {
    let output = run(&["resolve", "--job-root", job.root.path().to_str().unwrap()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let value = response(&output);
    assert_eq!(value["schema"], "resolved-book-v1");
    value
}

fn compare_positions(book: &Value, path: &Path) {
    let pdf = Document::load(path).unwrap();
    let pages = book["pages"].as_array().unwrap();
    assert_eq!(pages.len(), pdf.get_pages().len());
    for (number, (page, id)) in pages.iter().zip(pdf.get_pages().into_values()).enumerate() {
        let commands = lopdf::content::Content::decode(&pdf.get_page_content(id)).unwrap();
        let mut positions = Vec::new();
        let mut shown = 0;
        let mut images = 0;
        let mut matrices = Vec::new();
        let mut replacements = 0;
        let mut transform = None;
        for op in commands.operations {
            match op.operator.as_str() {
                "Tm" => positions.push((
                    op.operands[4].as_float().unwrap(),
                    op.operands[5].as_float().unwrap(),
                )),
                "Tj" => {
                    assert_ne!(op.operands[0].as_str().unwrap(), [0, 0]);
                    shown += 1;
                }
                "cm" => {
                    transform = Some(
                        op.operands
                            .iter()
                            .map(|o| o.as_float().unwrap())
                            .collect::<Vec<_>>(),
                    )
                }
                "Do" => {
                    images += 1;
                    matrices.push(transform.take().unwrap());
                }
                "BDC" if op.operands[1].as_dict().is_ok_and(|d| d.has(b"ActualText")) => {
                    replacements += 1
                }
                _ => {}
            }
        }
        assert_eq!(images, page["layout"]["images"].as_array().unwrap().len());
        for (matrix, expected) in matrices
            .iter()
            .zip(book["imageMatrices"][number].as_array().unwrap())
        {
            for (i, actual) in matrix.iter().enumerate() {
                assert!((*actual as f64 - expected[i].as_f64().unwrap()).abs() < 0.001);
            }
        }
        if page["layout"]["lines"].as_array().unwrap().iter().any(|l| {
            let text = l["text"].as_str().unwrap();
            text.contains("small caps") || text.contains("x\u{301}")
        }) {
            assert!(replacements > 0);
        }
        let mut expected = page["lines"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|runs| runs.as_array().unwrap())
            .chain((!page["label"].is_null()).then_some(&page["label"]))
            .flat_map(|r| r["glyphs"].as_array().unwrap())
            .map(|g| {
                (
                    g["x"].as_f64().unwrap() as f32,
                    g["y"].as_f64().unwrap() as f32,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(shown, expected.len());
        assert_eq!(positions.len(), expected.len());
        positions.sort_by(|a, b| a.partial_cmp(b).unwrap());
        expected.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for ((x, y), (a, b)) in positions.into_iter().zip(expected) {
            assert!((x - a).abs() <= 0.001 && (y - b).abs() <= 0.001);
        }
    }
}

#[test]
fn document_styles_and_leading_blank_lines_survive_pdf_encoding() {
    let mut job =
        PreparedJob::from_fixture_with_profile("full-model-v13.json", "generic-digital-pdf-v1");
    job.request["protocolVersion"] = json!(15);
    let mut sheet: Value = serde_json::from_str(include_str!(
        "../../Lorekeeper/Fonts/manuscript-typography-v2.json"
    ))
    .unwrap();
    sheet["body"]["fontFamilyKey"] = json!("mono");
    sheet["body"]["italic"] = json!(true);
    sheet["body"]["fontSizePoints"] = json!(11);
    sheet["body"]["lineHeight"] = json!(1.45);
    sheet["body"]["spaceAfterPoints"] = json!(3.25);
    job.request["document"]["typography"] = sheet;
    let chapter = &mut job.request["document"]["sections"][0]["chapters"][0];
    chapter["includeHeading"] = json!(false);
    let blocks = chapter["blocks"].as_array_mut().unwrap();
    blocks.splice(0..0,[
        json!({"id":"space1","type":"Paragraph","content":[]}),
        json!({"id":"space2","type":"Paragraph","content":[]}),
        json!({"id":"intro","type":"Paragraph","content":[{"type":"Text","text":" Opening \n\n Again ","marks":[]}]}),
    ]);
    job.write_request();
    let book = proof(&job);
    let lines = book["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["layout"]["lines"].as_array().unwrap())
        .filter(|l| {
            matches!(
                l["semanticId"].as_str(),
                Some("space1" | "space2" | "intro")
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), 5);
    for (line, (start, end)) in lines
        .iter()
        .zip([(0, 0), (0, 0), (0, 9), (10, 10), (11, 18)])
    {
        assert_eq!(line["sourceStartUtf16"], start);
        assert_eq!(line["sourceEndUtf16"], end);
    }
    for i in 0..4 {
        let step = 11.0 * 1.45 + if i < 2 { 3.25 } else { 0.0 };
        let advance = lines[i]["y"].as_f64().unwrap() - lines[i + 1]["y"].as_f64().unwrap();
        assert!((advance - step).abs() < 0.001, "baseline advance {advance}");
    }
    assert_eq!(lines[2]["text"], " Opening ");
    assert_eq!(lines[4]["text"], " Again ");
    assert_eq!(lines[2]["runs"][0]["face"], "MonoItalic");
    assert_eq!(lines[4]["runs"][0]["face"], "MonoItalic");
    let output = job.render();
    assert!(output.status.success(), "{}", stderr(&output));
    compare_positions(&book, &job.artifact(&response(&output), "book-pdf"));
}

#[test]
fn resolved_clusters_preserve_ligatures_and_combining_marks() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"][1]["content"] = json!([{
        "type":"Text","text":"office office x\u{301} x","marks":[]
    }]);
    job.write_request();
    let book = proof(&job);
    let glyphs = book["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["lines"].as_array().unwrap())
        .flat_map(|l| l.as_array().unwrap())
        .flat_map(|r| r["glyphs"].as_array().unwrap())
        .collect::<Vec<_>>();
    assert!(
        glyphs
            .iter()
            .any(|g| g["end"].as_u64().unwrap() > g["start"].as_u64().unwrap() + 1)
    );
    compare_positions(&book, &job.artifact(&response(&job.render()), "book-pdf"));
}

#[test]
fn resolved_pages_match_encoded_glyphs_and_images() {
    for fixture in ["rich-content-v14.json", "full-model-v13.json"] {
        let job = PreparedJob::from_fixture_with_profile(fixture, "generic-digital-pdf-v1");
        let book = proof(&job);
        let output = job.render();
        assert!(output.status.success(), "{}", stderr(&output));
        compare_positions(&book, &job.artifact(&response(&output), "book-pdf"));
    }
}

#[test]
fn v14_fixture_renders_rich_tables_and_note_atoms() {
    let job =
        PreparedJob::from_fixture_with_profile("rich-content-v14.json", "generic-digital-pdf-v1");
    let trace = job.layout_trace();
    let lines = trace["pages"]
        .as_array()
        .expect("layout pages")
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .collect::<Vec<_>>();
    assert!(lines.iter().any(|line| {
        line["semanticParentId"] == "footnotes"
            && line["text"]
                .as_str()
                .is_some_and(|text| text.contains("A retained note."))
    }));
    assert!(lines.iter().any(|line| {
        line["semanticId"] == "paragraph-a"
            && line["runs"].as_array().is_some_and(|runs| {
                runs.iter().any(|run| {
                    run["text"] == "1" && run["baselineShiftEm"].as_f64().unwrap_or_default() > 0.0
                })
            })
    }));
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert_eq!(response["protocolVersion"], 15);
    assert!(response["pageMap"].as_array().is_some_and(|entries| {
        entries
            .iter()
            .any(|entry| entry["blockId"] == "table-block-a")
    }));
}

#[test]
fn v15_footnote_artwork_fits_or_reports_unplaceable_content() {
    for (width, fits) in [(20, true), (100, false)] {
        let mut job = PreparedJob::from_fixture_with_profile(
            "rich-content-v14.json",
            "generic-digital-pdf-v1",
        );
        job.request["protocolVersion"] = json!(15);
        job.request["document"]["sections"][0]["chapters"][0]["notes"][0]["content"] = json!([{
            "id":"note-image", "type":"Figure", "assetId":"90000000-0000-0000-0000-000000000001",
            "altText":"An illustration in a note", "decorative":false,
            "presentation":{"widthPercent":width,"captionPlacement":"Below","fit":"Contain"},
            "content":[{"type":"Text","text":"A retained caption.","marks":[]}]
        }]);
        job.write_request();
        if fits {
            let trace = job.layout_trace();
            let image = trace["pages"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|page| page["images"].as_array().unwrap())
                .find(|image| image["semanticParentId"] == "footnotes")
                .expect("retained note artwork");
            assert_eq!(image["altText"], "An illustration in a note");
            assert!(image["y"].as_f64().unwrap() >= 54.0);
        }
        let output = job.render();
        if fits {
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stdout)
            );
        } else {
            assert!(has_diagnostic(
                &response(&output),
                "UnplaceableFootnoteContent"
            ));
        }
    }
}

#[test]
fn v15_footnotes_reserve_space_at_references_and_continue_with_styled_table_atoms() {
    let mut job =
        PreparedJob::from_fixture_with_profile("rich-content-v14.json", "generic-digital-pdf-v1");
    job.request["protocolVersion"] = json!(15);
    let chapter = &mut job.request["document"]["sections"][0]["chapters"][0];
    let atom = chapter["blocks"][0]["content"]
        .as_array_mut()
        .unwrap()
        .pop()
        .unwrap();
    chapter["blocks"][1]["table"]["rows"][1]["cells"][1]["content"][0]["content"] = json!([
        {"type":"Text","text":"Styled evidence", "marks":[{"type":"Emphasis"}]}, atom
    ]);
    chapter["notes"][0]["content"][0]["content"][0]["text"] = json!(
        "A long retained note with citation formatting and measured line wrapping. ".repeat(90)
    );
    chapter["notes"][0]["content"][0]["content"][0]["marks"] = json!([{"type":"Emphasis"}]);
    job.write_request();
    let trace = job.layout_trace();
    let pages = trace["pages"].as_array().unwrap();
    for page in pages {
        let painted_lines = page["paintOrder"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|item| item["kind"] == "line")
            .count();
        assert!(
            painted_lines == 0 || painted_lines == page["lines"].as_array().unwrap().len(),
            "a fixed paint order must draw every line, including the note region"
        );
    }
    let reference_page = pages
        .iter()
        .position(|page| {
            page["lines"].as_array().unwrap().iter().any(|line| {
                line["runs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|run| run["noteReferenceId"].as_str().is_some())
            })
        })
        .expect("table reference retains identity");
    let mut continuation = false;
    for (index, page) in pages.iter().enumerate() {
        let lines = page["lines"].as_array().unwrap();
        let notes = lines
            .iter()
            .filter(|line| line["semanticParentId"] == "footnotes")
            .collect::<Vec<_>>();
        if notes.is_empty() {
            continue;
        }
        assert!(
            index >= reference_page,
            "notes cannot precede their reference"
        );
        if index == reference_page {
            assert!(notes.len() >= 2, "reference page notes: {notes:?}");
        }
        let top = notes
            .iter()
            .map(|line| line["y"].as_f64().unwrap())
            .fold(0.0, f64::max);
        assert!(top <= 54.0 + (648.0 - 108.0) * 0.4, "40% reservation bound");
        for line in lines
            .iter()
            .filter(|line| line["semanticParentId"] != "footnotes" && line["artifact"] != true)
        {
            assert!(
                line["y"].as_f64().unwrap() > top,
                "body must remain above the note region"
            );
        }
        continuation |= notes
            .iter()
            .any(|line| line["text"].as_str().unwrap().contains("(continued)"));
        assert!(
            notes
                .iter()
                .flat_map(|line| line["runs"].as_array().unwrap())
                .any(|run| run["face"]
                    .as_str()
                    .is_some_and(|face| face.contains("Italic"))),
            "note italics survive continuation"
        );
    }
    assert!(continuation);
    assert!(
        pages[reference_page]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line["semanticParentId"] == "footnotes")
    );
    let output = job.render();
    assert!(output.status.success(), "stderr={}", stderr(&output));
}

#[test]
fn v15_renders_citation_text_and_generated_back_matter() {
    let mut job =
        PreparedJob::from_fixture_with_profile("rich-content-v14.json", "generic-digital-pdf-v1");
    job.request["protocolVersion"] = json!(15);
    job.request["document"]["sections"][0]["chapters"][0]["blocks"][0]["content"]
        .as_array_mut()
        .expect("paragraph content")
        .insert(
            1,
            json!({
                "id": "citation-a",
                "type": "Citation",
                "text": "(Nguyen, 2024, p. 42)",
                "marks": []
            }),
        );
    job.request["document"]["citationBackMatter"] = json!({
        "notes": [{
            "containerId": "chapter:20000000-0000-0000-0000-000000000001",
            "title": "Tables and notes",
            "entries": [{"number": 1, "runs": [
                {"text": "Linh Nguyen, "}, {"text": "Maps of Quiet Water", "italic": true}, {"text": ", 42."}
            ]}]
        }],
        "bibliographyTitle": "Bibliography",
        "entries": [{"runs": [
            {"text": "Nguyen, Linh. "}, {"text": "Maps of Quiet Water", "italic": true},
            {"text": ". North Window Press, 2024."}
        ]}],
        "diagnostics": []
    });
    job.request["document"]["sections"][0]["chapters"][0]["notes"][0]["kind"] = json!("Endnote");
    job.write_request();

    let trace = job.layout_trace();
    let text = trace["pages"]
        .as_array()
        .expect("layout pages")
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .filter_map(|line| line["text"].as_str())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(text.contains("(Nguyen, 2024, p. 42)"));
    assert_eq!(text.matches("Endnotes").count(), 1);
    assert!(text.contains("Author notes"));
    assert!(text.contains("Citations"));
    assert!(text.find("Endnotes").unwrap() < text.find("Bibliography").unwrap());
    assert!(text.contains("Linh Nguyen, Maps of Quiet Water, 42."));
    assert!(text.contains("Bibliography"));
    assert!(text.contains("Nguyen, Linh. Maps of Quiet Water."));
}

#[test]
fn v15_list_markers_preserve_resolved_numbers_and_nesting() {
    // Typography evidence matrix: semantic list markers and hanging indentation.
    let mut job =
        PreparedJob::from_fixture_with_profile("rich-content-v14.json", "generic-digital-pdf-v1");
    job.request["protocolVersion"] = json!(15);
    let chapter = &mut job.request["document"]["sections"][0]["chapters"][0];
    chapter["notes"] = json!([]);
    chapter["blocks"] = json!([
        {"id":"list-first","type":"ListItem","list":{"id":"sequence","ordered":true,"level":0,"start":7},
            "content":[{"type":"Text","text":"First numbered item","marks":[]}]},
        {"id":"list-nested","type":"ListItem","list":{"id":"sequence","ordered":true,"level":1,"start":1},
            "content":[{"type":"Text","text":"Nested numbered item","marks":[]}]},
        {"id":"list-second","type":"ListItem","list":{"id":"sequence","ordered":true,"level":0,"start":8},
            "content":[{"type":"Text","text":"Second numbered item","marks":[]}]}
    ]);
    job.write_request();
    let trace = job.layout_trace();
    let lines = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .collect::<Vec<_>>();
    let marker = |text: &str| {
        lines
            .iter()
            .find(|line| line["artifact"] == true && line["text"] == text)
            .unwrap()
    };
    assert!(marker("1. ")["x"].as_f64().unwrap() > marker("7. ")["x"].as_f64().unwrap());
    assert_eq!(marker("8. ")["x"], marker("7. ")["x"]);
    let output = job.render();
    assert!(output.status.success(), "stderr={}", stderr(&output));
}

#[test]
fn v15_repeated_designed_pages_keep_note_occurrences_and_atom_range_offsets() {
    // Composition and publication evidence: stored frame offsets exclude reference atoms.
    let mut job =
        PreparedJob::from_fixture_with_profile("rich-content-v14.json", "generic-digital-pdf-v1");
    job.request["protocolVersion"] = json!(15);
    let chapter = &mut job.request["document"]["sections"][0]["chapters"][0];
    chapter["notes"] = json!([]);
    chapter["blocks"] = json!([
        {"id":"first-placement","type":"DesignedPage","designedPageId":"shared"},
        {"id":"second-placement","type":"DesignedPage","designedPageId":"shared"}
    ]);
    chapter["designedPages"] = json!([]);
    for (placement, number) in [("first-placement", 1), ("second-placement", 2)] {
        chapter["designedPages"].as_array_mut().unwrap().push(json!({
            "id":"shared", "placementId":placement, "name":"Shared page", "revision":0,
            "semanticBlocks":[{"id":"copy","type":"Paragraph","content":[
                {"id":"ref","type":"NoteReference","noteId":"note","text":"","marks":[]},
                {"type":"Text","text":"Text","marks":[]},
                {"id":"cite","type":"Citation","text":"(River, 2024)","marks":[]}
            ]}],
            "semanticNotes":[{"id":"note","kind":"Endnote","number":number,
                "content":[{"id":"note-body","type":"Paragraph","content":[{"type":"Text","text":"Repeated page note.","marks":[]}]}]}],
            "variants":[{"id":"variant","geometryKey":"page","revision":0,"scene":{
                "schemaVersion":1,
                "surface":{"kind":"IndependentPage","outputPageMode":"SingleSurface","widthPoints":432,"heightPoints":648,"bleedPoints":0,"safeInsetPoints":24},
                "layers":[{"id":"layer","name":"Text","order":0,"visible":true}],
                "objects":[{"id":"frame","layerId":"layer","kind":"Text","visible":true,
                    "bounds":{"xPercent":10,"yPercent":10,"widthPercent":80,"heightPercent":20},
                    "contentReferences":[{"blockId":"copy","startOffset":0,"endOffset":4}],
                    "fontFamilyKey":"serif","fontSizePoints":11,"semanticRole":"Paragraph","readingOrder":1}]
            }}]
        }));
    }
    job.write_request();
    let trace = job.layout_trace();
    let lines = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .collect::<Vec<_>>();
    for number in [1, 2] {
        assert!(
            lines.iter().any(|line| line["text"]
                .as_str()
                .is_some_and(|text| text.contains(&format!("{number}Text(River, 2024)")))),
            "missing reference occurrence {number}: {lines:?}"
        );
        assert!(lines.iter().any(|line| {
            line["text"]
                .as_str()
                .is_some_and(|text| text.contains(&format!("{number}. Repeated page note.")))
        }));
    }
    for page in job.request["document"]["sections"][0]["chapters"][0]["designedPages"]
        .as_array_mut()
        .unwrap()
    {
        page["semanticNotes"][0]["kind"] = json!("Footnote");
    }
    job.write_request();
    let trace = job.layout_trace();
    let designed = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|page| page["kind"] == "DesignedPage")
        .collect::<Vec<_>>();
    assert_eq!(designed.len(), 2);
    for (index, page) in designed.iter().enumerate() {
        assert!(page["lines"].as_array().unwrap().iter().any(|line| {
            line["semanticParentId"] == "footnotes"
                && line["text"]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("{}.", index + 1))
        }));
    }
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
}

#[test]
fn v13_rejects_legacy_designed_page_names() {
    let mut job = PreparedJob::from_fixture("full-model-v13.json");
    job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"] = json!([]);
    job.write_request();

    let output = job.render();
    assert!(!output.status.success());
    assert!(has_diagnostic(
        &response(&output),
        "PRESS_LEGACY_DESIGNED_PAGE_CONTRACT"
    ));
}

#[test]
fn interior_scope_emits_only_validated_interior_artifacts() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["renderScope"] = json!("interior");
    job.write_request();

    let output = job.render();
    assert!(output.status.success(), "stderr={}", stderr(&output));
    let response = response(&output);
    let kinds = response["artifacts"]
        .as_array()
        .expect("artifact array")
        .iter()
        .map(|artifact| artifact["kind"].as_str().expect("artifact kind"))
        .collect::<Vec<_>>();
    assert_eq!(kinds, ["interior-pdf"]);
    assert_eq!(response["evidence"]["validationStatus"], "validated");
}

#[test]
fn cover_scope_requires_trusted_pagination_and_emits_only_the_cover_set() {
    let mut missing_count = PreparedJob::new("kdp-paperback-v1");
    missing_count.request["renderScope"] = json!("cover");
    missing_count.write_request();
    let failed = missing_count.render();
    assert!(!failed.status.success());
    assert!(has_diagnostic(
        &response(&failed),
        "PRESS_INTERIOR_PAGE_COUNT_REQUIRED"
    ));

    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["renderScope"] = json!("cover");
    job.request["interiorPageCount"] = json!(64);
    job.write_request();
    let output = job.render();
    assert!(output.status.success(), "stderr={}", stderr(&output));
    let response = response(&output);
    let kinds = response["artifacts"]
        .as_array()
        .expect("artifact array")
        .iter()
        .map(|artifact| artifact["kind"].as_str().expect("artifact kind"))
        .collect::<Vec<_>>();
    assert_eq!(kinds, ["perfect-bound-cover-pdf"]);
    assert!(response["pageMap"].as_array().is_some_and(Vec::is_empty));
}

#[test]
fn cover_preview_returns_pdf_warnings_without_production_evidence() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["renderScope"] = json!("cover");
    job.request["renderMode"] = json!("preview");
    job.request["interiorPageCount"] = json!(64);
    job.request["cover"]["isbn"] = json!("9780306406158");
    job.write_request();

    let output = job.render();
    assert!(output.status.success(), "stderr={}", stderr(&output));
    let response = response(&output);
    assert_eq!(response["evidence"], Value::Null);
    assert!(!has_diagnostic(&response, "PRESS_IMAGE_DPI_LOW"));
    assert!(has_diagnostic(&response, "PRESS_EAN13_INVALID"));
    assert_eq!(response["artifacts"][0]["kind"], "perfect-bound-cover-pdf");
}

#[test]
fn kdp_fixture_renders_pdf_17_with_complete_semantic_evidence() {
    let job = PreparedJob::new("kdp-paperback-v1");
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert_eq!(response["protocolVersion"], 15);
    assert_eq!(response["rendererVersion"], "2.4.0");
    assert_eq!(response["status"], "completed");
    assert_eq!(response["evidence"]["validationStatus"], "validated");
    assert_eq!(response["evidence"]["pdfVersion"], "1.7");
    assert_eq!(response["evidence"]["tocConverged"], true);
    assert_eq!(response["evidence"]["hasEncryption"], false);
    assert_eq!(response["evidence"]["hasTransparency"], false);
    assert_eq!(response["evidence"]["annotationCount"], 0);
    assert_eq!(response["evidence"]["fontsEmbedded"], true);
    assert_eq!(response["evidence"]["toUnicodeMapsPresent"], true);
    let progress: Value = serde_json::from_slice(
        &fs::read(job.root.path().join("progress.json")).expect("render progress sidecar"),
    )
    .expect("render progress JSON");
    assert_eq!(progress["jobId"], response["jobId"]);
    assert_eq!(progress["percent"], 100);
    assert_eq!(progress["message"], "Render complete");
    assert!(
        response["evidence"]["minimumEffectiveDpi"]
            .as_f64()
            .is_some_and(|dpi| dpi > 0.0)
    );
    assert!(!has_diagnostic(&response, "PRESS_IMAGE_DPI_LOW"));

    let page_map = response["pageMap"].as_array().expect("page map");
    for block in 1..=8 {
        let block_id = format!("60000000-0000-0000-0000-{block:012}");
        assert!(page_map.iter().any(|entry| entry["blockId"] == block_id));
    }
    let features = response["evidence"]["renderedFeatures"]
        .as_array()
        .expect("rendered features");
    for feature in [
        "flow-figure",
        "designed-page",
        "publication-section",
        "dedicated-cover",
        "inline-marks",
    ] {
        assert!(features.iter().any(|value| value == feature), "{feature}");
    }

    let interior = job.artifact(&response, "interior-pdf");
    let inspection = inspect(&interior);
    assert_eq!(inspection.version, "1.7");
    assert!(inspection.page_count > 0);
    assert!(inspection.all_fonts_embedded);
    assert!(inspection.all_fonts_have_to_unicode);
    assert!(
        inspection.font_count >= 3,
        "mixed serif, emphasis, and heading typography must use distinct embedded subsets"
    );
    assert!(!inspection.encrypted);
    assert_eq!(inspection.annotations, 0);
    assert!(inspection.image_xobjects > 0);

    let cover = job.artifact(&response, "cover-pdf");
    let cover_inspection = inspect(&cover);
    assert_eq!(cover_inspection.page_count, 1);
    assert!(cover_inspection.page_width > 12.0 * 72.0);
    assert!(cover_inspection.all_fonts_embedded);
}

#[test]
fn publication_sections_render_in_anchor_order_with_dynamic_contents() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["document"]["publicationSections"] = json!([
        {
            "id": "21000000-0000-0000-0000-000000000001",
            "title": "Title page",
            "kind": "TitlePage",
            "systemRole": "Title",
            "anchor": "Front",
            "localOrder": 0,
            "blocks": [{
                "id": "31000000-0000-0000-0000-000000000001",
                "type": "Heading",
                "styleRole": "chapter-title",
                "content": [{ "type": "Text", "text": "The Cartographer's Lantern", "marks": [] }]
            }],
            "pageCompositions": []
        },
        {
            "id": "21000000-0000-0000-0000-000000000002",
            "title": "Contents",
            "kind": "Contents",
            "systemRole": "Contents",
            "anchor": "Front",
            "localOrder": 1,
            "blocks": [],
            "pageCompositions": []
        },
        {
            "id": "21000000-0000-0000-0000-000000000003",
            "title": "About the author",
            "kind": "AboutAuthor",
            "systemRole": "None",
            "anchor": "Back",
            "localOrder": 0,
            "blocks": [{
                "id": "31000000-0000-0000-0000-000000000003",
                "type": "Paragraph",
                "styleRole": "body",
                "content": [{ "type": "Text", "text": "Mara Vale charts imaginary borders.", "marks": [] }]
            }],
            "pageCompositions": []
        }
    ]);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    assert_eq!(rendered["status"], "completed");
    let features = rendered["evidence"]["renderedFeatures"]
        .as_array()
        .expect("rendered features");
    assert!(features.iter().any(|value| value == "publication-section"));
    let page_map = rendered["pageMap"].as_array().expect("page map");
    assert!(
        page_map
            .iter()
            .any(|entry| entry["blockId"] == "31000000-0000-0000-0000-000000000001")
    );
    assert!(
        page_map
            .iter()
            .any(|entry| entry["blockId"] == "31000000-0000-0000-0000-000000000003")
    );
    assert!(inspect(&job.artifact(&rendered, "interior-pdf")).page_count >= 4);
}

#[test]
fn print_front_matter_preserves_configured_order_and_sides_with_advisory_warnings() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["document"]["sections"] = json!([]);
    // Authored front matter is not silently rewritten to match an optional convention.
    job.request["document"]["publicationSections"] = json!([
        {
            "id": "21000000-0000-0000-0000-000000000012",
            "title": "Copyright",
            "kind": "Copyright",
            "systemRole": "Copyright",
            "anchor": "Front",
            "localOrder": 0,
            "startSide": "Recto",
            "blocks": [{
                "id": "31000000-0000-0000-0000-000000000012",
                "type": "Paragraph",
                "styleRole": "body",
                "content": [{ "type": "Text", "text": "Copyright 2026 Mara Vale", "marks": [] }]
            }],
            "pageCompositions": []
        },
        {
            "id": "21000000-0000-0000-0000-000000000011",
            "title": "Title page",
            "kind": "TitlePage",
            "systemRole": "Title",
            "anchor": "Front",
            "localOrder": 1,
            "startSide": "Verso",
            "blocks": [{
                "id": "31000000-0000-0000-0000-000000000011",
                "type": "Heading",
                "styleRole": "chapter-title",
                "content": [{ "type": "Text", "text": "The Cartographer's Lantern", "marks": [] }]
            }],
            "pageCompositions": []
        }
    ]);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    assert_eq!(rendered["status"], "completed");
    let page_map = rendered["pageMap"].as_array().expect("page map");
    let title_page = page_map
        .iter()
        .find(|entry| entry["blockId"] == "31000000-0000-0000-0000-000000000011")
        .and_then(|entry| entry["pageNumber"].as_u64())
        .expect("title page map");
    let copyright_page = page_map
        .iter()
        .find(|entry| entry["blockId"] == "31000000-0000-0000-0000-000000000012")
        .and_then(|entry| entry["pageNumber"].as_u64())
        .expect("copyright page map");
    assert_eq!(
        copyright_page, 1,
        "configured copyright placement must be preserved"
    );
    assert_eq!(
        title_page, 2,
        "configured title placement must be preserved"
    );
    assert!(has_diagnostic(
        &rendered,
        "PRESS_FRONT_MATTER_ORDER_RECOMMENDATION"
    ));
    assert!(has_diagnostic(
        &rendered,
        "PRESS_FRONT_MATTER_SIDE_RECOMMENDATION"
    ));
}

#[test]
fn print_front_matter_places_the_numbered_parity_blank_before_contents() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["document"]["publicationSections"] = json!([
        {
            "id": "21000000-0000-0000-0000-000000000031",
            "title": "Title page",
            "kind": "TitlePage",
            "systemRole": "Title",
            "anchor": "Front",
            "localOrder": 0,
            "startSide": "Recto",
            "blocks": [{
                "id": "31000000-0000-0000-0000-000000000031",
                "type": "Heading",
                "styleRole": "chapter-title",
                "content": [{ "type": "Text", "text": "The Cartographer's Lantern", "marks": [] }]
            }],
            "pageCompositions": []
        },
        {
            "id": "21000000-0000-0000-0000-000000000032",
            "title": "Copyright",
            "kind": "Copyright",
            "systemRole": "Copyright",
            "anchor": "Front",
            "localOrder": 1,
            "startSide": "Verso",
            "blocks": [{
                "id": "31000000-0000-0000-0000-000000000032",
                "type": "Paragraph",
                "styleRole": "body",
                "content": [{ "type": "Text", "text": "Copyright 2026 Mara Vale", "marks": [] }]
            }],
            "pageCompositions": []
        },
        {
            "id": "21000000-0000-0000-0000-000000000033",
            "title": "Custom front matter",
            "kind": "Custom",
            "systemRole": "None",
            "anchor": "Front",
            "localOrder": 2,
            "startSide": "Next",
            "blocks": [{
                "id": "31000000-0000-0000-0000-000000000033",
                "type": "Paragraph",
                "styleRole": "body",
                "content": [{ "type": "Text", "text": "Custom front matter copy", "marks": [] }]
            }],
            "pageCompositions": []
        },
        {
            "id": "21000000-0000-0000-0000-000000000034",
            "title": "Contents",
            "kind": "Contents",
            "systemRole": "Contents",
            "anchor": "Front",
            "localOrder": 3,
            "startSide": "Recto",
            "blocks": [],
            "pageCompositions": []
        }
    ]);
    job.write_request();

    let output = job.render();
    assert!(output.status.success(), "{}", stderr(&output));
    let rendered = response(&output);
    let custom_page = rendered["pageMap"]
        .as_array()
        .expect("page map")
        .iter()
        .find(|entry| entry["blockId"] == "31000000-0000-0000-0000-000000000033")
        .and_then(|entry| entry["pageNumber"].as_u64())
        .expect("custom front matter page");
    assert_eq!(
        custom_page, 3,
        "next-available custom front matter must follow copyright directly"
    );

    let pdf = Document::load(job.artifact(&rendered, "interior-pdf")).expect("KDP PDF");
    let custom_text = pdf.extract_text(&[3]).expect("custom front matter text");
    assert!(custom_text.contains("Custom front matter copy"));
    let blank_text = pdf.extract_text(&[4]).expect("blank-leaf folio text");
    assert_eq!(
        blank_text.trim(),
        "iii",
        "the deliberate parity blank before Contents must carry and advance the front-matter folio"
    );
    let contents_text = pdf.extract_text(&[5]).expect("Contents text");
    assert!(contents_text.contains("Contents"));
}

#[test]
fn print_facing_designed_pages_begin_on_a_verso_leaf() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    let mut designed_chapter = job.request["document"]["sections"][0]["chapters"][1].clone();
    designed_chapter["includeHeading"] = json!(false);
    designed_chapter["synopsis"] = json!("");
    job.request["document"]["publicationSections"] = json!([]);
    job.request["document"]["sections"] = json!([{
        "id": "40000000-0000-0000-0000-000000000010",
        "title": "Picture Book",
        "includePage": false,
        "includeHeading": false,
        "chapters": [designed_chapter]
    }]);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    assert_eq!(rendered["status"], "completed");
    let first_leaf = rendered["pageMap"]
        .as_array()
        .expect("page map")
        .iter()
        .find(|entry| entry["blockId"] == "60000000-0000-0000-0000-000000000005")
        .and_then(|entry| entry["pageNumber"].as_u64())
        .expect("Designed Page map");
    assert_eq!(
        first_leaf, 2,
        "a facing spread must begin on the left/verso leaf"
    );
}

#[test]
fn print_copyright_can_fill_recto_before_a_title_spread() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    let composition =
        job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0].clone();
    let composition_id = composition["id"].as_str().expect("composition ID");
    job.request["document"]["sections"] = json!([]);
    job.request["document"]["publicationSections"] = json!([
        {
            "id": "21000000-0000-0000-0000-000000000022",
            "title": "Copyright",
            "kind": "Copyright",
            "systemRole": "Copyright",
            "anchor": "Front",
            "localOrder": 0,
            "startSide": "Recto",
            "blocks": [{
                "id": "31000000-0000-0000-0000-000000000022",
                "type": "Paragraph",
                "styleRole": "body",
                "content": [{ "type": "Text", "text": "Copyright 2026 Mara Vale", "marks": [] }]
            }],
            "pageCompositions": []
        },
        {
            "id": "21000000-0000-0000-0000-000000000021",
            "title": "Title page",
            "kind": "TitlePage",
            "systemRole": "Title",
            "anchor": "Front",
            "localOrder": 1,
            "startSide": "Next",
            "blocks": [{
                "id": "31000000-0000-0000-0000-000000000021",
                "type": "DesignedPage",
                "styleRole": "designed-page",
                "pageCompositionId": composition_id,
                "content": []
            }],
            "pageCompositions": [composition]
        }
    ]);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    let page_map = rendered["pageMap"].as_array().expect("page map");
    let title_spread = page_map
        .iter()
        .find(|entry| entry["blockId"] == "31000000-0000-0000-0000-000000000021")
        .and_then(|entry| entry["pageNumber"].as_u64())
        .expect("title spread page map");
    let copyright = page_map
        .iter()
        .find(|entry| entry["blockId"] == "31000000-0000-0000-0000-000000000022")
        .and_then(|entry| entry["pageNumber"].as_u64())
        .expect("copyright page map");
    assert_eq!(copyright, 1, "copyright can occupy the opening recto leaf");
    assert_eq!(
        title_spread, 2,
        "the following title spread begins on a verso leaf"
    );
    let title_side_warning = rendered["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .any(|item| {
            item["code"] == "PRESS_FRONT_MATTER_SIDE_RECOMMENDATION"
                && item["sourceId"] == "21000000-0000-0000-0000-000000000021"
        });
    assert!(
        !title_side_warning,
        "a title spread already covers the recto and must not get a side recommendation"
    );
}

#[test]
fn kdp_pdf_17_flattens_composition_opacity_without_pdf_transparency() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"][0]["scene"]
        ["objects"][0]["opacity"] = json!(0.5);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    assert_eq!(rendered["status"], "completed");
    assert_eq!(rendered["evidence"]["pdfVersion"], "1.7");
    assert_eq!(rendered["evidence"]["hasTransparency"], false);
    assert!(!inspect(&job.artifact(&rendered, "interior-pdf")).transparency);
}

#[test]
fn kdp_flattens_translucent_text_background_into_lower_page_art() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["ink"] = json!("Color");
    let artwork = rgb_png(2, 1, &[255, 0, 0, 255, 0, 0]);
    fs::write(job.root.path().join("input/assets/pixel.png"), &artwork).expect("page artwork");
    job.request["assets"][0]["byteLength"] = json!(artwork.len());
    job.request["assets"][0]["sha256"] = json!(hex_hash(&artwork));
    job.request["assets"][0]["widthPixels"] = json!(2);
    let scene = &mut job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"]
        [0]["scene"];
    scene["surface"] = json!({
        "kind": "IndependentPage", "outputPageMode": "SingleSurface",
        "widthPoints": 432, "heightPoints": 648, "bleedPoints": 0,
        "safeInsetPoints": 36, "allowIndependentPdfPage": false
    });
    scene["objects"][0]["imageFit"] = json!("Stretch");
    let text = &mut job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"]
        [0]["scene"]["objects"][1];
    text["bounds"] =
        json!({ "xPercent": 0, "yPercent": 0, "widthPercent": 50, "heightPercent": 100 });
    text["fillColor"] = json!("#000000");
    text["backgroundColor"] = json!("#ffffff");
    text["backgroundOpacity"] = json!(0.5);
    job.write_request();

    let rendered = response(&job.render());
    assert_eq!(rendered["status"], "completed");
    assert_eq!(rendered["evidence"]["hasTransparency"], false);
    let pdf = Document::load(job.artifact(&rendered, "interior-pdf")).expect("KDP PDF");
    let flattened_samples = pdf
        .objects
        .values()
        .filter_map(|object| {
            let stream = object.as_stream().ok()?;
            matches!(stream.dict.get(b"Subtype"), Ok(Object::Name(name)) if name == b"Image")
                .then(|| stream.decompressed_content().expect("image samples"))
        })
        .collect::<Vec<_>>();
    assert!(
        flattened_samples
            .into_iter()
            .any(|samples| samples == [255, 128, 128, 255, 0, 0]),
        "the translucent white text background must be baked into the red page artwork"
    );
    assert!(!inspect(&job.artifact(&rendered, "interior-pdf")).transparency);
}

#[test]
fn print_pdfs_embed_photographic_rgb_art_as_high_quality_jpeg_and_keep_cmyk_lossless() {
    const WIDTH: u32 = 640;
    const HEIGHT: u32 = 480;
    let mut seed = 0x2545_f491_u32;
    let mut samples = Vec::with_capacity((WIDTH * HEIGHT * 3) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            for channel in 0..3 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let base = match channel {
                    0 => 40 + x * 160 / WIDTH,
                    1 => 60 + y * 140 / HEIGHT,
                    _ => 90 + (x + y) * 100 / (WIDTH + HEIGHT),
                } as i32;
                let grain = (seed >> 24) as i32 % 7 - 3;
                samples.push((base + grain).clamp(0, 255) as u8);
            }
        }
    }
    let artwork = rgb_png(WIDTH, HEIGHT, &samples);
    let prepare = |profile: &str| {
        let mut job = PreparedJob::new(profile);
        job.request["ink"] = json!("Color");
        fs::write(job.root.path().join("input/assets/pixel.png"), &artwork).expect("page artwork");
        job.request["assets"][0]["byteLength"] = json!(artwork.len());
        job.request["assets"][0]["sha256"] = json!(hex_hash(&artwork));
        job.request["assets"][0]["widthPixels"] = json!(WIDTH);
        job.request["assets"][0]["heightPixels"] = json!(HEIGHT);
        job.write_request();
        job
    };
    let image_streams = |document: &Document| {
        document
            .objects
            .values()
            .filter_map(|object| {
                let stream = object.as_stream().ok()?;
                matches!(stream.dict.get(b"Subtype"), Ok(Object::Name(name)) if name == b"Image")
                    .then(|| stream.clone())
            })
            .collect::<Vec<_>>()
    };
    let name = |stream: &lopdf::Stream, key: &[u8]| {
        stream
            .dict
            .get(key)
            .ok()
            .and_then(|value| value.as_name().ok())
            .map(<[u8]>::to_vec)
    };

    let kdp = prepare("kdp-paperback-v1");
    let rendered = response(&kdp.render());
    assert_eq!(rendered["status"], "completed");
    let pdf = Document::load(kdp.artifact(&rendered, "interior-pdf")).expect("KDP PDF");
    let photo = image_streams(&pdf)
        .into_iter()
        .find(|stream| {
            stream
                .dict
                .get(b"Width")
                .ok()
                .and_then(|value| value.as_i64().ok())
                == Some(WIDTH as i64)
        })
        .expect("photographic page art");
    assert_eq!(name(&photo, b"Filter").as_deref(), Some(&b"DCTDecode"[..]));
    assert_eq!(
        name(&photo, b"ColorSpace").as_deref(),
        Some(&b"DeviceRGB"[..])
    );
    assert!(
        photo.content.len() * 4 < samples.len(),
        "JPEG page art must be far smaller than its raw samples"
    );
    let mut decoder =
        zune_jpeg::JpegDecoder::new(zune_core::bytestream::ZCursor::new(&photo.content[..]));
    let decoded = decoder.decode().expect("embedded JPEG decodes");
    assert_eq!(
        decoder.dimensions(),
        Some((WIDTH as usize, HEIGHT as usize))
    );
    assert_eq!(decoded.len(), samples.len());
    let squared_error = decoded
        .iter()
        .zip(&samples)
        .map(|(left, right)| (i64::from(*left) - i64::from(*right)).pow(2))
        .sum::<i64>() as f64
        / samples.len() as f64;
    let psnr = 10.0 * (255.0_f64 * 255.0 / squared_error.max(f64::EPSILON)).log10();
    // The per-pixel grain is a worst case for JPEG; 40 dB is the conventional visually lossless bound.
    assert!(
        psnr >= 40.0,
        "JPEG page art must keep its look; PSNR was {psnr:.1} dB"
    );
    assert!(inspect(&kdp.artifact(&rendered, "interior-pdf")).device_rgb);

    let ingram = prepare("ingram-paperback-pdfx1a-v1");
    let output = ingram.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    assert_eq!(rendered["status"], "completed");
    let pdf = Document::load(ingram.artifact(&rendered, "interior-pdf")).expect("Ingram PDF");
    let cmyk = image_streams(&pdf)
        .into_iter()
        .filter(|stream| name(stream, b"ColorSpace").as_deref() == Some(&b"DeviceCMYK"[..]))
        .collect::<Vec<_>>();
    assert!(
        !cmyk.is_empty(),
        "the Ingram interior must embed CMYK page art"
    );
    assert!(
        cmyk.iter()
            .all(|stream| name(stream, b"Filter").as_deref() == Some(&b"FlateDecode"[..])),
        "PDF/X-1a CMYK rasters stay lossless so total ink can be verified exactly"
    );
}

#[test]
fn kdp_omits_a_fully_transparent_text_background() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["ink"] = json!("Color");
    let scene = &mut job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"]
        [0]["scene"];
    scene["surface"] = json!({
        "kind": "IndependentPage", "outputPageMode": "SingleSurface",
        "widthPoints": 432, "heightPoints": 648, "bleedPoints": 0,
        "safeInsetPoints": 36, "allowIndependentPdfPage": false
    });
    scene["objects"][0]["imageFit"] = json!("Contain");
    let text = &mut scene["objects"][1];
    text["fillColor"] = json!("#000000");
    text["backgroundColor"] = json!("#ffffff");
    text["backgroundOpacity"] = json!(0);
    job.write_request();

    let rendered = response(&job.render());
    assert_eq!(rendered["status"], "completed");
    assert_eq!(rendered["evidence"]["hasTransparency"], false);
    let page_number = rendered["pageMap"]
        .as_array()
        .expect("page map")
        .iter()
        .find(|entry| entry["blockId"] == "60000000-0000-0000-0000-000000000005")
        .and_then(|entry| entry["pageNumber"].as_u64())
        .expect("designed page number") as u32;
    let pdf = Document::load(job.artifact(&rendered, "interior-pdf")).expect("KDP PDF");
    let page_id = pdf.get_pages()[&page_number];
    let page_content = pdf.get_page_content(page_id);
    let content = String::from_utf8_lossy(&page_content);
    assert!(
        !content.contains("1 1 1 rg"),
        "a zero-opacity white background must not become an opaque white rectangle"
    );
}

#[test]
fn ingram_flattens_composition_opacity_without_pdf_transparency() {
    let mut job = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"][0]["scene"]
        ["objects"][0]["opacity"] = json!(0.5);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    assert_eq!(rendered["status"], "completed");
    assert_eq!(rendered["evidence"]["pdfVersion"], "1.3");
    assert_eq!(rendered["evidence"]["hasTransparency"], false);
    let inspection = inspect(&job.artifact(&rendered, "interior-pdf"));
    assert!(inspection.pdfx_1a);
    assert!(!inspection.transparency);
}

#[test]
fn ingram_flattens_translucent_shape_into_lower_page_art() {
    let mut job = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    let artwork = rgb_png(256, 256, &vec![192; 256 * 256 * 3]);
    fs::write(job.root.path().join("input/assets/pixel.png"), &artwork).expect("page artwork");
    job.request["assets"][0]["byteLength"] = json!(artwork.len());
    job.request["assets"][0]["sha256"] = json!(hex_hash(&artwork));
    job.request["assets"][0]["widthPixels"] = json!(256);
    job.request["assets"][0]["heightPixels"] = json!(256);
    let objects =
        job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"][0]
            ["scene"]["objects"]
            .as_array_mut()
            .expect("composition objects");
    objects.push(json!({
        "id": "74000000-0000-0000-0000-000000000099",
        "layerId": "73000000-0000-0000-0000-000000000001",
        "kind": "Rectangle",
        "bounds": { "xPercent": 10, "yPercent": 10, "widthPercent": 25, "heightPercent": 25 },
        "fillColor": "#ff0000",
        "strokeColor": "transparent",
        "strokeWidthPoints": 0,
        "opacity": 0.5,
        "semanticRole": "Artifact",
        "zIndex": 4
    }));
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    assert_eq!(rendered["status"], "completed");
    assert_eq!(rendered["evidence"]["hasTransparency"], false);
    assert!(!inspect(&job.artifact(&rendered, "interior-pdf")).transparency);
}

#[test]
fn ingram_flattens_decorative_text_shadow_into_lower_page_art() {
    let mut job = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    let artwork = rgb_png(256, 256, &vec![192; 256 * 256 * 3]);
    fs::write(job.root.path().join("input/assets/pixel.png"), &artwork).expect("page artwork");
    job.request["assets"][0]["byteLength"] = json!(artwork.len());
    job.request["assets"][0]["sha256"] = json!(hex_hash(&artwork));
    job.request["assets"][0]["widthPixels"] = json!(256);
    job.request["assets"][0]["heightPixels"] = json!(256);
    let text = &mut job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"]
        [0]["scene"]["objects"][1];
    text["textShadow"] = json!("Soft");
    text["backgroundOpacity"] = json!(0);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    assert_eq!(rendered["status"], "completed");
    assert_eq!(rendered["evidence"]["hasTransparency"], false);
    let interior_path = job.artifact(&rendered, "interior-pdf");
    assert!(!inspect(&interior_path).transparency);
    let pdf = Document::load(&interior_path).expect("Ingram PDF");
    let page_numbers = pdf.get_pages().keys().copied().collect::<Vec<_>>();
    assert!(
        pdf.extract_text(&page_numbers)
            .expect("selectable semantic text")
            .contains("The sea occupied both leaves."),
        "decorative-shadow flattening must retain the semantic text"
    );
    assert!(
        pdf.objects
            .values()
            .filter_map(|object| {
                let stream = object.as_stream().ok()?;
                matches!(stream.dict.get(b"Subtype"), Ok(Object::Name(name)) if name == b"Image")
                    .then(|| stream.decompressed_content().expect("image samples"))
            })
            .any(|samples| samples.windows(2).any(|pair| pair[0] != pair[1])),
        "the decorative shadow must be baked into the otherwise uniform page artwork"
    );
}

#[test]
fn ingram_rejects_translucent_semantic_text_over_lower_page_art() {
    let mut job = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    let text = &mut job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"]
        [0]["scene"]["objects"][1];
    text["opacity"] = json!(0.5);
    text["backgroundOpacity"] = json!(0);
    job.write_request();

    let rendered = response(&job.render());
    assert_eq!(rendered["status"], "failed");
    assert!(has_diagnostic(&rendered, "PRESS_PDFX_TRANSPARENCY_OVERLAP"));
    assert!(rendered["artifacts"].as_array().unwrap().is_empty());
}

#[test]
fn digital_pdf_is_one_tagged_book_with_the_front_cover_as_page_one() {
    let job = PreparedJob::new("generic-digital-pdf-v1");
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert_eq!(response["status"], "completed");
    let artifacts = response["artifacts"].as_array().expect("artifacts");
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0]["kind"], "book-pdf");
    let inspection = inspect(&job.artifact(&response, "book-pdf"));
    assert!(inspection.page_count > 1);
    assert!(
        inspection.tagged,
        "Digital PDF must expose a structure tree"
    );
    assert!(
        inspection.document_language,
        "Digital PDF must declare its language"
    );
    assert!(
        response["pageMap"]
            .as_array()
            .expect("page map")
            .iter()
            .all(|entry| entry["pageNumber"].as_u64().is_some_and(|page| page >= 2))
    );
}

#[test]
fn short_digital_pdf_does_not_receive_artificial_blank_pages() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["trim"]["rectoChapterStarts"] = Value::Bool(false);
    job.request["document"]["includeTableOfContents"] = Value::Bool(false);
    job.request["document"]["publicationSections"] = json!([]);
    job.request["document"]["sections"] = json!([{
        "id": "act", "title": "", "includePage": false, "includeHeading": false,
        "chapters": [{
            "id": "chapter", "title": "", "includeHeading": false,
            "blocks": [{"id":"block","type":"Paragraph","content":[{"type":"Text","text":"Short book.","marks":[]}]}]
        }]
    }]);
    job.write_request();

    let response = response(&job.render());
    let inspection = inspect(&job.artifact(&response, "book-pdf"));
    assert_eq!(
        inspection.page_count, 2,
        "front cover plus one semantic body page"
    );
}

#[test]
fn digital_pdf_next_page_chapter_starts_do_not_insert_interchapter_blanks() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["trim"]["rectoChapterStarts"] = Value::Bool(false);
    job.request["document"]["includeTableOfContents"] = Value::Bool(false);
    job.request["document"]["publicationSections"] = json!([]);
    job.request["document"]["sections"] = two_short_chapters();
    job.write_request();

    let rendered = response(&job.render());
    assert_eq!(chapter_block_pages(&rendered), [2, 3]);
    assert_eq!(
        inspect(&job.artifact(&rendered, "book-pdf")).page_count,
        3,
        "front cover plus two consecutive chapter pages"
    );
}

#[test]
fn digital_pdf_recto_chapter_starts_include_the_front_cover_in_parity() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["trim"]["rectoChapterStarts"] = Value::Bool(true);
    job.request["document"]["includeTableOfContents"] = Value::Bool(false);
    job.request["document"]["publicationSections"] = json!([]);
    job.request["document"]["sections"] = two_short_chapters();
    job.write_request();

    let rendered = response(&job.render());
    let chapter_pages = chapter_block_pages(&rendered);
    assert_eq!(chapter_pages, [3, 5]);
    assert!(
        chapter_pages
            .into_iter()
            .all(|page| !page.is_multiple_of(2))
    );
    assert_eq!(
        inspect(&job.artifact(&rendered, "book-pdf")).page_count,
        5,
        "cover and intentional verso blanks must precede both recto chapter pages"
    );
}

#[test]
fn digital_pdf_exposes_semantic_roles_alt_text_bookmarks_and_internal_links() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    let long_paragraph = (0..80)
        .map(|index| format!("Semantic paragraph phrase {index}."))
        .collect::<Vec<_>>()
        .join(" ");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([
        { "id": "heading", "type": "Heading", "styleRole": "heading", "headingLevel": 2,
          "content": [{ "type": "Text", "text": "A semantic heading", "marks": [] }] },
        { "id": "figure", "type": "Figure", "styleRole": "figure-caption",
          "assetId": "90000000-0000-0000-0000-000000000001", "caption": "An accessible caption",
          "altText": "A black square used as a conformance illustration", "decorative": false,
          "presentation": { "placement": "Centered", "widthPercent": 60, "alignment": "Center",
            "textWrap": "None", "fit": "Contain", "cropXPercent": 50, "cropYPercent": 50,
            "spacingBeforePoints": 6, "spacingAfterPoints": 6, "startOnNewPage": false,
            "keepWithCaption": true, "captionPlacement": "Below" },
          "content": [{ "type": "Text", "text": "An accessible caption", "marks": [] }] },
        { "id": "body", "type": "Paragraph", "styleRole": "body",
          "content": [{ "type": "Text", "text": long_paragraph, "marks": [] }] },
        { "id": "list-1", "type": "ListItem", "styleRole": "list-item",
          "content": [{ "type": "Text", "text": "First list item", "marks": [] }] },
        { "id": "list-2", "type": "ListItem", "styleRole": "list-item",
          "content": [{ "type": "Text", "text": "Second list item", "marks": [] }] },
        { "id": "separator", "type": "Paragraph", "styleRole": "body",
          "content": [{ "type": "Text", "text": "A paragraph separates the lists.", "marks": [] }] },
        { "id": "list-3", "type": "ListItem", "styleRole": "list-item",
          "content": [{ "type": "Text", "text": "A separate list item", "marks": [] }] }
    ]);
    job.write_request();
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    let pdf = Document::load(job.artifact(&rendered, "book-pdf")).expect("Digital PDF");
    let catalog = pdf.catalog().expect("catalog");
    assert!(
        catalog.has(b"Outlines"),
        "chapter bookmarks must be present"
    );
    let roles = pdf
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .filter_map(|dictionary| dictionary.get(b"S").ok())
        .filter_map(|value| value.as_name().ok())
        .map(|name| name.to_vec())
        .collect::<Vec<_>>();
    for role in [b"Document".as_slice(), b"H2", b"P", b"Figure", b"Caption"] {
        assert!(
            roles.iter().any(|candidate| candidate == role),
            "missing structure role {}",
            String::from_utf8_lossy(role)
        );
    }
    assert!(
        roles.iter().any(|role| role.as_slice() == b"Link"),
        "TOC annotations require Link structure elements"
    );
    assert!(
        roles.iter().any(|role| role.as_slice() == b"TOCI"),
        "TOC links require TOCI structure parents"
    );
    let structure_dictionaries = pdf
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .collect::<Vec<_>>();
    assert!(
        structure_dictionaries.iter().any(|dictionary| {
            dictionary
                .get(b"S")
                .ok()
                .and_then(|value| value.as_name().ok())
                == Some(b"P")
                && dictionary
                    .get(b"K")
                    .ok()
                    .and_then(|value| value.as_array().ok())
                    .is_some_and(|children| children.len() > 2)
        }),
        "wrapped lines from one manuscript paragraph must share one semantic P element"
    );
    assert_eq!(
        roles.iter().filter(|role| role.as_slice() == b"L").count(),
        2,
        "separate adjacent-list runs must have distinct L containers"
    );
    assert_eq!(
        roles.iter().filter(|role| role.as_slice() == b"LI").count(),
        3,
        "each manuscript list item must retain its own LI element"
    );
    assert!(
        pdf.objects
            .values()
            .filter_map(|object| object.as_dict().ok())
            .any(|dictionary| dictionary
                .get(b"Alt")
                .ok()
                .and_then(|value| value.as_str().ok())
                .is_some_and(|value| String::from_utf8_lossy(value).contains("black square"))),
        "Figure structure element must carry alternative text"
    );
    let figure_id = pdf
        .objects
        .iter()
        .find_map(|(id, object)| {
            let dictionary = object.as_dict().ok()?;
            (dictionary
                .get(b"S")
                .ok()
                .and_then(|value| value.as_name().ok())
                == Some(b"Figure")
                && dictionary
                    .get(b"Alt")
                    .ok()
                    .and_then(|value| value.as_str().ok())
                    .is_some_and(|value| String::from_utf8_lossy(value).contains("black square")))
            .then_some(*id)
        })
        .expect("Figure structure element");
    assert!(
        pdf.objects.values().any(|object| {
            let Ok(dictionary) = object.as_dict() else {
                return false;
            };
            dictionary
                .get(b"S")
                .ok()
                .and_then(|value| value.as_name().ok())
                == Some(b"Caption")
                && dictionary
                    .get(b"P")
                    .ok()
                    .and_then(|value| value.as_reference().ok())
                    == Some(figure_id)
        }),
        "the caption must be a semantic child of its Figure"
    );
    assert!(
        pdf.get_pages()
            .values()
            .filter_map(|id| pdf.get_dictionary(*id).ok())
            .any(|page| page.get(b"Annots").is_ok()),
        "TOC must expose internal link annotations"
    );
    let expected_page_number = rendered["pageMap"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["chapterId"] == "50000000-0000-0000-0000-000000000001")
        .filter_map(|entry| entry["pageNumber"].as_u64())
        .min()
        .expect("first chapter page") as u32;
    let expected_page_id = *pdf
        .get_pages()
        .get(&expected_page_number)
        .expect("mapped chapter page");
    let link_target = pdf
        .get_pages()
        .values()
        .filter_map(|id| pdf.get_dictionary(*id).ok())
        .filter_map(|page| page.get(b"Annots").ok())
        .filter_map(|value| dereference(&pdf, value))
        .filter_map(|value| value.as_array().ok())
        .flatten()
        .filter_map(|value| dereference(&pdf, value))
        .filter_map(|value| value.as_dict().ok())
        .filter_map(|annotation| annotation.get(b"A").ok())
        .filter_map(|value| dereference(&pdf, value))
        .filter_map(|value| value.as_dict().ok())
        .filter_map(|action| action.get(b"D").ok())
        .filter_map(|value| dereference(&pdf, value))
        .filter_map(|value| value.as_array().ok())
        .filter_map(|destination| destination.first())
        .filter_map(|value| value.as_reference().ok())
        .next()
        .expect("TOC destination page");
    assert_eq!(
        link_target, expected_page_id,
        "Digital cover insertion must shift internal TOC destinations with the page map"
    );
}

#[test]
fn declared_project_font_is_shaped_subsetted_and_embedded_without_fallback() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    fs::create_dir_all(job.root.path().join("input/fonts")).expect("font directory");
    fs::write(
        job.root.path().join("input/fonts/project-regular.ttf"),
        CUSTOM_FONT,
    )
    .expect("project font");
    job.request["fonts"] = json!([{
        "id": "project-regular",
        "familyKey": "project:fixture",
        "weight": 400,
        "italic": false,
        "relativePath": "fonts/project-regular.ttf",
        "mediaType": "font/ttf",
        "byteLength": CUSTOM_FONT.len(),
        "sha256": hex_hash(CUSTOM_FONT),
        "embeddingRightsConfirmed": true
    }]);
    job.request["document"]["styles"][0]["definition"]["fontFamilyKey"] = json!("project:fixture");
    job.write_request();

    let layout = job.layout_trace();
    let run_faces = layout["pages"]
        .as_array()
        .expect("layout pages")
        .iter()
        .flat_map(|page| page["lines"].as_array().expect("layout lines"))
        .flat_map(|line| line["runs"].as_array().expect("layout runs"))
        .map(|run| run["face"].as_str().expect("stable string face identity"))
        .collect::<Vec<_>>();
    assert!(run_faces.contains(&"Custom0"));

    let book = proof(&job);
    assert_eq!(book["faces"]["Custom0"], hex_hash(CUSTOM_FONT));
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    compare_positions(&book, &job.artifact(&rendered, "book-pdf"));
    let inspection = inspect(&job.artifact(&rendered, "book-pdf"));
    assert!(
        inspection
            .font_names
            .iter()
            .any(|name| name.contains("LorekeeperCustom-project-fixture-400-Roman")),
        "the declared project face must be embedded under its own deterministic identity: {:?}",
        inspection.font_names
    );
}

#[test]
fn undeclared_font_family_is_rejected_instead_of_silently_substituted() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["styles"][0]["definition"]["fontFamilyKey"] =
        json!("builtin:unavailable-family");
    job.write_request();

    let output = job.render();
    assert!(!output.status.success());
    let rendered = response(&output);
    assert!(has_diagnostic(&rendered, "PRESS_FONT_FAMILY_UNSUPPORTED"));
    assert!(rendered["artifacts"].as_array().is_none_or(Vec::is_empty));
}

#[test]
fn declared_cff_otf_uses_cidfont_type0_and_an_opentype_fontfile3_stream() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    fs::create_dir_all(job.root.path().join("input/fonts")).expect("font directory");
    fs::write(
        job.root.path().join("input/fonts/project-cff.otf"),
        CUSTOM_CFF_FONT,
    )
    .expect("project CFF font");
    job.request["fonts"] = json!([{
        "id": "project-cff",
        "familyKey": "project:cff-fixture",
        "weight": 400,
        "italic": false,
        "relativePath": "fonts/project-cff.otf",
        "mediaType": "font/otf",
        "byteLength": CUSTOM_CFF_FONT.len(),
        "sha256": hex_hash(CUSTOM_CFF_FONT),
        "embeddingRightsConfirmed": true
    }]);
    job.request["document"]["styles"][0]["definition"]["fontFamilyKey"] =
        json!("project:cff-fixture");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "cff-body",
        "type": "Paragraph",
        "styleRole": "body",
        "content": [{ "type": "Text", "text": "Custom OTF", "marks": [] }]
    }]);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    let pdf = Document::load(job.artifact(&rendered, "book-pdf")).expect("Digital PDF");
    let cff_descendant = pdf
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .find(|dictionary| {
            dictionary
                .get(b"Subtype")
                .ok()
                .and_then(|value| value.as_name().ok())
                == Some(b"CIDFontType0")
        })
        .expect("CIDFontType0 descendant");
    let descriptor = cff_descendant
        .get(b"FontDescriptor")
        .ok()
        .and_then(|value| dereference(&pdf, value))
        .and_then(|value| value.as_dict().ok())
        .expect("CFF font descriptor");
    let font_file = descriptor
        .get(b"FontFile3")
        .ok()
        .and_then(|value| dereference(&pdf, value))
        .and_then(|value| value.as_stream().ok())
        .expect("FontFile3 stream");
    assert_eq!(
        font_file
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(|value| value.as_name().ok()),
        Some(b"OpenType".as_slice())
    );
}

#[test]
fn protocol_v12_renders_paragraph_presentation_and_structured_page_preview_data() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    let chapter_id = "50000000-0000-0000-0000-000000000001";
    let figure_id = "60000000-0000-0000-0000-000000000001";
    let designed_id = "60000000-0000-0000-0000-000000000002";
    let composition_id = "70000000-0000-0000-0000-000000000001";
    job.request["document"]["sections"] = json!([{
        "id": "act", "title": "", "includePage": false, "includeHeading": false,
        "chapters": [{
            "id": chapter_id, "title": "Visual chapter", "includeHeading": false,
            "blocks": [{
                "id": figure_id, "type": "Figure", "styleRole": "figure-caption",
                "assetId": "90000000-0000-0000-0000-000000000001", "caption": "A flowing caption", "altText": "A test illustration",
                "decorative": false,
                "presentation": { "placement": "Float", "widthPercent": 45, "alignment": "End",
                    "textWrap": "Start", "fit": "Cover", "cropXPercent": 25, "cropYPercent": 75,
                    "spacingBeforePoints": 4, "spacingAfterPoints": 8, "startOnNewPage": false,
                    "keepWithCaption": true, "captionPlacement": "Below" },
                "content": [{ "type": "Text", "text": "A flowing caption", "marks": [] }]
            }, {
                "id": designed_id, "type": "DesignedPage", "styleRole": "designed-page",
                "pageCompositionId": composition_id, "content": []
            }],
            "pageCompositions": [{
                "id": composition_id, "name": "Map spread", "revision": 1,
                "semanticBlocks": [{ "id": "semantic-heading", "type": "Heading", "styleRole": "heading",
                    "headingLevel": 2, "content": [
                        { "type": "Text", "text": "Map ", "marks": [] },
                        { "type": "Text", "text": "legend", "marks": [{ "type": "Strong" }] }
                    ] }],
                "variants": [{ "id": "variant", "geometryKey": "custom-wide", "revision": 1,
                    "scene": { "schemaVersion": 1,
                        "surface": { "kind": "IndependentPage", "outputPageMode": "SingleSurface",
                            "widthPoints": 792, "heightPoints": 432, "bleedPoints": 0,
                            "safeInsetPoints": 24, "allowIndependentPdfPage": true },
                        "layers": [{ "id": "80000000-0000-0000-0000-000000000001", "name": "Content", "order": 0 }],
                        "objects": [{ "id": "90000000-0000-0000-0000-000000000010",
                            "layerId": "80000000-0000-0000-0000-000000000001", "kind": "Rectangle",
                            "bounds": { "xPercent": 8, "yPercent": 8, "widthPercent": 84, "heightPercent": 84 },
                            "fillColor": "#f0e8d8", "strokeColor": "#19324d", "strokeWidthPoints": 2,
                            "opacity": 1, "semanticRole": "Artifact", "zIndex": -2 },
                        { "id": "90000000-0000-0000-0000-000000000011",
                            "layerId": "80000000-0000-0000-0000-000000000001", "kind": "Ellipse",
                            "bounds": { "xPercent": 35, "yPercent": 35, "widthPercent": 30, "heightPercent": 20 },
                            "fillColor": "#d7b45a", "strokeColor": "transparent", "strokeWidthPoints": 0,
                            "opacity": 0.5, "semanticRole": "Artifact", "zIndex": -1 },
                        { "id": "90000000-0000-0000-0000-000000000012",
                            "layerId": "80000000-0000-0000-0000-000000000001", "kind": "Line",
                            "bounds": { "xPercent": 12, "yPercent": 50, "widthPercent": 76, "heightPercent": 1 },
                            "strokeColor": "#19324d", "strokeWidthPoints": 3,
                            "opacity": 1, "semanticRole": "Artifact", "zIndex": 0 },
                        { "id": "90000000-0000-0000-0000-000000000013",
                            "layerId": "80000000-0000-0000-0000-000000000001", "kind": "Image", "visible": false,
                            "bounds": { "xPercent": 0, "yPercent": 0, "widthPercent": 10, "heightPercent": 10 },
                            "imageId": "ffffffff-ffff-ffff-ffff-ffffffffffff", "decorative": true,
                            "semanticRole": "Artifact", "zIndex": 0 },
                        { "id": "90000000-0000-0000-0000-000000000001",
                            "layerId": "80000000-0000-0000-0000-000000000001", "kind": "Image",
                            "bounds": { "xPercent": 0, "yPercent": 0, "widthPercent": 100, "heightPercent": 100 },
                            "imageId": "90000000-0000-0000-0000-000000000001", "imageFit": "Cover", "rotationDegrees": 30,
                            "altText": "A map", "decorative": false,
                            "semanticRole": "Figure", "readingOrder": 1, "zIndex": 0 },
                        { "id": "90000000-0000-0000-0000-000000000014",
                            "layerId": "80000000-0000-0000-0000-000000000001", "kind": "Text",
                            "bounds": { "xPercent": 10, "yPercent": 10, "widthPercent": 35, "heightPercent": 15 },
                            "contentReferences": [{ "blockId": "semantic-heading" }], "fontFamilyKey": "sans",
                            "fontSizePoints": 18, "letterSpacingEm": 0.1, "textAlignment": "Center",
                            "verticalAlignment": "Bottom", "backgroundColor": "#fff1cc", "backgroundOpacity": 0.8,
                            "textShadow": "Soft", "rotationDegrees": 30,
                            "semanticRole": "Heading2", "readingOrder": 2, "zIndex": 2 },
                        { "id": "90000000-0000-0000-0000-000000000015",
                            "layerId": "80000000-0000-0000-0000-000000000001", "kind": "Text",
                            "bounds": { "xPercent": 55, "yPercent": 25, "widthPercent": 40, "heightPercent": 50 },
                            "textBinding": "This composition text demonstrates justified spacing across wrapped lines.\nA hard break keeps this paragraph ending ragged.\nAnother final paragraph confirms hard-break endings.",
                            "fontFamilyKey": "sans", "fontSizePoints": 12, "textAlignment": "Justify",
                            "verticalAlignment": "Top", "textShadow": "Soft",
                            "semanticRole": "Paragraph", "readingOrder": 3, "zIndex": 3 }]
                    }
                }]
            }]
        }]
    }]);
    job.request["document"]["allowDesignedPageOverrides"] = Value::Bool(true);
    job.request["cover"]["backgroundColor"] = Value::String("#cc3311".to_owned());
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    let features = response["evidence"]["renderedFeatures"]
        .as_array()
        .expect("features");
    assert!(features.iter().any(|value| value == "flow-figure"));
    assert!(features.iter().any(|value| value == "designed-page"));
    assert_eq!(response["evidence"]["hasTransparency"], true);
    let map = response["pageMap"].as_array().expect("page map");
    assert!(map.iter().any(|entry| entry["blockId"] == figure_id));
    assert!(map.iter().any(|entry| entry["blockId"] == designed_id));
    let trace = job.layout_trace();
    let designed_page = trace["pages"]
        .as_array()
        .expect("trace pages")
        .iter()
        .find(|page| {
            page["lines"]
                .as_array()
                .is_some_and(|lines| lines.iter().any(|line| line["text"] == "Map legend"))
        })
        .expect("designed page trace");
    let heading = designed_page["lines"]
        .as_array()
        .expect("designed lines")
        .iter()
        .rfind(|line| line["text"] == "Map legend")
        .expect("semantic designed heading");
    assert!((heading["characterSpacing"].as_f64().unwrap() - 1.8).abs() < 0.01);
    assert!(
        heading["runs"].as_array().unwrap().iter().any(|run| {
            run["text"] == "legend"
                && run["face"]
                    .as_str()
                    .is_some_and(|face| face.contains("Bold"))
        }),
        "Designed Page references must preserve semantic inline marks rather than flattening text"
    );
    assert!(
        heading["x"].as_f64().unwrap() > 79.2,
        "center alignment must offset the line within its frame"
    );
    assert!(
        designed_page["shapes"].as_array().unwrap().len() >= 4,
        "the text frame background must remain a vector shape"
    );
    assert!(
        designed_page["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line["artifact"] == true && line["text"] == "Map legend"),
        "text shadow paint must be an artifact rather than duplicate semantic content"
    );
    let justified_lines = designed_page["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|line| line["semanticId"] == "90000000-0000-0000-0000-000000000015")
        .collect::<Vec<_>>();
    assert!(
        justified_lines.iter().any(|line| line["wordSpacing"]
            .as_f64()
            .is_some_and(|spacing| spacing > 12.0 * 0.25)),
        "composition Justify must distribute the full residual width even when it exceeds the former quarter-em cap"
    );
    let hard_break_line = justified_lines
        .iter()
        .find(|line| line["text"] == "A hard break keeps this paragraph ending ragged.")
        .expect("hard-break composition line");
    assert_eq!(hard_break_line["wordSpacing"], 0.0);
    let shadow = designed_page["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| {
            line["artifact"] == true
                && line["text"] == justified_lines[0]["text"]
                && line["wordSpacing"]
                    .as_f64()
                    .is_some_and(|spacing| spacing > 0.0)
        })
        .expect("justified composition shadow");
    assert_eq!(shadow["wordSpacing"], justified_lines[0]["wordSpacing"]);
    assert!(
        designed_page["images"]
            .as_array()
            .unwrap()
            .iter()
            .any(|image| {
                image["fit"] == "Cover"
                    && (image["rotationDegrees"].as_f64().unwrap() - 30.0).abs() < 0.01
            }),
        "Cover fit and arbitrary image rotation must survive structured layout"
    );
    let pdf = Document::load(job.artifact(&response, "book-pdf")).expect("Digital PDF");
    let first_page_id = *pdf.get_pages().values().next().expect("digital cover page");
    let cover_operations = lopdf::content::Content::decode(&pdf.get_page_content(first_page_id))
        .expect("digital cover content")
        .operations;
    assert!(
        cover_operations.iter().any(|operation| {
            operation.operator == "rg"
                && operation.operands.len() == 3
                && (number(&operation.operands[0]) - 0.8).abs() < 0.001
                && (number(&operation.operands[1]) - 0.2).abs() < 0.001
                && (number(&operation.operands[2]) - (17.0 / 255.0)).abs() < 0.001
        }),
        "the single-file Digital PDF cover must preserve its configured background color"
    );
    let has_wide_page = pdf.get_pages().values().any(|page_id| {
        let page = pdf.get_dictionary(*page_id).expect("page dictionary");
        inherited(&pdf, page, b"MediaBox")
            .and_then(|value| dereference(&pdf, value))
            .and_then(|value| value.as_array().ok())
            .is_some_and(|media_box| {
                (number(&media_box[2]) - number(&media_box[0]) - 792.0).abs() < 0.01
                    && (number(&media_box[3]) - number(&media_box[1]) - 432.0).abs() < 0.01
            })
    });
    assert!(
        has_wide_page,
        "Digital PDF must preserve the designed page's explicit page box"
    );
    let rendered_pages = pdf.get_pages();
    let wide_page_id = rendered_pages
        .values()
        .find(|page_id| {
            pdf.get_dictionary(**page_id)
                .ok()
                .and_then(|page| inherited(&pdf, page, b"MediaBox"))
                .and_then(|value| dereference(&pdf, value))
                .and_then(|value| value.as_array().ok())
                .is_some_and(|box_values| (number(&box_values[2]) - 792.0).abs() < 0.01)
        })
        .expect("wide designed page");
    let operations = lopdf::content::Content::decode(&pdf.get_page_content(*wide_page_id))
        .expect("designed page content")
        .operations;
    assert!(
        operations
            .iter()
            .filter(|operation| operation.operator == "re")
            .count()
            >= 2,
        "structured rectangles must remain vector paths"
    );
    assert!(
        operations.iter().any(|operation| operation.operator == "c"),
        "structured ellipses must remain vector Bezier paths"
    );
    assert!(
        operations.iter().any(|operation| operation.operator == "l"),
        "structured lines must remain vector paths"
    );
    assert!(
        operations
            .iter()
            .any(|operation| operation.operator == "gs"),
        "Digital composition opacity must be emitted through a graphics state"
    );
    let clockwise_rotation_matrices = operations
        .iter()
        .filter(|operation| operation.operator == "cm")
        .filter(|operation| {
            operation.operands.len() == 6
                && (number(&operation.operands[0]) - 30f64.to_radians().cos()).abs() < 0.001
                && (number(&operation.operands[1]) + 0.5).abs() < 0.001
        })
        .count();
    assert!(
        clockwise_rotation_matrices >= 2,
        "image and text PDF rotations must preserve the editor's clockwise-positive visual direction"
    );
    let image_paint = operations
        .iter()
        .position(|operation| operation.operator == "Do")
        .expect("scene image paint");
    let line_paint = operations
        .iter()
        .enumerate()
        .skip(image_paint + 1)
        .find(|(_, operation)| operation.operator == "l")
        .map(|(index, _)| index)
        .expect("line painted above scene image");
    assert!(
        image_paint < line_paint,
        "scene layer/z order must survive PDF serialization"
    );
}

#[test]
fn digital_layout_splits_facing_spreads_authored_as_edition_leaves_when_page_overrides_are_enabled()
{
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["allowDesignedPageOverrides"] = Value::Bool(true);
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "designed-spread", "type": "DesignedPage", "styleRole": "designed-page",
        "pageCompositionId": "spread-composition", "content": []
    }]);
    job.request["document"]["sections"][0]["chapters"][0]["pageCompositions"] = json!([{
        "id": "spread-composition", "name": "Facing artwork", "revision": 1,
        "semanticBlocks": [],
        "variants": [{ "id": "spread-variant", "geometryKey": "facing", "revision": 1,
            "scene": { "schemaVersion": 1,
                "surface": { "kind": "FacingSpread", "outputPageMode": "EditionLeaves",
                    "widthPoints": 864, "heightPoints": 648, "bleedPoints": 0,
                    "safeInsetPoints": 24, "allowIndependentPdfPage": false },
                "layers": [{ "id": "spread-layer", "name": "Artwork", "order": 0 }],
                "objects": [{ "id": "spread-image", "layerId": "spread-layer", "kind": "Image",
                    "bounds": { "xPercent": 0, "yPercent": 0, "widthPercent": 100, "heightPercent": 100 },
                    "imageId": "90000000-0000-0000-0000-000000000001", "imageFit": "Cover",
                    "altText": "Facing split sentinel", "decorative": false,
                    "semanticRole": "Figure", "readingOrder": 1, "zIndex": 0 }]
            }
        }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let designed_pages = trace["pages"]
        .as_array()
        .expect("trace pages")
        .iter()
        .filter(|page| {
            page["images"].as_array().is_some_and(|images| {
                images
                    .iter()
                    .any(|image| image["altText"] == "Facing split sentinel")
            })
        })
        .collect::<Vec<_>>();

    assert_eq!(
        designed_pages.len(),
        2,
        "an EditionLeaves facing spread must occupy two sequential leaf pages"
    );
    for page in designed_pages {
        assert!((page["widthPoints"].as_f64().unwrap() - 432.0).abs() < 0.01);
        assert!((page["heightPoints"].as_f64().unwrap() - 648.0).abs() < 0.01);
        assert_eq!(page["images"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn publication_sections_honor_flow_caption_and_accessibility_presentation() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["publicationSections"] = json!([{
        "id": "70000000-0000-0000-0000-000000000001",
        "anchor": "BeforeChapter",
        "targetId": "50000000-0000-0000-0000-000000000001",
        "kind": "ImagePage",
        "systemRole": "None",
        "localOrder": 0,
        "title": "Compass rose",
        "blocks": [{
            "id": "71000000-0000-0000-0000-000000000001",
            "type": "Figure",
            "styleRole": "figure-caption",
            "assetId": "90000000-0000-0000-0000-000000000001",
            "caption": "This caption is intentionally hidden.",
            "altText": "A navigational compass rose",
            "decorative": false,
            "language": "en-US",
            "accessibilityRole": "Diagram",
            "presentation": {
                "placement": "Float", "widthPercent": 42, "alignment": "End", "textWrap": "Start",
                "fit": "Contain", "cropXPercent": 25, "cropYPercent": 70,
                "spacingBeforePoints": 4, "spacingAfterPoints": 9, "startOnNewPage": false,
                "keepWithCaption": true, "captionPlacement": "Hidden"
            },
            "content": [{ "type": "Text", "text": "This caption is intentionally hidden.", "marks": [] }]
        }],
        "pageCompositions": []
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let pages = trace["pages"].as_array().unwrap();
    let publication_page_index = pages
        .iter()
        .position(|page| {
            page["images"].as_array().is_some_and(|images| {
                images
                    .iter()
                    .any(|image| image["altText"] == "A navigational compass rose")
            })
        })
        .expect("flowing publication section page");
    let placement_page = &pages[publication_page_index];
    let image = placement_page["images"]
        .as_array()
        .unwrap()
        .iter()
        .find(|image| image["altText"] == "A navigational compass rose")
        .unwrap();
    assert_eq!(image["textWrap"], "Start");
    assert_eq!(image["fit"], "Contain");
    assert_eq!(image["accessibilityRole"], "Diagram");
    assert_eq!(image["language"], "en-US");
    let chapter_page_index = pages
        .iter()
        .position(|page| {
            page["lines"].as_array().is_some_and(|lines| {
                lines.iter().any(|line| {
                    line["text"]
                        .as_str()
                        .is_some_and(|text| text.contains("First Coordinate"))
                })
            })
        })
        .expect("target chapter page");
    assert!(
        publication_page_index < chapter_page_index,
        "BeforeChapter publication content must appear directly before its target chapter"
    );
    assert!(
        !pages
            .iter()
            .flat_map(|page| page["lines"].as_array().into_iter().flatten())
            .any(|line| line["text"] == "This caption is intentionally hidden.")
    );
}

#[test]
fn floated_figure_wraps_following_prose_on_the_requested_side() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "float-figure", "type": "Figure", "styleRole": "figure-caption",
        "assetId": "90000000-0000-0000-0000-000000000001", "caption": "Float caption",
        "altText": "A test illustration", "decorative": false,
        "presentation": { "placement": "Float", "widthPercent": 40, "alignment": "End",
            "textWrap": "Start", "fit": "Contain", "cropXPercent": 30, "cropYPercent": 70,
            "spacingBeforePoints": 6, "spacingAfterPoints": 8, "startOnNewPage": false,
            "keepWithCaption": true, "captionPlacement": "Below" },
        "content": [{ "type": "Text", "text": "Float caption", "marks": [] }]
    }, {
        "id": "wrapped-prose", "type": "Paragraph", "styleRole": "body",
        "content": [{ "type": "Text", "text": "Wrapped prose remains beside the illustration while preserving a readable measure on the requested start side.", "marks": [] }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let page = trace["pages"]
        .as_array()
        .expect("pages")
        .iter()
        .find(|page| {
            page["lines"]
                .as_array()
                .is_some_and(|lines| lines.iter().any(|line| line["text"] == "Float caption"))
        })
        .expect("figure page");
    let image = &page["images"][0];
    let image_left = image["x"].as_f64().expect("image x");
    let image_bottom = image["y"].as_f64().expect("image y");
    let image_top = image_bottom + image["height"].as_f64().expect("image height");
    let prose = page["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .find(|line| {
            line["text"]
                .as_str()
                .is_some_and(|text| text.starts_with("Wrapped"))
        })
        .expect("wrapped prose line");
    let prose_x = prose["x"].as_f64().expect("prose x");
    let prose_y = prose["y"].as_f64().expect("prose y");
    assert!(
        prose_y > image_bottom && prose_y < image_top,
        "prose must share the figure's vertical band: prose_x={prose_x}, image_left={image_left}, prose_y={prose_y}, image_bottom={image_bottom}, image_top={image_top}"
    );
    assert!(
        prose_x < image_left,
        "Start-side wrap must place prose before an end-aligned figure"
    );
}

fn float_figure(id: &str, width_percent: u32, alignment: &str, text_wrap: &str) -> Value {
    let caption = format!("Caption for {id} wraps across a second line of figure caption text");
    json!({
        "id": id, "type": "Figure", "styleRole": "figure-caption",
        "assetId": "90000000-0000-0000-0000-000000000001", "caption": caption,
        "altText": format!("Illustration {id}"), "decorative": false,
        "presentation": { "placement": "Float", "widthPercent": width_percent,
            "alignment": alignment, "textWrap": text_wrap, "fit": "Contain",
            "cropXPercent": 50, "cropYPercent": 50, "spacingBeforePoints": 6,
            "spacingAfterPoints": 6, "startOnNewPage": false, "keepWithCaption": true,
            "captionPlacement": "Below" },
        "content": [{ "type": "Text", "text": caption, "marks": [] }]
    })
}

fn long_paragraph(id: &str, sentinel: &str) -> Value {
    json!({
        "id": id, "type": "Paragraph", "styleRole": "body",
        "content": [{ "type": "Text", "text": format!("{sentinel} ").repeat(60), "marks": [] }]
    })
}

fn line_top(line: &Value) -> f64 {
    line["y"].as_f64().unwrap() + line["size"].as_f64().unwrap() * 0.82
}

fn line_bottom(line: &Value) -> f64 {
    line["y"].as_f64().unwrap() - line["size"].as_f64().unwrap() * 0.30
}

/// The page holding a Figure, its image, and the lowest edge of image plus caption.
fn figure_band<'a>(pages: &'a [Value], id: &str) -> (usize, &'a Value, f64) {
    let (page_index, image) = pages
        .iter()
        .enumerate()
        .find_map(|(index, page)| {
            page["images"]
                .as_array()?
                .iter()
                .find(|image| image["semanticId"] == id)
                .map(|image| (index, image))
        })
        .expect("figure image");
    let bottom = pages[page_index]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|line| line["semanticId"] == id && line["semanticRole"] == "Caption")
        .map(line_bottom)
        .fold(image["y"].as_f64().unwrap(), f64::min);
    (page_index, image, bottom)
}

fn prose_lines<'a>(page: &'a Value, sentinel: &str) -> Vec<&'a Value> {
    page["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|line| {
            line["text"]
                .as_str()
                .is_some_and(|text| text.contains(sentinel))
        })
        .collect()
}

#[test]
fn wrapped_figure_without_a_readable_side_measure_reserves_its_band() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([
        float_figure("wide-float", 100, "Center", "End"),
        long_paragraph("after-wide-float", "Overlapsentinel")
    ]);
    job.write_request();

    let trace = job.layout_trace();
    let pages = trace["pages"].as_array().unwrap();
    let (page_index, image, band_bottom) = figure_band(pages, "wide-float");
    let image_top = image["y"].as_f64().unwrap() + image["height"].as_f64().unwrap();
    let prose = prose_lines(&pages[page_index], "Overlapsentinel");
    assert!(!prose.is_empty(), "prose continues on the figure page");
    for line in prose {
        assert!(
            line_top(line) <= band_bottom || line_bottom(line) >= image_top,
            "prose must not overlap the figure or its caption: line={line}, band_bottom={band_bottom}, image_top={image_top}"
        );
    }
    assert!(
        image["textWrap"].is_null(),
        "a wrap side without a readable measure must not report wrapping"
    );
}

#[test]
fn wrap_decision_uses_a_relative_quarter_measure_side_share() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    let cases = [
        ("half-centered", 50, "Center", "End", true),
        ("three-quarter-start", 75, "Start", "End", true),
        ("four-fifths-start", 80, "Start", "End", false),
        ("start-against-start", 40, "Start", "Start", false),
    ];
    let mut blocks = Vec::new();
    for (id, width, alignment, wrap, _) in cases {
        blocks.push(float_figure(id, width, alignment, wrap));
        blocks.push(long_paragraph(&format!("after-{id}"), "Sharesentinel"));
    }
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!(blocks);
    job.write_request();

    let trace = job.layout_trace();
    let pages = trace["pages"].as_array().unwrap();
    for (id, _, _, wrap, wraps) in cases {
        let (_, image, _) = figure_band(pages, id);
        if wraps {
            assert_eq!(
                image["textWrap"], wrap,
                "{id} leaves a quarter of the measure"
            );
        } else {
            assert!(
                image["textWrap"].is_null(),
                "{id} leaves less than a quarter of the measure"
            );
        }
    }
}

#[test]
fn wrapped_prose_stays_beside_the_caption_and_returns_below_the_band() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([
        float_figure("side-float", 40, "Start", "End"),
        long_paragraph("beside-float", "Besidesentinel")
    ]);
    job.write_request();

    let trace = job.layout_trace();
    let pages = trace["pages"].as_array().unwrap();
    let (page_index, image, band_bottom) = figure_band(pages, "side-float");
    assert_eq!(image["textWrap"], "End");
    let image_right = image["x"].as_f64().unwrap() + image["width"].as_f64().unwrap();
    let prose = prose_lines(&pages[page_index], "Besidesentinel");
    assert!(
        prose
            .iter()
            .any(|line| line["x"].as_f64().unwrap() >= image_right),
        "prose wraps on the requested end side"
    );
    let full_measure = prose
        .iter()
        .filter(|line| line["x"].as_f64().unwrap() < image_right)
        .collect::<Vec<_>>();
    assert!(
        !full_measure.is_empty(),
        "prose returns to the full measure"
    );
    for line in full_measure {
        assert!(
            line_top(line) <= band_bottom,
            "full-measure prose must start below the image and caption: line={line}, band_bottom={band_bottom}"
        );
    }
}

#[test]
fn content_that_cannot_wrap_starts_below_earlier_wrapped_figures() {
    let mut job =
        PreparedJob::from_fixture_with_profile("rich-content-v14.json", "generic-digital-pdf-v1");
    job.request["protocolVersion"] = json!(15);
    let chapter = &mut job.request["document"]["sections"][0]["chapters"][0];
    let table = chapter["blocks"][1].clone();
    chapter["notes"] = json!([]);
    chapter["blocks"] = json!([
        float_figure("first-float", 40, "Start", "End"),
        float_figure("second-float", 40, "Start", "End"),
        table
    ]);
    job.write_request();

    let trace = job.layout_trace();
    let pages = trace["pages"].as_array().unwrap();
    let (first_page, _, first_bottom) = figure_band(pages, "first-float");
    let (second_page, second_image, second_bottom) = figure_band(pages, "second-float");
    if second_page == first_page {
        let second_top =
            second_image["y"].as_f64().unwrap() + second_image["height"].as_f64().unwrap();
        assert!(
            second_top <= first_bottom,
            "a following Figure starts below an earlier wrapped band: second_top={second_top}, first_bottom={first_bottom}"
        );
    }
    let (table_page, table_line) = pages
        .iter()
        .enumerate()
        .find_map(|(index, page)| {
            page["lines"]
                .as_array()?
                .iter()
                .find(|line| line["text"] == "Name")
                .map(|line| (index, line))
        })
        .expect("table header line");
    if table_page == second_page {
        assert!(
            line_top(table_line) <= second_bottom,
            "a table starts below a wrapped band: line={table_line}, band_bottom={second_bottom}"
        );
    }
    assert!(
        first_page == second_page || table_page == second_page,
        "the fixture must exercise at least one same-page clearance"
    );
}

#[test]
fn figure_fit_crop_position_and_above_caption_are_preserved_in_layout() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "presented-figure", "type": "Figure", "styleRole": "figure-caption",
        "assetId": "90000000-0000-0000-0000-000000000001", "caption": "Caption above",
        "altText": "A test illustration", "decorative": false,
        "presentation": { "placement": "Centered", "widthPercent": 55, "alignment": "Center",
            "textWrap": "None", "fit": "Contain", "cropXPercent": 20, "cropYPercent": 80,
            "spacingBeforePoints": 10, "spacingAfterPoints": 12, "startOnNewPage": false,
            "keepWithCaption": true, "captionPlacement": "Above" },
        "content": [{ "type": "Text", "text": "Caption above", "marks": [] }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let page = trace["pages"]
        .as_array()
        .expect("pages")
        .iter()
        .find(|page| {
            page["lines"]
                .as_array()
                .is_some_and(|lines| lines.iter().any(|line| line["text"] == "Caption above"))
        })
        .expect("figure page");
    let image = &page["images"][0];
    assert_eq!(image["fit"], "Contain");
    assert!((image["cropX"].as_f64().unwrap() - 0.2).abs() < 0.001);
    assert!((image["cropY"].as_f64().unwrap() - 0.8).abs() < 0.001);
    let image_top = image["y"].as_f64().unwrap() + image["height"].as_f64().unwrap();
    let caption_y = page["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["text"] == "Caption above")
        .unwrap()["y"]
        .as_f64()
        .unwrap();
    assert!(
        caption_y > image_top,
        "Above captions must be laid out above the image frame"
    );
}

#[test]
fn start_on_new_page_keeps_a_centered_figure_in_normal_flow() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "lead", "type": "Paragraph", "styleRole": "body",
        "content": [{ "type": "Text", "text": "Lead prose", "marks": [] }]
    }, {
        "id": "new-page-flow", "type": "Figure", "styleRole": "figure-caption",
        "assetId": "90000000-0000-0000-0000-000000000001", "caption": "Flow caption",
        "altText": "A normal-flow illustration", "decorative": false,
        "presentation": { "placement": "Centered", "widthPercent": 45, "alignment": "Center",
            "textWrap": "None", "fit": "Contain", "cropXPercent": 50, "cropYPercent": 50,
            "spacingBeforePoints": 6, "spacingAfterPoints": 6, "startOnNewPage": true,
            "keepWithCaption": true, "captionPlacement": "Below" },
        "content": [{ "type": "Text", "text": "Flow caption", "marks": [] }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let page = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|page| {
            page["images"].as_array().is_some_and(|images| {
                images
                    .iter()
                    .any(|image| image["altText"] == "A normal-flow illustration")
            })
        })
        .expect("normal-flow figure page");
    let image = page["images"]
        .as_array()
        .unwrap()
        .iter()
        .find(|image| image["altText"] == "A normal-flow illustration")
        .unwrap();
    let page_height = job.request["trim"]["heightInches"].as_f64().unwrap() * 72.0;
    assert!(
        image["height"].as_f64().unwrap() < page_height * 0.5,
        "startOnNewPage must not imply a dedicated-page figure"
    );
}

#[test]
fn publication_section_figures_render_with_presentation_and_accessibility() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["publicationSections"] = json!([{
        "id": "figure-section", "anchor": "Front", "kind": "Preface", "systemRole": "None",
        "localOrder": 0, "title": "Illustrated preface", "blocks": [{
            "id": "section-figure", "type": "Figure", "styleRole": "figure-caption",
            "assetId": "90000000-0000-0000-0000-000000000001", "caption": "Matter caption",
            "altText": "Accessible section art", "decorative": false, "language": "en",
            "accessibilityRole": "Illustration",
            "presentation": { "placement": "Centered", "widthPercent": 52, "alignment": "Center",
                "textWrap": "None", "fit": "Contain", "cropXPercent": 25, "cropYPercent": 75,
                "spacingBeforePoints": 4, "spacingAfterPoints": 4, "startOnNewPage": false,
                "keepWithCaption": true, "captionPlacement": "Above" },
            "content": [{ "type": "Text", "text": "Matter caption", "marks": [] }]
        }], "pageCompositions": []
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let image = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["images"].as_array().into_iter().flatten())
        .find(|image| image["altText"] == "Accessible section art")
        .expect("publication section figure image");
    assert_eq!(image["fit"], "Contain");
    assert!((image["cropX"].as_f64().unwrap() - 0.25).abs() < 0.001);
    assert!((image["cropY"].as_f64().unwrap() - 0.75).abs() < 0.001);
}

#[test]
fn overlay_figure_caption_is_rendered_inside_the_image_frame() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "overlay-figure", "type": "Figure", "styleRole": "figure-caption",
        "assetId": "90000000-0000-0000-0000-000000000001", "caption": "Overlay caption",
        "altText": "A test illustration", "decorative": false,
        "presentation": { "placement": "Centered", "widthPercent": 70, "alignment": "Center",
            "textWrap": "None", "fit": "Cover", "cropXPercent": 50, "cropYPercent": 50,
            "spacingBeforePoints": 0, "spacingAfterPoints": 0, "startOnNewPage": false,
            "keepWithCaption": true, "captionPlacement": "Overlay" },
        "content": [{ "type": "Text", "text": "Overlay caption", "marks": [] }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let page = trace["pages"]
        .as_array()
        .expect("pages")
        .iter()
        .find(|page| {
            page["lines"]
                .as_array()
                .is_some_and(|lines| lines.iter().any(|line| line["text"] == "Overlay caption"))
        })
        .expect("overlay-caption page");
    let image = &page["images"][0];
    let image_bottom = image["y"].as_f64().unwrap();
    let image_top = image_bottom + image["height"].as_f64().unwrap();
    let caption = page["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["text"] == "Overlay caption")
        .unwrap();
    let caption_y = caption["y"].as_f64().unwrap();
    assert!(caption_y > image_bottom && caption_y < image_top);
    assert_eq!(
        caption["lightText"], true,
        "overlay copy must remain legible over artwork"
    );

    let background = page["shapes"]
        .as_array()
        .expect("overlay shapes")
        .iter()
        .find(|shape| shape["semanticId"] == "overlay-figure:caption-background")
        .expect("overlay caption background");
    assert_eq!(background["kind"], "Rectangle");
    assert_eq!(background["fillRgb"], json!([0.0, 0.0, 0.0]));
    assert!((background["opacity"].as_f64().unwrap() - 0.45).abs() < 0.001);
    assert!((background["x"].as_f64().unwrap() - image["x"].as_f64().unwrap()).abs() < 0.01);
    assert!(
        (background["width"].as_f64().unwrap() - image["width"].as_f64().unwrap()).abs() < 0.01
    );
    assert!(background["y"].as_f64().unwrap() < caption["y"].as_f64().unwrap());
    assert!(
        background["y"].as_f64().unwrap() + background["height"].as_f64().unwrap()
            > caption["y"].as_f64().unwrap()
    );

    let paint_order = page["paintOrder"].as_array().expect("overlay paint order");
    let image_index = paint_order
        .iter()
        .position(|paint| paint["kind"] == "image")
        .expect("image paint");
    let shape_index = paint_order
        .iter()
        .position(|paint| paint["kind"] == "shape")
        .expect("caption background paint");
    let line_index = paint_order
        .iter()
        .position(|paint| paint["kind"] == "line")
        .expect("caption text paint");
    assert!(image_index < shape_index && shape_index < line_index);

    let output = job.render();
    assert!(output.status.success(), "{}", stderr(&output));
    let rendered = response(&output);
    let book = job.artifact(&rendered, "book-pdf");
    assert!(inspect(&book).transparency);
    let pdf = Document::load(book).expect("Digital PDF");
    let pages = pdf.get_pages().keys().copied().collect::<Vec<_>>();
    assert!(
        pdf.extract_text(&pages)
            .expect("selectable overlay caption")
            .contains("Overlay caption")
    );
    assert!(pdf.get_pages().values().any(|page_id| {
        lopdf::content::Content::decode(&pdf.get_page_content(*page_id))
            .expect("page content")
            .operations
            .iter()
            .any(|operation| operation.operator == "gs")
    }));
}

#[test]
fn dedicated_overlay_caption_keeps_wrapped_lines_in_reading_order() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["layoutTraceMode"] = json!("browser-preview");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "dedicated-overlay", "type": "Figure", "styleRole": "figure-caption",
        "assetId": "90000000-0000-0000-0000-000000000001",
        "caption": "First words continue through a deliberately wrapped overlay caption for reading order.",
        "altText": "A dedicated overlay illustration", "decorative": false,
        "presentation": { "placement": "DedicatedPage", "widthPercent": 35,
            "alignment": "Center", "textWrap": "None", "fit": "Cover",
            "captionPlacement": "Overlay" },
        "content": [{ "type": "Text", "text": "First words continue through a deliberately wrapped overlay caption for reading order.", "marks": [] }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let page = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|page| {
            page["lines"].as_array().is_some_and(|lines| {
                lines.iter().any(|line| {
                    line["text"]
                        .as_str()
                        .is_some_and(|text| text.starts_with("First words"))
                })
            })
        })
        .expect("dedicated overlay page");
    let lines = page["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|line| line["semanticRole"] == "Caption")
        .collect::<Vec<_>>();
    assert!(lines.len() > 1, "fixture must wrap");
    assert!(
        lines
            .windows(2)
            .all(|pair| { pair[0]["y"].as_f64().unwrap() > pair[1]["y"].as_f64().unwrap() })
    );
}

#[test]
fn print_profiles_flatten_overlay_backing_and_keep_caption_selectable() {
    for profile in ["kdp-paperback-v1", "ingram-paperback-pdfx1a-v1"] {
        let mut job = PreparedJob::new(profile);
        let artwork = rgb_png(256, 256, &vec![192; 256 * 256 * 3]);
        fs::write(job.root.path().join("input/assets/pixel.png"), &artwork)
            .expect("print overlay artwork");
        job.request["assets"][0]["byteLength"] = json!(artwork.len());
        job.request["assets"][0]["sha256"] = json!(hex_hash(&artwork));
        job.request["assets"][0]["widthPixels"] = json!(256);
        job.request["assets"][0]["heightPixels"] = json!(256);
        job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
            "id": "print-overlay-figure", "type": "Figure", "styleRole": "figure-caption",
            "assetId": "90000000-0000-0000-0000-000000000001",
            "caption": "Selectable print overlay caption",
            "altText": "A print overlay illustration", "decorative": false,
            "presentation": { "placement": "Centered", "widthPercent": 70,
                "alignment": "Center", "textWrap": "None", "fit": "Cover",
                "captionPlacement": "Overlay" },
            "content": [{ "type": "Text", "text": "Selectable print overlay caption", "marks": [] }]
        }]);
        job.write_request();

        let output = job.render();
        assert!(
            output.status.success(),
            "{profile}: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            stderr(&output)
        );
        let rendered = response(&output);
        let interior = job.artifact(&rendered, "interior-pdf");
        assert!(!inspect(&interior).transparency, "{profile}");
        let pdf = Document::load(interior).expect("print interior");
        let pages = pdf.get_pages().keys().copied().collect::<Vec<_>>();
        assert!(
            pdf.extract_text(&pages)
                .expect("selectable print caption")
                .contains("Selectable print overlay caption"),
            "{profile}"
        );
    }
}

#[test]
fn ordinary_figure_caption_uses_shared_muted_text_color_in_trace_and_pdf() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "muted-caption", "type": "Figure", "styleRole": "figure-caption",
        "assetId": "90000000-0000-0000-0000-000000000001", "caption": "Muted caption",
        "altText": "A caption color illustration", "decorative": false,
        "presentation": { "placement": "Centered", "widthPercent": 70, "alignment": "Center",
            "textWrap": "None", "fit": "Contain", "captionPlacement": "Below" },
        "content": [{ "type": "Text", "text": "Muted caption", "marks": [] }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let caption = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .find(|line| line["text"] == "Muted caption")
        .expect("muted caption line");
    assert_rgb(&caption["fillRgb"], [0.278431, 0.329412, 0.403922]);

    let output = job.render();
    assert!(output.status.success(), "{}", stderr(&output));
    let rendered = response(&output);
    let pdf = Document::load(job.artifact(&rendered, "book-pdf")).expect("Digital PDF");
    let has_caption_color = pdf.get_pages().values().any(|page_id| {
        let content = pdf.get_page_content(*page_id);
        let text = String::from_utf8_lossy(&content);
        text.contains("0.3239531 g") || text.contains("0.3239 g")
    });
    assert!(
        has_caption_color,
        "PDF must retain the muted caption fill color"
    );
}

#[test]
fn figure_caption_uses_paragraph_style_indents_and_direct_precedence() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["layoutTraceMode"] = json!("browser-preview");
    job.request["document"]["styles"] = json!([{
        "semanticRole": "figure-caption", "kind": "Paragraph",
        "definition": {
            "fontSizePoints": 10.0, "lineHeight": 1.3, "textAlign": "left",
            "leftIndentEm": 1.0, "rightIndentEm": 0.5,
            "italic": true, "smallCaps": true
        }
    }]);
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "styled-caption", "type": "Figure", "styleRole": "figure-caption",
        "assetId": "90000000-0000-0000-0000-000000000001",
        "caption": "Styled caption remains ordinary text.",
        "altText": "A styled-caption illustration", "decorative": false,
        "paragraphPresentation": {
            "leftIndentEm": 1.5, "firstLineIndentEm": 0.25,
            "italic": false, "smallCaps": false
        },
        "presentation": { "placement": "Centered", "widthPercent": 70,
            "alignment": "Center", "textWrap": "None", "fit": "Contain",
            "captionPlacement": "Below" },
        "content": [{ "type": "Text", "text": "Styled caption remains ordinary text.", "marks": [] }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let page = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|page| {
            page["lines"].as_array().is_some_and(|lines| {
                lines.iter().any(|line| {
                    line["text"]
                        .as_str()
                        .is_some_and(|text| text.starts_with("Styled caption"))
                })
            })
        })
        .expect("figure page");
    let image = &page["images"][0];
    let caption = page["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| {
            line["text"]
                .as_str()
                .is_some_and(|text| text.starts_with("Styled caption"))
        })
        .expect("styled caption line");
    let expected_x = image["x"].as_f64().unwrap() + 10.0 * 1.75;
    assert!((caption["x"].as_f64().unwrap() - expected_x).abs() < 0.1);
    assert_eq!(caption["size"], 10.0);
    assert_eq!(caption["runs"][0]["face"], "SerifRegular");
    assert_eq!(caption["runs"][0]["sizeScale"], 1.0);
}

#[test]
fn browser_preview_blockquote_preserves_rule_gap_color_and_each_page_segment() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["layoutTraceMode"] = json!("browser-preview");
    job.request["trim"]["widthInches"] = json!(4.0);
    job.request["trim"]["heightInches"] = json!(5.0);
    job.request["trim"]["marginInches"] = json!(0.6);
    job.request["trim"]["bodyFontSizePoints"] = json!(10.0);
    job.request["trim"]["bodyLineHeight"] = json!(1.2);
    job.request["document"]["includeActHeadings"] = json!(false);
    job.request["document"]["includeChapterHeadings"] = json!(false);
    job.request["document"]["publicationSections"] = json!([]);
    let quote = (0..260)
        .map(|index| format!("Inset quotation phrase {index}."))
        .collect::<Vec<_>>()
        .join(" ");
    job.request["document"]["sections"] = json!([{
        "id": "quote-act", "title": "", "includePage": false, "includeHeading": false,
        "chapters": [{
            "id": "quote-chapter", "title": "", "includeHeading": false,
            "blocks": [
                { "id": "before-quote", "type": "Paragraph", "styleRole": "body",
                  "content": [{ "type": "Text", "text": "Before quote.", "marks": [] }] },
                { "id": "quote-block", "type": "BlockQuote", "styleRole": "block-quote",
                  "content": [{ "type": "Text", "text": quote, "marks": [] }] },
                { "id": "after-quote", "type": "Paragraph", "styleRole": "body",
                  "content": [{ "type": "Text", "text": "After quote.", "marks": [] }] }
            ]
        }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let pages = trace["pages"].as_array().expect("pages");
    let body_size = job.request["trim"]["bodyFontSizePoints"].as_f64().unwrap();
    let margin = job.request["trim"]["marginInches"].as_f64().unwrap() * 72.0;
    let quote_pages = pages
        .iter()
        .filter_map(|page| {
            let lines = page["lines"].as_array()?;
            lines
                .iter()
                .any(|line| line["semanticId"] == "quote-block")
                .then_some(page)
        })
        .collect::<Vec<_>>();
    assert!(
        quote_pages.len() > 1,
        "quote fixture must cross a page boundary"
    );
    for page in quote_pages {
        let lines = page["lines"].as_array().unwrap();
        let quote_lines = lines
            .iter()
            .filter(|line| line["semanticId"] == "quote-block")
            .collect::<Vec<_>>();
        assert!(!quote_lines.is_empty());
        for line in &quote_lines {
            assert_rgb(&line["fillRgb"], [0.423529, 0.458824, 0.490196]);
            assert!((line["size"].as_f64().unwrap() - body_size).abs() < 0.01);
            assert!((line["x"].as_f64().unwrap() - margin - body_size * 2.0).abs() < 0.1);
        }
        assert!(quote_lines.windows(2).all(|pair| {
            (pair[0]["y"].as_f64().unwrap() - pair[1]["y"].as_f64().unwrap() - 12.0).abs() < 0.1
        }));
        let rule = page["shapes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|shape| shape["semanticId"] == "quote-block:rule")
            .expect("one quote rule segment per page");
        assert_eq!(rule["kind"], "Rectangle");
        assert_rgb(&rule["fillRgb"], [0.807843, 0.831373, 0.854902]);
        assert!((rule["x"].as_f64().unwrap() - margin - body_size * 0.75).abs() < 0.1);
        assert!((rule["width"].as_f64().unwrap() - body_size * 0.25).abs() < 0.1);
        let first_y = quote_lines
            .iter()
            .map(|line| line["y"].as_f64().unwrap())
            .fold(f64::NEG_INFINITY, f64::max);
        let last_y = quote_lines
            .iter()
            .map(|line| line["y"].as_f64().unwrap())
            .fold(f64::INFINITY, f64::min);
        assert!(rule["y"].as_f64().unwrap() <= last_y - body_size * 0.38 + 0.1);
        assert!(
            rule["y"].as_f64().unwrap() + rule["height"].as_f64().unwrap()
                >= first_y + body_size * 0.82 - 0.1
        );
        let paint_order = page["paintOrder"].as_array().expect("quote paint order");
        let rule_index = paint_order
            .iter()
            .position(|paint| paint["kind"] == "shape")
            .expect("rule paint");
        let line_index = paint_order
            .iter()
            .position(|paint| paint["kind"] == "line")
            .expect("quote text paint");
        assert!(rule_index < line_index);
    }

    let output = job.render();
    assert!(output.status.success(), "{}", stderr(&output));
    let rendered = response(&output);
    let pdf = Document::load(job.artifact(&rendered, "book-pdf")).expect("Digital PDF");
    let operations = pdf
        .get_pages()
        .values()
        .flat_map(|page_id| {
            lopdf::content::Content::decode(&pdf.get_page_content(*page_id))
                .expect("page content")
                .operations
        })
        .collect::<Vec<_>>();
    let has_gray_fill = |expected: f64| {
        operations.iter().any(|operation| {
            operation.operator == "g"
                && operation.operands.len() == 1
                && (number(&operation.operands[0]) - expected).abs() < 0.001
        })
    };
    assert!(
        has_gray_fill(0.8280),
        "raw grayscale PDF must preserve the inset rule tone"
    );
    assert!(
        has_gray_fill(0.4534),
        "raw grayscale PDF must preserve the inset text tone"
    );
    let page_numbers = pdf.get_pages().keys().copied().collect::<Vec<_>>();
    assert!(
        pdf.extract_text(&page_numbers)
            .expect("selectable quote text")
            .contains("Inset quotation phrase 0"),
        "the decorated quotation must remain selectable text"
    );
}

#[test]
fn browser_preview_builtin_role_defaults_match_editor_role_selectors() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["layoutTraceMode"] = json!("browser-preview");
    job.request["document"]["includeActHeadings"] = json!(false);
    job.request["document"]["includeChapterHeadings"] = json!(false);
    job.request["document"]["publicationSections"] = json!([]);
    job.request["document"]["sections"] = json!([{
        "id": "role-act", "title": "", "includePage": false, "includeHeading": false,
        "chapters": [{
            "id": "role-chapter", "title": "", "includeHeading": false,
            "blocks": [
                { "id": "role-chapter-heading", "type": "Paragraph", "styleRole": "chapter-heading",
                  "content": [{ "type": "Text", "text": "Role chapter heading.", "marks": [] }] },
                { "id": "role-blockquote", "type": "Paragraph", "styleRole": "block-quote",
                  "content": [{ "type": "Text", "text": "Role quote paragraph.", "marks": [] }] }
            ]
        }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let lines = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .filter(|line| !line["artifact"].as_bool().unwrap_or(false))
        .collect::<Vec<_>>();
    let chapter_heading = lines
        .iter()
        .find(|line| line["semanticId"] == "role-chapter-heading")
        .expect("role heading line");
    assert_eq!(chapter_heading["size"], 22.0);
    assert_eq!(chapter_heading["runs"][0]["face"], "SansBold");
    let quote = lines
        .iter()
        .find(|line| line["semanticId"] == "role-blockquote")
        .expect("role quote line");
    let margin = job.request["trim"]["marginInches"].as_f64().unwrap() * 72.0;
    let body_size = job.request["trim"]["bodyFontSizePoints"].as_f64().unwrap();
    assert!((quote["x"].as_f64().unwrap() - margin - body_size * 2.0).abs() < 0.1);
    assert_rgb(&quote["fillRgb"], [0.423529, 0.458824, 0.490196]);
}

#[test]
fn digital_pdf_preserves_heading_levels_four_through_six() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["includeActHeadings"] = json!(false);
    job.request["document"]["includeChapterHeadings"] = json!(false);
    job.request["document"]["publicationSections"] = json!([]);
    job.request["document"]["sections"] = json!([{
        "id": "heading-act", "title": "", "includePage": false, "includeHeading": false,
        "chapters": [{
            "id": "heading-chapter", "title": "", "includeHeading": false,
            "blocks": [
                { "id": "h4", "type": "Heading", "styleRole": "subheading", "headingLevel": 4,
                  "content": [{ "type": "Text", "text": "Heading four.", "marks": [] }] },
                { "id": "h5", "type": "Heading", "styleRole": "subheading", "headingLevel": 5,
                  "content": [{ "type": "Text", "text": "Heading five.", "marks": [] }] },
                { "id": "h6", "type": "Heading", "styleRole": "subheading", "headingLevel": 6,
                  "content": [{ "type": "Text", "text": "Heading six.", "marks": [] }] }
            ]
        }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    for (id, role) in [("h4", "Heading4"), ("h5", "Heading5"), ("h6", "Heading6")] {
        assert!(
            trace["pages"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|page| page["lines"].as_array().into_iter().flatten())
                .any(|line| line["semanticId"] == id && line["semanticRole"] == role)
        );
    }

    let output = job.render();
    assert!(output.status.success(), "{}", stderr(&output));
    let rendered = response(&output);
    let pdf = Document::load(job.artifact(&rendered, "book-pdf")).expect("Digital PDF");
    let roles = pdf
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .filter_map(|dictionary| dictionary.get(b"S").ok())
        .filter_map(|value| value.as_name().ok())
        .collect::<Vec<_>>();
    for role in [b"H4".as_slice(), b"H5", b"H6"] {
        assert!(roles.contains(&role));
    }
}

#[test]
fn figure_caption_marks_survive_all_caption_placements() {
    for placement in ["Above", "Below", "Overlay", "Hidden"] {
        let mut job = PreparedJob::new("generic-digital-pdf-v1");
        job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
            "id": format!("marked-caption-{placement}"), "type": "Figure", "styleRole": "figure-caption",
            "assetId": "90000000-0000-0000-0000-000000000001", "caption": "Marked caption",
            "altText": "A marked-caption illustration", "decorative": false,
            "presentation": { "placement": "Centered", "widthPercent": 70, "alignment": "Center",
                "textWrap": "None", "fit": "Contain", "cropXPercent": 50, "cropYPercent": 50,
                "spacingBeforePoints": 0, "spacingAfterPoints": 0, "startOnNewPage": false,
                "keepWithCaption": true, "captionPlacement": placement },
            "content": [
                { "type": "Text", "text": "Marked ", "marks": [] },
                { "type": "Text", "text": "caption", "marks": [{ "type": "Strong" }] }
            ]
        }]);
        job.write_request();

        let trace = job.layout_trace();
        let caption_lines = trace["pages"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|page| page["lines"].as_array().into_iter().flatten())
            .filter(|line| line["semanticRole"] == "Caption")
            .filter(|line| {
                line["text"]
                    .as_str()
                    .is_some_and(|text| text.contains("Marked"))
            })
            .collect::<Vec<_>>();
        if placement == "Hidden" {
            assert!(caption_lines.is_empty(), "hidden caption must not render");
            continue;
        }
        let marked_run = caption_lines
            .iter()
            .flat_map(|line| line["runs"].as_array().into_iter().flatten())
            .find(|run| run["text"] == "caption")
            .expect("marked caption run");
        assert_eq!(marked_run["face"], "SerifBoldItalic");
        if placement == "Overlay" {
            assert!(caption_lines.iter().all(|line| line["lightText"] == true));
        } else {
            assert!(caption_lines.iter().all(|line| line["lightText"] == false));
        }
    }
}

#[test]
fn named_caption_style_controls_inline_and_dedicated_figure_layout() {
    for (index, placement) in ["Centered", "DedicatedPage"].into_iter().enumerate() {
        let mut job = PreparedJob::new("generic-digital-pdf-v1");
        job.request["document"]["styles"]
            .as_array_mut()
            .expect("document styles")
            .push(json!({
                "name": "Conformance caption",
                "kind": "Paragraph",
                "semanticRole": "conformance-caption",
                "definition": {
                    "fontFamilyKey": "sans",
                    "fontSizePoints": 13.0,
                    "lineHeight": 1.75,
                    "fontWeight": 700,
                    "italic": true,
                    "textAlign": "right",
                    "spaceBeforePoints": 9.0,
                    "spaceAfterPoints": 11.0
                }
            }));
        job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
            "id": format!("named-caption-{index}"),
            "type": "Figure",
            "styleRole": "conformance-caption",
            "assetId": "90000000-0000-0000-0000-000000000001",
            "caption": "Named caption style sentinel",
            "altText": "Named caption style illustration",
            "decorative": false,
            "presentation": {
                "placement": placement,
                "widthPercent": 60,
                "alignment": "Center",
                "textWrap": "None",
                "fit": "Contain",
                "captionPlacement": "Below"
            },
            "content": [{
                "type": "Text",
                "text": "Named caption style sentinel",
                "marks": []
            }]
        }]);
        job.write_request();

        let trace = job.layout_trace();
        let page = trace["pages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|page| {
                page["lines"].as_array().is_some_and(|lines| {
                    lines
                        .iter()
                        .any(|line| line["text"] == "Named caption style sentinel")
                })
            })
            .expect("named caption page");
        let caption = page["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|line| line["text"] == "Named caption style sentinel")
            .expect("named caption line");
        let image = page["images"]
            .as_array()
            .unwrap()
            .iter()
            .find(|image| image["altText"] == "Named caption style illustration")
            .expect("named caption image");
        assert_eq!(caption["size"], 13.0);
        assert_eq!(caption["runs"][0]["face"], "SansBoldItalic");
        assert_eq!(caption["semanticRole"], "Caption");
        assert!(caption["x"].as_f64().unwrap() > image["x"].as_f64().unwrap());
        assert_eq!(caption["lightText"], false);
        assert!(caption["y"].as_f64().unwrap() < image["y"].as_f64().unwrap());
    }
}

#[test]
fn full_bleed_figure_occupies_the_complete_physical_leaf() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "bleed-figure", "type": "Figure", "styleRole": "figure-caption",
        "assetId": "90000000-0000-0000-0000-000000000001", "caption": "", "altText": "Bleed illustration",
        "decorative": false,
        "presentation": { "placement": "FullBleed", "widthPercent": 100, "alignment": "Center",
            "textWrap": "None", "fit": "Cover", "cropXPercent": 50, "cropYPercent": 50,
            "spacingBeforePoints": 0, "spacingAfterPoints": 0, "startOnNewPage": true,
            "keepWithCaption": true, "captionPlacement": "Hidden" }, "content": []
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let page = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|page| {
            page["images"].as_array().is_some_and(|images| {
                images
                    .iter()
                    .any(|image| image["altText"] == "Bleed illustration")
            })
        })
        .expect("full-bleed page");
    let image = page["images"]
        .as_array()
        .unwrap()
        .iter()
        .find(|image| image["altText"] == "Bleed illustration")
        .unwrap();
    let expected_width = job.request["trim"]["widthInches"].as_f64().unwrap() * 72.0;
    let expected_height = job.request["trim"]["heightInches"].as_f64().unwrap() * 72.0;
    assert!(image["x"].as_f64().unwrap().abs() < 0.01);
    assert!(image["y"].as_f64().unwrap().abs() < 0.01);
    assert!((image["width"].as_f64().unwrap() - expected_width).abs() < 0.01);
    assert!((image["height"].as_f64().unwrap() - expected_height).abs() < 0.01);
}

#[test]
fn reusable_composition_style_controls_structured_text_output() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["ink"] = Value::String("Color".to_owned());
    let style_id = "81000000-0000-0000-0000-000000000001";
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "designed", "type": "DesignedPage", "styleRole": "designed-page",
        "pageCompositionId": "71000000-0000-0000-0000-000000000001", "content": []
    }]);
    job.request["document"]["sections"][0]["chapters"][0]["pageCompositions"] = json!([{
        "id": "71000000-0000-0000-0000-000000000001", "name": "Styled page", "revision": 1,
        "semanticBlocks": [{ "id": "styled-copy", "type": "Paragraph", "styleRole": "body",
            "content": [{ "type": "Text", "text": "Reusable style sentinel", "marks": [] }] }],
        "variants": [{ "id": "variant", "geometryKey": "digital", "revision": 1,
            "scene": { "schemaVersion": 1,
                "surface": { "kind": "SinglePage", "outputPageMode": "EditionLeaves", "widthPoints": 432,
                    "heightPoints": 648, "bleedPoints": 0, "safeInsetPoints": 24, "allowIndependentPdfPage": false },
                "layers": [{ "id": "82000000-0000-0000-0000-000000000001", "name": "Content", "order": 0 }],
                "styles": [{ "id": style_id, "name": "Colored display", "fontFamilyKey": "builtin:nunito",
                    "fontWeight": 700, "italic": false, "fontSizePoints": 24, "lineHeight": 1.1,
                    "fillColor": "#cc3366", "strokeColor": "transparent", "strokeWidthPoints": 0 }],
                "objects": [{ "id": "83000000-0000-0000-0000-000000000001",
                    "layerId": "82000000-0000-0000-0000-000000000001", "kind": "Text", "styleId": style_id,
                    "bounds": { "xPercent": 10, "yPercent": 10, "widthPercent": 80, "heightPercent": 25 },
                    "contentReferences": [{ "blockId": "styled-copy" }], "fontFamilyKey": "builtin:lora",
                    "fontWeight": 400, "fontSizePoints": 8, "fillColor": "#000000",
                    "semanticRole": "Paragraph", "readingOrder": 1, "zIndex": 1 }]
            }
        }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let line = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["lines"].as_array().unwrap())
        .find(|line| {
            line["text"]
                .as_str()
                .is_some_and(|text| text.contains("Reusable style sentinel"))
        })
        .expect("styled line");
    assert!((line["size"].as_f64().unwrap() - 24.0).abs() < 0.01);
    let fill = line["fillRgb"].as_array().expect("text fill RGB");
    assert!((fill[0].as_f64().unwrap() - 0.8).abs() < 0.001);
    assert!((fill[1].as_f64().unwrap() - 0.2).abs() < 0.001);
    assert!((fill[2].as_f64().unwrap() - 0.4).abs() < 0.001);

    let rendered = response(&job.render());
    let pdf = Document::load(job.artifact(&rendered, "book-pdf")).expect("Digital PDF");
    let has_requested_color = pdf.get_pages().values().any(|page_id| {
        lopdf::content::Content::decode(&pdf.get_page_content(*page_id))
            .ok()
            .is_some_and(|content| {
                content.operations.iter().any(|operation| {
                    operation.operator == "rg"
                        && operation.operands.len() == 3
                        && (number(&operation.operands[0]) - 0.8).abs() < 0.001
                        && (number(&operation.operands[1]) - 0.2).abs() < 0.001
                        && (number(&operation.operands[2]) - 0.4).abs() < 0.001
                })
            })
    });
    assert!(
        has_requested_color,
        "structured text must retain its requested RGB color"
    );
}

#[test]
fn print_full_bleed_uses_vendor_leaf_and_trim_boxes() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["trim"]["bleedInches"] = json!(0.125);
    job.request["document"]["sections"][0]["chapters"][0]["blocks"] = json!([{
        "id": "bleed-box-figure", "type": "Figure", "styleRole": "figure-caption",
        "assetId": "90000000-0000-0000-0000-000000000001", "caption": "", "altText": "Bleed box illustration",
        "decorative": false, "presentation": { "placement": "FullBleed", "widthPercent": 100,
            "alignment": "Center", "textWrap": "None", "fit": "Cover", "cropXPercent": 50,
            "cropYPercent": 50, "spacingBeforePoints": 0, "spacingAfterPoints": 0,
            "startOnNewPage": true, "keepWithCaption": true, "captionPlacement": "Hidden" }, "content": []
    }]);
    job.write_request();

    let book = proof(&job);
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    let page_number = response["pageMap"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["blockId"] == "bleed-box-figure")
        .unwrap()["pageNumber"]
        .as_u64()
        .unwrap() as u32;
    let path = job.artifact(&response, "interior-pdf");
    let pdf = Document::load(&path).unwrap();
    // Trim origins alternate sides. The writer must apply the same
    // transform that the screen uses for all marks on the sheet.
    for (leaf, (sheet, id)) in book["pages"]
        .as_array()
        .unwrap()
        .iter()
        .zip(pdf.get_pages().into_values())
        .enumerate()
    {
        let x = if leaf % 2 == 1 { 9.0 } else { 0.0 };
        assert_eq!(sheet["contentOffset"], json!([x, 9.0]));
        let commands = lopdf::content::Content::decode(&pdf.get_page_content(id)).unwrap();
        let cm = commands
            .operations
            .iter()
            .find(|op| op.operator == "cm")
            .unwrap();
        assert_eq!(
            cm.operands.iter().map(number).collect::<Vec<_>>(),
            vec![1., 0., 0., 1., x, 9.]
        );
        let trim = inherited(&pdf, pdf.get_dictionary(id).unwrap(), b"TrimBox")
            .and_then(|value| dereference(&pdf, value))
            .and_then(|value| value.as_array().ok())
            .unwrap();
        assert_eq!((number(&trim[0]), number(&trim[1])), (x, 9.0));
    }
    compare_positions(&book, &path);
    let page_id = pdf.get_pages()[&page_number];
    let page = pdf.get_dictionary(page_id).unwrap();
    let media = inherited(&pdf, page, b"MediaBox")
        .and_then(|value| dereference(&pdf, value))
        .and_then(|value| value.as_array().ok())
        .unwrap();
    let trim = inherited(&pdf, page, b"TrimBox")
        .and_then(|value| dereference(&pdf, value))
        .and_then(|value| value.as_array().ok())
        .unwrap();
    assert!((number(&media[2]) - number(&media[0]) - 6.125 * 72.0).abs() < 0.01);
    assert!((number(&media[3]) - number(&media[1]) - 9.25 * 72.0).abs() < 0.01);
    assert!((number(&trim[2]) - number(&trim[0]) - 6.0 * 72.0).abs() < 0.01);
    assert!((number(&trim[3]) - number(&trim[1]) - 9.0 * 72.0).abs() < 0.01);
}

#[test]
fn ingram_fixture_is_internally_validated_pdfx_1a() {
    let mut job = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    job.request["ink"] = Value::String("Color".to_owned());
    job.write_request();
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert_eq!(response["status"], "completed");
    assert_eq!(response["evidence"]["validationStatus"], "validated");
    assert_eq!(response["evidence"]["claimedStandard"], "PDF/X-1a:2001");
    assert_eq!(response["evidence"]["pdfVersion"], "1.3");
    assert_eq!(response["evidence"]["outputIntentCount"], 2);
    assert!(
        response["evidence"]["maximumTotalInkPercent"]
            .as_f64()
            .unwrap()
            <= 240.0
    );

    for kind in ["interior-pdf", "cover-pdf"] {
        let pdf = job.artifact(&response, kind);
        let inspection = inspect(&pdf);
        assert_eq!(inspection.version, "1.3");
        assert!(inspection.pdfx_1a);
        assert!(inspection.output_intents >= 1);
        assert!(inspection.all_fonts_embedded);
        assert!(inspection.all_fonts_have_to_unicode);
        assert!(!inspection.device_rgb);
        assert!(inspection.device_cmyk);
        assert!(inspection.image_xobjects > 0);
        assert!(!inspection.transparency);
        assert!(!inspection.encrypted);
        assert_eq!(inspection.annotations, 0);
    }
}

#[test]
fn invalid_ean_13_is_rejected_before_cover_output() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["cover"]["barcodeMode"] = Value::String("LorekeeperBarcode".to_owned());
    job.request["cover"]["isbn"] = Value::String("9780306406158".to_owned());
    job.write_request();

    let output = job.render();
    assert!(!output.status.success());
    let response = response(&output);
    assert_eq!(response["status"], "rejected");
    assert_eq!(
        response["jobId"], job.request["jobId"],
        "a parsed request rejection must remain bound to its originating job"
    );
    assert!(has_diagnostic(&response, "PRESS_EAN13_INVALID"));
    assert!(!job.root.path().join("output/cover.pdf").exists());
}

#[test]
fn utf8_bom_request_is_accepted_and_remains_job_bound() {
    let job = PreparedJob::new("kdp-paperback-v1");
    let mut bytes = vec![0xef, 0xbb, 0xbf];
    bytes.extend(serde_json::to_vec_pretty(&job.request).expect("request JSON"));
    fs::write(job.root.path().join("input/request.json"), bytes).expect("BOM request");

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert_eq!(response["status"], "completed");
    assert_eq!(response["jobId"], job.request["jobId"]);
}

#[test]
fn parsed_layout_rejections_are_bound_but_unparseable_requests_remain_unbound() {
    let mut parsed = PreparedJob::new("kdp-paperback-v1");
    parsed.request["cover"]["barcodeMode"] = Value::String("LorekeeperBarcode".to_owned());
    parsed.request["cover"]["isbn"] = Value::String("9780306406158".to_owned());
    parsed.write_request();
    let parsed_response = response(&parsed.layout());
    assert_eq!(parsed_response["status"], "rejected");
    assert_eq!(parsed_response["jobId"], parsed.request["jobId"]);
    assert!(has_diagnostic(&parsed_response, "PRESS_EAN13_INVALID"));

    for command in ["render", "layout"] {
        let malformed = PreparedJob::new("kdp-paperback-v1");
        fs::write(
            malformed.root.path().join("input/request.json"),
            b"{malformed",
        )
        .expect("malformed request");
        let output = if command == "render" {
            malformed.render()
        } else {
            malformed.layout()
        };
        let malformed_response = response(&output);
        assert_eq!(malformed_response["status"], "rejected");
        assert!(malformed_response.get("jobId").is_none());
        assert!(has_diagnostic(&malformed_response, "PRESS_REQUEST_INVALID"));
    }
}

#[test]
fn cover_copy_that_cannot_fit_the_safe_region_is_rejected() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["cover"]["description"] = Value::String("Bounded book description. ".repeat(100));
    job.write_request();

    let output = job.render();
    assert!(!output.status.success());
    let response = response(&output);
    assert_eq!(response["status"], "rejected");
    assert!(has_diagnostic(&response, "PRESS_COVER_TEXT_OVERFLOW"));
    assert!(!job.root.path().join("output/cover.pdf").exists());
}

#[test]
fn cancellation_corrupt_assets_and_undeclared_files_fail_atomically() {
    let cancelled = PreparedJob::new("kdp-paperback-v1");
    fs::write(cancelled.root.path().join("cancel.requested"), b"").expect("cancel marker");
    let cancelled_response = response(&cancelled.render());
    assert_eq!(cancelled_response["status"], "cancelled");
    assert!(has_diagnostic(
        &cancelled_response,
        "PRESS_RENDER_CANCELLED"
    ));

    let mut corrupt = PreparedJob::new("kdp-paperback-v1");
    let corrupt_bytes = b"not a png";
    fs::write(
        corrupt.root.path().join("input/assets/pixel.png"),
        corrupt_bytes,
    )
    .expect("corrupt asset");
    corrupt.request["assets"][0]["byteLength"] = json!(corrupt_bytes.len());
    corrupt.request["assets"][0]["sha256"] = Value::String(hex_hash(corrupt_bytes));
    corrupt.write_request();
    let corrupt_response = response(&corrupt.render());
    assert_eq!(corrupt_response["status"], "rejected");
    assert!(has_diagnostic(&corrupt_response, "PRESS_ASSET_CORRUPT"));

    let unexpected = PreparedJob::new("kdp-paperback-v1");
    fs::write(
        unexpected.root.path().join("input/assets/unexpected.png"),
        PIXEL_PNG,
    )
    .expect("unexpected asset");
    let unexpected_response = response(&unexpected.render());
    assert_eq!(unexpected_response["status"], "rejected");
    assert!(has_diagnostic(
        &unexpected_response,
        "PRESS_ASSET_UNDECLARED"
    ));

    let rogue_input = PreparedJob::new("kdp-paperback-v1");
    fs::write(
        rogue_input.root.path().join("input/undeclared.bin"),
        b"undeclared",
    )
    .expect("rogue input");
    let rogue_response = response(&rogue_input.render());
    assert_eq!(rogue_response["status"], "rejected");
    assert!(has_diagnostic(&rogue_response, "PRESS_ASSET_UNDECLARED"));

    for job in [&cancelled, &corrupt, &unexpected, &rogue_input] {
        assert!(!job.root.path().join("output").exists());
    }
}

#[test]
fn cancellation_during_render_discards_staging_and_never_promotes_output() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"][1]["content"][0]["text"] =
        Value::String("A deliberately long cancellable paragraph. ".repeat(10_000));
    job.write_request();
    let child = Command::new(env!("CARGO_BIN_EXE_lorekeeper-press"))
        .args(["render", "--job-root", job.root.path().to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start cancellable render");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !job.root.path().join(".output-staging").exists() && std::time::Instant::now() < deadline
    {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(
        job.root.path().join(".output-staging").exists(),
        "renderer never reached staging"
    );
    fs::write(job.root.path().join("cancel.requested"), b"").expect("cancel marker");
    let cancellation_started = std::time::Instant::now();
    let output = child.wait_with_output().expect("cancelled response");
    assert!(
        cancellation_started.elapsed() < std::time::Duration::from_secs(2),
        "renderer did not honor cancellation within the two-second bound"
    );
    let response = response(&output);
    assert_eq!(response["status"], "cancelled");
    assert!(has_diagnostic(&response, "PRESS_RENDER_CANCELLED"));
    assert!(!job.root.path().join("output").exists());
    assert!(!job.root.path().join(".output-staging").exists());
}

#[test]
fn identical_jobs_produce_identical_artifact_bytes() {
    let first = PreparedJob::new("kdp-paperback-v1");
    let second = PreparedJob::new("kdp-paperback-v1");
    let first_response = response(&first.render());
    let second_response = response(&second.render());

    for kind in ["interior-pdf", "cover-pdf"] {
        assert_eq!(
            fs::read(first.artifact(&first_response, kind)).expect("first artifact"),
            fs::read(second.artifact(&second_response, kind)).expect("second artifact")
        );
    }
}

#[test]
fn layout_trace_keeps_every_line_inside_the_content_box_and_preserves_text() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    let source = (0..240)
        .map(|index| format!("Retained line sentinel {index:03}."))
        .collect::<Vec<_>>()
        .join(" ");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"][1]["content"][0]["text"] =
        Value::String(source.clone());
    job.write_request();

    let trace = job.layout_trace();
    let pages = trace["pages"].as_array().expect("trace pages");
    assert!(
        pages
            .iter()
            .all(|page| page["widthPoints"].as_f64().is_some())
    );
    assert!(
        pages
            .iter()
            .all(|page| page["heightPoints"].as_f64().is_some())
    );
    assert!(pages.iter().all(|page| page["paintOrder"].is_array()));
    assert!(
        pages
            .iter()
            .flat_map(|page| page["paintOrder"].as_array().into_iter().flatten())
            .all(|paint| paint["kind"].as_str().is_some() && paint["index"].as_u64().is_some())
    );
    assert!(pages.iter().all(|page| page.get("pageLabel").is_some()));
    assert!(pages.iter().all(|page| page.get("bookmark").is_some()));
    let bottom = job.request["trim"]["marginInches"].as_f64().unwrap() * 72.0;
    let top = (job.request["trim"]["heightInches"].as_f64().unwrap()
        - job.request["trim"]["marginInches"].as_f64().unwrap())
        * 72.0;
    let body_lines = pages
        .iter()
        .filter(|page| page["kind"] == "Body")
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .collect::<Vec<_>>();
    for line in body_lines.iter().filter(|line| {
        line["text"]
            .as_str()
            .is_some_and(|text| text.contains("Retained") || text.contains("sentinel"))
    }) {
        let baseline = line["y"].as_f64().expect("baseline");
        let size = line["size"].as_f64().expect("size");
        assert!(line["rotationDegrees"].as_f64().is_some());
        assert!(line["opacity"].as_f64().is_some());
        assert!(line["baselineOffsetPoints"].as_f64().is_some());
        assert!(
            line["runs"]
                .as_array()
                .is_some_and(|runs| runs.iter().all(|run| run["face"].as_str().is_some()
                    && run["sizeScale"].as_f64().is_some()
                    && run["baselineShiftEm"].as_f64().is_some()
                    && run["underline"].as_bool().is_some()
                    && run["strikethrough"].as_bool().is_some()))
        );
        assert!(
            baseline - size * 0.3 >= bottom - 0.01,
            "line below content box: {line}"
        );
        assert!(
            baseline + size * 0.82 <= top + 0.01,
            "line above content box: {line}"
        );
    }
    let rendered = body_lines
        .iter()
        .map(|line| line["text"].as_str().unwrap_or_default().to_owned())
        .collect::<Vec<_>>()
        .join(" ");
    for index in 0..240 {
        assert!(
            rendered.contains(&format!("sentinel {index:03}")),
            "lost sentinel {index:03}"
        );
    }
}

#[test]
fn layout_trace_applies_sparse_paragraph_presentation_over_book_text_style() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    let block = &mut job.request["document"]["sections"][0]["chapters"][0]["blocks"][1];
    block["content"][0]["text"] = Value::String("Indented sentinel paragraph.".to_owned());
    block["paragraphPresentation"] = json!({
        "alignment": "Start",
        "leftIndentEm": 2.0,
        "rightIndentEm": 1.0,
        "firstLineIndentEm": 1.5,
        "spacingBeforePoints": 6.0,
        "spacingAfterPoints": 4.0,
        "keepWithNext": false,
        "startOnNewPage": false
    });
    job.write_request();

    let trace = job.layout_trace();
    let line = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .find(|line| {
            line["text"]
                .as_str()
                .is_some_and(|text| text.contains("Indented sentinel"))
        })
        .expect("indented line");
    let margin = job.request["trim"]["marginInches"].as_f64().unwrap() * 72.0;
    let body_size = job.request["trim"]["bodyFontSizePoints"].as_f64().unwrap();
    let expected_x = margin + body_size * (2.0 + 1.5);
    assert!((line["x"].as_f64().unwrap() - expected_x).abs() < 0.1);
}

#[test]
fn justified_first_line_indent_keeps_the_opening_line_inside_the_measure() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    let block = &mut job.request["document"]["sections"][0]["chapters"][0]["blocks"][1];
    block["content"] = json!([{
        "type": "Text",
        "text": "Indented sentinel paragraph keeps every justified line within the text block. "
            .repeat(6),
        "marks": []
    }]);
    block["paragraphPresentation"] = json!({
        "alignment": "Justify",
        "firstLineIndentEm": 1.5,
        "keepWithNext": false,
        "startOnNewPage": false
    });
    job.write_request();

    let trace = job.layout_trace();
    let lines = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .filter(|line| {
            line["text"]
                .as_str()
                .is_some_and(|text| text.contains("justified") || text.contains("sentinel"))
        })
        .collect::<Vec<_>>();
    assert!(
        lines.len() >= 4,
        "the paragraph must wrap onto several lines"
    );
    let right_edge = |line: &Value| {
        let advance = line["runs"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|run| run["glyphs"].as_array().into_iter().flatten())
            .map(|glyph| glyph["xAdvance"].as_f64().unwrap())
            .sum::<f64>();
        let spaces = line["text"].as_str().unwrap().matches(' ').count() as f64;
        line["x"].as_f64().unwrap() + advance + line["wordSpacing"].as_f64().unwrap() * spaces
    };
    let measure = right_edge(lines[1]);
    assert!(lines[0]["x"].as_f64().unwrap() > lines[1]["x"].as_f64().unwrap() + 10.0);
    assert!(
        (right_edge(lines[0]) - measure).abs() < 0.5,
        "the indented opening line must justify to the same right edge as the rest; first={} measure={measure}",
        right_edge(lines[0])
    );
}

#[test]
fn layout_trace_preserves_shaped_advances_offsets_and_global_chapter_numbering() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"][1]["content"][0]["text"] =
        Value::String("AVATAR office x\u{301}".to_owned());
    let second_act = job.request["document"]["sections"][0].clone();
    job.request["document"]["sections"]
        .as_array_mut()
        .unwrap()
        .push(second_act);
    job.write_request();

    let trace = job.layout_trace();
    let glyphs = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .flat_map(|line| line["runs"].as_array().into_iter().flatten())
        .flat_map(|run| run["glyphs"].as_array().into_iter().flatten())
        .collect::<Vec<_>>();
    assert!(
        glyphs
            .iter()
            .any(|glyph| glyph["xAdvance"].as_f64().is_some())
    );
    assert!(
        glyphs.iter().any(|glyph| {
            glyph["xOffset"].as_f64().unwrap_or_default() != 0.0
                || glyph["yOffset"].as_f64().unwrap_or_default() != 0.0
                || glyph["xAdvance"].as_f64().unwrap_or_default() == 0.0
        }),
        "combining-mark positioning must survive shaping"
    );
    let text = trace.to_string();
    assert!(text.contains("Chapter 1"));
    assert!(text.contains("Chapter 2"));
}

#[test]
fn browser_preview_reports_pending_image_accessibility_without_weakening_render_validation() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["layoutTraceMode"] = json!("browser-preview");
    let image = &mut job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"]
        [0]["scene"]["objects"][0];
    image["accessibilityDecisionPending"] = json!(true);
    image["altText"] = Value::Null;
    image["decorative"] = json!(false);
    job.write_request();

    let layout = job.layout();
    assert!(
        layout.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&layout.stdout),
        stderr(&layout)
    );
    let layout_response = response(&layout);
    assert!(has_diagnostic(
        &layout_response,
        "PRESS_ALT_DECISION_REQUIRED"
    ));
    assert_eq!(layout_response["diagnostics"][0]["severity"], "warning");

    let render = job.render();
    assert!(!render.status.success());
    assert!(has_diagnostic(
        &response(&render),
        "PRESS_ALT_DECISION_REQUIRED"
    ));
}

#[test]
fn browser_preview_clips_overflowing_composition_text_without_weakening_render_validation() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["layoutTraceMode"] = json!("browser-preview");
    let composition =
        &mut job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0];
    composition["semanticBlocks"][0]["content"][0]["text"] =
        Value::String("Overflow sentinel ".repeat(40));
    composition["variants"][0]["scene"]["objects"][1]["bounds"]["heightPercent"] = json!(3);
    job.write_request();

    let layout = job.layout();
    assert!(
        layout.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&layout.stdout),
        stderr(&layout)
    );
    let layout_response = response(&layout);
    let warning = layout_response["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .find(|diagnostic| diagnostic["code"] == "PRESS_COMPOSITION_TEXT_OVERFLOW")
        .expect("overflow warning");
    assert_eq!(warning["severity"], "warning");
    let visible_sentinels = layout_response["pages"]
        .as_array()
        .expect("pages")
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .filter(|line| {
            line["text"]
                .as_str()
                .is_some_and(|text| text.contains("Overflow sentinel"))
        })
        .count();
    assert!(
        visible_sentinels < 40,
        "preview must omit text hidden below the frame"
    );

    let render = job.render();
    assert!(!render.status.success());
    let rendered = response(&render);
    assert!(has_diagnostic(&rendered, "PRESS_COMPOSITION_TEXT_OVERFLOW"));
    assert_eq!(rendered["diagnostics"][0]["severity"], "error");
}

#[test]
fn composition_text_fits_when_the_last_line_em_box_fits_without_its_trailing_leading() {
    // Three 20 pt lines at 1.5 line height: the em boxes need 2 * 30 + 20 = 80 pt, while the
    // full line boxes need 90 pt. The trailing leading below the last line is not content.
    let render_with_frame_height = |height_points: f64| {
        let mut job = PreparedJob::new("kdp-paperback-v1");
        let composition =
            &mut job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0];
        composition["semanticBlocks"] = json!([]);
        let text = &mut composition["variants"][0]["scene"]["objects"][1];
        text["textBinding"] = json!("One\nTwo\nThree");
        text["contentReferences"] = json!([]);
        text["fontSizePoints"] = json!(20);
        text["lineHeight"] = json!(1.5);
        text["bounds"]["heightPercent"] = json!(height_points / 648.0 * 100.0);
        job.write_request();
        let output = job.render();
        (output.status.success(), response(&output))
    };

    let (fits, rendered) = render_with_frame_height(85.0);
    assert!(fits, "{rendered}");
    assert!(!has_diagnostic(
        &rendered,
        "PRESS_COMPOSITION_TEXT_OVERFLOW"
    ));

    let (fits, rejected) = render_with_frame_height(75.0);
    assert!(
        !fits,
        "a frame shorter than the last em box must still overflow"
    );
    assert!(has_diagnostic(&rejected, "PRESS_COMPOSITION_TEXT_OVERFLOW"));
}

#[test]
fn composition_objects_may_extend_beyond_the_surface_and_are_clipped() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    let text = &mut job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"]
        [0]["scene"]["objects"][1];
    text["bounds"]["xPercent"] = json!(-2);
    text["bounds"]["widthPercent"] = json!(34);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "objects that overlap a page edge must be clipped, not rejected: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    assert_eq!(response(&output)["status"], "completed");
}

#[test]
fn reading_copy_reports_pending_image_accessibility_without_blocking_the_pdf() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["outputPurpose"] = json!("reading-copy");
    let image = &mut job.request["document"]["sections"][0]["chapters"][1]["pageCompositions"][0]["variants"]
        [0]["scene"]["objects"][0];
    image["accessibilityDecisionPending"] = json!(true);
    image["altText"] = Value::Null;
    image["decorative"] = json!(false);
    job.request["cover"]["scene"] = json!({
        "schemaVersion": 1,
        "surface": {
            "kind": "SinglePage",
            "outputPageMode": "EditionLeaves",
            "widthPoints": 432.0,
            "heightPoints": 648.0,
            "bleedPoints": 0.0,
            "safeInsetPoints": 18.0,
            "allowIndependentPdfPage": false
        },
        "layers": [{ "id": "cover-layer", "name": "Cover", "order": 0 }],
        "objects": [{
            "id": "cover-art",
            "layerId": "cover-layer",
            "kind": "Image",
            "bounds": { "xPercent": 0, "yPercent": 0, "widthPercent": 100, "heightPercent": 100 },
            "imageId": "90000000-0000-0000-0000-000000000001",
            "imageFit": "Cover",
            "altText": null,
            "decorative": false,
            "accessibilityDecisionPending": true,
            "semanticRole": "Figure",
            "readingOrder": 1,
            "zIndex": 0
        }]
    });
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    assert_eq!(rendered["status"], "completed");
    let warnings = rendered["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .filter(|diagnostic| diagnostic["code"] == "PRESS_ALT_DECISION_REQUIRED")
        .collect::<Vec<_>>();
    assert_eq!(warnings.len(), 2);
    assert!(
        warnings
            .iter()
            .all(|warning| warning["severity"] == "warning")
    );
    assert_eq!(
        rendered["artifacts"].as_array().expect("artifacts")[0]["kind"],
        "book-pdf"
    );
}

#[test]
fn reading_copy_purpose_is_rejected_for_publication_profiles() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["outputPurpose"] = json!("reading-copy");
    job.write_request();

    let output = job.render();
    assert!(!output.status.success());
    assert!(has_diagnostic(
        &response(&output),
        "PRESS_OUTPUT_PURPOSE_INVALID"
    ));
}

#[test]
fn browser_preview_layout_trace_omits_unused_glyph_payloads() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["layoutTraceMode"] = Value::String("browser-preview".to_owned());
    job.write_request();

    let trace = job.layout_trace();
    let runs = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .flat_map(|line| line["runs"].as_array().into_iter().flatten())
        .collect::<Vec<_>>();
    assert!(!runs.is_empty());
    assert!(runs.iter().all(|run| run.get("glyphs").is_none()));
}

#[test]
fn pagination_trace_reports_the_final_print_page_count_without_a_cover() {
    let mut job = PreparedJob::new("bn-print-pdfa1b-v1");
    configure_bn_job(
        &mut job,
        "PersonalUse",
        "VendorSku",
        "FullWrapMeasured",
        "TopToBottom",
    );
    job.request["layoutTraceMode"] = json!("pagination");
    job.request["cover"] = Value::Null;
    job.write_request();

    let trace = job.layout_trace();
    assert!(
        trace["pageCount"].as_u64().is_some_and(|pages| pages > 0),
        "pagination trace must report a positive page count: {trace}"
    );
    assert!(trace.get("pages").is_none());
    assert_eq!(trace["rendererVersion"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn browser_preview_reports_deterministic_utf16_source_ranges_across_wrapping_and_pages() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["layoutTraceMode"] = json!("browser-preview");
    job.request["trim"]["widthInches"] = json!(4.0);
    job.request["trim"]["heightInches"] = json!(5.0);
    job.request["trim"]["marginInches"] = json!(0.75);
    let source = "repeat 😀 repeat ".repeat(180);
    job.request["document"]["includeActHeadings"] = json!(false);
    job.request["document"]["includeChapterHeadings"] = json!(false);
    job.request["document"]["publicationSections"] = json!([]);
    job.request["document"]["sections"] = json!([{
        "id": "act", "title": "", "includePage": false, "includeHeading": false,
        "chapters": [{
            "id": "chapter", "title": "", "includeHeading": false,
            "blocks": [{
                "id": "utf16-block", "type": "Paragraph", "styleRole": "body",
                "content": [
                    { "type": "Text", "text": &source[..source.len() / 2], "marks": [{"type": "Strong"}] },
                    { "type": "Text", "text": &source[source.len() / 2..], "marks": [] }
                ]
            }]
        }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let pages = trace["pages"].as_array().expect("pages");
    let lines = pages
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .filter(|line| line["semanticId"] == "utf16-block")
        .collect::<Vec<_>>();
    assert!(pages.len() > 1, "fixture must cross a page boundary");
    assert!(lines.len() > 2, "fixture must wrap into multiple lines");
    let source_utf16_len = source.encode_utf16().count() as u64;
    let mut previous_end = 0;
    for line in lines {
        let start = line["sourceStartUtf16"].as_u64().expect("source start");
        let end = line["sourceEndUtf16"].as_u64().expect("source end");
        assert!(start >= previous_end);
        assert!(end >= start);
        assert!(end <= source_utf16_len);
        previous_end = end;
    }
    assert!(previous_end > source_utf16_len / 2);
}

#[test]
fn emitted_pdf_text_matrices_match_harfrust_layout_positions() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["cover"] = Value::Null;
    job.request["document"]["includeActHeadings"] = Value::Bool(false);
    job.request["document"]["includeChapterHeadings"] = Value::Bool(false);
    job.request["document"]["publicationSections"] = json!([]);
    job.request["document"]["sections"] = json!([{
        "id": "act", "title": "", "includePage": false, "includeHeading": false,
        "chapters": [{
            "id": "chapter", "title": "", "includeHeading": false,
            "blocks": [{
                "id": "block", "type": "Paragraph", "styleRole": "body",
                "content": [
                    { "type": "Text", "text": "base ", "marks": [] },
                    { "type": "Text", "text": "sup", "marks": [{ "type": "Superscript" }] },
                    { "type": "Text", "text": " sub", "marks": [{ "type": "Subscript" }] }
                ]
            }]
        }]
    }]);
    job.write_request();

    let trace = job.layout_trace();
    let line = trace["pages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page["lines"].as_array().into_iter().flatten())
        .find(|line| line["text"] == "base sup sub")
        .expect("shaped trace line");
    let glyph_count = line["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|run| run["glyphs"].as_array().unwrap().len())
        .sum::<usize>();
    let rendered = response(&job.render());
    let document = Document::load(job.artifact(&rendered, "interior-pdf")).expect("PDF");
    let page_id = *document.get_pages().values().next().unwrap();
    let operations = lopdf::content::Content::decode(&document.get_page_content(page_id))
        .unwrap()
        .operations;
    let matrices = operations
        .iter()
        .filter(|operation| operation.operator == "Tm")
        .take(glyph_count)
        .collect::<Vec<_>>();
    assert_eq!(matrices.len(), glyph_count);
    let mut advance = 0.0;
    let mut matrix_index = 0;
    for run in line["runs"].as_array().unwrap() {
        let run_size = line["size"].as_f64().unwrap() * run["sizeScale"].as_f64().unwrap();
        let baseline_shift = run_size * run["baselineShiftEm"].as_f64().unwrap();
        for glyph in run["glyphs"].as_array().unwrap() {
            let matrix = &matrices[matrix_index];
            let actual_x = number(&matrix.operands[4]);
            let actual_y = number(&matrix.operands[5]);
            let expected_x =
                line["x"].as_f64().unwrap() + advance + glyph["xOffset"].as_f64().unwrap();
            let expected_y =
                line["y"].as_f64().unwrap() + baseline_shift + glyph["yOffset"].as_f64().unwrap();
            assert!(
                (actual_x - expected_x).abs() < 0.02,
                "x placement differs: {matrix:?}"
            );
            assert!(
                (actual_y - expected_y).abs() < 0.02,
                "y placement differs: {matrix:?}"
            );
            advance += glyph["xAdvance"].as_f64().unwrap();
            matrix_index += 1;
        }
    }
}

#[test]
fn black_and_white_intent_outputs_gray_images_but_keeps_color_cover_independent() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["ink"] = Value::String("BlackAndWhite".to_owned());
    job.write_request();
    let rendered = response(&job.render());
    let interior = inspect(&job.artifact(&rendered, "interior-pdf"));
    assert!(!interior.device_rgb);
    assert!(!interior.device_cmyk);
    assert!(interior.device_gray);
    let cover = inspect(&job.artifact(&rendered, "cover-pdf"));
    assert!(cover.device_rgb);
    assert!(!cover.device_cmyk);

    let mut ingram = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    ingram.request["ink"] = Value::String("BlackAndWhite".to_owned());
    ingram.write_request();
    let ingram_response = response(&ingram.render());
    let ingram_interior = inspect(&ingram.artifact(&ingram_response, "interior-pdf"));
    assert!(ingram_interior.device_gray && !ingram_interior.device_rgb);
    let ingram_cover = inspect(&ingram.artifact(&ingram_response, "cover-pdf"));
    assert!(ingram_cover.device_cmyk && !ingram_cover.device_rgb);
}

#[test]
fn long_spine_copy_is_rejected_and_subset_tags_are_standard_six_letter_tags() {
    let mut overflow = PreparedJob::new("kdp-paperback-v1");
    overflow.request["cover"]["spineText"] = Value::String("W".repeat(240));
    overflow.write_request();
    let rejected = response(&overflow.render());
    assert_eq!(rejected["status"], "rejected");
    assert!(has_diagnostic(&rejected, "PRESS_COVER_TEXT_OVERFLOW"));

    let job = PreparedJob::new("kdp-paperback-v1");
    let rendered = response(&job.render());
    for name in inspect(&job.artifact(&rendered, "interior-pdf")).font_names {
        let bytes = name.as_bytes();
        assert!(
            bytes.len() > 7 && bytes[0..6].iter().all(u8::is_ascii_uppercase) && bytes[6] == b'+',
            "invalid subset name {name}"
        );
    }
}

#[test]
fn cover_width_is_derived_from_the_final_interior_page_count() {
    let short = PreparedJob::new("kdp-paperback-v1");
    let mut long = PreparedJob::new("kdp-paperback-v1");
    long.request["document"]["sections"][0]["chapters"][0]["blocks"][1]["content"][0]["text"] =
        Value::String("A measured sentence fills the page. ".repeat(2_000));
    long.write_request();

    let short_response = response(&short.render());
    let long_response = response(&long.render());
    let short_pages = artifact_value(&short_response, "interior-pdf")["pageCount"]
        .as_u64()
        .unwrap();
    let long_pages = artifact_value(&long_response, "interior-pdf")["pageCount"]
        .as_u64()
        .unwrap();
    assert!(long_pages > short_pages);
    assert!(
        long_response["evidence"]["coverWidthPoints"]
            .as_f64()
            .unwrap()
            > short_response["evidence"]["coverWidthPoints"]
                .as_f64()
                .unwrap()
    );
    let expected_spine = long_pages as f64 * 0.002252 * 72.0;
    let actual_spine = long_response["evidence"]["spineWidthPoints"]
        .as_f64()
        .unwrap();
    assert!((actual_spine - expected_spine).abs() < 0.001);
}

#[test]
fn cover_scene_region_constraints_reflow_surface_bounds_without_double_mapping() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["cover"]["title"] = json!("X");
    job.request["cover"]["scene"] = json!({
        "schemaVersion": 1,
        "surface": {
            "kind": "FacingSpread",
            "outputPageMode": "EditionLeaves",
            "widthPoints": 900.0,
            "heightPoints": 666.0,
            "bleedPoints": 9.0,
            "safeInsetPoints": 18.0,
            "allowIndependentPdfPage": false
        },
        "layers": [{ "id": "cover-layer", "name": "Cover", "order": 0 }],
        "objects": [{
            "id": "cover-title",
            "layerId": "cover-layer",
            "kind": "Text",
            "name": "Title",
            "bounds": { "xPercent": 60.0, "yPercent": 12.0, "widthPercent": 30.0, "heightPercent": 12.0 },
            "textBinding": "title",
            "fontFamilyKey": "builtin:nunito",
            "fontWeight": 700,
            "fontSizePoints": 28.0,
            "fillColor": "#ffffff",
            "regionConstraint": "Front",
            "semanticRole": "Heading1",
            "readingOrder": 1,
            "zIndex": 0
        }]
    });
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    let pdf = Document::load(job.artifact(&rendered, "cover-pdf")).expect("cover PDF");
    let page_id = *pdf.get_pages().values().next().expect("cover page");
    let width = inspect(&job.artifact(&rendered, "cover-pdf")).page_width;
    let operations = lopdf::content::Content::decode(&pdf.get_page_content(page_id))
        .expect("cover content")
        .operations;
    let text_x = operations
        .iter()
        .find(|operation| operation.operator == "Tm")
        .and_then(|operation| operation.operands.get(4))
        .map(number)
        .expect("title text matrix");

    let old_width = 900.0;
    let bleed = 9.0;
    let panel = 432.0;
    let old_spine = old_width - bleed * 2.0 - panel * 2.0;
    let local_x = (old_width * 0.60 - (bleed + panel + old_spine)) / panel;
    let new_spine = width - bleed * 2.0 - panel * 2.0;
    let expected_x = bleed + panel + new_spine + local_x * panel;
    assert!(
        (text_x - expected_x).abs() < 0.05,
        "region-bound surface coordinate was remapped twice: expected {expected_x}, got {text_x}"
    );
}

#[test]
fn unsupported_script_fails_without_artifacts() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["document"]["language"] = Value::String("ar".to_owned());
    job.request["document"]["title"] = Value::String("كتاب".to_owned());
    job.write_request();

    let output = job.render();
    assert!(!output.status.success());
    let response = response(&output);
    assert_eq!(response["status"], "rejected");
    assert!(response["artifacts"].as_array().unwrap().is_empty());
    assert!(has_diagnostic(&response, "PRESS_LANGUAGE_UNSUPPORTED"));
    assert!(!job.root.path().join("output/interior.pdf").exists());
}

#[test]
fn unsupported_inline_language_fails_without_artifacts() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"][1]["content"][0]["marks"] =
        json!([{ "type": "Language", "value": "fr" }]);
    job.write_request();

    let output = job.render();
    assert!(!output.status.success());
    let response = response(&output);
    assert_eq!(response["status"], "rejected");
    assert!(has_diagnostic(&response, "PRESS_LANGUAGE_UNSUPPORTED"));
    assert!(!job.root.path().join("output/interior.pdf").exists());
}

#[test]
fn blank_optional_languages_inherit_the_document_language() {
    let mut job = PreparedJob::new("generic-digital-pdf-v1");
    job.request["document"]["sections"][0]["chapters"][0]["blocks"][0]["language"] =
        Value::String(String::new());
    job.request["document"]["sections"][0]["chapters"][0]["blocks"][1]["content"][0]["marks"] =
        json!([{ "type": "Language", "value": "" }]);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    assert_eq!(response(&output)["status"], "completed");
}

#[test]
fn traversal_and_hash_mismatch_are_rejected_before_output() {
    let mut traversal = PreparedJob::new("kdp-paperback-v1");
    traversal.request["assets"][0]["relativePath"] = Value::String("../outside.png".to_owned());
    traversal.write_request();
    let traversal_response = response(&traversal.render());
    assert_eq!(traversal_response["status"], "rejected");
    assert!(has_diagnostic(
        &traversal_response,
        "PRESS_ASSET_PATH_UNSAFE"
    ));

    let mut modified = PreparedJob::new("kdp-paperback-v1");
    modified.request["assets"][0]["sha256"] = Value::String("0".repeat(64));
    modified.write_request();
    let response = response(&modified.render());
    assert_eq!(response["status"], "rejected");
    assert!(has_diagnostic(&response, "PRESS_ASSET_HASH_MISMATCH"));
    assert!(!modified.root.path().join("output/interior.pdf").exists());
}

#[test]
fn linked_or_reparse_input_directories_are_rejected_before_asset_use() {
    let job = PreparedJob::new("kdp-paperback-v1");
    let linked = job.root.path().join("input/assets");
    let target = job.root.path().join("outside-assets");
    fs::create_dir_all(&target).expect("outside assets");
    fs::copy(linked.join("pixel.png"), target.join("pixel.png")).expect("copy fixture");
    fs::remove_dir_all(&linked).expect("remove ordinary asset directory");
    create_directory_link(&target, &linked);

    let output = job.render();
    let rendered = response(&output);
    assert!(!output.status.success());
    assert!(has_diagnostic(&rendered, "PRESS_ASSET_PATH_UNSAFE"));
    assert!(!job.root.path().join("output").exists());
}

#[cfg(unix)]
fn create_directory_link(target: &Path, linked: &Path) {
    std::os::unix::fs::symlink(target, linked).expect("directory symlink");
}

#[cfg(windows)]
fn create_directory_link(target: &Path, linked: &Path) {
    let output = Command::new("powershell")
        .env("LOREKEEPER_TEST_LINK", linked)
        .env("LOREKEEPER_TEST_TARGET", target)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "New-Item -ItemType Junction -Path $env:LOREKEEPER_TEST_LINK -Target $env:LOREKEEPER_TEST_TARGET | Out-Null",
        ])
        .output()
        .expect("create directory junction");
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn undeclared_semantic_asset_references_are_rejected_before_output() {
    let mut job = PreparedJob::new("kdp-paperback-v1");
    job.request["cover"]["assetId"] = Value::String("missing-asset".to_owned());
    job.write_request();

    let output = job.render();
    assert!(!output.status.success());
    let response = response(&output);
    assert_eq!(response["status"], "rejected");
    assert!(has_diagnostic(&response, "PRESS_ASSET_REFERENCE_MISSING"));
    assert!(!job.root.path().join("output").exists());
    assert!(!job.root.path().join(".output-staging").exists());
}

#[test]
fn an_existing_output_is_never_overwritten() {
    let job = PreparedJob::new("kdp-paperback-v1");
    fs::create_dir_all(job.root.path().join("output")).expect("output directory");
    fs::write(job.root.path().join("output/interior.pdf"), b"preserve me").expect("sentinel");

    let output = job.render();
    assert!(!output.status.success());
    let response = response(&output);
    assert_eq!(response["status"], "failed");
    assert!(has_diagnostic(&response, "PRESS_OUTPUT_UNSAFE"));
    assert_eq!(
        fs::read(job.root.path().join("output/interior.pdf")).expect("sentinel"),
        b"preserve me"
    );
}

#[test]
fn immutable_negative_case_matrix_rejects_each_declared_violation() {
    let fixture: Value =
        serde_json::from_slice(include_bytes!("../fixtures/negative-cases-v4.json"))
            .expect("negative fixture matrix");
    for case in fixture["cases"].as_array().expect("cases") {
        let mut job = PreparedJob::new("kdp-paperback-v1");
        let pointer = case["pointer"].as_str().expect("pointer");
        *job.request.pointer_mut(pointer).expect("fixture pointer") = case["value"].clone();
        job.write_request();

        let output = job.render();
        let response = response(&output);
        let diagnostic = case["diagnostic"].as_str().expect("diagnostic");
        assert!(
            !output.status.success() && has_diagnostic(&response, diagnostic),
            "case={} response={response}",
            case["name"]
        );
        assert!(!job.root.path().join("output").exists());
    }
}

#[test]
fn independent_harness_rejects_every_immutable_invalid_pdf_structure() {
    let fixture: Value =
        serde_json::from_slice(include_bytes!("../fixtures/invalid-pdf-structures-v3.json"))
            .expect("invalid PDF fixture matrix");
    for case in fixture["cases"].as_array().expect("cases") {
        let directory = TempDir::new().expect("invalid PDF directory");
        let path = directory.path().join("invalid.pdf");
        fs::write(&path, case["bytes"].as_str().expect("fixture bytes")).expect("invalid PDF");
        assert!(
            Document::load(&path).is_err(),
            "independent parser accepted invalid case {}",
            case["name"]
        );
    }
}

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lorekeeper-press"))
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("start press")
}

#[test]
fn kdp_hardcover_uses_case_laminate_geometry_from_the_resolved_product() {
    let mut job = PreparedJob::new("kdp-hardcover-v1");
    job.configure_physical((
        "kdp-hc-bw-50-2252",
        "AmazonKdp",
        "Hardcover",
        "CaseLaminate",
        &["case-wrap"],
    ));
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    let pages = response["artifacts"].as_array().expect("artifacts");
    assert!(pages.iter().any(|item| item["kind"] == "case-cover-pdf"));
    let interior_pages = artifact_value(&response, "interior-pdf")["pageCount"]
        .as_u64()
        .expect("page count") as f64;
    let normalized = if (interior_pages as usize).is_multiple_of(2) {
        interior_pages
    } else {
        interior_pages + 1.0
    };
    let expected = (12.0 + normalized * 0.002252 + 1.02) * 72.0;
    let actual = response["evidence"]["coverWidthPoints"]
        .as_f64()
        .expect("cover width");
    assert!(
        (actual - expected).abs() < 0.01,
        "actual={actual} expected={expected}"
    );
}

#[test]
fn every_specific_frozen_spine_table_has_an_exact_even_page_measurement() {
    let registry: Value =
        serde_json::from_slice(include_bytes!("../assets/print-artifact-profiles-v1.json"))
            .expect("print registry");
    for product in registry["profiles"].as_array().expect("profiles") {
        if product["vendor"] == "Generic" || product["spineModel"]["kind"] != "FrozenLookup" {
            continue;
        }
        let minimum = product["minimumPages"].as_u64().expect("minimum") as usize;
        let maximum = product["maximumPages"].as_u64().expect("maximum") as usize;
        let anchors = product["spineModel"]["anchors"]
            .as_array()
            .expect("frozen anchors");
        let pages: Vec<_> = anchors
            .iter()
            .map(|anchor| anchor["pages"].as_u64().expect("anchor page") as usize)
            .collect();
        assert_eq!(pages.first(), Some(&minimum), "{}", product["key"]);
        assert_eq!(pages.last(), Some(&maximum), "{}", product["key"]);
        assert_eq!(
            pages.len(),
            (maximum - minimum) / 2 + 1,
            "{}",
            product["key"]
        );
        assert!(
            pages.windows(2).all(|pair| pair[1] == pair[0] + 2),
            "{} has a missing normalized page measurement",
            product["key"]
        );
        assert!(
            anchors
                .iter()
                .all(|anchor| anchor["inches"].as_f64().is_some_and(|value| value > 0.0))
        );
    }
}

#[test]
fn retired_generic_print_profile_keys_are_unknown() {
    for retired in ["generic-perfectbound-v1", "generic-pb-bw-50-white"] {
        let mut job = PreparedJob::new("generic-print-v2");
        job.configure_physical((
            "generic-pb-bw",
            "Generic",
            "Paperback",
            "PrintedCover",
            &["perfect-bound-outside"],
        ));
        job.request["printArtifactProfile"]["printerDimensions"] =
            json!({ "paperThicknessInches": 0.0025 });
        job.request["printArtifactProfile"]["artifactProfileKey"] = json!(retired);
        job.write_request();
        let output = job.render();
        assert!(!output.status.success(), "{retired}");
        assert!(
            has_diagnostic(&response(&output), "PRESS_PRINT_ARTIFACT_PROFILE_UNKNOWN"),
            "{retired}"
        );
    }
}

fn normalized_interior_pages(response: &Value) -> f64 {
    let pages = artifact_value(response, "interior-pdf")["pageCount"]
        .as_u64()
        .expect("page count") as f64;
    if (pages as usize).is_multiple_of(2) {
        pages
    } else {
        pages + 1.0
    }
}

#[test]
fn generic_paperback_cover_uses_the_users_paper_thickness_and_spine_allowance() {
    let mut job = PreparedJob::new("generic-print-v2");
    job.configure_physical((
        "generic-pb-bw",
        "Generic",
        "Paperback",
        "PrintedCover",
        &["perfect-bound-outside"],
    ));
    job.request["printArtifactProfile"]["printerDimensions"] =
        json!({ "paperThicknessInches": 0.003, "spineAllowanceInches": 0.06 });
    job.write_request();
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert!(
        response["artifacts"]
            .as_array()
            .expect("artifacts")
            .iter()
            .any(|item| item["kind"] == "perfect-bound-cover-pdf")
    );
    let expected = (12.0 + normalized_interior_pages(&response) * 0.003 + 0.06 + 0.25) * 72.0;
    let actual = response["evidence"]["coverWidthPoints"]
        .as_f64()
        .expect("cover width");
    assert!(
        (actual - expected).abs() < 0.01,
        "actual={actual} expected={expected}"
    );
}

#[test]
fn generic_hardcover_case_wrap_uses_the_users_wrap_and_hinge() {
    let mut job = PreparedJob::new("generic-print-v2");
    job.configure_physical((
        "generic-case-bw",
        "Generic",
        "Hardcover",
        "CaseLaminate",
        &["case-wrap"],
    ));
    job.request["printArtifactProfile"]["printerDimensions"] = json!({
        "paperThicknessInches": 0.0025,
        "spineAllowanceInches": 0.0,
        "caseWrapInches": 0.75,
        "caseHingeInches": 0.4
    });
    job.write_request();
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert!(
        response["artifacts"]
            .as_array()
            .expect("artifacts")
            .iter()
            .any(|item| item["kind"] == "case-cover-pdf")
    );
    let expected =
        (12.0 + normalized_interior_pages(&response) * 0.0025 + 2.0 * 0.4 + 2.0 * 0.75) * 72.0;
    let actual = response["evidence"]["coverWidthPoints"]
        .as_f64()
        .expect("cover width");
    assert!(
        (actual - expected).abs() < 0.01,
        "actual={actual} expected={expected}"
    );
}

#[test]
fn generic_print_requires_complete_in_range_printer_dimensions() {
    let cases = [
        (
            "generic-pb-bw",
            "Paperback",
            "PrintedCover",
            "perfect-bound-outside",
            None,
            "PRESS_PRINTER_DIMENSIONS_REQUIRED",
        ),
        (
            "generic-case-bw",
            "Hardcover",
            "CaseLaminate",
            "case-wrap",
            Some(json!({ "paperThicknessInches": 0.0025 })),
            "PRESS_PRINTER_DIMENSIONS_REQUIRED",
        ),
        (
            "generic-pb-bw",
            "Paperback",
            "PrintedCover",
            "perfect-bound-outside",
            Some(json!({ "paperThicknessInches": 0.5 })),
            "PRESS_PRINTER_DIMENSIONS_INVALID",
        ),
        (
            "generic-pb-bw",
            "Paperback",
            "PrintedCover",
            "perfect-bound-outside",
            Some(json!({ "paperThicknessInches": 0.0025, "caseWrapInches": 0.75 })),
            "PRESS_PRINTER_DIMENSIONS_INVALID",
        ),
    ];
    for (key, format, material, surface, dimensions, code) in cases {
        let mut job = PreparedJob::new("generic-print-v2");
        job.configure_physical((key, "Generic", format, material, &[surface]));
        if let Some(dimensions) = dimensions {
            job.request["printArtifactProfile"]["printerDimensions"] = dimensions;
            job.write_request();
        }
        let output = job.render();
        assert!(!output.status.success(), "{key} {code}");
        assert!(has_diagnostic(&response(&output), code), "{key} {code}");
    }
}

#[test]
fn named_vendor_profiles_reject_printer_dimensions() {
    let mut job = PreparedJob::new("kdp-hardcover-v1");
    job.configure_physical((
        "kdp-hc-bw-50-2252",
        "AmazonKdp",
        "Hardcover",
        "CaseLaminate",
        &["case-wrap"],
    ));
    job.request["printArtifactProfile"]["printerDimensions"] =
        json!({ "paperThicknessInches": 0.003, "caseWrapInches": 0.75 });
    job.write_request();
    let output = job.render();
    assert!(!output.status.success());
    assert!(has_diagnostic(
        &response(&output),
        "PRESS_PRINT_ARTIFACT_PROFILE_MISMATCH"
    ));
}

#[test]
fn ingram_duplex_cover_is_one_two_page_pdf_outside_then_blank_inside_by_default() {
    let mut job = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    job.configure_physical((
        "ingram-pb-bw-50-2009",
        "IngramSpark",
        "Paperback",
        "PrintedCover",
        &["perfect-bound-outside", "perfect-bound-inside"],
    ));
    job.request["printArtifactProfile"]["coverMode"] = json!("Duplex");
    job.request["cover"]["barcodeMode"] = json!("LorekeeperBarcode");
    job.write_request();
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert_eq!(
        artifact_value(&response, "perfect-bound-cover-pdf")["pageCount"],
        2
    );
    let document =
        Document::load(job.artifact(&response, "perfect-bound-cover-pdf")).expect("cover PDF");
    let pages = document.get_pages();
    assert_eq!(pages.len(), 2);
    let inside_content = document.get_page_content(*pages.values().nth(1).expect("inside page"));
    let inside_operators = String::from_utf8_lossy(&inside_content);
    assert!(
        !inside_operators.contains(" Tf") && !inside_operators.contains(" Do"),
        "the default duplex inside surface must contain no text or image ink"
    );
}

#[test]
fn ingram_duplex_cover_renders_independent_inside_art_and_rejects_the_spine_no_ink_region() {
    let mut job = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    job.configure_physical((
        "ingram-pb-bw-50-2009",
        "IngramSpark",
        "Paperback",
        "PrintedCover",
        &["perfect-bound-outside", "perfect-bound-inside"],
    ));
    job.request["printArtifactProfile"]["coverMode"] = json!("Duplex");
    job.request["cover"]["barcodeMode"] = json!("LorekeeperBarcode");
    job.request["cover"]["scenes"]["perfect-bound-inside"] = json!({
        "schemaVersion": 1,
        "surface": { "kind": "FacingSpread", "outputPageMode": "SingleSurface",
            "widthPoints": 900, "heightPoints": 666, "bleedPoints": 9,
            "safeInsetPoints": 36, "allowIndependentPdfPage": false },
        "layers": [{ "id": "91000000-0000-0000-0000-000000000001", "name": "Inside", "order": 0 }],
        "objects": [{ "id": "92000000-0000-0000-0000-000000000001",
            "layerId": "91000000-0000-0000-0000-000000000001", "kind": "Rectangle",
            "bounds": { "xPercent": 5, "yPercent": 10, "widthPercent": 35, "heightPercent": 80 },
            "fillColor": "#777777", "strokeColor": "transparent", "strokeWidthPoints": 0,
            "opacity": 1, "semanticRole": "Artifact", "zIndex": 0 }]
    });
    job.write_request();
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    let document =
        Document::load(job.artifact(&rendered, "perfect-bound-cover-pdf")).expect("cover PDF");
    let pages = document.get_pages();
    let inside_content = document.get_page_content(*pages.values().nth(1).expect("inside page"));
    assert!(
        String::from_utf8_lossy(&inside_content).contains(" re"),
        "the independent inside scene must be painted on cover page two"
    );

    let mut invalid = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    invalid.configure_physical((
        "ingram-pb-bw-50-2009",
        "IngramSpark",
        "Paperback",
        "PrintedCover",
        &["perfect-bound-outside", "perfect-bound-inside"],
    ));
    invalid.request["printArtifactProfile"]["coverMode"] = json!("Duplex");
    invalid.request["cover"]["barcodeMode"] = json!("LorekeeperBarcode");
    invalid.request["cover"]["scenes"]["perfect-bound-inside"] = json!({
        "schemaVersion": 1,
        "surface": { "kind": "FacingSpread", "outputPageMode": "SingleSurface",
            "widthPoints": 900, "heightPoints": 666, "bleedPoints": 9,
            "safeInsetPoints": 36, "allowIndependentPdfPage": false },
        "layers": [{ "id": "93000000-0000-0000-0000-000000000001", "name": "Inside", "order": 0 }],
        "objects": [{ "id": "94000000-0000-0000-0000-000000000001",
            "layerId": "93000000-0000-0000-0000-000000000001", "kind": "Rectangle",
            "bounds": { "xPercent": 49, "yPercent": 10, "widthPercent": 2, "heightPercent": 80 },
            "fillColor": "#777777", "strokeColor": "transparent", "strokeWidthPoints": 0,
            "opacity": 1, "semanticRole": "Artifact", "zIndex": 0 }]
    });
    invalid.write_request();
    let invalid_output = invalid.render();
    assert!(!invalid_output.status.success());
    assert!(has_diagnostic(
        &response(&invalid_output),
        "PRESS_DUPLEX_INSIDE_SPINE_INK"
    ));
}

#[test]
fn ingram_jacketed_case_emits_independent_case_and_jacket_artifacts() {
    let mut job = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    job.configure_physical((
        "ingram-hc-jacketed-case-premium70",
        "IngramSpark",
        "Hardcover",
        "JacketedCaseLaminate",
        &["case-wrap", "dust-jacket"],
    ));
    job.request["ink"] = json!("PremiumColor");
    job.write_request();
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert_eq!(artifact_value(&response, "case-cover-pdf")["pageCount"], 1);
    assert_eq!(artifact_value(&response, "dust-jacket-pdf")["pageCount"], 1);
    let case_width = inspect(&job.artifact(&response, "case-cover-pdf")).page_width;
    let jacket_width = inspect(&job.artifact(&response, "dust-jacket-pdf")).page_width;
    assert!(jacket_width > case_width);
    let spine_width = response["evidence"]["spineWidthPoints"]
        .as_f64()
        .expect("spine width evidence");
    let expected_jacket_width = 2.0 * (6.0 + 0.4375) * 72.0 + spine_width + 7.25 * 72.0;
    assert!((jacket_width - expected_jacket_width).abs() < 0.25);
}

#[test]
fn ingram_digital_cloth_without_jacket_emits_setup_manifest_not_cover_pdf() {
    let mut job = PreparedJob::new("ingram-paperback-pdfx1a-v1");
    job.configure_physical((
        "ingram-hc-cloth-bw-50-2009",
        "IngramSpark",
        "Hardcover",
        "DigitalCloth",
        &["digital-cloth-setup"],
    ));
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert!(
        response["artifacts"]
            .as_array()
            .expect("artifacts")
            .iter()
            .any(|item| item["kind"] == "print-setup-manifest")
    );
    let setup_manifest = response["artifacts"]
        .as_array()
        .expect("artifacts")
        .iter()
        .find(|item| item["kind"] == "print-setup-manifest")
        .expect("cloth setup manifest");
    assert_eq!(setup_manifest["mediaType"], "application/json");
    assert!(
        !response["artifacts"]
            .as_array()
            .expect("artifacts")
            .iter()
            .any(|item| item["kind"]
                .as_str()
                .is_some_and(|kind| kind.ends_with("cover-pdf")))
    );
}

#[test]
fn barnes_and_noble_personal_and_for_sale_modes_emit_pdfa_and_mode_specific_packages() {
    for (project_use, identifier_mode, submission, direction) in [
        (
            "PersonalUse",
            "VendorSku",
            "FullWrapMeasured",
            "TopToBottom",
        ),
        (
            "ForSale",
            "VendorAssignedIsbn",
            "SeparatePanelsVendorSpine",
            "BottomToTop",
        ),
        (
            "PersonalUse",
            "VendorSku",
            "SeparatePanelsVendorSpine",
            "Horizontal",
        ),
    ] {
        let mut job = PreparedJob::new("bn-print-pdfa1b-v1");
        configure_bn_job(
            &mut job,
            project_use,
            identifier_mode,
            submission,
            direction,
        );
        job.write_request();
        let output = job.render();
        assert!(
            output.status.success(),
            "mode={project_use} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            stderr(&output)
        );
        let response = response(&output);
        assert_eq!(response["evidence"]["declaredStandard"], "PDF/A-1b");
        assert_eq!(response["evidence"]["pdfVersion"], "1.4");
        let artifacts = response["artifacts"].as_array().expect("artifacts");
        assert!(
            artifacts
                .iter()
                .any(|item| item["kind"] == "print-setup-manifest")
        );
        if submission == "FullWrapMeasured" {
            assert!(
                artifacts
                    .iter()
                    .any(|item| item["kind"] == "perfect-bound-cover-pdf")
            );
        } else {
            assert!(
                artifacts
                    .iter()
                    .any(|item| item["kind"] == "front-cover-pdf")
            );
            assert!(
                artifacts
                    .iter()
                    .any(|item| item["kind"] == "back-cover-pdf")
            );
            assert!(
                !artifacts
                    .iter()
                    .any(|item| item["kind"] == "perfect-bound-cover-pdf")
            );
        }
        let manifest: Value = serde_json::from_slice(
            &fs::read(job.artifact(&response, "print-setup-manifest")).expect("manifest"),
        )
        .expect("manifest JSON");
        assert_eq!(manifest["projectUse"], project_use);
        assert_eq!(manifest["identifier"]["mode"], identifier_mode);
        assert_eq!(manifest["coverSubmissionMode"], submission);
        assert_eq!(manifest["spineReadingDirection"], direction);
        assert_eq!(manifest["barcode"]["mode"], "VendorOverlay");
        assert_eq!(manifest["schemaVersion"], 2);
        assert!(manifest.get("template").is_none());
        assert!(
            (manifest["geometry"]["spineWidthInches"]
                .as_f64()
                .expect("spine width")
                - 0.06)
                .abs()
                < 0.000_1
        );
        assert!(
            (manifest["geometry"]["fullCoverWidthInches"]
                .as_f64()
                .expect("full cover width")
                - 12.31)
                .abs()
                < 0.000_1
        );
    }
}

#[test]
fn barnes_and_noble_uses_registry_geometry_and_rejects_ineligible_spine_text() {
    let mut spine = PreparedJob::new("bn-print-pdfa1b-v1");
    configure_bn_job(
        &mut spine,
        "PersonalUse",
        "VendorSku",
        "FullWrapMeasured",
        "TopToBottom",
    );
    spine.request["cover"]["spineText"] = json!("Too narrow");
    spine.write_request();
    let output = spine.render();
    assert!(!output.status.success());
    assert!(has_diagnostic(
        &response(&output),
        "PRESS_BN_SPINE_TEXT_INELIGIBLE"
    ));

    let mut altered = PreparedJob::new("bn-print-pdfa1b-v1");
    configure_bn_job(
        &mut altered,
        "ForSale",
        "VendorAssignedIsbn",
        "FullWrapMeasured",
        "TopToBottom",
    );
    altered.request["printArtifactProfile"]["spineModel"]["baseInches"] = json!(0.05);
    altered.write_request();
    let output = altered.render();
    assert!(!output.status.success());
    assert!(has_diagnostic(
        &response(&output),
        "PRESS_PRINT_ARTIFACT_PROFILE_MISMATCH"
    ));
}

#[test]
fn barnes_and_noble_profiles_own_their_wrap_and_panel_geometry() {
    for (key, format, material, surface, artifact, expected_spine, expected_width) in [
        (
            "bn-pb-bw-50-6x9",
            "Paperback",
            "PrintedCover",
            "perfect-bound-outside",
            "perfect-bound-cover-pdf",
            0.06,
            12.31,
        ),
        (
            "bn-pb-bw-45-6x9",
            "Paperback",
            "PrintedCover",
            "perfect-bound-outside",
            "perfect-bound-cover-pdf",
            0.07,
            12.32,
        ),
        (
            "bn-hc-case-bw-50-6x9",
            "Hardcover",
            "CaseLaminate",
            "case-wrap",
            "case-cover-pdf",
            0.18,
            14.068_889,
        ),
        (
            "bn-hc-jacket-bw-50-6x9",
            "Hardcover",
            "JacketedCaseLaminate",
            "dust-jacket",
            "dust-jacket-pdf",
            0.18,
            20.318_889,
        ),
    ] {
        let mut job = PreparedJob::new("bn-print-pdfa1b-v1");
        job.configure_physical((key, "BarnesAndNoblePress", format, material, &[surface]));
        job.request["printArtifactProfile"]["projectUse"] = json!("PersonalUse");
        job.request["printArtifactProfile"]["identifierMode"] = json!("VendorSku");
        job.request["printArtifactProfile"]["coverSubmissionMode"] = json!("FullWrapMeasured");
        job.request["cover"]["barcodeMode"] = json!("VendorOverlay");
        job.write_request();

        let output = job.render();
        assert!(
            output.status.success(),
            "profile={key} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            stderr(&output)
        );
        let response = response(&output);
        let manifest: Value = serde_json::from_slice(
            &fs::read(job.artifact(&response, "print-setup-manifest")).expect("manifest"),
        )
        .expect("manifest JSON");
        assert!(
            (manifest["geometry"]["spineWidthInches"]
                .as_f64()
                .expect("spine")
                - expected_spine)
                .abs()
                < 0.000_1,
            "{key}"
        );
        assert!(
            (manifest["geometry"]["fullCoverWidthInches"]
                .as_f64()
                .expect("cover width")
                - expected_width)
                .abs()
                < 0.000_1,
            "{key}"
        );
        assert!(
            (inspect(&job.artifact(&response, artifact)).page_width - expected_width * 72.0).abs()
                < 0.02,
            "{key}"
        );
        let expected_flap = if surface == "dust-jacket" { 3.375 } else { 0.0 };
        assert!(
            (manifest["geometry"]["backCoverXInches"]
                .as_f64()
                .expect("back x")
                - expected_flap)
                .abs()
                < 0.000_1,
            "{key}"
        );
        assert_eq!(manifest["artifactToUpload"]["fullCover"], artifact, "{key}");
    }

    let mut panels = PreparedJob::new("bn-print-pdfa1b-v1");
    panels.configure_physical((
        "bn-hc-jacket-bw-50-6x9",
        "BarnesAndNoblePress",
        "Hardcover",
        "JacketedCaseLaminate",
        &["dust-jacket"],
    ));
    panels.request["printArtifactProfile"]["projectUse"] = json!("PersonalUse");
    panels.request["printArtifactProfile"]["identifierMode"] = json!("VendorSku");
    panels.request["printArtifactProfile"]["coverSubmissionMode"] =
        json!("SeparatePanelsVendorSpine");
    panels.request["cover"]["barcodeMode"] = json!("VendorOverlay");
    panels.write_request();
    let output = panels.render();
    assert!(output.status.success(), "stderr={}", stderr(&output));
    let response = response(&output);
    for kind in ["front-cover-pdf", "back-cover-pdf"] {
        assert!(
            (inspect(&panels.artifact(&response, kind)).page_width - 6.694_444 * 72.0).abs() < 0.02,
            "{kind}"
        );
    }
}

#[test]
fn barnes_and_noble_precomposes_transparent_cover_images_into_lower_artwork() {
    let mut job = PreparedJob::new("bn-print-pdfa1b-v1");
    configure_bn_job(
        &mut job,
        "PersonalUse",
        "VendorSku",
        "FullWrapMeasured",
        "TopToBottom",
    );
    let background = rgb_png(2, 1, &[255, 0, 0, 255, 0, 0]);
    fs::write(job.root.path().join("input/assets/pixel.png"), &background)
        .expect("cover background");
    job.request["assets"][0]["byteLength"] = json!(background.len());
    job.request["assets"][0]["sha256"] = json!(hex_hash(&background));
    job.request["assets"][0]["widthPixels"] = json!(2);
    let icon = rgba_png(2, 1, &[0, 0, 255, 255, 0, 255, 0, 0]);
    fs::write(job.root.path().join("input/assets/icon.png"), &icon).expect("transparent icon");
    job.request["assets"]
        .as_array_mut()
        .expect("asset declarations")
        .push(json!({
            "id": "90000000-0000-0000-0000-000000000099",
            "relativePath": "assets/icon.png",
            "mediaType": "image/png",
            "byteLength": icon.len(),
            "sha256": hex_hash(&icon),
            "widthPixels": 2,
            "heightPixels": 1,
            "altText": "A transparent cover icon."
        }));
    job.request["cover"]["scenes"]["perfect-bound-outside"] = json!({
        "schemaVersion": 1,
        "surface": {
            "kind": "FacingSpread", "outputPageMode": "SingleSurface",
            "widthPoints": 900, "heightPoints": 666, "bleedPoints": 9,
            "safeInsetPoints": 36, "allowIndependentPdfPage": false
        },
        "layers": [{ "id": "91000000-0000-0000-0000-000000000099", "name": "Artwork", "order": 0 }],
        "objects": [
            {
                "id": "92000000-0000-0000-0000-000000000098",
                "layerId": "91000000-0000-0000-0000-000000000099",
                "kind": "Image", "visible": true,
                "bounds": { "xPercent": 0, "yPercent": 0, "widthPercent": 100, "heightPercent": 100 },
                "imageId": "90000000-0000-0000-0000-000000000001",
                "imageFit": "Stretch", "opacity": 1,
                "decorative": true, "semanticRole": "Artifact", "zIndex": 0
            },
            {
                "id": "92000000-0000-0000-0000-000000000099",
                "layerId": "91000000-0000-0000-0000-000000000099",
                "kind": "Image", "visible": true,
                "bounds": { "xPercent": 0, "yPercent": 0, "widthPercent": 100, "heightPercent": 100 },
                "imageId": "90000000-0000-0000-0000-000000000099",
                "imageFit": "Stretch", "opacity": 0.5,
                "decorative": true, "semanticRole": "Artifact", "zIndex": 1
            }
        ]
    });
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let rendered = response(&output);
    assert_eq!(rendered["status"], "completed");
    assert_eq!(rendered["evidence"]["hasTransparency"], false);
    let pdf = Document::load(job.artifact(&rendered, "cover-pdf")).expect("B&N cover PDF");
    assert!(
        pdf.objects
            .values()
            .filter_map(|object| {
                let stream = object.as_stream().ok()?;
                matches!(stream.dict.get(b"Subtype"), Ok(Object::Name(name)) if name == b"Image")
                    .then(|| stream.decompressed_content().expect("image samples"))
            })
            .any(|samples| samples == [128, 0, 128, 255, 0, 0]),
        "the blue half-opacity icon pixel must blend into red artwork while its transparent pixel leaves the artwork unchanged"
    );
    let embedded_images = pdf
        .objects
        .values()
        .filter_map(|object| object.as_stream().ok())
        .filter(|stream| matches!(stream.dict.get(b"Subtype"), Ok(Object::Name(name)) if name == b"Image"))
        .count();
    assert_eq!(
        embedded_images, 1,
        "the cover must embed only the composite it paints, not the baked source art, the icon, or interior images"
    );
    for (_, page) in pdf.get_pages() {
        for content in pdf.get_page_contents(page) {
            let stream = pdf
                .get_object(content)
                .and_then(Object::as_stream)
                .expect("page content stream");
            assert!(
                matches!(stream.dict.get(b"Filter"), Ok(Object::Name(name)) if name == b"FlateDecode"),
                "page content streams must be Flate-compressed"
            );
        }
    }
}

fn configure_lulu_job(
    job: &mut PreparedJob,
    project_use: &str,
    identifier_mode: &str,
    physical: (&str, &str, &str, &str, &[&str]),
) {
    job.configure_physical(physical);
    job.request["printArtifactProfile"]["projectUse"] = json!(project_use);
    job.request["printArtifactProfile"]["identifierMode"] = json!(identifier_mode);
    job.request["printArtifactProfile"]["coverSubmissionMode"] = json!("FullWrapMeasured");
    job.request["cover"]["spineReadingDirection"] = json!("TopToBottom");
}

fn lulu_chapters(count: usize) -> Value {
    const LULU_BODY_PAGE: &str = "Lulu interior body text for pagination volume. ";
    json!([{
        "id": "act",
        "title": "",
        "includePage": false,
        "includeHeading": false,
        "chapters": [{
            "id": "chapter-one",
            "title": "Chapter one",
            "includeHeading": true,
            "blocks": (0..count)
                .map(|index| {
                    json!({
                        "id": format!("block-{index}"),
                        "type": "Paragraph",
                        "content": [{"type": "Text", "text": LULU_BODY_PAGE.repeat(80), "marks": []}]
                    })
                })
                .collect::<Vec<_>>()
        }]
    }])
}

fn lulu_interior_pages(response: &Value, job: &PreparedJob, kind: &str) -> usize {
    inspect(&job.artifact(response, kind)).page_count
}

// These are immutable 2.1.17 artifact packages, not editable project inputs.
// Exercise current adapter policy against their actual raw PDF boxes.
#[test]
fn archived_paperbacks_match_adapter_options_and_engine_inspection() {
    use lorekeeper_press::{model::RenderRequest, pdf};
    for (folder, key, ink, width, height, count) in [
        (
            "falanaras-blood-knight",
            "lulu-pb-bw-60-white",
            "BlackAndWhite",
            6.0,
            9.0,
            354,
        ),
        (
            "my-dad-the-lighthouse-keeper",
            "lulu-pb-premcolor-80-white",
            "Color",
            8.5,
            11.0,
            34,
        ),
    ] {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../examples")
            .join(folder);
        let manifest: Value =
            serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["profile"]["profileId"], key);
        let mut job = PreparedJob::new("lulu-print-v1");
        configure_lulu_job(
            &mut job,
            "PersonalUse",
            "VendorSku",
            (
                key,
                "Lulu",
                "Paperback",
                "PrintedCover",
                &["perfect-bound-outside"],
            ),
        );
        job.request["ink"] = json!(ink);
        job.request["trim"]["widthInches"] = json!(width);
        job.request["trim"]["heightInches"] = json!(height);
        job.request["trim"]["bleedInches"] = json!(0.125);
        job.request["cover"]["bleedInches"] = json!(0.125);
        let request: RenderRequest = serde_json::from_value(job.request).unwrap();
        let model = &request.print_artifact_profile.as_ref().unwrap().spine_model;
        let spine = (model.base_inches + model.inches_per_page.unwrap() * count as f32) * 72.;
        let interior = pdf::interior(&request, false, false);
        let cover = pdf::cover(
            &request,
            false,
            false,
            interior.width * 2. + spine,
            interior.height,
            spine,
        );
        for (name, expected, pages) in [
            ("interior.pdf", interior, count),
            ("outside-cover.pdf", cover, 1),
        ] {
            let path = dir.join(name);
            let file = manifest["files"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["path"] == name)
                .unwrap();
            let bytes = fs::read(&path).unwrap();
            assert_eq!(file["sha256"], hex_hash(&bytes));
            assert_eq!(file["byteLength"], bytes.len());
            assert_eq!(Document::load_mem(&bytes).unwrap().get_pages().len(), pages);
            press_engine::inspect::validate(&path, &expected).unwrap();
        }
    }
}

#[test]
fn lulu_paperback_uses_the_registry_caliper_and_full_wrap_geometry() {
    let mut job = PreparedJob::new("lulu-print-v1");
    configure_lulu_job(
        &mut job,
        "PersonalUse",
        "VendorSku",
        (
            "lulu-pb-bw-60-white",
            "Lulu",
            "Paperback",
            "PrintedCover",
            &["perfect-bound-outside"],
        ),
    );
    job.request["document"]["sections"] = lulu_chapters(150);
    assert_eq!(
        job.request["printArtifactProfile"]["coverSafetyInches"],
        json!(0.5)
    );
    assert_eq!(
        job.request["printArtifactProfile"]["barcodeWidthInches"],
        json!(3.622)
    );
    assert_eq!(
        job.request["printArtifactProfile"]["barcodeHeightInches"],
        json!(1.26)
    );
    assert_eq!(
        job.request["printArtifactProfile"]["barcodeInsetInches"],
        json!(0.5)
    );
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    let pages = lulu_interior_pages(&response, &job, "interior-pdf");
    assert!(pages >= 100, "the padded interior has {pages} pages");
    let expected_spine = pages as f64 / 444.0 + 0.06;
    let cover = inspect(&job.artifact(&response, "cover-pdf"));
    assert_eq!(cover.page_count, 1);
    assert!((cover.page_width / 72.0 - (12.25 + expected_spine)).abs() < 0.01);
}

#[test]
fn lulu_rejects_cover_safety_geometry_that_differs_from_the_registry() {
    let mut job = PreparedJob::new("lulu-print-v1");
    configure_lulu_job(
        &mut job,
        "PersonalUse",
        "VendorSku",
        (
            "lulu-pb-bw-60-white",
            "Lulu",
            "Paperback",
            "PrintedCover",
            &["perfect-bound-outside"],
        ),
    );
    job.request["printArtifactProfile"]["coverSafetyInches"] = json!(0.25);
    job.write_request();

    let output = job.render();
    assert!(!output.status.success());
    assert!(has_diagnostic(
        &response(&output),
        "PRESS_PRINT_ARTIFACT_PROFILE_MISMATCH"
    ));
}

#[test]
fn lulu_hardcover_resolves_frozen_lookup_spine_anchors() {
    let registry: Value =
        serde_json::from_slice(include_bytes!("../assets/print-artifact-profiles-v1.json"))
            .expect("print registry");
    let catalog = registry["profiles"]
        .as_array()
        .expect("profiles")
        .iter()
        .find(|item| item["key"] == "lulu-hc-case-bw-80-white")
        .expect("Lulu hardcover catalog");
    let anchors = catalog["spineModel"]["anchors"]
        .as_array()
        .expect("frozen anchors");
    let anchor = |pages: u64| {
        anchors
            .iter()
            .find(|item| item["pages"].as_u64() == Some(pages))
            .map(|item| item["inches"].as_f64().expect("anchor inches"))
            .expect("anchor page")
    };
    assert_eq!(anchor(24), 0.25);
    assert_eq!(anchor(168), 0.625);

    let mut job = PreparedJob::new("lulu-print-v1");
    configure_lulu_job(
        &mut job,
        "PersonalUse",
        "VendorSku",
        (
            "lulu-hc-case-bw-80-white",
            "Lulu",
            "Hardcover",
            "CaseLaminate",
            &["case-wrap"],
        ),
    );
    job.request["document"]["sections"] = lulu_chapters(120);
    job.write_request();

    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    let pages = lulu_interior_pages(&response, &job, "interior-pdf");
    let expected_spine = anchor(pages as u64);
    let cover = inspect(&job.artifact(&response, "case-cover-pdf"));
    assert_eq!(cover.page_count, 1);
    assert!((cover.page_width / 72.0 - (12.25 + expected_spine)).abs() < 0.01);
}

#[test]
fn lulu_rejects_spine_text_below_100_pages_and_accepts_it_at_100() {
    let mut short = PreparedJob::new("lulu-print-v1");
    configure_lulu_job(
        &mut short,
        "PersonalUse",
        "VendorSku",
        (
            "lulu-pb-bw-60-white",
            "Lulu",
            "Paperback",
            "PrintedCover",
            &["perfect-bound-outside"],
        ),
    );
    short.request["cover"]["spineText"] = json!("Too short");
    short.write_request();
    let output = short.render();
    assert!(!output.status.success());
    assert!(has_diagnostic(
        &response(&output),
        "PRESS_LULU_SPINE_TEXT_INELIGIBLE"
    ));

    let mut eligible = PreparedJob::new("lulu-print-v1");
    configure_lulu_job(
        &mut eligible,
        "PersonalUse",
        "VendorSku",
        (
            "lulu-pb-bw-60-white",
            "Lulu",
            "Paperback",
            "PrintedCover",
            &["perfect-bound-outside"],
        ),
    );
    eligible.request["cover"]["spineText"] = json!("One hundred pages");
    eligible.request["document"]["sections"] = lulu_chapters(150);
    eligible.write_request();

    let output = eligible.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
}

#[test]
fn lulu_personal_use_omits_the_barcode_and_for_sale_renders_the_generated_ean_13() {
    let mut personal = PreparedJob::new("lulu-print-v1");
    configure_lulu_job(
        &mut personal,
        "PersonalUse",
        "VendorSku",
        (
            "lulu-pb-bw-60-white",
            "Lulu",
            "Paperback",
            "PrintedCover",
            &["perfect-bound-outside"],
        ),
    );
    personal.request["cover"]["barcodeMode"] = json!("None");
    personal.request["cover"]["isbn"] = Value::Null;
    personal.write_request();
    let output = personal.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let personal_pdf = Document::load(personal.artifact(&response(&output), "cover-pdf"))
        .expect("personal-use cover PDF");
    let personal_samples = personal_pdf.get_page_content(
        *personal_pdf
            .get_pages()
            .values()
            .next()
            .expect("cover page"),
    );
    let personal_content = String::from_utf8_lossy(&personal_samples);
    assert!(!personal_content.contains("1.15 46 re"));
    assert!(!personal_content.contains("1.15 42 re"));

    let mut for_sale = PreparedJob::new("lulu-print-v1");
    configure_lulu_job(
        &mut for_sale,
        "ForSale",
        "UserSuppliedIsbn",
        (
            "lulu-pb-bw-60-white",
            "Lulu",
            "Paperback",
            "PrintedCover",
            &["perfect-bound-outside"],
        ),
    );
    for_sale.request["cover"]["barcodeMode"] = json!("LorekeeperBarcode");
    for_sale.request["cover"]["isbn"] = json!("9780306406157");
    for_sale.write_request();
    let output = for_sale.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let for_sale_pdf = Document::load(for_sale.artifact(&response(&output), "cover-pdf"))
        .expect("for-sale cover PDF");
    let for_sale_samples = for_sale_pdf.get_page_content(
        *for_sale_pdf
            .get_pages()
            .values()
            .next()
            .expect("cover page"),
    );
    let for_sale_content = String::from_utf8_lossy(&for_sale_samples);
    assert!(for_sale_content.contains("1.15 46 re"));
    assert!(for_sale_content.contains("1.15 42 re"));
}

#[test]
fn lulu_print_output_is_pdf_17_with_embedded_fonts_and_srgb_flattened_art() {
    let mut job = PreparedJob::new("lulu-print-v1");
    configure_lulu_job(
        &mut job,
        "ForSale",
        "UserSuppliedIsbn",
        (
            "lulu-pb-bw-60-white",
            "Lulu",
            "Paperback",
            "PrintedCover",
            &["perfect-bound-outside"],
        ),
    );
    job.request["cover"]["barcodeMode"] = json!("LorekeeperBarcode");
    job.request["cover"]["isbn"] = json!("9780306406157");
    job.request["cover"]["scene"] = json!({
        "surface": { "widthPoints": 900.0, "heightPoints": 666.0 },
        "layers": [{ "id": "art", "name": "Artwork", "order": 0 }],
        "objects": [
            {
                "id": "background",
                "layerId": "art",
                "kind": "Rectangle",
                "bounds": { "xPercent": 0.0, "yPercent": 0.0, "widthPercent": 100.0, "heightPercent": 100.0 },
                "fillColor": "#16324f",
                "opacity": 1.0,
                "zIndex": 0,
                "decorative": true,
                "semanticRole": "Artifact"
            },
            {
                "id": "translucent-art",
                "layerId": "art",
                "kind": "Rectangle",
                "bounds": { "xPercent": 10.0, "yPercent": 10.0, "widthPercent": 20.0, "heightPercent": 20.0 },
                "fillColor": "#f0a020",
                "opacity": 0.5,
                "zIndex": 1,
                "decorative": true,
                "semanticRole": "Artifact"
            }
        ]
    });
    job.write_request();
    let output = job.render();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        stderr(&output)
    );
    let response = response(&output);
    assert_eq!(response["evidence"]["pdfVersion"], "1.7");
    assert_eq!(response["evidence"]["fontsEmbedded"], true);
    assert_eq!(response["evidence"]["hasTransparency"], false);
    assert_eq!(response["evidence"]["hasEncryption"], false);
    let interior = inspect(&job.artifact(&response, "interior-pdf"));
    assert_eq!(interior.version, "1.7");
    assert!(interior.all_fonts_embedded);
    assert!(!interior.transparency);
    assert!(!interior.device_cmyk);
    let cover = inspect(&job.artifact(&response, "cover-pdf"));
    assert!(cover.all_fonts_embedded);
    assert!(cover.device_rgb);
    assert!(!cover.device_cmyk);
    assert!(!cover.transparency);
}

fn configure_bn_job(
    job: &mut PreparedJob,
    project_use: &str,
    identifier_mode: &str,
    submission: &str,
    direction: &str,
) {
    job.configure_physical((
        "bn-pb-bw-50-6x9",
        "BarnesAndNoblePress",
        "Paperback",
        "PrintedCover",
        &["perfect-bound-outside"],
    ));
    job.request["printArtifactProfile"]["projectUse"] = json!(project_use);
    job.request["printArtifactProfile"]["identifierMode"] = json!(identifier_mode);
    job.request["printArtifactProfile"]["coverSubmissionMode"] = json!(submission);
    job.request["cover"]["barcodeMode"] = json!("VendorOverlay");
    job.request["cover"]["spineReadingDirection"] = json!(direction);
}

struct PreparedJob {
    root: TempDir,
    request: Value,
}

impl PreparedJob {
    fn new(profile: &str) -> Self {
        // The broad compatibility matrix intentionally exercises the v12
        // boundary adapter. Current-contract coverage loads v13 explicitly.
        Self::from_fixture_with_profile("full-model-v12.json", profile)
    }

    fn from_fixture(fixture: &str) -> Self {
        Self::from_fixture_with_profile(fixture, "kdp-paperback-v1")
    }

    fn from_fixture_with_profile(fixture: &str, profile: &str) -> Self {
        let root = TempDir::new().expect("job root");
        fs::create_dir_all(root.path().join("input/assets")).expect("input assets");
        fs::write(root.path().join("input/assets/pixel.png"), PIXEL_PNG).expect("pixel PNG");
        let fixture_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(fixture);
        let mut request: Value = serde_json::from_slice(&fs::read(fixture_path).expect("fixture"))
            .expect("canonical request");
        let profile = match profile {
            "generic-paperback-v1" => "generic-print-v2",
            "kdp-paperback-v1" => "kdp-paperback-v2",
            "ingram-paperback-pdfx1a-v1" => "ingram-print-pdfx1a-v2",
            other => other,
        };
        request["profile"] = Value::String(profile.to_owned());
        if profile == "generic-digital-pdf-v1" {
            if request.get("cover").is_some_and(|cover| !cover.is_null()) {
                request["cover"]["barcodeMode"] = json!("None");
                request["cover"]["surfaces"] = json!([]);
            }
            request["printArtifactProfile"] = Value::Null;
        } else {
            let registry: Value =
                serde_json::from_slice(include_bytes!("../assets/print-artifact-profiles-v1.json"))
                    .expect("print registry");
            let artifact_profile_key = if profile == "ingram-print-pdfx1a-v2" {
                "ingram-pb-bw-50-2009"
            } else {
                "kdp-pb-bw-50-2252"
            };
            let catalog = registry["profiles"]
                .as_array()
                .expect("profiles")
                .iter()
                .find(|item| item["key"] == artifact_profile_key)
                .expect("catalog product");
            request["cover"]["surfaces"] = json!(["perfect-bound-outside"]);
            request["printArtifactProfile"] = json!({
                "registryVersion": registry["registryVersion"],
                "registrySha256": hex_hash(include_bytes!("../assets/print-artifact-profiles-v1.json")),
                "artifactProfileKey": artifact_profile_key,
                "vendor": catalog["vendor"],
                "format": catalog["format"],
                "binding": catalog["binding"],
                "interiorProcess": catalog["interiorProcess"],
                "basisWeightPounds": catalog["basisWeightPounds"],
                "gsm": catalog["gsm"],
                "coverMaterial": catalog["coverMaterial"],
                "coverMode": "Simplex",
                "minimumPages": catalog["minimumPages"],
                "maximumPages": catalog["maximumPages"],
                "minimumSubmittedPages": catalog["minimumSubmittedPages"],
                "maximumSubmittedPages": catalog["maximumSubmittedPages"],
                "coverSafetyInches": catalog.get("coverSafetyInches").cloned().unwrap_or_else(|| json!(0.25)),
                "barcodeWidthInches": catalog.get("barcodeWidthInches").cloned().unwrap_or_else(|| json!(2.0)),
                "barcodeHeightInches": catalog.get("barcodeHeightInches").cloned().unwrap_or_else(|| json!(1.2)),
                "barcodeInsetInches": catalog.get("barcodeInsetInches").cloned().unwrap_or_else(|| json!(0.25)),
                "spineModel": catalog["spineModel"],
                "requiredCoverSurfaces": ["perfect-bound-outside"]
            });
        }
        if let Some(asset) = request["assets"]
            .as_array_mut()
            .and_then(|assets| assets.first_mut())
        {
            asset["byteLength"] = json!(PIXEL_PNG.len());
            asset["sha256"] = Value::String(hex_hash(PIXEL_PNG));
        }
        let job = Self { root, request };
        job.write_request();
        job
    }

    fn write_request(&self) {
        fs::create_dir_all(self.root.path().join("input")).expect("input directory");
        fs::write(
            self.root.path().join("input/request.json"),
            serde_json::to_vec_pretty(&self.request).expect("request JSON"),
        )
        .expect("write request");
    }

    fn configure_physical(&mut self, config: (&str, &str, &str, &str, &[&str])) {
        let (artifact_profile_key, vendor, format, cover_material, surfaces) = config;
        let registry: Value =
            serde_json::from_slice(include_bytes!("../assets/print-artifact-profiles-v1.json"))
                .expect("print registry");
        let catalog = registry["profiles"]
            .as_array()
            .expect("profiles")
            .iter()
            .find(|item| item["key"] == artifact_profile_key)
            .expect("catalog product");
        self.request["printArtifactProfile"] = json!({
            "registryVersion": registry["registryVersion"],
            "registrySha256": hex_hash(include_bytes!("../assets/print-artifact-profiles-v1.json")),
            "artifactProfileKey": artifact_profile_key,
            "vendor": vendor,
            "format": format,
            "binding": catalog["binding"],
            "interiorProcess": catalog["interiorProcess"],
            "basisWeightPounds": catalog["basisWeightPounds"],
            "gsm": catalog["gsm"],
            "coverMaterial": cover_material,
            "coverMode": if surfaces.contains(&"perfect-bound-inside") { "Duplex" } else { "Simplex" },
            "minimumPages": catalog["minimumPages"],
            "maximumPages": catalog["maximumPages"],
            "minimumSubmittedPages": catalog["minimumSubmittedPages"],
            "maximumSubmittedPages": catalog["maximumSubmittedPages"],
            "coverSafetyInches": catalog.get("coverSafetyInches").cloned().unwrap_or_else(|| json!(0.25)),
            "barcodeWidthInches": catalog.get("barcodeWidthInches").cloned().unwrap_or_else(|| json!(2.0)),
            "barcodeHeightInches": catalog.get("barcodeHeightInches").cloned().unwrap_or_else(|| json!(1.2)),
            "barcodeInsetInches": catalog.get("barcodeInsetInches").cloned().unwrap_or_else(|| json!(0.25)),
            "spineModel": catalog["spineModel"],
            "requiredCoverSurfaces": surfaces,
        });
        self.request["cover"]["surfaces"] = json!(surfaces);
        self.write_request();
    }

    fn render(&self) -> Output {
        let child = Command::new(env!("CARGO_BIN_EXE_lorekeeper-press"))
            .args([
                "render",
                "--job-root",
                self.root.path().to_str().expect("UTF-8 path"),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start render");
        child.wait_with_output().expect("render response")
    }

    fn layout(&self) -> Output {
        run(&[
            "layout",
            "--job-root",
            self.root.path().to_str().expect("UTF-8 path"),
        ])
    }

    fn layout_trace(&self) -> Value {
        let output = self.layout();
        assert!(
            output.status.success(),
            "stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            stderr(&output)
        );
        response(&output)
    }

    fn artifact(&self, response: &Value, kind: &str) -> PathBuf {
        let relative = artifact_value(response, kind)["relativePath"]
            .as_str()
            .expect("artifact relative path");
        self.root
            .path()
            .join(relative.replace('/', std::path::MAIN_SEPARATOR_STR))
    }
}

fn response(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "invalid response: {error}; stdout={}; stderr={}",
            String::from_utf8_lossy(&output.stdout),
            stderr(output)
        )
    })
}

fn artifact_value<'a>(response: &'a Value, kind: &str) -> &'a Value {
    let kind = if kind == "cover-pdf" {
        "perfect-bound-cover-pdf"
    } else {
        kind
    };
    response["artifacts"]
        .as_array()
        .expect("artifact array")
        .iter()
        .find(|artifact| artifact["kind"] == kind)
        .expect("artifact kind")
}

fn two_short_chapters() -> Value {
    json!([{
        "id": "act",
        "title": "",
        "includePage": false,
        "includeHeading": false,
        "chapters": [
            {
                "id": "chapter-one",
                "title": "Chapter one",
                "includeHeading": true,
                "blocks": [{
                    "id": "block-one",
                    "type": "Paragraph",
                    "content": [{"type": "Text", "text": "First short chapter.", "marks": []}]
                }]
            },
            {
                "id": "chapter-two",
                "title": "Chapter two",
                "includeHeading": true,
                "blocks": [{
                    "id": "block-two",
                    "type": "Paragraph",
                    "content": [{"type": "Text", "text": "Second short chapter.", "marks": []}]
                }]
            }
        ]
    }])
}

fn chapter_block_pages(response: &Value) -> [u64; 2] {
    ["block-one", "block-two"].map(|block_id| {
        response["pageMap"]
            .as_array()
            .expect("page map")
            .iter()
            .find(|entry| entry["blockId"] == block_id)
            .and_then(|entry| entry["pageNumber"].as_u64())
            .unwrap_or_else(|| panic!("missing page map for {block_id}"))
    })
}

fn has_diagnostic(response: &Value, code: &str) -> bool {
    response["diagnostics"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item["code"] == code))
}

fn assert_rgb(value: &Value, expected: [f64; 3]) {
    let actual = value.as_array().expect("RGB array");
    assert_eq!(actual.len(), 3);
    for (value, expected) in actual.iter().zip(expected) {
        assert!((value.as_f64().expect("RGB component") - expected).abs() < 0.00001);
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn hex_hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn rgb_png(width: u32, height: u32, samples: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("PNG header");
        writer.write_image_data(samples).expect("PNG samples");
    }
    bytes
}

fn rgba_png(width: u32, height: u32, samples: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("PNG header");
        writer.write_image_data(samples).expect("PNG samples");
    }
    bytes
}

struct PdfInspection {
    version: String,
    page_count: usize,
    page_width: f64,
    all_fonts_embedded: bool,
    all_fonts_have_to_unicode: bool,
    font_count: usize,
    output_intents: usize,
    annotations: usize,
    encrypted: bool,
    transparency: bool,
    device_rgb: bool,
    device_cmyk: bool,
    device_gray: bool,
    image_xobjects: usize,
    pdfx_1a: bool,
    font_names: Vec<String>,
    tagged: bool,
    document_language: bool,
}

fn inspect(path: &Path) -> PdfInspection {
    let document = Document::load(path).expect("independent PDF parse");
    let pages = document.get_pages();
    let first_page = document
        .get_dictionary(*pages.values().next().expect("PDF page"))
        .expect("page dictionary");
    let media_box = inherited(&document, first_page, b"MediaBox")
        .and_then(|value| dereference(&document, value))
        .and_then(|value| value.as_array().ok())
        .expect("MediaBox");
    let width = number(&media_box[2]) - number(&media_box[0]);
    let catalog = document.catalog().expect("catalog");
    let tagged = catalog.has(b"StructTreeRoot") && catalog.has(b"MarkInfo");
    let document_language = catalog.has(b"Lang");
    let output_intents = catalog
        .get(b"OutputIntents")
        .ok()
        .and_then(|value| dereference(&document, value))
        .and_then(|value| value.as_array().ok())
        .map_or(0, Vec::len);
    let info = document
        .trailer
        .get(b"Info")
        .ok()
        .and_then(|value| dereference(&document, value))
        .and_then(|value| value.as_dict().ok());
    let pdfx_1a = info
        .and_then(|dictionary| dictionary.get(b"GTS_PDFXVersion").ok())
        .is_some_and(|value| match value {
            Object::String(bytes, _) => String::from_utf8_lossy(bytes).contains("PDF/X-1a:2001"),
            _ => false,
        });
    let mut fonts = Vec::new();
    let mut annotations = 0;
    let mut device_rgb = false;
    let mut transparency = false;
    let mut device_cmyk = false;
    let mut device_gray = false;
    let mut image_xobjects = 0;
    for page_id in pages.values() {
        let page = document.get_dictionary(*page_id).expect("page");
        annotations += page
            .get(b"Annots")
            .ok()
            .and_then(|value| dereference(&document, value))
            .and_then(|value| value.as_array().ok())
            .map_or(0, Vec::len);
        if let Some(resources) = inherited(&document, page, b"Resources")
            .and_then(|value| dereference(&document, value))
            .and_then(|value| value.as_dict().ok())
        {
            collect_fonts(&document, resources, &mut fonts);
            let rendered = format!("{resources:?}");
            device_rgb |= rendered.contains("DeviceRGB");
            device_cmyk |= rendered.contains("DeviceCMYK");
            transparency |= rendered.contains("ExtGState") || rendered.contains("SMask");
            if let Some(x_objects) = resources
                .get(b"XObject")
                .ok()
                .and_then(|value| dereference(&document, value))
                .and_then(|value| value.as_dict().ok())
            {
                image_xobjects += x_objects.len();
                for (_, value) in x_objects.iter() {
                    let Some(object) =
                        dereference(&document, value).and_then(|value| value.as_stream().ok())
                    else {
                        continue;
                    };
                    let color_space = object.dict.get(b"ColorSpace").ok();
                    device_rgb |=
                        matches!(color_space, Some(Object::Name(name)) if name == b"DeviceRGB");
                    device_cmyk |=
                        matches!(color_space, Some(Object::Name(name)) if name == b"DeviceCMYK");
                    device_gray |=
                        matches!(color_space, Some(Object::Name(name)) if name == b"DeviceGray");
                    transparency |= object.dict.has(b"SMask");
                }
            }
        }
        let content = document.get_page_content(*page_id);
        let rendered = String::from_utf8_lossy(&content);
        device_rgb |= rendered.contains(" rg") || rendered.contains(" RG");
    }

    PdfInspection {
        version: document.version.clone(),
        page_count: pages.len(),
        page_width: width,
        all_fonts_embedded: !fonts.is_empty() && fonts.iter().all(|font| font.1),
        all_fonts_have_to_unicode: !fonts.is_empty() && fonts.iter().all(|font| font.2),
        font_count: fonts
            .iter()
            .map(|font| font.0.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        output_intents,
        annotations,
        encrypted: document.trailer.has(b"Encrypt"),
        transparency,
        device_rgb,
        device_cmyk,
        device_gray,
        image_xobjects,
        pdfx_1a,
        font_names: fonts.iter().map(|font| font.0.clone()).collect(),
        tagged,
        document_language,
    }
}

fn collect_fonts(
    document: &Document,
    resources: &lopdf::Dictionary,
    found: &mut Vec<(String, bool, bool)>,
) {
    let Some(fonts) = resources
        .get(b"Font")
        .ok()
        .and_then(|value| dereference(document, value))
        .and_then(|value| value.as_dict().ok())
    else {
        return;
    };
    for (_, value) in fonts.iter() {
        let Some(font) = dereference(document, value).and_then(|value| value.as_dict().ok()) else {
            continue;
        };
        let to_unicode = font.has(b"ToUnicode");
        let name = font
            .get(b"BaseFont")
            .ok()
            .and_then(|value| value.as_name().ok())
            .map_or_else(
                || "unknown".to_owned(),
                |value| String::from_utf8_lossy(value).into_owned(),
            );
        let embedded = font
            .get(b"DescendantFonts")
            .ok()
            .and_then(|value| dereference(document, value))
            .and_then(|value| value.as_array().ok())
            .is_some_and(|descendants| {
                descendants.iter().any(|value| {
                    dereference(document, value)
                        .and_then(|value| value.as_dict().ok())
                        .and_then(|font| font.get(b"FontDescriptor").ok())
                        .and_then(|value| dereference(document, value))
                        .and_then(|value| value.as_dict().ok())
                        .is_some_and(|descriptor| {
                            descriptor.has(b"FontFile")
                                || descriptor.has(b"FontFile2")
                                || descriptor.has(b"FontFile3")
                        })
                })
            });
        found.push((name, embedded, to_unicode));
    }
}

fn inherited<'a>(
    document: &'a Document,
    dictionary: &'a lopdf::Dictionary,
    key: &[u8],
) -> Option<&'a Object> {
    if let Ok(value) = dictionary.get(key) {
        return Some(value);
    }
    dictionary
        .get(b"Parent")
        .ok()
        .and_then(|value| dereference(document, value))
        .and_then(|value| value.as_dict().ok())
        .and_then(|parent| inherited(document, parent, key))
}

fn dereference<'a>(document: &'a Document, value: &'a Object) -> Option<&'a Object> {
    match value {
        Object::Reference(id) => document.get_object(*id).ok(),
        _ => Some(value),
    }
}

fn number(value: &Object) -> f64 {
    match value {
        Object::Integer(value) => *value as f64,
        Object::Real(value) => *value as f64,
        _ => panic!("expected number"),
    }
}
