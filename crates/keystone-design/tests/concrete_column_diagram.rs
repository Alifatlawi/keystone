//! Interaction diagram data of designed concrete columns (ACI 318-19 and
//! EN 1992-1-1): the P–M curve at the governing moment direction passes
//! through the pure axial capacities, and the governing demand read off the
//! curve has the ratio of the check.

use keystone_core::{FrameSection, Material, Model, PatternType, ResultSource, SectionShape, restraint};
use keystone_design::ConcreteCode;
use keystone_design::concrete::{project, ratio_on_curve};
use keystone_design::concrete::aci318::{ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteDesignSettings};
use keystone_design::design_concrete_frame;

/// Cantilever column 3 m, 500 × 400 mm, loaded at the top in two cases with
/// biaxial shear (so biaxial moments at the base).
fn cantilever() -> (Model, Vec<ResultSource>) {
    let mut m = Model::new("column");
    let conc = m.materials.insert(Material::concrete("C30", 30.0e6));
    let sec = m.sections.insert(FrameSection::new("C500x400", conc, SectionShape::Rectangle { depth: 0.5, width: 0.4 }));
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 3.0]);
    m.joints[base].restraint = restraint::FIXED;
    m.add_frame(base, top, sec);
    let mut sources = Vec::new();
    for (name, load) in [("A", [40.0e3, 25.0e3, -1500.0e3]), ("B", [-60.0e3, 10.0e3, -800.0e3]), ("C", [5.0e3, -45.0e3, -2200.0e3])] {
        let (pat, case) = m.add_pattern_with_case(name, PatternType::Dead, 0.0);
        m.add_joint_load(pat, top, [load[0], load[1], load[2], 0.0, 0.0, 0.0]);
        sources.push(ResultSource::Case(case));
    }
    (m, sources)
}

fn settings() -> ConcreteDesignSettings {
    let defaults = ConcreteDesignParams {
        fy: 500.0e6,
        fyt: 500.0e6,
        column_mode: ColumnMode::Check,
        column_layout: Some(ColumnLayout::Rectangular { bars_along_3: 3, bars_along_2: 4 }),
        bar_diameter: 0.025,
        cover_side: 0.06,
        nominal_cover: None,
        ..Default::default()
    };
    ConcreteDesignSettings { defaults, ..Default::default() }
}

#[test]
fn curve_through_axial_capacity_and_governing_ratio_matches_the_check() {
    let (m, sources) = cantilever();
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    for code in [ConcreteCode::Aci318_19, ConcreteCode::En1992_1_1] {
        let out = design_concrete_frame(&m, frame, &results, &sources, code, &settings());
        let inter = out.column_interaction(0).unwrap_or_else(|| panic!("{code:?}: no interaction data"));
        let check_ratio = match &out {
            keystone_design::ConcreteResults::Aci318_19(v) => v[0].column.as_ref().unwrap().ratio,
            keystone_design::ConcreteResults::En1992_1_1(v) => v[0].column.as_ref().unwrap().ratio,
        };
        // Every station of every case is a demand point; the governing one has the check's ratio.
        assert!(inter.demands.len() >= 3 * 2, "{code:?}");
        let g = inter.governing_demand().unwrap();
        assert!((g.ratio - check_ratio).abs() < 1e-12, "{code:?}: {} vs {check_ratio}", g.ratio);
        assert!(inter.demands.iter().all(|d| d.ratio <= g.ratio));
        assert!(check_ratio > 0.1 && check_ratio < 2.0, "{code:?}: ratio {check_ratio}");

        let alpha = inter.alpha();
        assert!(g.design[1].abs() > 1.0 && g.design[2].abs() > 1.0, "biaxial governing demand");
        let curve = inter.pm_curve(alpha, 90);
        // Through the pure axial capacities (φPn,max / NRd,0 and the tension capacity).
        let p_max = inter.section.phi_pn_max();
        let top = curve.points[0];
        assert!(top[0].abs() < 1e-6 * p_max && (top[1] - p_max).abs() < 1e-9 * p_max, "{code:?}: {top:?} vs {p_max}");
        let bottom = curve.points[90];
        assert!((bottom[1] + inter.section.phi_pnt()).abs() < 1e-9 * p_max && bottom[0].abs() < 1e-6 * p_max);
        assert!(curve.points.iter().all(|p| p[1] <= p_max * (1.0 + 1e-9)));
        // The governing demand lies in the plane of the curve: |D|/|C| along its ray is the check's ratio.
        let d = project(&g.design, alpha);
        let full_m = (g.design[1].powi(2) + g.design[2].powi(2)).sqrt();
        assert!((d[0] - full_m).abs() < 1e-9 * full_m);
        let scale = [p_max * inter.section.size(), p_max];
        let r = ratio_on_curve(&curve.points, d, scale).unwrap();
        assert!((r - check_ratio).abs() < 0.01 * check_ratio, "{code:?}: curve ratio {r} vs check {check_ratio}");
        // The moment contour at the governing axial force exists and is closed around the origin.
        let contour = inter.m_contour(g.design[0], 72);
        assert!(contour.len() > 60, "{code:?}");
    }
}
