//! The model review (roadmap W1) on purpose-built models: each check finds
//! the fault it is meant to find, and the verification models pass with
//! only the findings listed in `verification_models_pass_with_known_notes`.

use keystone_core::check::ObjectRef;
use keystone_core::seismic::*;
use keystone_core::wind::{Asce7Wind, WindCode, WindLoads};
use keystone_core::*;
use keystone_session::Session;
use keystone_session::review::{Category, ModelReview, ReviewItem, ReviewOptions, Status};
use std::path::PathBuf;

fn verification(name: &str) -> Session {
    Session::open(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../verification/{name}.ksm"))).unwrap()
}

fn item<'a>(r: &'a ModelReview, id: &str) -> &'a ReviewItem {
    r.item(id).unwrap_or_else(|| panic!("no item {id} in\n{:#?}", r.items.iter().map(|i| &i.id).collect::<Vec<_>>()))
}

fn ids_with(r: &ModelReview, status: Status) -> Vec<&str> {
    r.items.iter().filter(|i| i.status == status).map(|i| i.id.as_str()).collect()
}

/// A one-bay steel moment frame with a storey: the review reports the AISC
/// 360 storey ratio (B2 of the first-order results, nominal stiffness, limit
/// 1.5) for the steel design combinations.
#[test]
fn storey_sidesway_ratio_is_reviewed() {
    let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
    m.set_storeys(vec![Storey::new("L1", 3.5, 3.5)]);
    let mut s = Session::new(m);
    let r = s.analyze_and_review();
    let i = item(&r, "stability.sidesway");
    assert_eq!(i.status, Status::Pass, "{}", i.message);
    assert!(i.message.contains("B2"), "{}", i.message);
    let ratio = i.values.iter().find(|v| v.label == "Largest ratio").unwrap().value;
    assert!((1.0..=1.5).contains(&ratio), "{ratio}");
    // Without storeys there is no item.
    let mut s = Session::new(templates::portal_frame_2d(1, 6.0, 1, 3.5));
    assert!(s.analyze_and_review().item("stability.sidesway").is_none());
}

#[test]
fn verification_models_pass_with_known_notes() {
    for name in ["portal", "building", "slab"] {
        let mut s = verification(name);
        let r = s.analyze_and_review();
        assert!(r.analysed);
        assert!(ids_with(&r, Status::Fail).is_empty(), "{name}: {:?}", ids_with(&r, Status::Fail));
        // Every static case is in equilibrium to round-off.
        let eq: Vec<_> = r.category(Category::Equilibrium).filter(|i| i.id.starts_with("equilibrium.case.")).collect();
        assert!(!eq.is_empty());
        for i in eq {
            assert_eq!(i.status, Status::Pass, "{name}: {}", i.message);
            let rel = i.values.iter().find(|v| v.label == "Relative error").unwrap().value;
            assert!(rel < 1e-10, "{name}: {rel}");
            // Round-off reads as 0, not as 0.0000000000004657 (UI review #13).
            assert!(!i.message.contains("0.000000"), "{name}: {}", i.message);
            for label in ["Force error", "Moment error"] {
                assert_eq!(i.values.iter().find(|v| v.label == label).unwrap().value, 0.0, "{name}: {label}");
            }
        }
        assert_eq!(item(&r, "stability.conditioning").status, Status::Pass);
        assert_eq!(item(&r, "hygiene.model_check").status, Status::Pass);
        // Known findings of these models: none for the mass source (mass from loads,
        // self weight counted once since the 2026-10-17 template fix).
        let mut expected: Vec<&str> = vec![];
        if name == "building" {
            expected.push("modal.participation.MODAL.UX");
        }
        expected.sort();
        let mut warnings = ids_with(&r, Status::Warn);
        warnings.sort();
        assert_eq!(warnings, expected, "{name}");
    }
}

