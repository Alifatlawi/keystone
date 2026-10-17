use super::*;

fn state() -> State {
    let mut m = templates::space_frame(2, 6.0, 1, 5.0, 1, 3.5);
    let mut wing = GridDef::cartesian("Wing", &[0.0, 4.0], &[0.0, 5.0], &[]);
    wing.origin = [12.0, 0.0, 0.0];
    wing.rotation = 30.0;
    let ring = GridDef::cylindrical("Ring", &[3.0], &[0.0, 90.0, 180.0, 270.0], &[0.0]);
    m.grid.systems = vec![wing, ring];
    State::new(m)
}

fn has(pts: &[[f64; 3]], p: [f64; 3]) -> bool {
    pts.iter().any(|q| (0..3).all(|k| (q[k] - p[k]).abs() < 1e-9))
}

#[test]
fn snapping_to_rotated_and_cylindrical_intersections() {
    let mut s = state();
    let wing = s.model.grid.systems[0].clone();
    // Plan at Z = 3.5: global points, the wing (no Z lines: every plan),
    // not the ring (its only level is Z = 0).
    s.view = ViewPlane::Plan(1);
    let pts = grid_points(&s);
    assert!(has(&pts, [6.0, 5.0, 3.5]));
    let w = wing.to_global([4.0, 5.0, 3.5]);
    assert!(has(&pts, w), "rotated intersection {w:?}");
    assert!(!has(&pts, [3.0, 0.0, 0.0]));
    assert_eq!(pts.len(), 3 * 2 + 2 * 2);
    // Plan at Z = 0: the ring's points too.
    s.view = ViewPlane::Plan(0);
    let pts = grid_points(&s);
    assert!(has(&pts, [0.0, 3.0, 0.0]) && has(&pts, [-3.0, 0.0, 0.0]));
    // A hidden system is not snapped to.
    s.session.model.grid.systems[1].visible = false;
    assert!(!has(&grid_points(&s), [0.0, 3.0, 0.0]));
    // Elevation along the wing's X line B: only its points in that plane.
    s.view = ViewPlane::SystemLine { system: 1, axis: 0, line: 1 };
    let pts = grid_points(&s);
    assert!(!pts.is_empty());
    let pl = s.view.plane(&s.model.grid).unwrap();
    assert!(pts.iter().all(|p| pl.distance(*p).abs() < 1e-6));
}

#[test]
fn lines_bubbles_and_dimensions_of_the_view() {
    let mut s = state();
    s.view = ViewPlane::Plan(1);
    let vg = view_grid(&s);
    // Global 3 + 2, wing 2 + 2, the ring in every plan: 1 circle + 4 radial lines.
    assert_eq!(vg.lines.len(), 5 + 4 + 5);
    assert!(vg.lines.iter().any(|l| matches!(&l.label, LineLabel::OnCircle(t, _) if t == "A")));
    assert!(vg.dims.is_empty());
    s.session.model.grid.dimensions = true;
    s.session.model.grid.systems[0].dimensions = true;
    let vg = view_grid(&s);
    // Global X: chain + overall; Y: chain; wing X and Y chains.
    assert_eq!(vg.dims.len(), 2 + 1 + 2);
    assert_eq!(vg.dims[0].texts, ["6", "6"]);
    assert_eq!(vg.dims[1].texts, ["12"]);
    // Own labels and bubble ends of the global grid.
    let mut g = s.model.grid.global();
    g.lines[0][1].label = "B'".into();
    g.lines[0][1].bubble = BubbleEnd::Both;
    g.lines[1][0].visible = false;
    s.session.model.grid.set_global(&g);
    let vg = view_grid(&s);
    assert!(vg.lines.iter().any(|l| l.label == LineLabel::Bubble("B'".into(), BubbleEnd::Both)));
    // Global Y line 1 is hidden: only the wing's line 1 and the ring's radial line 1 remain.
    assert_eq!(vg.lines.iter().filter(|l| l.label == LineLabel::Bubble("1".into(), BubbleEnd::Start)).count(), 2);
    // Elevation XZ: X lines with top bubbles, Z lines as levels.
    s.view = ViewPlane::ElevationXZ(1);
    let vg = view_grid(&s);
    assert!(vg.lines.iter().any(|l| l.label == LineLabel::Top("B'".into())));
    assert_eq!(vg.lines.iter().filter(|l| matches!(l.label, LineLabel::Level(..))).count(), 2);
    // Elevation along the wing's line B (rotated): its Y lines cross it.
    s.view = ViewPlane::SystemLine { system: 1, axis: 0, line: 1 };
    let vg = view_grid(&s);
    assert_eq!(vg.lines.iter().filter(|l| matches!(l.label, LineLabel::Top(_))).count(), 2);
}

/// A roof grid inclined 20° (X′ rising: −20° about Y′) at the eaves (0, 0, 3.5).
fn inclined() -> (State, GridDef) {
    let m = templates::space_frame(2, 6.0, 1, 5.0, 1, 3.5);
    let mut roof = GridDef::cartesian("Roof", &[0.0, 4.0, 8.0], &[0.0, 5.0], &[0.0, 2.0]);
    roof.origin = [0.0, 0.0, 3.5];
    roof.tilt = [-20.0, 0.0];
    let mut s = State::new(m);
    s.session.model.grid.systems = vec![roof.clone()];
    (s, roof)
}

