//! Floor load areas through the session: one undo step per command,
//! regeneration in place (ids kept), automatic update before analysis,
//! `.ksm` round trip, and end-to-end beam forces against hand calculations.

use keystone_core::*;
use keystone_session::Session;
use std::collections::BTreeSet;

/// One bay of four simply supported beams around a 6 m × 5 m floor at
/// z = 3: corner joints fixed, each beam released for bending at both ends
/// and for torsion at end j, so its end shears and moments are statics.
/// Pattern FLOOR (no self weight) with a linear static case of its own.
fn bay() -> (Session, Vec<JointId>, Vec<FrameId>, PatternId, CaseId) {
    let mut m = templates::blank(1, 6.0, 1, 5.0, 1, 3.0);
    m.cases.retain(|_, _| false);
    m.combos.retain(|_, _| false);
    let beam = m.sections.find("BEAM").unwrap();
    let j: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]].iter().map(|p| m.add_joint([p[0], p[1], 3.0])).collect();
    for &k in &j {
        m.joints[k].restraint = restraint::FIXED;
    }
    let mut f = Vec::new();
    for k in 0..4 {
        let id = m.add_frame(j[k], j[(k + 1) % 4], beam);
        m.frames[id].releases = Releases::new([false, false, false, false, true, true], [false, false, false, true, true, true]);
        f.push(id);
    }
    let (p, c) = m.add_pattern_with_case("FLOOR", PatternType::Live, 0.0);
    (Session::new(m), j, f, p, c)
}

fn load(pattern: PatternId, kn: f64) -> LoadAreaLoad {
    LoadAreaLoad::uniform(pattern, kn * 1e3, LoadDirection::Gravity)
}