#[test]
fn slab_load_intensities_are_compared_with_plausibility_ranges() {
    let mut s = verification("slab");
    let r = s.analyze_and_review();
    let floor = item(&r, "loads.floor_area");
    assert!((floor.values[0].value - 540.0).abs() < 1e-6, "{}", floor.message);
    let dead = item(&r, "loads.intensity.DEAD");
    assert_eq!(dead.status, Status::Pass);
    assert!(dead.message.contains("plausibility range 3–15 kN/m²") && dead.message.contains("not a code value"), "{}", dead.message);
    let live = item(&r, "loads.intensity.LIVE");
    assert!((live.values[1].value - 2.0e3).abs() < 1e-6, "{}", live.message);
    // A live load entered in the wrong unit (50 kN/m² instead of 5) is flagged.
    let live_id = s.model.patterns.find("LIVE").unwrap();
    s.edit("scale live", |m| {
        for l in m.area_loads.iter_mut().filter(|l| l.pattern == live_id) {
            if let AreaLoadKind::Uniform { value, .. } = &mut l.kind {
                *value *= 25.0;
            }
        }
    });
    let r = s.model_review();
    assert!(!r.analysed);
    let live = item(&r, "loads.intensity.LIVE");
    assert_eq!(live.status, Status::Warn);
    assert!(live.message.contains("Higher than usual"), "{}", live.message);
    // Without results the analysis checks are notes.
    assert_eq!(item(&r, "equilibrium").status, Status::Note);
    assert_eq!(item(&r, "stability.analysis").status, Status::Note);
}

#[test]
fn load_without_a_path_fails_equilibrium() {
    // A continuous beam with a point load put on a joint that floats beside the
    // beam (drawn without connecting it): the load never reaches a support.
    let mut m = templates::continuous_beam(&[6.0, 6.0]);
    let p = m.patterns.first_id().unwrap();
    let loose = m.add_joint([3.0, 0.5, 0.0]);
    m.joint_loads.push(JointLoad::new(p, loose, [0.0, 0.0, -50e3, 0.0, 0.0, 0.0]));
    let mut s = Session::new(m);
    let r = s.analyze_and_review();
    let case = s.model.cases.iter().find(|(_, c)| matches!(&c.kind, LoadCaseKind::LinearStatic { loads, .. } if loads.iter().any(|l| l.pattern == p))).unwrap().1.name.clone();
    let eq = item(&r, &format!("equilibrium.case.{case}"));
    assert_eq!(eq.status, Status::Fail, "{}", eq.message);
    assert!(eq.objects.contains(&ObjectRef::Joint(loose)), "{:?}", eq.objects);
    assert!(eq.message.contains("no load path"), "{}", eq.message);
    let path = item(&r, "loads.path");
    assert_eq!(path.status, Status::Warn);
    assert_eq!(path.objects, vec![ObjectRef::Joint(loose)]);
    assert_eq!(r.worst(), Status::Fail);
}

#[test]
fn load_in_an_inactive_direction_fails_equilibrium() {
    // A plane frame (XZ) with a load in Y: the analysis drops it.
    let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
    assert_eq!(m.options.active_dofs, AnalysisOptions::PLANE_FRAME_XZ);
    let p = m.patterns.first_id().unwrap();
    let top = m.joints.iter().max_by(|a, b| a.1.position[2].total_cmp(&b.1.position[2])).unwrap().0;
    m.joint_loads.push(JointLoad::new(p, top, [0.0, 20e3, 0.0, 0.0, 0.0, 0.0]));
    let mut s = Session::new(m);
    let r = s.analyze_and_review();
    let failing: Vec<_> = r.category(Category::Equilibrium).filter(|i| i.status == Status::Fail).collect();
    assert!(!failing.is_empty());
    assert!(failing.iter().all(|i| i.objects.contains(&ObjectRef::Joint(top))));
    assert!(item(&r, "loads.path").message.contains("direction the analysis does not include"));
}

