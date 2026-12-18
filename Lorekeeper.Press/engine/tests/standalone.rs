use lopdf::{Document, Object};
use press_engine::{font, job};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const CARD: &[u8] = include_bytes!("../examples/card.json");
const BOOK: &[u8] = include_bytes!("../examples/book.json");

fn cli(root: &Path, success: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_press"))
        .args(["render", "--job-root"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(if success { 0 } else { 2 }),
        "{output:?}"
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn raw_pdfs_match_in_memory_and_cli_with_no_registry_or_implicit_matter() {
    for (input, count, w, h, phrase) in [
        (CARD, 1, 312., 90., "Northbound"),
        (BOOK, 5, 432., 648., "The Folded Sea"),
    ] {
        let result = job::parse(input)
            .unwrap()
            .render(|_| panic!("no dependencies"), || false)
            .unwrap();
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::write(dir.join("job.json"), input).unwrap();
        let response = cli(dir, true);
        let bytes = fs::read(dir.join("output.pdf")).unwrap();
        assert_eq!(bytes, result.bytes);
        assert_eq!(response["sha256"], job::sha256(&bytes));
        let pdf = Document::load_mem(&bytes).unwrap();
        let pages = pdf.get_pages();
        assert_eq!(pages.len(), count);
        for id in pages.values() {
            let rect = pdf
                .get_dictionary(*id)
                .unwrap()
                .get(b"MediaBox")
                .unwrap()
                .as_array()
                .unwrap();
            assert_eq!(
                rect.iter()
                    .map(|v| v.as_float().unwrap())
                    .collect::<Vec<_>>(),
                [0., 0., w, h]
            );
        }
        let text = pdf
            .extract_text(&pages.keys().copied().collect::<Vec<_>>())
            .unwrap();
        assert!(text.contains(phrase), "{text}");
        assert!(
            pdf.objects
                .values()
                .filter_map(|o| o.as_dict().ok())
                .any(|d| d.has(b"FontFile2"))
        );
        assert!(
            pdf.objects
                .values()
                .filter_map(|o| o.as_dict().ok())
                .any(|d| d.has(b"ToUnicode"))
        );
        if count > 1 {
            for n in [2, 4] {
                assert!(pdf.extract_text(&[n]).unwrap().trim().is_empty());
            }
        }
        fs::write(dir.join("output.pdf"), b"existing").unwrap();
        assert_eq!(cli(dir, false)["error"]["code"], "PRESS_OUTPUT_FAILED");
        assert_eq!(fs::read(dir.join("output.pdf")).unwrap(), b"existing");
    }
}

#[test]
fn bounded_input_and_cancellation_leave_no_partial_pdf() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let mut card: Value = serde_json::from_slice(CARD).unwrap();
    let path = dir.join("job.json");
    fs::write(&path, CARD).unwrap();
    fs::write(dir.join("cancel.requested"), []).unwrap();
    assert_eq!(cli(dir, false)["error"]["code"], "PRESS_RENDER_CANCELLED");
    fs::remove_file(dir.join("cancel.requested")).unwrap();
    card["version"] = json!(2);
    fs::write(&path, card.to_string()).unwrap();
    assert_eq!(cli(dir, false)["error"]["sourceId"], "/version");
    card["version"] = json!(1);
    card["styles"]["label"]["size"] = json!(90);
    fs::write(&path, card.to_string()).unwrap();
    assert_eq!(cli(dir, false)["error"]["sourceId"], "/sections/0/blocks/0");
    card["images"] = json!([{"id":"x","relativePath":"../outside","byteLength":1,"widthPixels":1,"heightPixels":1,"mediaType":"image/png","sha256":"a".repeat(64)}]);
    let job = job::parse(card.to_string().as_bytes()).unwrap();
    let err = job
        .render(|_| panic!("must reject traversal before opening"), || false)
        .err()
        .unwrap();
    assert_eq!(err.source_id.as_deref(), Some("/images/0"));
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

#[test]
fn isolated_fonts_and_image_bytes_survive_mixed_masters() {
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 1, 1);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[32, 80, 120])
            .unwrap();
    }
    let data = font::BODY_FONT;
    let mut card: Value = serde_json::from_slice(CARD).unwrap();
    card["fonts"] = json!([{"id":"face","familyKey":"Custom","weight":400,"italic":false,
        "relativePath":"face.ttf","mediaType":"font/ttf","embeddingRightsConfirmed":true,
        "byteLength":data.len(),"sha256":job::sha256(data)}]);
    card["images"] = json!([{"id":"tile","relativePath":"tile.png","mediaType":"image/png",
        "widthPixels":1,"heightPixels":1,"byteLength":png.len(),"sha256":job::sha256(&png)}]);
    card["styles"]["label"]["family"] = json!("Custom");
    card["masters"]["square"] = json!({"width":120,"height":120,"margin":0});
    card["sections"]
        .as_array_mut()
        .unwrap()
        .push(json!({"master":"square","blocks":[{"type":"imagePage","asset":"tile"}]}));
    let job = job::parse(card.to_string().as_bytes()).unwrap();
    for _ in 0..2 {
        let out = job
            .render(
                |name| {
                    Ok(if name == "face.ttf" {
                        data.to_vec()
                    } else {
                        png.clone()
                    })
                },
                || false,
            )
            .unwrap();
        assert_eq!(font::custom_family("Custom"), None);
        let pdf = Document::load_mem(&out.bytes).unwrap();
        let second = pdf.get_pages()[&2];
        assert_eq!(
            pdf.get_dictionary(second)
                .unwrap()
                .get(b"MediaBox")
                .unwrap()
                .as_array()
                .unwrap()[2]
                .as_float()
                .unwrap(),
            120.
        );
        assert!(pdf.objects.values().any(|o| matches!(o,Object::Stream(s) if s.dict.get(b"Subtype").and_then(Object::as_name).ok()==Some(b"Image".as_slice()))));
    }
    let error = job
        .render(
            |name| {
                Ok(if name == "face.ttf" {
                    data.to_vec()
                } else {
                    vec![0; png.len()]
                })
            },
            || false,
        )
        .err()
        .unwrap();
    assert_eq!(error.source_id.as_deref(), Some("/images/0"));
    assert_eq!(font::custom_family("Custom"), None);
}
