//! Dimensions, the measure tool, snapping to background layers and the
//! workspace round trip of both (no GPU).

use super::measure::*;
use super::*;
use crate::background::{BackgroundLayer, BgPlane};
use crate::drawing::{SnapCache, SnapKind, locate};
use crate::state::ViewPlane;
use eframe::egui::{pos2, vec2};
use keystone_io::import::dxf::{DxfDrawing, DxfEntity, DxfGeom, DxfImport, DxfLayer, DxfReport};

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn measure_math() {
    let (l, d) = distance([1.0, 2.0, 3.0], [4.0, 6.0, 15.0]);
    assert!(close(l, 13.0));
    assert_eq!(d, [3.0, 4.0, 12.0]);
    assert!(close(angle_deg([1.0, 0.0, 0.0], [0.0; 3], [0.0, 2.0, 0.0]).unwrap(), 90.0));
    assert!(close(angle_deg([3.0, 0.0, 0.0], [0.0; 3], [1.0, 1.0, 0.0]).unwrap(), 45.0));
    assert!(close(angle_deg([1.0, 0.0, 0.0], [0.0; 3], [-5.0, 0.0, 0.0]).unwrap(), 180.0));
    assert!(close(angle_deg([1.0, 0.0, 0.0], [0.0; 3], [7.0, 0.0, 0.0]).unwrap(), 0.0));
    assert!(angle_deg([0.0; 3], [0.0; 3], [1.0, 0.0, 0.0]).is_none());
    // A 6 x 4 rectangle in a plane sloping 3:4 (a roof): area 24 in any orientation.
    let rect = [[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [6.0, 3.2, 2.4], [0.0, 3.2, 2.4]];
    assert!(close(polygon_area(&rect), 24.0));
    let mut rev = rect;
    rev.reverse();
    assert!(close(polygon_area(&rev), 24.0));
    assert!(close(perimeter(&rect, true), 20.0));
    assert!(close(perimeter(&rect, false), 16.0));
    // An L-shaped (concave) floor: 6 x 6 minus 3 x 3.
    let l_shape = [[0.0, 0.0, 3.5], [6.0, 0.0, 3.5], [6.0, 3.0, 3.5], [3.0, 3.0, 3.5], [3.0, 6.0, 3.5], [0.0, 6.0, 3.5]];
    assert!(close(polygon_area(&l_shape), 27.0));
    assert_eq!(polygon_area(&rect[..2]), 0.0);
}

#[test]
fn measurement_texts_with_units() {
    let si = keystone_core::UnitSystem::parse("kN, m, C").unwrap();
    let m = Measurement { kind: MeasureKind::Distance, points: vec![[1.0, 2.0, 3.0], [4.0, 6.0, 15.0]] };
    let lines = m.lines(&si);
    assert_eq!(lines[0], "Distance 13.000 m");
    assert_eq!(lines[1..4], ["ΔX 3.000 m", "ΔY 4.000 m", "ΔZ 12.000 m"]);
    assert_eq!(lines[4], "Horizontal 5.000 m");
    assert!(m.summary(&si).starts_with("Distance 13.000 m (ΔX 3.000 m"));
    let mm = keystone_core::UnitSystem::parse("kN, mm, C").unwrap();
    assert_eq!(m.label(&mm), "13000.0 mm");
    let a = Measurement { kind: MeasureKind::Angle, points: vec![[3.0, 0.0, 0.0], [0.0; 3], [1.0, 1.0, 0.0]] };
    assert_eq!(a.label(&si), "45.00°");
    let area = Measurement { kind: MeasureKind::Area, points: vec![[0.0; 3], [6.0, 0.0, 0.0], [6.0, 4.0, 0.0], [0.0, 4.0, 0.0]] };
    assert_eq!(area.lines(&si)[0], "Area 24.000 m²");
    assert_eq!(area.lines(&si)[1], "Perimeter 20.000 m");
}

/// A plan of a 2 x 2 bay building (6 m bays, storeys of 3.5 m) seen from above.
fn plan_state() -> (State, Rect) {
    let mut s = State::new(keystone_core::templates::blank(2, 6.0, 2, 6.0, 2, 3.5));
    s.load_workspace();
    s.view = ViewPlane::Plan(1);
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    if let Some((yaw, pitch)) = s.view.camera_angles(&s.model.grid) {
        s.camera.set_view(yaw, pitch);
    }
    s.camera.fit(rect, &[[-1.0, -1.0, 3.5], [13.0, 13.0, 3.5]]);
    (s, rect)
}

#[test]
fn linear_dimension_follows_its_joints() {
    let (mut s, _) = plan_state();
    let a = s.model.add_joint([0.0, 0.0, 3.5]);
    let b = s.model.add_joint([6.0, 3.0, 3.5]);
    s.model_rev += 1;
    // Pick: joint, joint, then 1 m to the side (above in the plan) for the line.
    start_dimension(&mut s, DimTool::Horizontal);
    pick_point(&mut s, [0.0, 0.0, 3.5]);
    pick_point(&mut s, [6.0, 3.0, 3.5]);
    assert_eq!(s.dimensions.items().len(), 0);
    assert!(prompt(&s).unwrap().contains("dimension line"));
    pick_point(&mut s, [2.0, -1.0, 3.5]);
    assert_eq!(s.dimensions.items().len(), 1);
    // The tool stays on for the next dimension.
    assert!(matches!(&s.aids.picking, Some(Picking::Dimension(DimTool::Horizontal, p)) if p.is_empty()));
    let d = s.dimensions.items()[0].clone();
    let Dimension::Linear { a: pa, b: pb, along, offset, normal } = d else { panic!("{d:?}") };
    assert_eq!((pa, pb), (DimPoint::Joint(a), DimPoint::Joint(b)));
    assert_eq!(along, Along::X);
    assert_eq!(normal, [0.0, 0.0, 1.0]);
    // Side = Z × X = +Y: the click at y = -1 puts the line 1 m below joint a.
    assert!(close(offset, -1.0));
    let units = s.units();
    assert!(close(d.value(&s.model).unwrap(), 6.0));
    let g = d.geometry(&s.model, &units).unwrap();
    assert_eq!(g.ticks, vec![[0.0, -1.0, 3.5], [6.0, -1.0, 3.5]]);
    assert_eq!(g.segs[1], [[6.0, 3.0, 3.5], [6.0, -1.0, 3.5]], "extension line from b");
    // Moving joint b moves the dimension with it.
    s.edit("Moved joint", |m| m.joints[b].position = [7.5, 2.0, 3.5]);
    assert!(close(d.value(&s.model).unwrap(), 7.5));
    assert_eq!(d.geometry(&s.model, &units).unwrap().ticks[1], [7.5, -1.0, 3.5]);
    // True length and vertical (Y) dimensions of the same points.
    let aligned = Dimension::Linear { a: pa, b: pb, along: Along::Aligned, offset: 0.5, normal };
    assert!(close(aligned.value(&s.model).unwrap(), (7.5f64 * 7.5 + 4.0).sqrt()));
    let vertical = Dimension::Linear { a: pa, b: pb, along: Along::Y, offset: 0.0, normal };
    assert!(close(vertical.value(&s.model).unwrap(), 2.0));
    assert_eq!(vertical.value_text(&s.model, &units), "2.000");
    // Deleting the joint makes the dimension invalid (not drawn, flagged in the list).
    s.edit("Deleted joint", |m| {
        m.joints.remove(b);
    });
    assert!(!d.is_valid(&s.model));
    assert!(d.value(&s.model).is_none());
    assert!(d.geometry(&s.model, &units).is_none());
}

#[test]
fn angular_radius_and_level() {
    let (mut s, _) = plan_state();
    start_dimension(&mut s, DimTool::Angular);
    for p in [[4.0, 0.0, 3.5], [0.0, 0.0, 3.5], [3.0, 3.0, 3.5]] {
        pick_point(&mut s, p);
    }
    start_dimension(&mut s, DimTool::Radius);
    pick_point(&mut s, [6.0, 6.0, 3.5]);
    pick_point(&mut s, [9.0, 10.0, 3.5]);
    start_dimension(&mut s, DimTool::Level);
    pick_point(&mut s, [6.0, 6.0, -2.5]);
    let units = s.units();
    let texts: Vec<String> = s.dimensions.items().iter().map(|d| d.value_text(&s.model, &units)).collect();
    assert_eq!(texts, ["45.00°", "R 5.000", "-2.500"]);
    assert_eq!(Dimension::Level { point: DimPoint::At([0.0, 0.0, 3.5]) }.value_text(&s.model, &units), "+3.500");
    assert_eq!(Dimension::Level { point: DimPoint::At([0.0; 3]) }.value_text(&s.model, &units), "±0.000");
    // The angle's arc runs from the first arm to the second at its radius.
    let g = s.dimensions.items()[0].geometry(&s.model, &units).unwrap();
    let first = g.segs[0][0];
    assert!(close(first[0], 0.35 * 4.0) && close(first[1], 0.0));
    // Coinciding points make no dimension.
    start_dimension(&mut s, DimTool::Aligned);
    pick_point(&mut s, [1.0, 1.0, 3.5]);
    pick_point(&mut s, [1.0, 1.0, 3.5]);
    assert!(matches!(&s.aids.picking, Some(Picking::Dimension(_, p)) if p.len() == 1));
}

#[test]
fn measure_tool_picking() {
    let (mut s, _) = plan_state();
    start_measure(&mut s, MeasureKind::Distance);
    pick_point(&mut s, [0.0, 0.0, 3.5]);
    pick_point(&mut s, [3.0, 4.0, 3.5]);
    assert!(s.status.starts_with("Distance 5.000 m"), "{}", s.status);
    assert!(s.aids.measured.is_some());
    // Area: corners, then the first corner closes it.
    start_measure(&mut s, MeasureKind::Area);
    assert!(s.aids.measured.is_none());
    for p in [[0.0, 0.0, 3.5], [6.0, 0.0, 3.5], [6.0, 4.0, 3.5]] {
        pick_point(&mut s, p);
    }
    assert!(finish_area(&mut s));
    let m = s.aids.measured.clone().unwrap();
    assert!(close(polygon_area(&m.points), 12.0));
    for p in [[0.0, 0.0, 3.5], [6.0, 0.0, 3.5], [6.0, 4.0, 3.5], [0.0, 4.0, 3.5], [0.0, 0.0, 3.5]] {
        pick_point(&mut s, p);
    }
    assert!(close(polygon_area(&s.aids.measured.as_ref().unwrap().points), 24.0));
    assert!(s.status.starts_with("Area 24.000 m²"), "{}", s.status);
    // Measuring adds nothing to the model or the workspace.
    s.sync_workspace();
    assert!(s.session.workspace.is_none());
    assert!(!s.dirty);
}

fn plan_drawing() -> DxfImport {
    let layers = vec![DxfLayer { name: "A-WALL".into(), color: 1, off: false, frozen: false }];
    let e = |geom| DxfEntity { layer: 0, color: None, geom };
    let entities = vec![
        e(DxfGeom::Line([1000.0, 1000.0, 5000.0, 1000.0])),
        e(DxfGeom::Line([2000.0, 500.0, 2000.0, 3000.0])),
        e(DxfGeom::Circle([9000.0, 9000.0, 300.0])),
    ];
    DxfImport { drawing: DxfDrawing { insunits: 4, layers, entities }, report: DxfReport::default() }
}

#[test]
fn snapping_to_background_points() {
    let (mut s, rect) = plan_state();
    let (layer, _) = BackgroundLayer::from_import("Plan", "", plan_drawing(), BgPlane::Plan { z: 3.5, all_plans: false });
    s.backgrounds.set(vec![layer.clone()]);
    s.aids.picking = Some(Picking::Guide(Vec::new()));
    let mut cache = SnapCache::default();
    let at = |s: &State, p: [f64; 3]| s.camera.project(rect, p);
    let hit = |s: &State, cache: &mut SnapCache, p: [f64; 3]| locate(s, cache, rect, at(s, p) + vec2(2.0, 1.0), false).unwrap();
    let h = hit(&s, &mut cache, [5.0, 1.0, 3.5]);
    assert_eq!(h.kind, SnapKind::BackgroundEnd);
    assert!(close(h.point[0], 5.0) && close(h.point[1], 1.0) && close(h.point[2], 3.5));
    assert_eq!(hit(&s, &mut cache, [3.0, 1.0, 3.5]).kind, SnapKind::BackgroundMid);
    let c = hit(&s, &mut cache, [9.0, 9.0, 3.5]);
    assert_eq!(c.kind, SnapKind::BackgroundCentre);
    assert!(close(c.point[0], 9.0) && close(c.point[1], 9.0));
    // Crossing of the two wall lines.
    let x = hit(&s, &mut cache, [2.0, 1.0, 3.5]);
    assert_eq!(x.kind, SnapKind::Intersection);
    assert!(close(x.point[0], 2.0) && close(x.point[1], 1.0), "{x:?}");
    // A joint at the same place wins over the background.
    s.model.add_joint([5.0, 1.0, 3.5]);
    s.model_rev += 1;
    assert_eq!(hit(&s, &mut cache, [5.0, 1.0, 3.5]).kind, SnapKind::Joint);
    // Off: the snap toggle, the layer's own snap flag, or another plan.
    s.snap.background = false;
    assert_ne!(hit(&s, &mut cache, [3.0, 1.0, 3.5]).kind, SnapKind::BackgroundMid);
    s.snap.background = true;
    let mut l2 = layer.clone();
    l2.snap = false;
    s.backgrounds.set(vec![l2]);
    assert_ne!(hit(&s, &mut cache, [3.0, 1.0, 3.5]).kind, SnapKind::BackgroundMid);
    s.backgrounds.set(vec![layer.clone()]);
    s.view = ViewPlane::Plan(2);
    assert_ne!(hit(&s, &mut cache, [3.0, 1.0, 7.0]).kind, SnapKind::BackgroundMid);
    // Shown in every plan: snapped at that plan's level.
    let mut all = layer;
    all.placement.plane = BgPlane::Plan { z: 3.5, all_plans: true };
    s.backgrounds.set(vec![all]);
    let h = hit(&s, &mut cache, [3.0, 1.0, 7.0]);
    assert_eq!(h.kind, SnapKind::BackgroundMid);
    assert!(close(h.point[2], 7.0));
}

#[test]
fn tracing_a_frame_over_the_background() {
    let (mut s, rect) = plan_state();
    let (layer, _) = BackgroundLayer::from_import("Plan", "", plan_drawing(), BgPlane::Plan { z: 3.5, all_plans: false });
    s.backgrounds.set(vec![layer]);
    s.tool = crate::state::Tool::DrawFrame;
    let mut cache = SnapCache::default();
    for p in [[1.0, 1.0, 3.5], [5.0, 1.0, 3.5]] {
        let h = locate(&s, &mut cache, rect, s.camera.project(rect, p), false).unwrap();
        assert_eq!(h.kind, SnapKind::BackgroundEnd);
        crate::drawing::place_point(&mut s, h.point);
    }
    assert_eq!(s.model.frames.len(), 1);
    let id = s.model.frames.ids().next().unwrap();
    let (a, b) = s.model.frame_endpoints(id);
    assert!(close(a[0], 1.0) && close(b[0], 5.0) && close(a[2], 3.5));
}

#[test]
fn workspace_round_trip() {
    let (mut s, _) = plan_state();
    // A model without background layers or dimensions writes its file as before.
    let before = s.session.to_document_string().unwrap();
    s.sync_workspace();
    assert_eq!(s.session.to_document_string().unwrap(), before);
    assert!(!before.contains("workspace"));

    let j = s.model.add_joint([0.0, 0.0, 3.5]);
    s.model_rev += 1;
    let (mut layer, _) = BackgroundLayer::from_import("Ground floor", "/plans/gf.dxf", plan_drawing(), BgPlane::Plan { z: 3.5, all_plans: true });
    layer.placement.rotation = 15.0;
    layer.layers[0].color = Some([1, 2, 3]);
    s.backgrounds.set(vec![layer]);
    s.dimensions.push(Dimension::Linear { a: DimPoint::Joint(j), b: DimPoint::At([6.0, 0.0, 3.5]), along: Along::X, offset: 1.25, normal: [0.0, 0.0, 1.0] });
    s.dimensions.push(Dimension::Level { point: DimPoint::Joint(j) });
    s.sync_workspace();
    assert!(s.dirty, "a new background layer is an unsaved change");
    let text = s.session.to_document_string().unwrap();
    assert!(text.contains("\"backgrounds\"") && text.contains("\"dimensions\"") && text.contains("Ground floor"));

    let session = keystone_session::Session::from_document_str(&text).unwrap();
    let mut t = State::with_session(session);
    t.load_workspace();
    assert_eq!(t.backgrounds.layers(), s.backgrounds.layers());
    assert_eq!(t.backgrounds.prepared(0), s.backgrounds.prepared(0));
    assert_eq!(t.dimensions.items(), s.dimensions.items());
    t.sync_workspace();
    assert!(!t.dirty, "loading is not a change");
    assert_eq!(t.session.to_document_string().unwrap(), text, "saving again writes the same text");
    // Removing them again removes the workspace section.
    t.backgrounds.set(Vec::new());
    t.dimensions.set(Vec::new());
    t.sync_workspace();
    assert!(t.session.workspace.is_none());
}
