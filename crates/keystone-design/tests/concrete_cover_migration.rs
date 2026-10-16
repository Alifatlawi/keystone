//! Concrete cover input and old files.
//!
//! Before T-I the three covers of [`ConcreteDesignParams`] were the distances
//! from the faces to the bar centres (axis distances). They are now derived
//! from the nominal cover to the links, the link diameter and the bar
//! diameter. Old design settings (no `nominal_cover` field) keep their
//! values as axis distances, and the default nominal cover reproduces the
//! former default axis distance exactly, so every existing model designs to
//! the same results, bit for bit.
//!
//! `dump_for_migration_proof` (ignored) writes the full results and
//! calculation records of a concrete frame with default and with legacy
//! settings, both codes, to `$KEYSTONE_GOLDEN_OUT`; running it before and
//! after a change to the cover input and comparing the files proves that
//! the change keeps old results.

use keystone_core::{FrameLoadKind, FrameSection, LoadDirection, Material, MaterialKind, Model, ResultSource, SectionShape, templates};
use keystone_design::common::trace::TraceStep;
use keystone_design::concrete::aci318::{
    self, BeamBars, BeamMode, ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteDesignSettings, ConcreteMemberType, NominalCover, RebarStrength,
};
use keystone_design::{ConcreteCode, ConcreteResults, design_concrete_model};

/// Two-bay, two-storey concrete frame (columns 400 × 400, beams 300 × 550,
/// one circular column of 450 mm) from the 2D portal template.
fn concrete_frame() -> (Model, Vec<ResultSource>) {
    let mut m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
    let conc = m.materials.find("CONC").unwrap();
    let col = m.sections.find("COL").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[col].material = conc;
    m.sections[col].shape = SectionShape::Rectangle { depth: 0.4, width: 0.4 };
    m.sections[beam].material = conc;
    m.sections[beam].shape = SectionShape::Rectangle { depth: 0.55, width: 0.3 };
    let round = m.sections.insert(FrameSection::new("ROUND", conc, SectionShape::Circle { diameter: 0.45 }));
    let first_column = m.frames.first_id().unwrap();
    m.frames[first_column].section = round;
    m.options.output_stations = 9;
    let combos = m.combos.iter().map(|(id, _)| ResultSource::Combo(id)).collect();
    (m, combos)
}

/// Settings with non-default axis distances, written as an old file would
/// have them: the fields added since are removed from the JSON.
fn legacy_settings(m: &Model) -> ConcreteDesignSettings {
    let mut frames = m.frames.iter().map(|(id, _)| id);
    let first = frames.next().unwrap();
    let beam = m.frames.iter().map(|(id, _)| id).next_back().unwrap();
    let mut s = ConcreteDesignSettings::default();
    s.defaults.cover_top = 0.045;
    s.defaults.cover_bottom = 0.052;
    s.defaults.cover_side = 0.048;
    s.defaults.bar_diameter = 0.016;
    s.defaults.stirrup_diameter = 0.008;
    s.defaults.fy = 500.0e6;
    s.defaults.fyt = 500.0e6;
    s.overrides.insert(
        first,
        ConcreteDesignParams {
            column_mode: ColumnMode::Check,
            column_layout: Some(ColumnLayout::Circular { bars: 8 }),
            bar_diameter: 0.025,
            cover_side: 0.055,
            ..s.defaults
        },
    );
    s.overrides.insert(
        beam,
        ConcreteDesignParams {
            member_type: ConcreteMemberType::Beam,
            beam_mode: BeamMode::Check,
            beam_bars: BeamBars { top_count: 4, top_diameter: 0.02, bottom_count: 3, bottom_diameter: 0.025, stirrup_legs: 2, stirrup_spacing: 0.15 },
            cover_top: 0.03,
            cover_bottom: 0.035,
            ..s.defaults
        },
    );
    let mut v = serde_json::to_value(&s).unwrap();
    strip_new_fields(&mut v);
    serde_json::from_value(v).unwrap()
}