#[test]
fn missing_support_is_reported_as_a_mechanism() {
    // A space frame on vertical rollers only: nothing resists sway.
    let mut m = templates::space_frame(1, 6.0, 1, 6.0, 1, 3.5);
    let supported: Vec<JointId> = m.joints.iter().filter(|(_, j)| j.is_supported()).map(|(id, _)| id).collect();
    for j in supported {
        m.joints[j].restraint = restraint::ROLLER_Z;
    }
    let mut s = Session::new(m);
    let r = s.analyze_and_review();
    assert!(!r.analysed);
    let st = item(&r, "stability.analysis");
    assert_eq!(st.status, Status::Fail);
    assert!(st.message.contains("mechanism") && st.message.contains("missing support"), "{}", st.message);
    let ObjectRef::Joint(j) = st.objects[0] else { panic!("{:?}", st.objects) };
    assert!(s.model.joints.contains(j));
    assert_eq!(item(&r, "hygiene.supports").status, Status::Warn);
    // The error belongs to this model: any edit clears it.
    assert!(s.analysis_error().is_some());
    s.edit("support", |m| {
        let id = m.joints.ids().next().unwrap();
        m.joints[id].restraint = restraint::FIXED;
    });
    assert!(s.analysis_error().is_none());
    assert_eq!(item(&s.model_review(), "stability.analysis").status, Status::Note);
}

#[test]
fn implausible_material_constants_are_warnings() {
    let mut s = verification("portal");
    let steel = s.model.materials.ids().next().unwrap();
    // E entered in kPa instead of MPa, density in kN/m³ as if it were kg/m³.
    s.edit("bad material", |m| {
        m.materials[steel].e = 200e6;
        m.materials[steel].unit_mass = 77.0;
    });
    let r = s.model_review();
    let name = s.model.materials[steel].name.clone();
    let mat = item(&r, &format!("hygiene.material.{name}"));
    assert_eq!(mat.status, Status::Warn);
    assert!(mat.message.contains("E = 200 MPa is outside the plausibility range 190000 MPa–215000 MPa"), "{}", mat.message);
    assert!(mat.message.contains("mass density 77 kg/m³") && mat.message.contains("weight per volume"), "{}", mat.message);
    assert_eq!(mat.objects.len(), s.model.frames.len());
    assert!(r.item("hygiene.materials").is_none());
}

#[test]
fn zero_section_properties_fail() {
    let mut s = verification("portal");
    let sec = s.model.sections.ids().next().unwrap();
    s.edit("zero section", |m| {
        let mut props = m.sections[sec].properties();
        props.torsion = 0.0;
        m.sections[sec].shape = SectionShape::General(props);
    });
    let r = s.model_review();
    let name = s.model.sections[sec].name.clone();
    let it = item(&r, &format!("hygiene.section.{name}"));
    assert_eq!(it.status, Status::Fail);
    assert!(it.message.contains("torsion constant J"), "{}", it.message);
}

#[test]
fn too_few_modes_warn_about_mass_participation() {
    let mut s = verification("building");
    let modal = s.model.cases.find("MODAL").unwrap();
    let r = s.analyze_and_review();
    let x = item(&r, "modal.participation.MODAL.UX");
    assert_eq!(x.status, Status::Warn);
    assert!(x.message.contains("usual practice target of 90 %"), "{}", x.message);
    // Enough modes: both directions pass and say how many modes were needed.
    s.edit("modes", |m| m.cases[modal].kind = LoadCaseKind::Modal { modes: 30, use_pdelta: false, target: None });
    let r = s.analyze_and_review();
    for d in ["UX", "UY"] {
        let it = item(&r, &format!("modal.participation.MODAL.{d}"));
        assert_eq!(it.status, Status::Pass, "{}", it.message);
        assert!(it.message.contains("reached with"), "{}", it.message);
    }
    // A higher target is a threshold of the options.
    let strict = s.model_review_with(&ReviewOptions { mass_participation_target: 0.9999, ..Default::default() });
    assert_eq!(item(&strict, "modal.participation.MODAL.UX").status, Status::Warn);
}

