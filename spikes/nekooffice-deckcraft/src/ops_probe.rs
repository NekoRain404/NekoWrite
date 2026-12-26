//! Slide command ordering/duplicate/undo and model-level hit-testing probe.

use deckcraft_engine::Session;
use deckcraft_engine::tools::Hit;
use deckcraft_geom::Point;
use deckcraft_model::ShapeId;
use serde_json::json;

use crate::report::Report;

fn titles(session: &Session) -> Vec<String> {
    session
        .doc()
        .expect("doc")
        .doc
        .slides
        .iter()
        .map(|s| s.title())
        .collect()
}

pub fn probe_slide_ops_hit(report: &mut Report) {
    let mut session = Session::new();
    session.execute("file.new", &json!({})).expect("file.new");
    for title in ["Alpha", "Beta", "Gamma"] {
        session
            .execute("slide.new", &json!({"layout": "titleOnly", "title": title}))
            .expect("slide.new");
    }
    let initial = titles(&session);

    session
        .execute("slide.notes", &json!({"index": 1, "text": "alpha notes"}))
        .expect("slide.notes");
    session
        .execute("slide.hide", &json!({"index": 1, "hidden": true}))
        .expect("slide.hide");
    let duplicated = session
        .execute("slide.duplicate", &json!({"index": 1}))
        .expect("slide.duplicate");
    let after_duplicate = titles(&session);
    let dup_ok = after_duplicate == ["", "Alpha", "Alpha", "Beta", "Gamma"]
        && duplicated
            .get("ids")
            .and_then(|v| v.as_array())
            .is_some_and(|a| a.len() == 1);
    let doc_after_dup = session.doc().expect("doc").doc.as_ref().clone();
    let new_ids: Vec<u32> = doc_after_dup.slides.iter().map(|s| s.id.0).collect();
    let unique_ids = {
        let mut ids = new_ids.clone();
        ids.sort_unstable();
        ids.dedup();
        ids.len() == new_ids.len()
    };
    let validate_ok = doc_after_dup.validate().is_empty();
    let copy_state = doc_after_dup
        .slides
        .get(2)
        .map(|s| (s.hidden, s.notes_text()));

    report.check(
        "slide-ops.initial",
        initial == ["", "Alpha", "Beta", "Gamma"],
        &format!("order={initial:?}"),
    );
    report.check(
        "slide-ops.duplicate",
        dup_ok && unique_ids && validate_ok,
        &format!("order={after_duplicate:?} unique_ids={unique_ids} validate={validate_ok}"),
    );
    report.check(
        "slide-ops.duplicate-state",
        copy_state == Some((true, "alpha notes".to_string())),
        &format!("copy(hidden,notes)={copy_state:?}"),
    );

    session
        .execute("slide.move", &json!({"from": 4, "to": 0}))
        .expect("slide.move");
    let after_move = titles(&session);
    report.check(
        "slide-ops.move",
        after_move == ["Gamma", "", "Alpha", "Alpha", "Beta"],
        &format!("order={after_move:?}"),
    );

    let deleted = session
        .execute("slide.delete", &json!({"index": 2}))
        .expect("slide.delete");
    let after_delete = titles(&session);
    let delete_ok = deleted.get("deleted").and_then(|v| v.as_u64()) == Some(1)
        && deleted.get("remaining").and_then(|v| v.as_u64()) == Some(4)
        && after_delete == ["Gamma", "", "Alpha", "Beta"];
    report.check(
        "slide-ops.delete",
        delete_ok,
        &format!("order={after_delete:?} response={deleted}"),
    );

    session.execute("edit.undo", &json!({})).expect("edit.undo");
    let after_undo = titles(&session);
    report.check(
        "slide-ops.undo-delete",
        after_undo == ["Gamma", "", "Alpha", "Alpha", "Beta"],
        &format!("order={after_undo:?}"),
    );

    session
        .execute("slide.new", &json!({"layout": "blank"}))
        .expect("blank slide");
    let back = session
        .execute(
            "shape.insert",
            &json!({"preset": "rect", "rect": [100, 100, 200, 100], "text": "Back"}),
        )
        .expect("insert back");
    let front = session
        .execute(
            "shape.insert",
            &json!({"preset": "rect", "rect": [150, 120, 200, 100], "text": "Front"}),
        )
        .expect("insert front");
    let back_id = ShapeId(back["id"].as_u64().expect("back id") as u32);
    let front_id = ShapeId(front["id"].as_u64().expect("front id") as u32);
    let shape_hit = |hit: &Option<Hit>, id: ShapeId| matches!(hit, Some(Hit::Shape { id: got, .. }) if *got == id);

    let overlap = session.hit_test(Point::new(200.0, 150.0), 3.0);
    let back_only = session.hit_test(Point::new(120.0, 110.0), 3.0);
    let empty = session.hit_test(Point::new(900.0, 500.0), 3.0);
    let hit_ok = shape_hit(&overlap, front_id) && shape_hit(&back_only, back_id) && empty.is_none();
    let overlap_text = matches!(&overlap, Some(Hit::Shape { text: true, .. }));

    session
        .execute(
            "shape.visible",
            &json!({"id": front_id.0, "visible": false}),
        )
        .expect("hide front");
    let overlap_hidden = session.hit_test(Point::new(200.0, 150.0), 3.0);
    let hidden_ok = shape_hit(&overlap_hidden, back_id);

    report.check(
        "hit-testing.z-order",
        hit_ok,
        &format!(
            "overlap={:?} back_only={:?} empty={:?} overlap_text={}",
            overlap, back_only, empty, overlap_text
        ),
    );
    report.check(
        "hit-testing.hidden-shape-skipped",
        hidden_ok,
        &format!("overlap_after_hide={overlap_hidden:?}"),
    );
}
