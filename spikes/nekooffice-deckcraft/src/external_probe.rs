//! External real-fixture PPTX/ODP probe runner for NKO-010.

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::external_analysis::{analyze_odp, analyze_presentation, generated_hidden_deck};

pub fn run_external(samples_dir: &Path, out_dir: &Path) {
    let exports_dir = out_dir.join("exports");
    fs::create_dir_all(&exports_dir).expect("create exports dir");
    let mut files: Vec<_> = fs::read_dir(samples_dir)
        .expect("read samples dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && matches!(p.extension().and_then(|e| e.to_str()), Some("pptx" | "odp")))
        .collect();
    files.sort();
    let mut fixtures = Vec::new();
    for path in files {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let bytes = fs::read(&path).expect("read sample");
        if name.ends_with(".odp") {
            let value = analyze_odp(&name, &bytes);
            println!(
                "EXTERNAL | {name} | odp | bytes={} | sniff={} | import=rejected | error={:?}",
                bytes.len(),
                value["sniff"],
                value["error"]
            );
            fixtures.push(value);
        } else {
            let sniff = deckcraft_pptx::sniff(&bytes);
            match deckcraft_pptx::import_report(&bytes) {
                Ok((presentation, missing, warnings)) => {
                    let value = analyze_presentation(
                        &name,
                        "pptx",
                        presentation,
                        missing,
                        warnings,
                        Some(&bytes),
                        &exports_dir,
                    );
                    println!(
                        "EXTERNAL | {name} | pptx | bytes={} | slides={} | masters={} | layouts={} | media={} | notes_slides={} | hidden={:?} | kept_parts={} | validate={} | export={} | reimport_ok={} | losses={} | hit={}/{} self={} hidden_leaks={}",
                        bytes.len(),
                        value["slides"],
                        value["masters"],
                        value["layouts"],
                        value["media"],
                        value["notes_slides"],
                        value["hidden"],
                        value["kept_parts"].as_array().map(|a| a.len()).unwrap_or(0),
                        value["validate_problems"].as_array().map(|a| a.len()).unwrap_or(0),
                        value["export"]["ok"],
                        value["roundtrip"]["ok"],
                        value["roundtrip"]["losses"].as_array().map(|a| a.len()).unwrap_or(0),
                        value["hit"]["some"],
                        value["hit"]["tested"],
                        value["hit"]["self"],
                        value["hit"]["hidden_leaks"]
                    );
                    fixtures.push(value);
                }
                Err(error) => {
                    println!("EXTERNAL | {name} | pptx | sniff={sniff} | import=rejected | error={error}");
                    fixtures.push(json!({
                        "file": name,
                        "kind": "pptx",
                        "bytes": bytes.len(),
                        "sniff": sniff,
                        "import_ok": false,
                        "error": error.to_string(),
                        "slides": null,
                        "hidden": [],
                        "notes_texts": [],
                        "slide_texts": [],
                        "validate_problems": [],
                        "export": {"ok": false},
                        "roundtrip": {"ok": false, "losses": []},
                        "hit": {"tested": 0, "some": 0, "self": 0, "text": 0, "hidden_tested": 0, "hidden_leaks": 0},
                    }));
                }
            }
        }
    }

    let generated = generated_hidden_deck();
    let generated_value = analyze_presentation(
        "generated-hidden-notes.pptx",
        "generated-pptx",
        generated,
        Vec::new(),
        Vec::new(),
        None,
        &exports_dir,
    );
    println!(
        "EXTERNAL | generated-hidden-notes.pptx | generated | slides={} | hidden={:?} | notes_slides={} | export={} | reimport_ok={} | losses={}",
        generated_value["slides"],
        generated_value["hidden"],
        generated_value["notes_slides"],
        generated_value["export"]["ok"],
        generated_value["roundtrip"]["ok"],
        generated_value["roundtrip"]["losses"].as_array().map(|a| a.len()).unwrap_or(0)
    );
    fixtures.push(generated_value);

    let json = json!({"fixtures": fixtures});
    fs::write(out_dir.join("external-results.json"), serde_json::to_string_pretty(&json).expect("json"))
        .expect("write external-results.json");

    let mut tsv = String::from("file\tkind\tbytes\tsniff\timport_ok\tslides\tmasters\tlayouts\tmedia\tnotes_slides\thidden\tkept_parts\tvalidate_problems\texport_bytes\treimport_ok\tlosses\thit_tested\thit_some\thit_self\thidden_leaks\terror\n");
    if let Some(list) = json["fixtures"].as_array() {
        for f in list {
            let text = |k: &str| f.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let num = |v: &Value| v.as_u64().map(|x| x.to_string()).unwrap_or_else(|| "-".to_string());
            let arr = |k: &str| f.get(k).and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
            tsv.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                text("file"),
                text("kind"),
                num(&f["bytes"]),
                f.get("sniff").and_then(Value::as_bool).map(|b| b.to_string()).unwrap_or_else(|| "-".into()),
                f.get("import_ok").and_then(Value::as_bool).map(|b| b.to_string()).unwrap_or_else(|| "-".into()),
                num(&f["slides"]),
                num(&f["masters"]),
                num(&f["layouts"]),
                num(&f["media"]),
                num(&f["notes_slides"]),
                f.get("hidden").and_then(Value::as_array).map(|a| format!("{a:?}")).unwrap_or_else(|| "[]".into()),
                arr("kept_parts"),
                arr("validate_problems"),
                num(&f["export"]["bytes"]),
                f["roundtrip"]["ok"].as_bool().map(|b| b.to_string()).unwrap_or_else(|| "-".into()),
                f["roundtrip"]["losses"].as_array().map(|a| a.len()).unwrap_or(0),
                num(&f["hit"]["tested"]),
                num(&f["hit"]["some"]),
                num(&f["hit"]["self"]),
                num(&f["hit"]["hidden_leaks"]),
                f.get("error").and_then(Value::as_str).or_else(|| f["export"]["error"].as_str()).unwrap_or(""),
            ));
        }
    }
    fs::write(out_dir.join("external-samples.tsv"), tsv).expect("write external-samples.tsv");
    println!("EXTERNAL | wrote {} fixtures to {}", json["fixtures"].as_array().map(|a| a.len()).unwrap_or(0), out_dir.display());
}