/// Removes the cover and rebar fields added with T-I (a no-op on older code).
fn strip_new_fields(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            for key in ["nominal_cover", "rebar_material", "link_material"] {
                map.remove(key);
            }
            map.values_mut().for_each(strip_new_fields);
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(strip_new_fields),
        _ => {}
    }
}

/// Full results of both codes; with `traces` false the calculation records
/// are left out (only the numbers and notes).
fn dump(m: &Model, combos: &[ResultSource], settings: &ConcreteDesignSettings, traces: bool) -> String {
    let results = keystone_solver::analyze(m).unwrap();
    let mut out = String::new();
    for code in ConcreteCode::ALL {
        let mut r = design_concrete_model(m, &results, combos, code, settings);
        if !traces {
            match &mut r {
                ConcreteResults::Aci318_19(v) => v.iter_mut().for_each(|d| d.trace = None),
                ConcreteResults::En1992_1_1(v) => v.iter_mut().for_each(|d| d.trace = None),
            }
        }
        out.push_str(&format!("==== {code:?}\n{r:#?}\n"));
    }
    out
}

fn close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!((actual - expected).abs() <= rel * expected.abs(), "{what}: got {actual}, expected {expected}");
}

/// Value of the first traced step with `symbol`.
fn traced(d: &keystone_design::concrete::aci318::ConcreteDesign, symbol: &str) -> (f64, String) {
    let t = d.trace.as_ref().expect("trace");
    t.sections
        .iter()
        .flat_map(|s| &s.steps)
        .find_map(|s| match s {
            TraceStep::Value { symbol: sym, value, expression, .. } if sym == symbol => Some((*value, expression.clone())),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no step {symbol}"))
}

/// Simply supported 8 m beam, 300 × 600 mm, factored 40 kN/m (no self-weight).
fn concrete_beam() -> (Model, ResultSource) {
    let mut m = templates::continuous_beam(&[8.0]);
    let conc = m.materials.find("CONC").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].material = conc;
    m.sections[beam].shape = SectionShape::Rectangle { depth: 0.6, width: 0.3 };
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.frame_loads.clear();
    let frame = m.frames.first_id().unwrap();
    m.add_frame_load(dead, frame, FrameLoadKind::uniform(LoadDirection::Gravity, 40.0e3));
    m.options.output_stations = 17;
    let case = m.cases.find("DEAD").unwrap();
    (m, ResultSource::Case(case))
}

fn without_traces(r: &ConcreteResults) -> String {
    let mut r = r.clone();
    match &mut r {
        ConcreteResults::Aci318_19(v) => v.iter_mut().for_each(|d| d.trace = None),
        ConcreteResults::En1992_1_1(v) => v.iter_mut().for_each(|d| d.trace = None),
    }
    format!("{r:?}")
}

#[test]
fn default_nominal_cover_gives_the_former_axis_distance_exactly() {
    let p = ConcreteDesignParams::default();
    assert_eq!(p.nominal_cover, Some(NominalCover::uniform(0.04)));
    // 40 + (10 + 20/2) = 60 mm, bit for bit.
    assert_eq!(p.axis_distances(), [0.06; 3]);
    assert_eq!([p.cover_top, p.cover_bottom, p.cover_side], [0.06; 3]);
    let model = Model::new("x");
    assert_eq!(p.resolved(&model), p, "the defaults resolve to themselves");
    // The default nominal cover and the former axis distances design identically.
    let (m, combos) = concrete_frame();
    let results = keystone_solver::analyze(&m).unwrap();
    let legacy = ConcreteDesignSettings { defaults: ConcreteDesignParams { nominal_cover: None, ..p }, ..Default::default() };
    for code in ConcreteCode::ALL {
        let a = design_concrete_model(&m, &results, &combos, code, &ConcreteDesignSettings::default());
        let b = design_concrete_model(&m, &results, &combos, code, &legacy);
        assert_eq!(without_traces(&a), without_traces(&b), "{code:?}");
    }
}

#[test]
fn old_files_keep_their_axis_distances() {
    let (m, _) = concrete_frame();
    let s = legacy_settings(&m);
    assert_eq!(s.defaults.nominal_cover, None);
    assert!(s.overrides.values().all(|p| p.nominal_cover.is_none()));
    assert_eq!(s.defaults.axis_distances(), [0.045, 0.052, 0.048]);
    for p in std::iter::once(&s.defaults).chain(s.overrides.values()) {
        let r = p.resolved(&m);
        assert_eq!([r.cover_top, r.cover_bottom, r.cover_side], [p.cover_top, p.cover_bottom, p.cover_side]);
    }
    // An old file with the former defaults reads as the default nominal cover
    // and is written back unchanged (no new field).
    let old = r#"{"defaults": {"cover_top": 0.06, "cover_bottom": 0.06, "cover_side": 0.06, "bar_diameter": 0.02, "stirrup_diameter": 0.01}}"#;
    let s: ConcreteDesignSettings = serde_json::from_str(old).unwrap();
    assert_eq!(s, ConcreteDesignSettings::default());
    let text = serde_json::to_string(&s).unwrap();
    assert!(!text.contains("nominal_cover") && !text.contains("rebar_material"), "{text}");
    // An old file with 25 mm bars at 60 mm keeps the axis distance (40 mm
    // nominal cover would put them at 62.5 mm).
    let old = r#"{"defaults": {"cover_top": 0.06, "cover_bottom": 0.06, "cover_side": 0.06, "bar_diameter": 0.025}}"#;
    let s: ConcreteDesignSettings = serde_json::from_str(old).unwrap();
    assert_eq!(s.defaults.nominal_cover, None);
    assert_eq!(s.defaults.axis_distances(), [0.06; 3]);
    // A nominal cover is written and read back.
    let mut s = ConcreteDesignSettings::default();
    s.defaults.nominal_cover = Some(NominalCover { top: 0.03, bottom: 0.035, side: 0.025 });
    s.defaults.sync_axis_distances();
    let back: ConcreteDesignSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back, s);
}

