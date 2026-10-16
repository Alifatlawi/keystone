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