/// |V2| at both ends and |M3| at midspan of frame `f` (kN, kN·m).
fn beam_forces(s: &Session, c: CaseId, f: FrameId) -> (f64, f64, f64) {
    let res = s.results.as_ref().expect("results");
    let (r, _) = res.envelope(ResultSource::Case(c)).unwrap();
    let fr = &r.frames[&f];
    let len = s.model.frame_length(f);
    let mid = (0..fr.stations.len()).min_by(|&a, &b| (fr.stations[a] - len / 2.0).abs().total_cmp(&(fr.stations[b] - len / 2.0).abs())).unwrap();
    assert!((fr.stations[mid] - len / 2.0).abs() < 1e-9, "a station at midspan");
    let last = fr.forces.len() - 1;
    (fr.forces[0][1].abs() / 1e3, fr.forces[last][1].abs() / 1e3, fr.forces[mid][5].abs() / 1e3)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

#[test]
fn two_way_bay_beam_forces_match_hand_calculation() {
    // p = 5 kN/m², 6 m × 5 m, two-way (45° lines):
    // long beams (6 m): trapezoid w = 5·5/2 = 12.5 kN/m, ramps a = 2.5 m;
    //   W = 12.5·(6 − 2.5) = 43.75 kN, V = 21.875 kN,
    //   M = w(3L² − 4a²)/24 = 12.5·(108 − 25)/24 = 43.229 kN·m.
    // short beams (5 m): triangle peak 12.5 kN/m, W = 31.25 kN, V = 15.625 kN,
    //   M = wL²/12 = 12.5·25/12 = 26.042 kN·m.
    let (mut s, j, f, p, c) = bay();
    let (ids, up) = s.add_load_areas(&[j], Distribution::TwoWay, &[load(p, 5.0)]).unwrap();
    assert_eq!(ids.len(), 1);
    assert!(up.generation.messages().is_empty(), "{:?}", up.generation.messages());
    s.analyze().unwrap();
    for &k in &[f[0], f[2]] {
        let (vi, vj, m) = beam_forces(&s, c, k);
        assert!(close(vi, 21.875) && close(vj, 21.875) && close(m, 12.5 * 83.0 / 24.0), "{vi} {vj} {m}");
    }
    for &k in &[f[1], f[3]] {
        let (vi, vj, m) = beam_forces(&s, c, k);
        assert!(close(vi, 15.625) && close(vj, 15.625) && close(m, 12.5 * 25.0 / 12.0), "{vi} {vj} {m}");
    }
    // Reactions add up to area × pressure = 150 kN.
    let (r, _) = s.results.as_ref().unwrap().envelope(ResultSource::Case(c)).unwrap();
    assert!(close(r.base_reaction[2] / 1e3, 150.0), "{}", r.base_reaction[2]);
}

#[test]
fn one_way_bay_beam_forces_match_hand_calculation() {
    // Span along X: the beams at x = 0 and 6 (5 m) carry w = 5·6/2 = 15 kN/m:
    // V = 15·5/2 = 37.5 kN, M = 15·5²/8 = 46.875 kN·m; the X beams nothing.
    let (mut s, j, f, p, c) = bay();
    s.add_load_areas(&[j], Distribution::OneWay { angle: 0.0 }, &[load(p, 5.0)]).unwrap();
    s.analyze().unwrap();
    for &k in &[f[1], f[3]] {
        let (vi, vj, m) = beam_forces(&s, c, k);
        assert!(close(vi, 37.5) && close(vj, 37.5) && close(m, 46.875), "{vi} {vj} {m}");
    }
    for &k in &[f[0], f[2]] {
        let (vi, _, m) = beam_forces(&s, c, k);
        assert!(vi.abs() < 1e-6 && m.abs() < 1e-6, "{vi} {m}");
    }
}

#[test]
fn commands_are_single_undo_steps_and_keep_ids() {
    let (mut s, j, f, p, _) = bay();
    let steps = s.history().descriptions.len();
    let (ids, up) = s.add_load_areas(std::slice::from_ref(&j), Distribution::TwoWay, &[load(p, 5.0)]).unwrap();
    let id = ids[0];
    assert_eq!(up.changed.unwrap().description, "Added 1 floor load area(s)");
    assert_eq!(s.history().descriptions.len(), steps + 1);
    assert_eq!(s.model.frame_loads.len(), 10);
    // The same corners again are refused.
    assert!(s.add_load_areas(std::slice::from_ref(&j), Distribution::TwoWay, &[]).is_err());
    // Changing the distribution regenerates in place: same load area id,
    // loads replaced, one step.
    let up = s.change_load_areas(&BTreeSet::from([id]), "Changed floor load area", |a| a.distribution = Distribution::OneWay { angle: 90.0 });
    assert!(up.changed.is_some() && up.applied.changed);
    assert_eq!(s.history().descriptions.len(), steps + 2);
    assert!(s.model.load_areas.contains(id) && s.model.load_areas.len() == 1);
    assert_eq!(s.model.frame_loads.len(), 2);
    assert!(s.model.frame_loads.iter().all(|l| l.generated == Some(GeneratedBy::LoadArea(id))));
    // Updating when nothing changed adds no step.
    assert!(s.update_floor_loads("Updated floor loads").changed.is_none());
    // A user load on a beam is kept by every regeneration.
    s.edit("Added frame load", |m| m.add_frame_load(p, f[0], FrameLoadKind::uniform(LoadDirection::Gravity, 1.0e3)));
    s.change_load_areas(&BTreeSet::from([id]), "Changed floor load area", |a| a.loads[0].value = 7.0e3);
    assert_eq!(s.model.frame_loads.iter().filter(|l| l.generated.is_none()).count(), 1);
    // Undo restores the previous distribution and its loads.
    s.undo();
    assert!(s.model.frame_loads.iter().any(|l| matches!(l.kind, FrameLoadKind::Distributed { value_start, .. } if (value_start - 12.5e3).abs() < 1e-6)));
    // Deleting removes the loads too, one step; undo brings both back.
    s.delete_load_areas(&BTreeSet::from([id]));
    assert!(s.model.load_areas.is_empty() && s.model.frame_loads.iter().all(|l| l.generated.is_none()));
    s.undo();
    assert!(s.model.load_areas.contains(id) && s.model.frame_loads.iter().any(|l| l.generated.is_some()));
}

#[test]
fn stale_loads_are_updated_before_analysis() {
    let (mut s, j, f, p, c) = bay();
    s.add_load_areas(std::slice::from_ref(&j), Distribution::OneWay { angle: 0.0 }, &[load(p, 5.0)]).unwrap();
    // Split a supporting beam: the generated load is cut in two by the
    // split (still marked), and the next analysis brings the loads up to
    // date as a step of its own.
    let at = s.model.add_joint([0.0, 2.0, 3.0]);
    let mut second = None;
    s.edit("Divided frame", |m| second = Some(keystone_core::edit::mesh::split_frame(m, f[3], at, 3.0 / 5.0)));
    let steps = s.history().descriptions.len();
    s.model.joints[j[2]].position = [6.5, 5.0, 3.0];
    assert!(s.floor_loads_stale());
    s.analyze().unwrap();
    assert_eq!(s.history().descriptions.len(), steps + 1);
    assert_eq!(s.history().descriptions.last().copied(), Some("Updated floor loads before analysis"));
    assert!(!s.floor_loads_stale() && s.results.is_some());
    // Both pieces of the split beam carry the line load; reactions = 150 kN.
    let second = second.unwrap();
    assert!(s.model.frame_loads.iter().any(|l| l.frame == second && l.generated.is_some()));
    let (r, _) = s.results.as_ref().unwrap().envelope(ResultSource::Case(c)).unwrap();
    let area = 0.5 * (6.0 + 6.5) * 5.0;
    assert!(close(r.base_reaction[2] / 1e3, 5.0 * area), "{}", r.base_reaction[2]);
}

#[test]
fn ksm_round_trip_keeps_load_areas_and_marks() {
    let (mut s, j, _, p, _) = bay();
    let plain = s.to_document_string().unwrap();
    assert!(!plain.contains("load_areas") && !plain.contains("generated"), "no new keys without load areas");
    s.add_load_areas(&[j], Distribution::OneWay { angle: 30.0 }, &[load(p, 5.0), LoadAreaLoad { projected: true, ..load(p, 1.0) }]).unwrap();
    let text = s.to_document_string().unwrap();
    let back = Session::from_document_str(&text).unwrap();
    assert_eq!(back.model, s.model);
    assert!(!back.floor_loads_stale());
}

#[test]
fn linear_pressure_beam_forces_match_hand_calculation() {
    // One-way along X, p = 2 kN/m² at x = 0 to 8 kN/m² at x = 6: a strip is
    // a simple span, so the beam at x = 0 carries 6·(2·2 + 8)/6 = 12 kN/m and
    // the beam at x = 6 carries 6·(2 + 2·8)/6 = 18 kN/m over 5 m:
    //   V = 30 / 45 kN, M = wL²/8 = 37.5 / 56.25 kN·m; Σ = 150 kN = 5 kN/m² × 30 m².
    let (mut s, j, f, p, c) = bay();
    let field = LinearPressure::along_axis(0, 0.0, 2e3, 6.0, 8e3);
    s.add_load_areas(&[j], Distribution::OneWay { angle: 0.0 }, &[LoadAreaLoad::varying(p, field, LoadDirection::Gravity)]).unwrap();
    s.analyze().unwrap();
    let (vi, vj, m) = beam_forces(&s, c, f[3]);
    assert!(close(vi, 30.0) && close(vj, 30.0) && close(m, 37.5), "{vi} {vj} {m}");
    let (vi, vj, m) = beam_forces(&s, c, f[1]);
    assert!(close(vi, 45.0) && close(vj, 45.0) && close(m, 56.25), "{vi} {vj} {m}");
    let (r, _) = s.results.as_ref().unwrap().envelope(ResultSource::Case(c)).unwrap();
    assert!(close(r.base_reaction[2] / 1e3, 150.0), "{}", r.base_reaction[2]);
    // The linear load survives the file.
    let back = Session::from_document_str(&s.to_document_string().unwrap()).unwrap();
    assert_eq!(back.model.load_areas, s.model.load_areas);
    assert!(!back.floor_loads_stale());
}

#[test]
fn copying_a_storey_brings_its_floor_loads() {
    // Three storeys of a 6 × 5 m bay; the first floor's load area is copied
    // to the two above and their frame loads are generated in the same step.
    let mut m = templates::space_frame(1, 6.0, 1, 5.0, 3, 3.5);
    let g = keystone_core::model::storeys::generate(&m, &keystone_core::model::storeys::StoreySource::GridZ, None).unwrap();
    m.set_storeys(g.storeys);
    let p = m.add_pattern("FLOOR", PatternType::Live, 0.0);
    let mut s = Session::new(m);
    let c: Vec<JointId> = [[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]].iter().map(|q| s.model.joint_at([q[0], q[1], 3.5], 1e-9).unwrap()).collect();
    s.add_load_areas(&[c], Distribution::TwoWay, &[load(p, 4.0)]).unwrap();
    let steps = s.history().descriptions.len();
    s.copy_floor(0, &[1, 2]).unwrap();
    assert_eq!(s.history().descriptions.len(), steps + 1, "one undo step");
    assert_eq!(s.model.load_areas.len(), 3);
    assert!(!s.floor_loads_stale(), "the copies' loads were generated with the copy");
    let total: f64 = s
        .model
        .frame_loads
        .iter()
        .filter(|l| l.pattern == p && l.generated.is_some())
        .map(|l| match l.relative_kind(s.model.frame_length(l.frame)) {
            FrameLoadKind::Distributed { start, end, value_start, value_end, .. } => {
                0.5 * (value_start + value_end) * (end - start) * s.model.frame_length(l.frame)
            }
            _ => 0.0,
        })
        .sum();
    assert!(close(total / 1e3, 3.0 * 4.0 * 30.0), "{total}");
    s.undo();
    assert_eq!(s.model.load_areas.len(), 1);
}