#[test]
fn nominal_cover_sets_the_effective_depth() {
    // cnom = 30 mm, Øw = 10 mm, Ø = 25 mm: a = 30 + 10 + 12.5 = 52.5 mm,
    // d = 600 − 52.5 = 547.5 mm (EN 1992-1-1 4.4.1.1: cover to the links).
    let p = ConcreteDesignParams { nominal_cover: Some(NominalCover::uniform(0.03)), bar_diameter: 0.025, ..Default::default() };
    close(p.axis_distances()[1], 0.0525, 1e-12, "a,bot");
    let (d_bot, d_top) = p.effective_depths(0.6);
    close(d_bot, 0.5475, 1e-12, "d,bot");
    close(d_top, 0.5475, 1e-12, "d,top");
    // Beams in check mode use the provided bar diameters: Ø16 top, Ø32 bottom.
    let c = ConcreteDesignParams {
        beam_mode: BeamMode::Check,
        beam_bars: BeamBars { top_diameter: 0.016, bottom_diameter: 0.032, ..Default::default() },
        ..p
    };
    let [t, b, s] = c.axis_distances();
    close(t, 0.048, 1e-12, "a,top");
    close(b, 0.056, 1e-12, "a,bot");
    close(s, 0.0525, 1e-12, "a,side");
    // Converting old axis distances gives the equivalent nominal cover.
    let legacy = ConcreteDesignParams { nominal_cover: None, cover_top: 0.05, cover_bottom: 0.055, cover_side: 0.045, ..Default::default() };
    let n = legacy.equivalent_nominal_cover();
    close(n.top, 0.03, 1e-12, "cnom,top");
    close(n.bottom, 0.035, 1e-12, "cnom,bot");
    close(n.side, 0.025, 1e-12, "cnom,side");

    // ACI 318-19 beam: Mu = 320 kN·m at midspan, d = 547.5 mm:
    // a = d − √(d² − 2Mu/(0.9·0.85·f'c·b)) = 100.1066 mm, As = 0.85·28·300·a/420 = 1701.812 mm²
    // (60 mm to the bar centres gave 1730.884 mm²).
    let (m, source) = concrete_beam();
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let d = aci318::design_frame(&m, frame, &results, &[source], &p);
    close(d.beam.as_ref().unwrap().max_as_bottom, 1701.812e-6, 1e-5, "As bottom");
    // The check sheet shows the derivation.
    let (c_bot, expression) = traced(&d, "c,bot");
    close(c_bot, 0.0525, 1e-12, "traced c,bot");
    assert_eq!(expression, "{cnom} + {Øw} + {Ø}/2");
    close(traced(&d, "d,bot").0, 0.5475, 1e-12, "traced d,bot");
    // Old settings show the axis distance as an input.
    let old = aci318::design_frame(&m, frame, &results, &[source], &ConcreteDesignParams { nominal_cover: None, ..Default::default() });
    assert_eq!(traced(&old, "c,bot").1, "{c,bot}");
}