#[test]
fn torsional_first_mode_is_noted() {
    // One central column carries a floor whose mass sits at four far corners:
    // the floor turns more easily than it sways.
    let mut m = Model::new("torsion");
    let steel = m.materials.insert(Material::steel("S", 355e6, 490e6));
    let mut rigid = Material::steel("R", 355e6, 490e6);
    rigid.unit_mass = 0.0;
    rigid.unit_weight = 0.0;
    let rigid = m.materials.insert(rigid);
    let col = m.sections.insert(FrameSection::new("C", steel, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let beam = m.sections.insert(FrameSection::new("B", rigid, SectionShape::Rectangle { depth: 2.0, width: 2.0 }));
    let base = m.add_joint([0.0, 0.0, 0.0]);
    m.joints[base].restraint = restraint::FIXED;
    let top = m.add_joint([0.0, 0.0, 3.5]);
    m.add_frame(base, top, col);
    for (x, y) in [(10.0, 10.0), (-10.0, 10.0), (-10.0, -10.0), (10.0, -10.0)] {
        let c = m.add_joint([x, y, 3.5]);
        m.joints[c].mass = [1e4, 1e4, 0.0, 0.0, 0.0, 0.0];
        m.add_frame(top, c, beam);
    }
    m.cases.insert(LoadCase::new("MODAL", LoadCaseKind::Modal { modes: 3, use_pdelta: false, target: None }));
    let mut s = Session::new(m);
    let r = s.analyze_and_review();
    let first = item(&r, "modal.first_mode.MODAL");
    assert_eq!(first.status, Status::Note, "{}", first.message);
    assert!(first.message.contains("predominantly torsional"), "{}", first.message);
    assert!(first.values[1].value > 0.9, "{}", first.values[1].value);
    // The portal sways: mainly translational.
    let mut p = verification("portal");
    let r = p.analyze_and_review();
    assert_eq!(item(&r, "modal.first_mode.MODAL").status, Status::Pass);
}

#[test]
fn generated_seismic_loads_match_cs_times_w() {
    let mut s = verification("building");
    let modal = s.model.cases.find("MODAL").unwrap();
    s.analyze().unwrap();
    let p = Asce7Elf { period: PeriodSource::Modal { case: modal }, system: Asce7PeriodSystem::SteelMomentFrame, ..Default::default() };
    s.generate_seismic_loads(&SeismicLoads::new(SeismicCode::Asce7_22(p))).unwrap();
    let r = s.analyze_and_review();
    for d in ["X", "Y"] {
        let it = item(&r, &format!("hand.seismic.{d}"));
        assert_eq!(it.status, Status::Pass, "{}", it.message);
        assert!(it.message.contains("V = Cs × W") && it.message.contains("base shear"), "{}", it.message);
    }
    // The generated cases are in equilibrium too, and the W5 indicators are listed.
    assert!(r.category(Category::Equilibrium).filter(|i| i.title.starts_with("Case EQ")).all(|i| i.status == Status::Pass));
    assert!(r.items.iter().any(|i| i.id.starts_with("hand.seismic.indicator.")));
    // A generated load edited by hand no longer matches the generator.
    let px = s.model.patterns.find("EQX+e").unwrap();
    s.edit("edit", |m| {
        for l in m.joint_loads.iter_mut().filter(|l| l.pattern == px) {
            l.values[0] *= 1.2;
        }
    });
    assert_eq!(item(&s.model_review(), "hand.seismic").status, Status::Note);
    let r = s.analyze_and_review();
    let it = item(&r, "hand.seismic.X");
    assert_eq!(it.status, Status::Warn);
    assert!(it.message.contains("EQX+e applies") && it.message.contains("generate them again"), "{}", it.message);
    assert_eq!(item(&r, "hand.seismic.Y").status, Status::Pass);
}

#[test]
fn generated_wind_loads_are_checked() {
    let mut s = verification("building");
    s.generate_wind_loads(&WindLoads::new(WindCode::Asce7_22(Asce7Wind::default()))).unwrap();
    let r = s.analyze_and_review();
    let it = item(&r, "hand.wind.patterns");
    assert_eq!(it.status, Status::Pass, "{}", it.message);
    assert!(it.message.contains("14 generated pattern(s)"), "{}", it.message);
    let x = item(&r, "hand.wind.X");
    assert!(x.message.contains("on average"), "{}", x.message);
    // Every generated wind case is in equilibrium.
    let wind: Vec<_> = r.category(Category::Equilibrium).filter(|i| i.title.starts_with("Case W")).collect();
    assert_eq!(wind.len(), 14);
    assert!(wind.iter().all(|i| i.status == Status::Pass));
}

#[test]
fn empty_patterns_and_self_weight_notes() {
    let mut s = verification("portal");
    s.edit("patterns", |m| {
        m.add_pattern("EMPTY", PatternType::Live, 0.0);
        let dead = m.patterns.find("DEAD").unwrap();
        m.patterns[dead].self_weight = 0.0;
        m.add_pattern("SNOW", PatternType::Snow, 1.0);
    });
    let r = s.model_review();
    assert_eq!(item(&r, "loads.empty.EMPTY").status, Status::Warn);
    let sw = item(&r, "loads.self_weight");
    assert_eq!(sw.status, Status::Note);
    assert!(sw.message.contains("No dead pattern includes the self weight"), "{}", sw.message);
    assert_eq!(item(&r, "loads.self_weight.SNOW").status, Status::Note);
}

#[test]
fn drift_and_deflection_summaries_follow_the_checks() {
    let mut s = verification("portal");
    s.analyze().unwrap();
    let r = s.model_review();
    assert_eq!(item(&r, "service.deflection").status, Status::Note);
    let inputs = s.design.settings.service.deflection_or_default(&s.model);
    s.check_deflections(&inputs).unwrap();
    let inputs = s.design.settings.service.drift_or_default(&s.model);
    s.check_drift(&inputs).unwrap();
    let r = s.model_review();
    let d = item(&r, "service.deflection");
    assert_ne!(d.status, Status::Note, "{}", d.message);
    assert!(d.message.contains("member(s) checked"), "{}", d.message);
    assert_ne!(item(&r, "service.drift").status, Status::Note);
}

#[test]
fn outputs_text_markdown_and_json() {
    let mut s = verification("portal");
    let r = s.analyze_and_review();
    let text = r.to_text(&s.model);
    assert!(text.contains("Equilibrium per load case") && text.contains("[PASS] Case DEAD") && text.contains("Summary: 0 fail"), "{text}");
    let md = r.to_markdown(&s.model);
    assert!(md.starts_with("# Model review: ") && md.contains("## Hand-check estimates") && md.contains("| **PASS** |"), "{md}");
    assert!(md.contains("not code requirements"));
    let json = r.to_json(&s.model);
    let items = json["items"].as_array().unwrap();
    assert_eq!(items.len(), r.items.len());
    let dead = items.iter().find(|i| i["id"] == "equilibrium.case.DEAD").unwrap();
    assert_eq!(dead["status"], "pass");
    assert_eq!(dead["category"], "equilibrium");
    assert!(dead["values"].as_array().unwrap().iter().any(|v| v["unit"] == "N"));
    let gravity = items.iter().find(|i| i["id"] == "hand.gravity").unwrap();
    assert_eq!(gravity["objects"][0]["type"], "frame");
    assert_eq!(json["summary"]["fail"], 0);
}

#[test]
fn design_basis_records_criteria_and_assumptions() {
    let mut s = verification("building");
    s.analyze().unwrap();
    let b = s.design_basis();
    for h in ["Codes and standards", "Units", "Materials", "Sections", "Load patterns", "Load cases", "Load combinations", "Mass source", "Analysis options and solver", "Design settings", "Assumptions"] {
        assert!(b.section(h).is_some(), "missing {h}");
    }
    let codes = b.section("Codes and standards").unwrap();
    assert!(codes.lines[0].starts_with("Steel design: AISC 360-16 LRFD"), "{:?}", codes.lines);
    let (head, rows) = b.section("Load patterns").unwrap().table.clone().unwrap();
    assert_eq!(head[0], "Pattern");
    assert_eq!(rows.len(), s.model.patterns.len());
    let solver = b.section("Analysis options and solver").unwrap();
    assert!(solver.lines.iter().any(|l| l.starts_with("Last analysis: 480 equations")), "{:?}", solver.lines);
    let md = b.to_markdown();
    assert!(md.starts_with("# Design criteria and assumptions: ") && md.contains("## 3. Materials") && md.contains("| Material |"), "{md}");
    let text = b.to_text();
    assert!(text.contains("Mass source") && text.contains("Element self mass: not included"), "{text}");
}

#[test]
fn a_new_model_keeps_its_own_display_units() {
    let mut s = keystone_session::Session::new(keystone_core::templates::space_frame(1, 6.0, 1, 5.0, 1, 3.0));
    let mut m = keystone_core::templates::blank(2, 6.0, 2, 5.0, 2, 3.0);
    let other = keystone_core::UnitSystem::PRESETS.into_iter().find(|u| *u != s.model.display_units).unwrap();
    m.display_units = other;
    s.replace_model(m, None);
    assert_eq!(s.model.display_units, other);
}

/// The review's self weight takes the weight modifiers the analysis takes:
/// the area's own (0.5 here) and the frame's times its section's.
#[test]
fn self_weight_follows_area_and_frame_weight_modifiers() {
    let mut m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 2);
    for p in m.patterns.ids().collect::<Vec<_>>() {
        m.patterns[p].self_weight = 0.0;
    }
    m.add_pattern_with_case("SW", PatternType::Dead, 1.0);
    for a in m.areas.ids().collect::<Vec<_>>() {
        m.areas[a].modifiers = Some(ShellModifiers { weight: 0.5, ..ShellModifiers::ONE });
    }
    let frames: Vec<FrameId> = m.frames.ids().collect();
    // A beam (both ends at the floor level).
    let beam = *frames.iter().find(|&&f| m.joints[m.frames[f].joint_i].position[2] > 0.0 && m.joints[m.frames[f].joint_j].position[2] > 0.0).unwrap();
    m.frames[beam].modifiers = Some(PropertyModifiers { weight: 0.25, ..PropertyModifiers::ONE });
    // By hand: half the slab weight, a quarter of the beam's.
    let mut expected = 0.0;
    for (id, a) in m.areas.iter() {
        let s = &m.shell_sections[a.section];
        expected += 0.5 * m.materials[s.material].unit_weight * s.thickness * m.area_size(id);
    }
    for &f in &frames {
        let s = &m.sections[m.frames[f].section];
        let k = if f == beam { 0.25 } else { 1.0 };
        expected += k * m.materials[s.material].unit_weight * s.properties().area * s.modifiers.weight * m.frame_length(f);
    }
    let mut s = Session::new(m);
    let r = s.analyze_and_review();
    let eq = item(&r, "equilibrium.case.SW");
    let value = |label: &str| eq.values.iter().find(|v| v.label == label).unwrap().value;
    assert_eq!(eq.status, Status::Pass, "{}", eq.message);
    assert!(value("Relative error") < 1e-10, "{}", eq.message);
    assert!((value("Applied Fz") + expected).abs() < 1e-9 * expected, "{} vs {expected}", value("Applied Fz"));
    assert!((value("Reaction Fz") - expected).abs() < 1e-9 * expected, "{} vs {expected}", value("Reaction Fz"));
}
