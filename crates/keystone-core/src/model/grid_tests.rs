use super::*;
use crate::model::Model;

fn close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

fn close3(a: [f64; 3], b: [f64; 3]) -> bool {
    close(&a, &b)
}

#[test]
fn pattern_spacing_mode() {
    let v = parse_pattern("0, 4*6, 7.5", PatternMode::Spacing).unwrap();
    assert!(close(&v, &[0.0, 6.0, 12.0, 18.0, 24.0, 31.5]), "{v:?}");
    // Spaces as separators, spaces around '*', 'x' and '×' as the operator.
    let v = parse_pattern("-3 2 * 5  2x4 1×2.5", PatternMode::Spacing).unwrap();
    assert!(close(&v, &[-3.0, 2.0, 7.0, 11.0, 15.0, 17.5]), "{v:?}");
    // Starting with n*s starts at 0.
    assert!(close(&parse_pattern("3*6", PatternMode::Spacing).unwrap(), &[0.0, 6.0, 12.0, 18.0]));
    assert!(parse_pattern("  ", PatternMode::Spacing).unwrap().is_empty());
    assert_eq!(parse_pattern("5", PatternMode::Spacing).unwrap(), vec![5.0]);
}

#[test]
fn pattern_ordinate_mode() {
    let v = parse_pattern("0, 4*6, 31.5", PatternMode::Ordinates).unwrap();
    assert!(close(&v, &[0.0, 6.0, 12.0, 18.0, 24.0, 31.5]));
    let v = parse_pattern("0 6 12; 20", PatternMode::Ordinates).unwrap();
    assert!(close(&v, &[0.0, 6.0, 12.0, 20.0]));
}

#[test]
fn pattern_errors_say_what_is_wrong() {
    let e = parse_pattern("0, 4*6, 7.5", PatternMode::Ordinates).unwrap_err();
    assert!(e.contains("Item 3") && e.contains("must increase") && e.contains("24") && e.contains("Spacing"), "{e}");
    let e = parse_pattern("0, 6, -2", PatternMode::Spacing).unwrap_err();
    assert!(e.contains("Item 3") && e.contains("greater than zero"), "{e}");
    let e = parse_pattern("0, a*6", PatternMode::Spacing).unwrap_err();
    assert!(e.contains("Item 2") && e.contains("whole number"), "{e}");
    let e = parse_pattern("0, 2.5*6", PatternMode::Spacing).unwrap_err();
    assert!(e.contains("whole number"), "{e}");
    let e = parse_pattern("0, 0*6", PatternMode::Spacing).unwrap_err();
    assert!(e.contains("between 1 and"), "{e}");
    let e = parse_pattern("0, 3*-6", PatternMode::Spacing).unwrap_err();
    assert!(e.contains("spacing must be greater than zero"), "{e}");
    let e = parse_pattern("0, six", PatternMode::Spacing).unwrap_err();
    assert!(e.contains("'six' is not a number"), "{e}");
}

#[test]
fn pattern_round_trip_both_modes() {
    let f = |v: f64| crate::units::fmt_sig(v, 6);
    let ords = [0.0, 6.0, 12.0, 18.0, 24.0, 31.5, 36.0];
    let s = format_pattern(&ords, PatternMode::Spacing, f);
    assert_eq!(s, "0, 4*6, 7.5, 4.5");
    assert!(close(&parse_pattern(&s, PatternMode::Spacing).unwrap(), &ords));
    let o = format_pattern(&ords, PatternMode::Ordinates, f);
    assert_eq!(o, "0, 4*6, 31.5, 36");
    assert!(close(&parse_pattern(&o, PatternMode::Ordinates).unwrap(), &ords));
    assert_eq!(format_pattern(&[], PatternMode::Spacing, f), "");
    assert_eq!(format_pattern(&[2.0], PatternMode::Ordinates, f), "2");
}

#[test]
fn pattern_in_display_units() {
    // Values are read in the units typed; the caller converts (mm → m).
    let u = crate::units::UnitSystem::KN_MM_C;
    let v: Vec<f64> = parse_pattern("0, 2*6000, 7500", PatternMode::Spacing)
        .unwrap()
        .into_iter()
        .map(|x| u.from_display(crate::units::Quantity::Length, x))
        .collect();
    assert!(close(&v, &[0.0, 6.0, 12.0, 19.5]), "{v:?}");
}

