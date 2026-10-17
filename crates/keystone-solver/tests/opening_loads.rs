//! Opening loads (`Model::opening_loads`): a pressure over an opening carried
//! to the mesh nodes along its edges.
//!
//! Checks: Σ reactions = q·A_opening for both distributions and every mesh
//! size, the resultant acts at the opening's centroid for a rectangle
//! (symmetric trapezoids and triangles), loads per projected area on a
//! sloping slab, local 3 on a wall, and the warning for an opening that cuts
//! no area. The split between the edges (trapezoids q·b/2 high on the long
//! sides, triangles on the short ones; 3.75 / 1.25 kN for 2 × 1 m at 5 kPa) is
//! checked by hand in `keystone_core::loads::opening`.

use keystone_core::loads::{OpeningDistribution, OpeningLoad};
use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

fn static_of(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not a static case"),
    }
}

fn polygon(m: &mut Model, pts: &[[f64; 3]]) -> Vec<JointId> {
    let tol = m.merge_tolerance();
    pts.iter().map(|&p| m.joint_at_or_add(p, tol)).collect()
}

/// A 6 × 4 m slab (meshed at `size`) on four pinned corners with a 2 × 1 m
/// opening at x 2…4, y 1.5…2.5 (centroid (3, 2)), and a pattern HATCH.
fn slab(size: f64, z: impl Fn(f64) -> f64) -> (Model, OpeningId, PatternId, CaseId) {
    let mut m = Model::new("opening load");
    let mat = m.materials.insert(Material::concrete("C30", 30e9));
    let sec = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    let p = |x: f64, y: f64| [x, y, z(x)];
    let js = polygon(&mut m, &[p(0.0, 0.0), p(6.0, 0.0), p(6.0, 4.0), p(0.0, 4.0)]);
    for &j in &js {
        m.joints[j].restraint = [true, true, true, false, false, false];
    }
    let a = m.add_area(js, sec);
    m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size }));
    let o = polygon(&mut m, &[p(2.0, 1.5), p(4.0, 1.5), p(4.0, 2.5), p(2.0, 2.5)]);
    let o = m.add_opening(o);
    let (pat, case) = m.add_pattern_with_case("HATCH", PatternType::Dead, 0.0);
    (m, o, pat, case)
}

fn load(pattern: PatternId, opening: OpeningId, value: f64) -> OpeningLoad {
    OpeningLoad { pattern, opening, direction: LoadDirection::Gravity, value, projected: false, distribution: OpeningDistribution::Tributary }
}

#[test]
fn the_reactions_carry_q_times_the_opening_area_at_its_centroid() {
    for size in [0.5, 0.25, 0.3] {
        for distribution in OpeningDistribution::ALL {
            let (mut m, o, p, case) = slab(size, |_| 0.0);
            m.opening_loads.push(OpeningLoad { distribution, ..load(p, o, 5e3) });
            let r = analyze(&m).expect("analysis");
            let s = static_of(&r, case);
            // q·A = 5 kPa · 2 m² = 10 kN upward reaction.
            assert!((s.base_reaction[2] - 10e3).abs() < 1e-9 * 10e3, "size {size} {distribution:?}: {:?}", s.base_reaction);
            // Moment of the reactions about the origin: (3, 2, 0) × (0, 0, 10 kN).
            assert!((s.base_reaction[3] - 20e3).abs() < 1e-6 * 20e3, "size {size} {distribution:?}: {:?}", s.base_reaction);
            assert!((s.base_reaction[4] + 30e3).abs() < 1e-6 * 30e3, "size {size} {distribution:?}: {:?}", s.base_reaction);
            assert!(r.warnings.iter().all(|w| !w.text.contains("opening")), "{:?}", r.warnings);
        }
    }
}

#[test]
fn projected_and_local_loads_and_an_opening_off_the_slab() {
    // A slab sloping 3:4 along X (cos α = 0.8): 5 kPa per projected area on
    // a 2 × 1 m (plan) opening whose true area is 2.5 m² gives 5·2.5·0.8 = 10 kN.
    let (mut m, o, p, case) = slab(0.5, |x| 0.75 * x);
    m.opening_loads.push(OpeningLoad { projected: true, ..load(p, o, 5e3) });
    let r = analyze(&m).expect("analysis");
    assert!((static_of(&r, case).base_reaction[2] - 10e3).abs() < 1e-6 * 10e3);
    // Per true area: 5 · 2.5 = 12.5 kN.
    m.opening_loads[0].projected = false;
    let r = analyze(&m).expect("analysis");
    assert!((static_of(&r, case).base_reaction[2] - 12.5e3).abs() < 1e-6 * 12.5e3);
    // Local 3 (the opening's corners counter-clockwise seen from above: up):
    // the reactions push down by 10 kN on the flat slab.
    let (mut m, o, p, case) = slab(0.5, |_| 0.0);
    m.opening_loads.push(OpeningLoad { direction: LoadDirection::Local3, ..load(p, o, 5e3) });
    let r = analyze(&m).expect("analysis");
    assert!((static_of(&r, case).base_reaction[2] + 10e3).abs() < 1e-9 * 10e3);
    // An opening outside the slab: ignored with a warning.
    let off = polygon(&mut m, &[[10.0, 0.0, 0.0], [11.0, 0.0, 0.0], [11.0, 1.0, 0.0]]);
    let off = m.add_opening(off);
    m.opening_loads.push(load(p, off, 5e3));
    let r = analyze(&m).expect("analysis");
    assert!(r.warnings.iter().any(|w| w.text.contains("cuts no area")), "{:?}", r.warnings);
}
