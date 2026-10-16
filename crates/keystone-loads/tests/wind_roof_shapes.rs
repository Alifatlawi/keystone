//! EN 1991-1-4 hipped roofs (7.2.6) and friction (7.5), parapet net
//! pressures (7.4.1), and the refusals for roof shapes without rules.
//!
//! Published check: C. Sachpazis, "Wind loading to EN 1991-1-4 for a hipped
//! roof example" (Tedds, 2014): 32 × 10 m, eaves 15 m, h = 16.82 m, α0 =
//! α90 = 20°, e = 32 m for wind on the long side. Zone cpe,10 (Table 7.5
//! at 20°): F −0.77, G −0.70, H −0.27, I −0.47, J −0.90, K −0.97, L −1.40,
//! M −0.67, N −0.27. Zone areas (true): F 43.59, G 54.49, H 45.59, I 80.32,
//! J 23.16, K 40.18, L 28.61, M 24.60 m².

use keystone_core::wind::*;
use keystone_core::*;
use keystone_loads::wind::{self, Direction};

/// A hipped building 32 × 10 m (ridge along X), eaves at 15 m, ridge at
/// `zr`, hip ends with the same pitch; four corner columns.
fn hipped(zr: f64) -> (Model, Vec<AreaId>) {
    let (lx, ly, ze) = (32.0, 10.0, 15.0);
    let run = 5.0;
    let mut m = Model::new("hip");
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 0.4, thickness: 0.02 }));
    let shell = m.shell_sections.insert(ShellSection::new("ROOF", steel, ShellKind::Shell, 0.01));
    let mut j = |p: [f64; 3]| m.joint_at_or_add(p, 1e-9);
    let (a, b, c, d) = (j([0.0, 0.0, ze]), j([lx, 0.0, ze]), j([lx, ly, ze]), j([0.0, ly, ze]));
    let (r0, r1) = (j([run, 5.0, zr]), j([lx - run, 5.0, zr]));
    let areas = vec![
        m.add_area(vec![a, b, r1, r0], shell),
        m.add_area(vec![c, d, r0, r1], shell),
        m.add_area(vec![d, a, r0], shell),
        m.add_area(vec![b, c, r1], shell),
    ];
    for p in [[0.0, 0.0], [lx, 0.0], [lx, ly], [0.0, ly]] {
        let top = m.joint_at_or_add([p[0], p[1], ze], 1e-9);
        let base = m.add_joint([p[0], p[1], 0.0]);
        m.joints[base].restraint = restraint::FIXED;
        m.add_frame(base, top, col);
    }
    (m, areas)
}

fn en_def(areas: &[AreaId], fit: ZoneFit) -> WindLoads {
    let mut def = WindLoads::new(WindCode::En1991_1_4(En1991Wind { torsion: false, ..Default::default() }));
    def.roofs = vec![WindRoof { name: "H".into(), areas: areas.to_vec(), ..Default::default() }];
    def.roof_options.fit = fit;
    def
}

#[test]
fn en_hipped_roof_zones_tedds_example() {
    let zr = 15.0 + 5.0 * 20f64.to_radians().tan();
    let (m, areas) = hipped(zr);
    let def = en_def(&areas, ZoneFit::Average);
    let out = wind::compute(&m, &def).unwrap();
    assert_eq!(out.roofs[0].geometry.shape, wind::Shape::Hip);
    // Wind along +Y: on the long side (θ = 0°); the negative-values variant.
    let k = out.patterns.iter().position(|p| p.roof.is_some_and(|r| r.direction == Direction::Y && r.sign > 0.0 && r.variant == 0 && r.internal == 1)).unwrap();
    let zones = &out.roofs[0].zones[k];
    let cos = 20f64.to_radians().cos();
    let area = |name: &str| zones.iter().filter(|z| z.name == name).map(|z| z.area()).sum::<f64>() / cos;
    let cp = |name: &str| zones.iter().find(|z| z.name == name).unwrap().cp;
    for (name, a, c) in [("F", 43.59, -0.77), ("G", 54.49, -0.70), ("H", 45.59, -0.27), ("I", 80.32, -0.47), ("J", 23.16, -0.90), ("K", 40.18, -0.97), ("L", 28.61, -1.40), ("M", 24.60, -0.67)] {
        assert!((area(name) - a).abs() < 0.01, "area {name}: {} vs {a}", area(name));
        assert!((cp(name) - c).abs() < 0.005, "cpe {name}: {} vs {c}", cp(name));
    }
    // The zones cover the roof exactly.
    let total: f64 = zones.iter().map(|z| z.area()).sum();
    assert!((total - 320.0).abs() < 1e-6, "{total}");
    // Wind along the ridge (θ = 90°): N on the main slopes beyond e/2 (e = min(10, 33.6) = 10 m).
    let k = out.patterns.iter().position(|p| p.roof.is_some_and(|r| r.direction == Direction::X && r.sign > 0.0 && r.variant == 0)).unwrap();
    let zones = &out.roofs[0].zones[k];
    let n: f64 = zones.iter().filter(|z| z.name == "N").map(|z| z.area()).sum();
    // Tedds: N 259.66 m² (true area).
    assert!((n / cos - 259.66).abs() < 0.01, "N {}", n / cos);
    assert!(zones.iter().all(|z| z.name != "K"));
    assert!((zones.iter().map(|z| z.area()).sum::<f64>() - 320.0).abs() < 1e-6);
    // The roof loads (area-weighted per slope) carry Σ p·A in plan.
    for (pi, pat) in out.patterns.iter().enumerate() {
        if pat.roof.is_none() {
            continue;
        }
        let expected: f64 = out.roofs[0].zones[pi].iter().map(|z| -z.p * z.area()).sum();
        let fz: f64 = out.roof_loads[pi]
            .areas
            .iter()
            .map(|(a, kind)| match kind {
                AreaLoadKind::Uniform { direction: LoadDirection::GlobalZ, value } => {
                    let pts = m.area_points(*a);
                    let p = keystone_core::polygon::PolygonPlane::of_polygon(&pts).unwrap();
                    let q: Vec<[f64; 2]> = pts.iter().map(|&x| p.to2(x)).collect();
                    value * keystone_core::polygon::signed_area(&q).abs()
                }
                _ => 0.0,
            })
            .sum();
        assert!((fz - expected).abs() < 1e-6 * expected.abs().max(1.0), "{}: {fz} vs {expected}", pat.suffix);
    }
    // Frames on a hipped roof are refused.
    let mut d2 = def.clone();
    let f = m.frames.first_id().unwrap();
    d2.roofs[0].frames = vec![f];
    assert!(wind::compute(&m, &d2).is_err());
}