fn in_plane(vg: &ViewGrid, pl: &keystone_core::GridPlane) -> bool {
    vg.lines.iter().all(|l| l.pts.iter().all(|p| pl.distance(*p).abs() < 1e-9))
}

/// Every consumer of an inclined grid: its levels and elevations as views
/// (lines in the plane, the camera along the normal), snapping in them,
/// global plans without it, 3D on its lowest level, quick draw on its
/// level and along its lines, typed points and the cursor in its axes.
#[test]
fn inclined_grid_views_snapping_and_quick_draw() {
    let (mut s, d) = inclined();
    let (s20, c20) = 20f64.to_radians().sin_cos();
    // X′ rises at 20°: (cos 20, 0, sin 20); Z′ = (−sin 20, 0, cos 20).
    assert!(keystone_core::distance(d.x_dir(), [c20, 0.0, s20]) < 1e-12 && keystone_core::distance(d.z_dir(), [-s20, 0.0, c20]) < 1e-12);
    // 3D: on its lowest level (local z = 0): its 3 + 2 lines in that plane.
    s.view = ViewPlane::ThreeD;
    let level0 = d.line_plane(2, 0).unwrap();
    let vg = view_grid(&s);
    let on0 = vg.lines.iter().filter(|l| l.pts.iter().all(|p| level0.distance(*p).abs() < 1e-9)).count();
    assert!(on0 >= 5, "{on0}");
    // A global plan shows no inclined line (none lies in the plan).
    s.view = ViewPlane::Plan(1);
    let vg = view_grid(&s);
    assert!(vg.lines.iter().all(|l| l.pts.iter().all(|p| (p[2] - 3.5).abs() < 1e-9)));
    // Its upper level as a view: only its own lines, all in the plane; the
    // camera looks along the normal; snap points lie in the plane.
    s.view = ViewPlane::SystemLine { system: 1, axis: 2, line: 1 };
    let pl = s.view.plane(&s.model.grid).unwrap();
    let vg = view_grid(&s);
    assert_eq!(vg.lines.len(), 5);
    assert!(in_plane(&vg, &pl));
    let (yaw, pitch) = s.view.camera_angles(&s.model.grid).unwrap();
    s.camera.set_view(yaw, pitch);
    let eye = s.camera.basis().toward_eye;
    assert!((eye.x - pl.normal[0]).abs() < 1e-9 && (eye.y - pl.normal[1]).abs() < 1e-9 && (eye.z - pl.normal[2]).abs() < 1e-9, "{eye:?} vs {:?}", pl.normal);
    let pts = grid_points(&s);
    assert_eq!(pts.len(), 6);
    assert!(pts.iter().all(|p| pl.distance(*p).abs() < 1e-9));
    assert!(s.view.title(&s.model, &s.units()).starts_with("Inclined plane"));
    // Quick draw on that level: the cell between X′ 4…8 and Y′ 0…5.
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    s.camera.fit(rect, &[d.to_global([0.0, 0.0, 2.0]), d.to_global([8.0, 5.0, 2.0])]);
    s.quick.kind = QuickKind::Areas;
    let h = s.camera.project(rect, d.to_global([6.0, 2.0, 2.0]));
    let Ok(super::quick_draw::QuickTarget::Cell(c)) = super::quick_draw::target(&s, rect, h) else { panic!() };
    assert!(keystone_core::distance(c[0], d.to_global([4.0, 0.0, 2.0])) < 1e-6 && keystone_core::distance(c[2], d.to_global([8.0, 5.0, 2.0])) < 1e-6, "{c:?}");
    // The elevation along X′ line B: lines crossing it run along Z′.
    s.view = ViewPlane::SystemLine { system: 1, axis: 0, line: 1 };
    let pl = s.view.plane(&s.model.grid).unwrap();
    let vg = view_grid(&s);
    assert!(!vg.lines.is_empty() && in_plane(&vg, &pl));
    let vertical = vg.lines.iter().find(|l| matches!(l.label, LineLabel::Top(_))).unwrap();
    let (a, b) = (vertical.pts[0], vertical.pts[1]);
    let along = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let n = (along[0] * along[0] + along[1] * along[1] + along[2] * along[2]).sqrt();
    assert!(keystone_core::distance(along.map(|x| x / n), d.z_dir()) < 1e-9);
    // Typed points and the cursor in the roof's axes.
    s.aids.csys = 1;
    let p = crate::drawing::parse_point(&s, "4, 5, 0").unwrap();
    assert!(keystone_core::distance(p, d.to_global([4.0, 5.0, 0.0])) < 1e-9);
    let t = crate::layout::status_bar::cursor_text_in(Some(d.to_global([4.0, 5.0, 2.0])), &s.units(), s.model.grid.csys(1).as_ref());
    assert_eq!(t, "X 4  Y 5  Z 2 m");
    // A named coordinate system in the status bar and for typed points.
    s.session.model.grid.coordinate_systems.push(keystone_core::CoordSystem::new("S", [1.0, 0.0, 0.0], [90.0, 0.0, 0.0]));
    s.aids.csys = 2;
    let p = crate::drawing::parse_point(&s, "2, 0, 0").unwrap();
    assert!(keystone_core::distance(p, [1.0, 2.0, 0.0]) < 1e-9, "{p:?}");
}
