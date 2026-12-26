//! Unknown OPC part preservation probe for PPTX round trips.

use deckcraft_model::defaults;

use crate::report::Report;
use crate::zip_util::{rezip, unzip};

const ITEM: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><b:Sources xmlns:b="http://schemas.openxmlformats.org/officeDocument/2006/bibliography"/>"#;
const PROPS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?><ds:datastoreItem ds:itemID="{11111111-2222-3333-4444-555555555555}" xmlns:ds="http://schemas.openxmlformats.org/officeDocument/2006/customXml"><ds:schemaRefs/></ds:datastoreItem>"#;
const ITEM_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXmlProps" Target="itemProps1.xml"/></Relationships>"#;
const SCRATCH: &str = r#"<?xml version="1.0" encoding="UTF-8"?><scratch vendor="example"/>"#;
const BLOB: &[u8] = &[0x00, 0x01, 0x02, 0xff, 0xfe, b'b', b'i', b'n'];

pub fn probe_unknown_parts(report: &mut Report) {
    let deck = defaults::new_presentation(None);
    let bytes = deckcraft_pptx::export(&deck).expect("export base");
    let mut entries = unzip(&bytes);

    let content_types = String::from_utf8(
        entries
            .get("[Content_Types].xml")
            .expect("content types")
            .clone(),
    )
    .expect("utf8");
    let content_types = content_types.replacen(
        "</Types>",
        concat!(
            r#"<Override PartName="/customXml/item1.xml" ContentType="application/xml"/>"#,
            r#"<Override PartName="/customXml/itemProps1.xml" ContentType="application/vnd.openxmlformats-officedocument.customXmlProperties+xml"/>"#,
            r#"<Override PartName="/extra/scratch.xml" ContentType="application/xml"/>"#,
            r#"<Override PartName="/customXml/blob.bin" ContentType="application/octet-stream"/>"#,
            "</Types>",
        ),
        1,
    );
    entries.insert("[Content_Types].xml".into(), content_types.into_bytes());

    let rels_key = "ppt/_rels/presentation.xml.rels";
    let rels =
        String::from_utf8(entries.get(rels_key).expect("presentation rels").clone()).expect("utf8");
    let rels = rels.replacen(
        "</Relationships>",
        concat!(
            r#"<Relationship Id="rIdNeko1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml"/>"#,
            r#"<Relationship Id="rIdNeko2" Type="http://example.com/relationships/scratch" Target="../extra/scratch.xml"/>"#,
            r#"<Relationship Id="rIdNeko3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/blob.bin"/>"#,
            "</Relationships>",
        ),
        1,
    );
    entries.insert(rels_key.into(), rels.into_bytes());
    entries.insert("customXml/item1.xml".into(), ITEM.as_bytes().to_vec());
    entries.insert("customXml/itemProps1.xml".into(), PROPS.as_bytes().to_vec());
    entries.insert(
        "customXml/_rels/item1.xml.rels".into(),
        ITEM_RELS.as_bytes().to_vec(),
    );
    entries.insert("extra/scratch.xml".into(), SCRATCH.as_bytes().to_vec());
    entries.insert("customXml/blob.bin".into(), BLOB.to_vec());

    let injected = rezip(&entries);
    let imported = deckcraft_pptx::import(&injected).expect("import injected");
    let kept_names: Vec<String> = imported.kept_parts.iter().map(|k| k.name.clone()).collect();
    let has_item = imported
        .kept_parts
        .iter()
        .any(|k| k.name == "customXml/item1.xml" && k.xml == ITEM);
    let has_props = imported
        .kept_parts
        .iter()
        .any(|k| k.name == "customXml/itemProps1.xml" && k.xml == PROPS);
    let has_rels = imported
        .kept_parts
        .iter()
        .any(|k| k.name == "customXml/_rels/item1.xml.rels" && k.xml == ITEM_RELS);
    let dropped_scratch = !imported
        .kept_parts
        .iter()
        .any(|k| k.name == "extra/scratch.xml");
    let dropped_blob = !imported
        .kept_parts
        .iter()
        .any(|k| k.name == "customXml/blob.bin");

    let saved = deckcraft_pptx::export(&imported).expect("export kept parts");
    let saved_entries = unzip(&saved);
    let preserved_item = saved_entries
        .get("customXml/item1.xml")
        .is_some_and(|v| v == ITEM.as_bytes());
    let preserved_props = saved_entries
        .get("customXml/itemProps1.xml")
        .is_some_and(|v| v == PROPS.as_bytes());
    let preserved_rels = saved_entries
        .get("customXml/_rels/item1.xml.rels")
        .is_some_and(|v| v == ITEM_RELS.as_bytes());
    let saved_ct =
        String::from_utf8_lossy(saved_entries.get("[Content_Types].xml").expect("saved ct"));
    let saved_rels = String::from_utf8_lossy(saved_entries.get(rels_key).expect("saved rels"));
    let ct_has_item = saved_ct.contains(r#"PartName="/customXml/item1.xml""#);
    let rel_has_item = saved_rels.contains("customXml/item1.xml");
    let scratch_gone = !saved_entries.contains_key("extra/scratch.xml");
    let blob_gone = !saved_entries.contains_key("customXml/blob.bin");

    let again = deckcraft_pptx::import(&saved).expect("reimport kept parts");
    let stable = again.kept_parts.len() == imported.kept_parts.len()
        && again.kept_parts.iter().all(|k| {
            imported
                .kept_parts
                .iter()
                .any(|x| x.name == k.name && x.xml == k.xml)
        });

    report.check(
        "unknown-kept.custom-xml",
        has_item && has_props && has_rels,
        &format!("kept_parts=[{}]", kept_names.join(", ")),
    );
    report.check(
        "unknown-lost.unknown-rel-and-binary",
        dropped_scratch && dropped_blob,
        &format!("scratch_dropped={dropped_scratch} binary_blob_dropped={dropped_blob}"),
    );
    report.check(
        "unknown-saved.text-parts",
        preserved_item && preserved_props && preserved_rels && ct_has_item && rel_has_item,
        &format!("item={preserved_item} props={preserved_props} rels={preserved_rels} ct={ct_has_item} rel={rel_has_item}"),
    );
    report.check(
        "unknown-saved.dropped-parts",
        scratch_gone && blob_gone,
        &format!("scratch_gone={scratch_gone} blob_gone={blob_gone}"),
    );
    report.check(
        "unknown-second-pass",
        stable,
        &format!("kept_parts={}", again.kept_parts.len()),
    );
}
