//! Lasso Fill (`paint.lasso_fill`): the area a loop encloses takes the fill, the paint mode
//! clips it to the selected fill, and it is one undo step.

use crate::Session;
use anicraft_doc::{ElementId, ElementKind, Paint};
use anicraft_geom::{Rect, Vec2};
use serde_json::{Value, json};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A four-corner loop round the stage area (x0, y0)..(x1, y1).
fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
    json!([[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

/// Whether a filled shape on the active layer covers `p`.
fn covers(s: &Session, p: Vec2) -> bool {
    s.visible_elements()
        .iter()
        .any(|e| matches!(&e.kind, ElementKind::Shape(sh) if sh.fill.is_some() && sh.path.contains(p, &e.transform, sh.fill_rule)))
}

/// Whether the new red paint, not the selected blue source, covers this point.
fn red_covers(s: &Session, p: Vec2) -> bool {
    s.visible_elements().iter().any(|e| {
        matches!(&e.kind, ElementKind::Shape(sh) if matches!(&sh.fill, Some(Paint::Solid(c)) if c.r > c.b) && sh.path.contains(p, &e.transform, sh.fill_rule))
    })
}

/// The bounds of every filled shape on the active layer.
fn fill_bounds(s: &Session) -> Rect {
    s.visible_elements().iter().fold(Rect::EMPTY, |r, e| match &e.kind {
        ElementKind::Shape(sh) if sh.fill.is_some() => r.union(&sh.path.bounds().transformed(&e.transform)),
        _ => r,
    })
}

/// The fill covers the area inside the loop, and nothing outside it.
#[test]
fn the_fill_covers_the_area_the_loop_encloses() {
    let mut s = Session::default();
    let v = run(&mut s, "paint.lasso_fill", json!({"points": square(100.0, 100.0, 300.0, 200.0), "color": "#ff0000", "object": false}));
    assert_eq!(v["merged"], json!(true));
    assert!(covers(&s, Vec2::new(200.0, 150.0)), "the middle of the loop is filled");
    assert!(!covers(&s, Vec2::new(50.0, 50.0)), "the stage outside the loop is not");
    let b = fill_bounds(&s);
    assert!(b.min.x >= 99.9 && b.max.x <= 300.1 && b.min.y >= 99.9 && b.max.y <= 200.1, "the fill stays inside the loop: {b:?}");
}

/// Paint Selection paints only inside the selected fill: nothing spills past its edge.
#[test]
fn paint_selection_clips_the_fill_to_the_selected_fill() {
    let mut s = Session::default();
    let rect =
        run(&mut s, "draw.rect", json!({"x": 100, "y": 100, "w": 200, "h": 100, "fill": "#3366cc", "stroke": null, "object": true}))["element"]
            .as_u64()
            .expect("a rectangle");
    s.select_only([ElementId(rect)]);
    let v = run(
        &mut s,
        "paint.lasso_fill",
        json!({"points": square(150.0, 120.0, 400.0, 180.0), "color": "#ff0000", "mode": "selection", "object": true}),
    );
    assert_eq!(v["merged"], json!(false));
    assert!(red_covers(&s, Vec2::new(250.0, 150.0)), "new red paint covers the overlap");
    assert!(!red_covers(&s, Vec2::new(350.0, 150.0)), "new paint does not spill past the selected fill");
    assert!(covers(&s, Vec2::new(125.0, 150.0)), "the original fill remains outside the loop");
    assert!(!red_covers(&s, Vec2::new(125.0, 150.0)), "new paint stays inside the loop");
    assert!(fill_bounds(&s).max.x <= 300.1, "nothing lies past the selected fill's edge");
}

/// Paint Selection with no fill selected paints nothing and says so, rather than filling the loop.
#[test]
fn paint_selection_with_nothing_selected_paints_nothing() {
    let mut s = Session::default();
    let layer = s.timeline().layer(s.layer).expect("active layer");
    s.frame = layer.end_frame();
    assert!(s.timeline().layer(s.layer).expect("active layer").keyframe_at(s.frame).is_none(), "the fixture starts outside a keyframe");
    let (doc, revision, history) = (s.doc.clone(), s.revision, s.history_len());
    let v = run(&mut s, "paint.lasso_fill", json!({"points": square(100.0, 100.0, 300.0, 200.0), "mode": "selection"}));
    assert_eq!(v["painted"], json!(false));
    assert!(s.doc == doc, "nothing painted must not create a keyframe");
    assert_eq!(s.revision, revision);
    assert_eq!(s.history_len(), history);
}

/// The whole fill is one undo step.
#[test]
fn a_lasso_fill_is_one_undo_step() {
    let mut s = Session::default();
    let before = s.visible_elements().len();
    run(&mut s, "paint.lasso_fill", json!({"points": square(100.0, 100.0, 300.0, 200.0), "color": "#ff0000"}));
    assert_ne!(s.visible_elements().len(), before, "the loop filled something");
    s.undo().expect("one step to undo");
    assert_eq!(s.visible_elements().len(), before);
}

/// A loop with no area to enclose is refused, not filled.
#[test]
fn a_loop_with_no_area_is_refused() {
    let mut s = Session::default();
    assert!(s.execute("paint.lasso_fill", &json!({"points": [[0, 0], [50, 0], [100, 0]]})).is_err());
}