#[test]
fn bays_from_zero() {
    assert!(close(&parse_bays("3*6, 7.5").unwrap(), &[0.0, 6.0, 12.0, 18.0, 25.5]));
    assert!(close(&parse_bays("6 6 7.5").unwrap(), &[0.0, 6.0, 12.0, 19.5]));
    assert!(parse_bays("").unwrap_err().contains("at least one bay"));
    assert!(parse_bays("6, 0").unwrap_err().contains("wider than zero"));
    let f = |v: f64| crate::units::fmt_sig(v, 6);
    assert_eq!(format_bays(&[0.0, 6.0, 12.0, 18.0, 25.5], f), "3*6, 7.5");
}

#[test]
fn labels_auto_and_own() {
    assert_eq!((0..3).map(|k| auto_label(0, k)).collect::<Vec<_>>(), ["A", "B", "C"]);
    assert_eq!(auto_label(0, 26), "AA");
    assert_eq!(auto_label(1, 0), "1");
    assert_eq!(auto_label(2, 1), "Z2");
    let mut g = GridSystem::new(vec![0.0, 6.0, 12.0], vec![0.0, 5.0], vec![0.0, 3.5]);
    let mut d = g.global();
    assert_eq!(d.lines[0].iter().map(|l| l.label.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
    d.lines[0][1].label = "B'".into();
    d.lines[1][0].visible = false;
    d.lines[1][1].bubble = BubbleEnd::Both;
    g.set_global(&d);
    assert_eq!(g.styles.len(), 3);
    assert_eq!(g.label(0, 1), "B'");
    assert!(g.has_own_label(0, 1) && !g.has_own_label(0, 0));
    assert_eq!(g.global(), d);
    // Saved and read back.
    let json = serde_json::to_string(&g).unwrap();
    let back: GridSystem = serde_json::from_str(&json).unwrap();
    assert_eq!(back, g);
    assert_eq!(back.global(), d);
    // Inserting a line keeps the own label with its line; automatic labels renumber.
    let mut d2 = back.global();
    d2.lines[0].insert(1, GridLine::new(3.0, "B"));
    d2.lines[0][3].label = "D".into();
    let mut g2 = back.clone();
    g2.set_global(&d2);
    assert_eq!((0..4).map(|k| g2.label(0, k)).collect::<Vec<_>>(), ["A", "B", "B'", "D"]);
    // Only the own label is stored (B and D are automatic in their new places).
    assert_eq!(g2.styles.iter().filter(|s| s.axis == 0).count(), 1);
}

#[test]
fn old_grid_written_in_old_form() {
    let old = r#"{"x":[0.0,6.0],"y":[0.0,5.0],"z":[0.0,3.5]}"#;
    let g: GridSystem = serde_json::from_str(old).unwrap();
    assert_eq!(serde_json::to_string(&g).unwrap(), old);
    // Through the global grid system and back: still the old form.
    let mut g2 = g.clone();
    g2.set_all(&g.all());
    assert_eq!(serde_json::to_string(&g2).unwrap(), old);
}

#[test]
fn rotated_grid_points_and_planes() {
    let mut d = GridDef::cartesian("Wing", &[0.0, 6.0], &[0.0, 5.0], &[]);
    d.origin = [10.0, 2.0, 0.0];
    d.rotation = 30.0;
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let pts = d.points();
    assert_eq!(pts.len(), 4);
    // Local (6, 5) → global origin + 6·(c, s) + 5·(-s, c).
    let want = [10.0 + 6.0 * c - 5.0 * s, 2.0 + 6.0 * s + 5.0 * c, 0.0];
    assert!(pts.iter().any(|p| close3(*p, want)), "{pts:?}");
    assert!(close3(d.to_grid(want), [6.0, 5.0, 0.0]));
    assert!(close3(d.to_global([6.0, 5.0, 0.0]), want));
    // Line B (x = 6) is the vertical plane through that point, normal along local X.
    let pl = d.line_plane(0, 1).unwrap();
    assert!(pl.distance(want).abs() < 1e-9);
    assert!(pl.distance([10.0, 2.0, 0.0]).abs() > 5.9);
    assert!(pl.axis_aligned().is_none());
    // Line 2 (y = 5) plane contains the point too.
    assert!(d.line_plane(1, 1).unwrap().distance(want).abs() < 1e-9);
    // Plan lines are rotated segments through the points.
    let lines = d.plan_lines(0.0, 1.0);
    assert_eq!(lines.len(), 4);
    let LineShape::Segment(a, b) = lines[1].shape else { panic!() };
    let dir = [b[0] - a[0], b[1] - a[1]];
    let len = dir[0].hypot(dir[1]);
    assert!((dir[0] / len + s).abs() < 1e-9 && (dir[1] / len - c).abs() < 1e-9);
    // All visible systems snap: global grid points plus the wing.
    let mut g = GridSystem::new(vec![0.0, 6.0], vec![0.0], vec![0.0]);
    g.systems.push(d.clone());
    assert_eq!(g.snap_points().len(), 2 + 4);
    g.systems[0].visible = false;
    assert_eq!(g.snap_points().len(), 2);
}

#[test]
fn unrotated_system_planes_are_axis_aligned() {
    let mut d = GridDef::cartesian("Offset", &[0.0, 4.0], &[0.0, 3.0], &[0.0, 3.0]);
    d.origin = [100.0, 50.0, 1.0];
    assert_eq!(d.line_plane(0, 1).unwrap().axis_aligned(), Some((0, 104.0)));
    let (axis, v) = d.line_plane(1, 1).unwrap().axis_aligned().unwrap();
    assert_eq!(axis, 1);
    assert!((v - 53.0).abs() < 1e-12);
    assert_eq!(d.line_plane(2, 1).unwrap().axis_aligned(), Some((2, 4.0)));
    assert_eq!(d.levels(), vec![1.0, 4.0]);
}

#[test]
fn cylindrical_grid_points() {
    let angles: Vec<f64> = (0..12).map(|k| k as f64 * 30.0).collect();
    let mut d = GridDef::cylindrical("Tower", &[0.0, 5.0, 10.0], &angles, &[0.0, 4.0]);
    d.origin = [20.0, 20.0, 0.0];
    d.rotation = 15.0;
    let pts = d.points();
    // Centre once per level, 2 circles × 12 angles per level.
    assert_eq!(pts.len(), 2 * (1 + 2 * 12));
    let t = (30.0f64 + 15.0).to_radians();
    let want = [20.0 + 10.0 * t.cos(), 20.0 + 10.0 * t.sin(), 4.0];
    assert!(pts.iter().any(|p| close3(*p, want)));
    let g = d.to_grid(want);
    assert!(close3(g, [10.0, 30.0, 4.0]), "{g:?}");
    // 0, 30 … 330 goes round: full circles; radial lines from the centre.
    let lines = d.plan_lines(0.0, 2.0);
    let circles: Vec<_> = lines.iter().filter(|l| l.axis == 0).collect();
    assert_eq!(circles.len(), 2);
    assert!(circles.iter().all(|l| l.shape.is_full_circle()));
    let radial = lines.iter().find(|l| l.axis == 1 && l.index == 3).unwrap();
    let (b, a) = radial.shape.ends();
    assert!(close3(a, [20.0, 20.0, 0.0]));
    let t = (90.0f64 + 15.0).to_radians();
    assert!(close3(b, [20.0 + 12.0 * t.cos(), 20.0 + 12.0 * t.sin(), 0.0]));
    // A quarter: arcs from 0° to 90°, no full circle.
    let q = GridDef::cylindrical("Quarter", &[5.0, 10.0], &[0.0, 45.0, 90.0], &[]);
    let lines = q.plan_lines(0.0, 1.0);
    let arc = lines.iter().find(|l| l.axis == 0).unwrap();
    assert!(!arc.shape.is_full_circle());
    let (s, e) = arc.shape.ends();
    assert!(close3(s, [5.0, 0.0, 0.0]) && close3(e, [0.0, 5.0, 0.0]));
    // Radial line plane: vertical, through the centre, along the angle.
    let pl = q.line_plane(1, 1).unwrap();
    assert!(pl.distance([3.0, 3.0, 7.0]).abs() < 1e-9);
    assert!(q.line_plane(0, 0).is_none());
}

#[test]
fn validation_messages() {
    let mut d = GridDef::cartesian("G", &[0.0, 6.0], &[0.0], &[]);
    assert!(d.validate().is_ok());
    d.lines[0][1].label = "A".into();
    assert!(d.validate().unwrap_err().contains("label A is used by two X lines"));
    d.lines[0][1].label = "B".into();
    d.lines[0][1].ordinate = 0.0;
    assert!(d.validate().unwrap_err().contains("X lines A and B are at the same position"));
    let c = GridDef::cylindrical("C", &[-1.0], &[0.0], &[]);
    assert!(c.validate().unwrap_err().contains("radii"));
    let c = GridDef::cylindrical("C", &[1.0], &[0.0, 360.0], &[]);
    assert!(c.validate().unwrap_err().contains("360"));
}

#[test]
fn glue_moves_joints_on_moved_lines() {
    let mut m = Model::new("glue");
    m.grid = GridSystem::new(vec![0.0, 6.0, 12.0], vec![0.0, 5.0], vec![0.0, 3.0]);
    let on_b = m.add_joint([6.0, 5.0, 3.0]);
    let on_b_low = m.add_joint([6.0, 0.0, 0.0]);
    let on_c = m.add_joint([12.0, 0.0, 0.0]);
    let off = m.add_joint([7.0, 2.0, 0.0]);
    let def = m.grid.global();
    // B moves to 7, C to 13 (both at once: from the old positions).
    let moves = [vec![(6.0, 7.0), (12.0, 13.0)], vec![], vec![]];
    let n = glue_joints(&mut m, &def, &moves);
    assert_eq!(n, 3);
    assert_eq!(m.joints[on_b].position, [7.0, 5.0, 3.0]);
    assert_eq!(m.joints[on_b_low].position, [7.0, 0.0, 0.0]);
    assert_eq!(m.joints[on_c].position, [13.0, 0.0, 0.0]);
    assert_eq!(m.joints[off].position, [7.0, 2.0, 0.0]);
}

#[test]
fn glue_in_rotated_and_cylindrical_systems() {
    let mut d = GridDef::cartesian("Wing", &[0.0, 6.0], &[0.0, 5.0], &[]);
    d.origin = [10.0, 0.0, 0.0];
    d.rotation = 90.0;
    let p = d.to_global([6.0, 5.0, 2.0]);
    let moved = d.glued_position(&[vec![(6.0, 8.0)], vec![], vec![]], p, 1e-6).unwrap();
    assert!(close3(moved, d.to_global([8.0, 5.0, 2.0])));
    assert!(d.glued_position(&[vec![(0.0, 1.0)], vec![], vec![]], p, 1e-6).is_none());
    // Cylindrical: a radius change moves joints radially, an angle change rotates them.
    let c = GridDef::cylindrical("Ring", &[5.0, 10.0], &[0.0, 90.0], &[]);
    let q = c.to_global([10.0, 90.0, 0.0]);
    let r = c.glued_position(&[vec![(10.0, 12.0)], vec![], vec![]], q, 1e-6).unwrap();
    assert!(close3(r, [0.0, 12.0, 0.0]), "{r:?}");
    let a = c.glued_position(&[vec![], vec![(90.0, 60.0)], vec![]], q, 1e-6).unwrap();
    let t = 60f64.to_radians();
    assert!(close3(a, [10.0 * t.cos(), 10.0 * t.sin(), 0.0]), "{a:?}");
    // The centre has no angle: it does not follow angle lines.
    assert!(c.glued_position(&[vec![], vec![(0.0, 30.0)], vec![]], [0.0, 0.0, 0.0], 1e-6).is_none());
}

#[test]
fn systems_round_trip_through_all() {
    let mut g = GridSystem::new(vec![0.0, 6.0], vec![0.0, 5.0], vec![0.0, 3.5]);
    let mut wing = GridDef::cartesian("Wing", &[0.0, 4.0], &[0.0, 3.0], &[0.0, 3.5]);
    wing.rotation = 30.0;
    wing.origin = [12.0, 0.0, 0.0];
    wing.dimensions = true;
    let ring = GridDef::cylindrical("Ring", &[5.0], &[0.0, 45.0], &[]);
    let mut all = g.all();
    all.push(wing.clone());
    all.push(ring.clone());
    g.set_all(&all);
    assert_eq!(g.names(), ["Global", "Wing", "Ring"]);
    assert_eq!(g.get(1), Some(wing));
    let json = serde_json::to_string_pretty(&g).unwrap();
    let back: GridSystem = serde_json::from_str(&json).unwrap();
    assert_eq!(back, g);
    assert_eq!(back.all(), g.all());
}

/// An inclined grid: not turned about Z, then 30° about Y′ (right-hand
/// rule: X′ dips below the horizontal). By hand X′ = (cos 30, 0, −sin 30),
/// Y′ = Y, Z′ = (sin 30, 0, cos 30); the local point (2, 0, 1) at origin
/// (1, 2, 3) is (1 + 2 cos 30 + sin 30, 2, 3 − 2 sin 30 + cos 30).
#[test]
fn inclined_grid_axes_points_planes_and_glue() {
    let (s, c) = 30f64.to_radians().sin_cos();
    let mut d = GridDef::cartesian("Roof", &[0.0, 2.0, 4.0], &[0.0, 3.0], &[0.0, 1.0]);
    d.origin = [1.0, 2.0, 3.0];
    d.tilt = [30.0, 0.0];
    assert!(d.is_inclined());
    assert!(close3(d.x_dir(), [c, 0.0, -s]) && close3(d.y_dir(), [0.0, 1.0, 0.0]) && close3(d.z_dir(), [s, 0.0, c]));
    let p = d.to_global([2.0, 0.0, 1.0]);
    assert!(close3(p, [1.0 + 2.0 * c + s, 2.0, 3.0 - 2.0 * s + c]), "{p:?}");
    assert!(close3(d.to_grid(p), [2.0, 0.0, 1.0]));
    // Level lines lie in the level plane (local z = 1), every intersection on a level.
    for l in d.level_lines(1.0, 0.5) {
        let (a, b) = l.shape.ends();
        assert!((d.to_grid(a)[2] - 1.0).abs() < 1e-9 && (d.to_grid(b)[2] - 1.0).abs() < 1e-9);
    }
    assert_eq!(d.points().len(), 3 * 2 * 2);
    assert!(d.points().iter().all(|q| { let g = d.to_grid(*q); g[2].abs() < 1e-9 || (g[2] - 1.0).abs() < 1e-9 }));
    // Planes: the level normal to Z′, the X lines' planes normal to X′ with Z′ as their second direction.
    let lv = d.line_plane(2, 1).unwrap();
    assert!(close3(lv.normal, d.z_dir()) && close3(lv.u, d.x_dir()) && lv.distance(p).abs() < 1e-9);
    let xp = d.line_plane(0, 1).unwrap();
    assert!(close3(xp.normal, d.x_dir()) && close3(xp.v(), d.z_dir()));
    assert!(xp.distance(d.to_global([2.0, 7.0, -4.0])).abs() < 1e-9);
    let yp = d.line_plane(1, 1).unwrap();
    assert!(close3(yp.v(), d.z_dir()) && yp.distance(d.to_global([9.0, 3.0, 5.0])).abs() < 1e-9);
    // A level grid's planes are unchanged (v = global Z in elevations).
    let level = GridDef::cartesian("L", &[0.0], &[0.0], &[0.0]);
    assert!(close3(level.line_plane(0, 0).unwrap().v(), [0.0, 0.0, 1.0]));
    // Glue: a joint on X line 2 moves with it along X′.
    let mut moves: LineMoves = Default::default();
    moves[0].push((2.0, 2.5));
    let q = d.glued_position(&moves, d.to_global([2.0, 3.0, 1.0]), 1e-6).unwrap();
    assert!(close3(q, d.to_global([2.5, 3.0, 1.0])));
    // As a load system its axes are the same.
    assert!(close3(d.user_axes().axes[2], d.z_dir()));
    // Only Cartesian grids incline, and not with a storey range.
    assert!(d.validate().is_ok());
    let mut cyl = GridDef::cylindrical("C", &[1.0], &[0.0], &[]);
    cyl.tilt = [10.0, 0.0];
    assert!(cyl.validate().unwrap_err().contains("cylindrical"));
    d.storeys = Some(StoreyRange { bottom: "1".into(), top: "2".into() });
    assert!(d.validate().unwrap_err().contains("storey"));
    // Written only when inclined.
    let json = serde_json::to_string(&level).unwrap();
    assert!(!json.contains("tilt"));
}

/// A coordinate system serves the status bar and typed points as a grid
/// system without lines, with the same axes.
#[test]
fn coordinate_systems_as_cursor_systems() {
    let mut g = GridSystem::new(vec![0.0], vec![0.0], vec![0.0]);
    g.systems.push(GridDef::cartesian("Wing", &[0.0], &[0.0], &[]));
    g.coordinate_systems.push(crate::model::CoordSystem::new("S", [1.0, 0.0, 0.0], [30.0, 0.0, 20.0]));
    assert_eq!(g.csys_names(), ["Global", "Wing", "S"]);
    let d = g.csys(2).unwrap();
    let want = crate::model::system_rotation([30.0, 0.0, 20.0]);
    for k in 0..3 {
        assert!(close3(d.axes()[k], want[k]));
    }
    assert!(close3(d.to_global([1.0, 0.0, 0.0]), [1.0 + want[0][0], want[0][1], want[0][2]]));
    assert_eq!(g.csys(1).unwrap().name, "Wing");
    assert!(g.csys(3).is_none());
}