/// Friction (7.5) on a flat roof 120 × 10 m (wind along X, the long way):
/// Afr beyond min(2b, 4h) = min(20, 4h) from the upwind edge, cfr = 0.01,
/// Ffr = cfr·qp·Afr; none across (Apa ≤ 4·Ape). SBE "Multi-Storey Steel
/// Buildings Part 3" Appendix A 3.5 uses the same rule (wind on the gable:
/// friction beyond 20 m; on the long side none).
#[test]
fn en_friction_on_a_flat_roof() {
    let mut m = Model::new("flat");
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 0.4, thickness: 0.02 }));
    let shell = m.shell_sections.insert(ShellSection::new("ROOF", steel, ShellKind::Shell, 0.01));
    let mut areas = Vec::new();
    for k in 0..6 {
        let x0 = 20.0 * k as f64;
        let js: Vec<JointId> = [[x0, 0.0], [x0 + 20.0, 0.0], [x0 + 20.0, 10.0], [x0, 10.0]].iter().map(|p| m.joint_at_or_add([p[0], p[1], 8.0], 1e-9)).collect();
        areas.push(m.add_area(js, shell));
    }
    for p in [[0.0, 0.0], [120.0, 0.0], [120.0, 10.0], [0.0, 10.0]] {
        let top = m.joint_at_or_add([p[0], p[1], 8.0], 1e-9);
        let base = m.add_joint([p[0], p[1], 0.0]);
        m.joints[base].restraint = restraint::FIXED;
        m.add_frame(base, top, col);
    }
    let mut def = en_def(&areas, ZoneFit::Average);
    def.roof_options.friction = Some(0.01);
    def.roof_options.internal = false;
    let out = wind::compute(&m, &def).unwrap();
    let k = out.patterns.iter().position(|p| p.roof.is_some_and(|r| r.direction == Direction::X && r.sign > 0.0)).unwrap();
    let f = out.roofs[0].zones[k].iter().find(|z| z.name == "friction").unwrap();
    let lines = out.trace_lines();
    let qp: f64 = {
        let l = lines.iter().find(|l| l.starts_with("Peak velocity pressure at ze: qp(ze) =")).unwrap();
        l.rsplit(" = ").next().unwrap().split_whitespace().next().unwrap().parse::<f64>().unwrap() * 1e3
    };
    assert!((f.friction - 0.01 * qp).abs() < 1e-3 * f.friction, "{} vs {}", f.friction, 0.01 * qp);
    // Roof coordinates: the ridge (flat roof: the long side) along X, u = Y, v = X.
    assert_eq!((f.u, f.v), ([0.0, 10.0], [20.0, 120.0]), "beyond min(2b = 20, 4h = 32) m");
    let fx: f64 = out.roof_loads[k].areas.iter().filter_map(|(_, kind)| match kind {
        AreaLoadKind::Uniform { direction: LoadDirection::GlobalX, value } => Some(value * 200.0),
        _ => None,
    }).sum();
    assert!((fx - f.friction * 1000.0).abs() < 1e-9 * fx, "Ffr = cfr·qp·Afr");
    // Across the building (along Y): Apa = 1200 + 2·8·10 ≤ 4·Ape = 4·2·8·120: none.
    let k = out.patterns.iter().position(|p| p.roof.is_some_and(|r| r.direction == Direction::Y)).unwrap();
    assert!(out.roofs[0].zones[k].iter().all(|z| z.name != "friction"));
    assert!(lines.iter().any(|l| l.contains("friction may be disregarded (5.3(4))")));
    // Parapet net pressures (7.4.1) are reported for a flat roof with a parapet.
    def.roof_options.parapet = 1.0;
    let out = wind::compute(&m, &def).unwrap();
    assert!(out.trace_lines().iter().any(|l| l.contains("Table 7.9 with return corners") && l.contains("cp,net 2.10")));
}

/// Shapes without rules are refused with the reason.
#[test]
fn refusals_for_other_shapes() {
    let zr = 15.0 + 5.0 * 20f64.to_radians().tan();
    let (m, areas) = hipped(zr);
    let mut def = en_def(&areas, ZoneFit::Average);
    def.code = WindCode::Asce7_22(Asce7Wind::default());
    let e = wind::compute(&m, &def).unwrap_err();
    assert!(e.contains("hip-roof coefficients") && e.contains("envelope procedure"), "{e}");
}