#[test]
fn rebar_grade_sets_the_yield_strength() {
    let (mut m, source) = concrete_beam();
    let mut b500 = Material::steel("B500B", 500.0e6, 540.0e6);
    b500.kind = MaterialKind::Rebar;
    let grade = m.materials.insert(b500);
    let results = keystone_solver::analyze(&m).unwrap();
    let frame = m.frames.first_id().unwrap();
    let with_grade = ConcreteDesignParams { rebar_material: Some(grade), link_material: Some(grade), ..Default::default() };
    let r = with_grade.resolved(&m);
    assert_eq!((r.fy, r.fyt), (500.0e6, 500.0e6));
    assert!(matches!(with_grade.longitudinal_strength(&m), RebarStrength::Grade(g, v) if g.name == "B500B" && v == 500.0e6));
    // Same results as typing fy = fyt = 500 MPa: As = 1730.884·420/500 = 1453.942 mm².
    let typed = ConcreteDesignParams { fy: 500.0e6, fyt: 500.0e6, ..Default::default() };
    let a = aci318::design_frame(&m, frame, &results, &[source], &with_grade);
    let b = aci318::design_frame(&m, frame, &results, &[source], &typed);
    close(a.beam.as_ref().unwrap().max_as_bottom, 1453.942e-6, 1e-5, "As with B500B");
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    // A missing or wrong material falls back to the number and says so.
    let conc = m.materials.find("CONC").unwrap();
    let wrong = ConcreteDesignParams { rebar_material: Some(conc), ..Default::default() };
    assert_eq!(wrong.resolved(&m).fy, 420.0e6);
    let d = aci318::design_frame(&m, frame, &results, &[source], &wrong);
    assert!(d.notes.iter().any(|n| n.contains("not a rebar material")), "{:?}", d.notes);
    m.materials.remove(grade);
    assert!(matches!(with_grade.longitudinal_strength(&m), RebarStrength::Fallback(v, _) if v == 420.0e6));
}

/// Writes `<prefix>_default.txt` (default settings, results without the
/// calculation records, whose cover rows now show the nominal cover) and
/// `<prefix>_legacy.txt` (old-file settings, everything).
#[test]
#[ignore = "writes the migration proof dumps to $KEYSTONE_GOLDEN_OUT_{default,legacy}.txt"]
fn dump_for_migration_proof() {
    let prefix = std::env::var("KEYSTONE_GOLDEN_OUT").expect("set KEYSTONE_GOLDEN_OUT");
    let (m, combos) = concrete_frame();
    std::fs::write(format!("{prefix}_default.txt"), dump(&m, &combos, &ConcreteDesignSettings::default(), false)).unwrap();
    std::fs::write(format!("{prefix}_legacy.txt"), dump(&m, &combos, &legacy_settings(&m), true)).unwrap();
}
