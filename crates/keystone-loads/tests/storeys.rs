//! The seismic and wind generators take their levels from the model's storeys
//! when their level source is automatic: storeys equal to the levels the
//! generators derive themselves give exactly the same loads.

use keystone_core::model::storeys::{self, StoreySource};
use keystone_core::seismic::*;
use keystone_core::wind::*;
use keystone_core::*;
use keystone_loads::{seismic, wind};

fn building() -> Model {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../verification/building.ksm")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    serde_json::from_value(doc["model"].clone()).unwrap()
}

/// The generated joint loads, as comparable text (exact values).
fn joint_loads(m: &Model) -> Vec<String> {
    let mut v: Vec<String> = m.joint_loads.iter().map(|l| format!("{} {} {:?}", m.patterns[l.pattern].name, m.joints[l.joint].name, l.values)).collect();
    v.sort();
    v
}

/// The building with a rigid diaphragm at every floor above the base.
fn with_diaphragms(m: &Model) -> Model {
    let mut out = m.clone();
    let levels = storeys::generate(m, &StoreySource::JointElevations, None).unwrap();
    for (k, st) in levels.storeys.iter().enumerate() {
        let d = out.diaphragms.insert(Diaphragm { name: format!("D{}", k + 1) });
        let ids: Vec<JointId> = out.joints.ids().collect();
        for id in ids {
            if (out.joints[id].position[2] - st.elevation).abs() < 1e-6 {
                out.joints[id].diaphragm = Some(d);
            }
        }
    }
    out
}

fn with_storeys(m: &Model, source: StoreySource) -> Model {
    let mut out = m.clone();
    let g = storeys::generate(m, &source, None).unwrap();
    out.set_storeys(g.storeys);
    out
}

#[test]
fn seismic_loads_identical_with_storeys_at_the_derived_levels() {
    let p = Asce7Elf { system: Asce7PeriodSystem::SteelMomentFrame, ..Default::default() };
    let def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    for (m, sources) in [
        (building(), vec![StoreySource::JointElevations, StoreySource::GridZ]),
        (with_diaphragms(&building()), vec![StoreySource::Diaphragms, StoreySource::GridZ]),
    ] {
        seismic_with_storeys(&m, &def, &sources);
    }
}

fn seismic_with_storeys(m: &Model, def: &SeismicLoads, sources: &[StoreySource]) {
    let m = m.clone();
    let def = def.clone();
    let mut plain = m.clone();
    let (out, _) = seismic::generate(&mut plain, &def, None).unwrap();
    assert_eq!(out.storeys.storeys.len(), 5);
    for source in sources.iter().cloned() {
        let mut s = with_storeys(&m, source.clone());
        assert_eq!(s.storey_elevations(), out.storeys.storeys.iter().map(|st| st.elevation).collect::<Vec<_>>(), "{source:?}");
        let (with, _) = seismic::generate(&mut s, &def, None).unwrap();
        assert!(with.storeys.notes.iter().any(|n| n.contains("the model's storeys")), "{:?}", with.storeys.notes);
        assert_eq!(with.storeys.base, out.storeys.base);
        assert_eq!(with.directions, out.directions, "{source:?}");
        assert_eq!(joint_loads(&s), joint_loads(&plain), "{source:?}");
    }
    // Storeys elsewhere move the levels: the masses are lumped to them.
    let mut two = m.clone();
    let g = storeys::generate(&m, &StoreySource::Elevations(vec![out.storeys.storeys[1].elevation, out.storeys.height()]), None).unwrap();
    two.set_storeys(g.storeys);
    let (other, _) = seismic::generate(&mut two, &def, None).unwrap();
    assert_eq!(other.storeys.storeys.len(), 2);
    let total = |o: &seismic::SeismicOutcome| o.storeys.mass(seismic::Direction::X);
    assert!((total(&other) - total(&out)).abs() < 1e-9 * total(&out));
    // An explicit level source still wins over the storeys.
    let mut explicit = two.clone();
    let mut grid = def.clone();
    grid.levels = LevelSource::GridZ;
    let (g, _) = seismic::generate(&mut explicit, &grid, None).unwrap();
    assert_eq!(g.storeys.storeys.len(), out.storeys.storeys.len());
}

#[test]
fn wind_loads_identical_with_storeys_at_the_derived_levels() {
    let def = WindLoads::new(WindCode::Asce7_22(Asce7Wind::default()));
    for (m, source) in [(building(), StoreySource::GridZ), (with_diaphragms(&building()), StoreySource::Diaphragms)] {
        let mut plain = m.clone();
        let (out, _) = wind::generate(&mut plain, &def).unwrap();
        assert_eq!(out.storeys.storeys.len(), 5);
        let mut s = with_storeys(&m, source);
        let (with, _) = wind::generate(&mut s, &def).unwrap();
        assert!(with.storeys.notes.iter().any(|n| n.contains("the model's storeys")), "{:?}", with.storeys.notes);
        assert_eq!(with.storeys.storeys, out.storeys.storeys);
        assert_eq!(with.directions, out.directions);
        assert_eq!(joint_loads(&s), joint_loads(&plain));
    }
}
