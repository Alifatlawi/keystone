//! The built-in material library (`data/materials/`): every row parses, the
//! tabulated values agree with the code formulas they come from, thickness
//! ranges are looked up correctly, and starter sets and change tracking work.

use keystone_core::{MaterialKind, templates};
use keystone_library::materials::{
    self, GradeEntry, GradeKind, MaterialLibrary, Query, StarterSet, Status, changes, parse_table,
};

fn lib() -> &'static MaterialLibrary {
    MaterialLibrary::built_in()
}

fn get(id: &str) -> &'static GradeEntry {
    lib().get(id).unwrap_or_else(|| panic!("{id} is in the library"))
}

const MPA: f64 = 1.0e6;

#[test]
fn every_built_in_row_parses() {
    for (file, text) in materials::BUILT_IN {
        let t = parse_table(text).unwrap_or_else(|e| panic!("{file}: {e}"));
        let rows = text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).count() - 1;
        assert_eq!(t.grades.len() + t.thickness.len(), rows, "{file}: every data row is read");
        assert!(!t.licence.is_empty(), "{file} states its licence");
    }
    let l = lib();
    let count = |k: GradeKind| l.entries.iter().filter(|e| e.kind == k).count();
    assert!(count(GradeKind::Concrete) >= 14 + 8 + 13, "EN classes and ACI strengths");
    assert!(count(GradeKind::Rebar) >= 3 + 3 + 8 + 4);
    assert!(count(GradeKind::StructuralSteel) >= 18 + 7);
    for e in &l.entries {
        let m = &e.material;
        assert!(m.validate().is_ok(), "{}", e.id);
        assert_eq!(m.kind, e.kind.material_kind(), "{}", e.id);
        let g = m.grade.as_ref().expect("library materials carry their grade");
        assert_eq!(g.library_id, e.id);
        assert!(!e.source.is_empty() && !e.standard.is_empty() && !e.region.is_empty(), "{}", e.id);
        assert!(g.standard.starts_with(&e.standard), "{}", e.id);
        match e.kind {
            GradeKind::Concrete => assert!(m.fc > 0.0 || g.fc_cube.is_some(), "{}", e.id),
            _ => assert!(m.fy > 0.0 && m.fu >= m.fy, "{}", e.id),
        }
    }
    // Names are unique within a region, so a set of grades can be added together.
    for (i, a) in l.entries.iter().enumerate() {
        for b in &l.entries[i + 1..] {
            assert!(!(a.region == b.region && a.material.name == b.material.name), "{} / {}", a.id, b.id);
        }
    }
}

#[test]
fn bad_tables_are_rejected_with_the_line() {
    let head = "# keystone-material-table: 1\n# kind: rebar\n# licence: test\n\
                id,region,standard,edition,source,grade,name,units,status,fy,fu,k,e,nu,alpha,unit_weight,density\n";
    let ok = format!("{head}x,R,S,1,T,G,N,MPa,verified,500,,1.08,200000,0.3,10,78.5,7850\n");
    let t = parse_table(&ok).unwrap();
    assert!((t.grades[0].material.fu - 540.0 * MPA).abs() < 1.0, "fu = k·fy");
    let bad_units = format!("{head}x,R,S,1,T,G,N,bar,verified,500,,1.08,200000,0.3,10,78.5,7850\n");
    assert!(parse_table(&bad_units).unwrap_err().starts_with("line 5:"));
    let no_fy = format!("{head}x,R,S,1,T,G,N,MPa,verified,,,1.08,200000,0.3,10,78.5,7850\n");
    assert!(parse_table(&no_fy).unwrap_err().contains("'fy'"));
    let mass = format!("{head}x,R,S,1,T,G,N,MPa,verified,500,,1.08,200000,0.3,10,78.5,2500\n");
    assert!(parse_table(&mass).unwrap_err().contains("disagree"));
    assert!(parse_table("id\n").unwrap_err().contains("keystone-material-table"));
}

/// EN 1992-1-1 Table 3.1: the tabulated values against the expressions of
/// its last column (rounded as the table rounds them).
#[test]
fn en1992_table_3_1_matches_its_formulas() {
    let classes: Vec<&GradeEntry> = lib().entries.iter().filter(|e| e.standard == "EN 1992-1-1" && e.kind == GradeKind::Concrete).collect();
    assert_eq!(classes.len(), 14, "C12/15 … C90/105");
    for e in classes {
        let m = &e.material;
        let g = m.grade.as_ref().unwrap();
        let c = &e.concrete;
        let fck = m.fc / MPA;
        let fcm = c.fcm.unwrap() / MPA;
        assert_eq!(fcm, fck + 8.0, "{}: fcm = fck + 8", e.id);
        let fctm = if fck <= 50.0 { 0.30 * fck.powf(2.0 / 3.0) } else { 2.12 * (1.0 + fcm / 10.0).ln() };
        let tab = g.fctm.unwrap() / MPA;
        assert!((tab - fctm).abs() <= 0.051, "{}: fctm {tab} vs {fctm:.3}", e.id);
        assert!((c.fctk005.unwrap() / MPA - 0.7 * tab).abs() <= 0.1, "{}: fctk,0.05 = 0.7 fctm", e.id);
        assert!((c.fctk095.unwrap() / MPA - 1.3 * tab).abs() <= 0.11, "{}: fctk,0.95 = 1.3 fctm", e.id);
        let ecm = 22.0 * (fcm / 10.0).powf(0.3);
        assert!((m.e / 1.0e9 - ecm).abs() <= 0.5, "{}: Ecm {} vs {ecm:.2} GPa", e.id, m.e / 1e9);
        let pm = |v: Option<f64>| v.unwrap() * 1.0e3;
        let ec1 = (0.7 * fcm.powf(0.31)).min(2.8);
        assert!((pm(c.eps_c1) - ec1).abs() <= 0.05, "{}: εc1", e.id);
        let (ecu1, ec2, ecu2, n, ec3) = if fck < 50.0 {
            (3.5, 2.0, 3.5, 2.0, 1.75)
        } else {
            (
                2.8 + 27.0 * ((98.0 - fcm) / 100.0).powi(4),
                2.0 + 0.085 * (fck - 50.0).powf(0.53),
                2.6 + 35.0 * ((90.0 - fck) / 100.0).powi(4),
                1.4 + 23.4 * ((90.0 - fck) / 100.0).powi(4),
                1.75 + 0.55 * (fck - 50.0) / 40.0,
            )
        };
        assert!((pm(c.eps_cu1) - ecu1.min(3.5)).abs() <= 0.051, "{}: εcu1", e.id);
        assert!((pm(c.eps_c2) - ec2).abs() <= 0.051, "{}: εc2", e.id);
        assert!((pm(c.eps_cu2) - ecu2.min(3.5)).abs() <= 0.051, "{}: εcu2", e.id);
        assert!((c.n.unwrap() - n.min(2.0)).abs() <= 0.051, "{}: n", e.id);
        assert!((pm(c.eps_c3) - ec3).abs() <= 0.051, "{}: εc3", e.id);
        assert_eq!(c.eps_cu3, c.eps_cu2, "{}: εcu3 = εcu2", e.id);
        assert_eq!(g.eps_cu, c.eps_cu2, "{}: design strain εcu2", e.id);
        assert_eq!((m.nu, m.alpha), (0.2, 10.0e-6), "{}: 3.1.3(4), (5)", e.id);
        assert!((m.unit_weight - 25.0e3).abs() < 1e-6, "{}: 25 kN/m³", e.id);
    }
    // The class quoted most often, by hand: C30/37.
    let c30 = get("en1992-c30-37");
    assert_eq!(c30.material.name, "C30/37");
    assert_eq!(c30.material.fc, 30.0 * MPA);
    assert_eq!(c30.material.grade.as_ref().unwrap().fc_cube, Some(37.0 * MPA));
    assert_eq!(c30.concrete.fcm, Some(38.0 * MPA));
    assert_eq!(c30.material.grade.as_ref().unwrap().fctm, Some(2.9 * MPA));
    assert_eq!(c30.material.e, 33.0e9);
}

#[test]
fn aci_modulus_follows_19_2_2_1() {
    for e in lib().entries.iter().filter(|e| e.standard == "ACI 318" || e.standard == "SBC 304") {
        let m = &e.material;
        let ec = if e.units == materials::RowUnits::Psi {
            57_000.0 * (m.fc / materials::PSI).sqrt() * materials::PSI
        } else {
            4_700.0 * (m.fc / MPA).sqrt() * MPA
        };
        assert!((m.e - ec).abs() / ec < 2.0e-4, "{}: Ec {} vs {ec}", e.id, m.e);
        assert_eq!(m.grade.as_ref().unwrap().eps_cu, Some(0.003), "{}: 22.2.2.1", e.id);
    }
    // f'c = 28 MPa: Ec = 4700·√28 = 24 870 MPa ≈ 24.9 GPa.
    let c28 = get("aci318-fc28mpa");
    assert!((c28.material.e / 1.0e9 - 24.87).abs() < 0.01);
    // f'c = 4000 psi: Ec = 57 000·√4000 = 3 605 000 psi.
    let c4 = get("aci318-fc4000psi");
    assert!((c4.material.e / materials::PSI - 3_605_000.0).abs() < 1_000.0);
    assert!((c4.material.unit_weight - 150.0 * 157.087_464).abs() < 1.0, "150 pcf");
}

#[test]
fn steel_grades_and_rebar_by_hand() {
    let a992 = get("astm-a992");
    assert!((a992.material.fy - 50.0e3 * materials::PSI).abs() < 1.0);
    assert!((a992.material.e - 29.0e6 * materials::PSI).abs() < 1.0e3);
    assert!((a992.material.fy / MPA - 344.7).abs() < 0.1, "50 ksi = 344.7 MPa");
    let s355 = get("en10025-2-s355");
    assert_eq!((s355.material.fy, s355.material.fu, s355.material.e), (355.0 * MPA, 490.0 * MPA, 210.0e9), "Table 3.1 with AC:2009");
    let b500b = get("en1992-b500b");
    let g = b500b.material.grade.as_ref().unwrap();
    assert_eq!((b500b.material.fy, g.k, g.eps_uk, g.ductility_class.as_str()), (500.0 * MPA, Some(1.08), Some(0.05), "B"));
    assert!((b500b.material.fu - 540.0 * MPA).abs() < 1.0);
    let gr60 = get("astm-a615-gr60");
    assert!((gr60.material.fy - 60.0e3 * materials::PSI).abs() < 1.0);
    assert!((gr60.material.fu - 90.0e3 * materials::PSI).abs() < 1.0);
    let a706 = get("astm-a706-gr60");
    assert!((a706.material.grade.as_ref().unwrap().fy_max.unwrap() - 78.0e3 * materials::PSI).abs() < 1.0);
}

#[test]
fn yield_strength_by_thickness() {
    let s355 = get("en10025-2-s355");
    let m = s355.to_material(false);
    let fy = |t_mm: f64| m.strengths_for_thickness(t_mm * 1e-3).map(|(fy, _)| fy / MPA);
    // EN 1993-1-1 Table 3.1: t ≤ 40 mm 355/490, 40 < t ≤ 80 mm 335/470.
    assert_eq!(fy(10.0), Some(355.0));
    assert_eq!(fy(40.0), Some(355.0));
    assert_eq!(fy(40.5), Some(335.0));
    assert_eq!(m.strengths_for_thickness(0.060), Some((335.0 * MPA, 470.0 * MPA)));
    assert_eq!(fy(80.0), Some(335.0));
    assert_eq!(fy(81.0), None, "outside Table 3.1");
    // The product standard's ranges, when chosen.
    let p = s355.to_material(true);
    let fy = |t_mm: f64| p.strengths_for_thickness(t_mm * 1e-3).map(|(fy, _)| fy / MPA);
    assert_eq!(fy(16.0), Some(355.0));
    assert_eq!(fy(17.0), Some(345.0));
    assert_eq!(fy(63.0), Some(335.0));
    assert_eq!(fy(100.0), Some(315.0));
    assert_eq!(fy(120.0), Some(295.0));
    assert!(p.grade.as_ref().unwrap().thickness_source.starts_with("EN 10025-2"));
    // Grades without ranges have one value.
    assert_eq!(get("astm-a992").material.strengths_for_thickness(0.05), None);
}

#[test]
fn search_by_region_type_standard_and_text() {
    let l = lib();
    assert!(l.regions().starts_with(&["Eurocode", "USA"]));
    let q = Query { region: Some("Eurocode".into()), kind: Some(GradeKind::Concrete), ..Default::default() };
    assert_eq!(l.search(&q).len(), 14);
    let q = Query { kind: Some(GradeKind::StructuralSteel), text: "s355".into(), ..Default::default() };
    let names: Vec<&str> = l.search(&q).iter().map(|&i| l.entries[i].material.name.as_str()).collect();
    assert!(names.contains(&"S355") && names.contains(&"S355H (EN 10210)"), "{names:?}");
    let q = Query { standard: Some("ASTM A500".into()), ..Default::default() };
    assert_eq!(l.search(&q).len(), 2, "A500-21: round and rectangular alike");
    assert!(l.standards(Some("USA"), Some(GradeKind::Rebar)).contains(&"ASTM A706"));
    assert!(l.entries.iter().any(|e| e.status == Status::Verified));
}

#[test]
fn changes_from_the_library_are_listed() {
    let e = get("en1992-c30-37");
    let mut m = e.to_material(false);
    m.name = "My C30".into();
    assert!(changes(&m, e).is_empty(), "a new name is not a change of values");
    m.e = 30.0e9;
    m.unit_weight = 24.0e3;
    let c = changes(&m, e);
    assert_eq!(c.iter().map(|c| c.field).collect::<Vec<_>>(), ["E", "γ"]);
    assert_eq!((c[0].library, c[0].current), (33.0e9, 30.0e9));
    materials::reset_to_library(&mut m, e);
    assert!(changes(&m, e).is_empty());
    assert_eq!(m.name, "My C30");
    assert_eq!(lib().entry_of(&m).map(|x| x.id.as_str()), Some("en1992-c30-37"));
}

#[test]
fn regional_grades_say_how_sure_they_are() {
    for e in &lib().entries {
        match e.standard.as_str() {
            "SBC 304" => assert_eq!(e.status, Status::AsParent, "{}: as ACI 318, not checked", e.id),
            "ECP 203" | "ES 262-2" => assert_eq!(e.status, Status::ToConfirm, "{}", e.id),
            _ => {}
        }
    }
    // ECP grades are cube strengths: no cylinder f'c, so the ACI/EN checks refuse them.
    let ecp = get("ecp203-fcu25");
    assert_eq!(ecp.material.fc, 0.0);
    assert_eq!(ecp.material.grade.as_ref().unwrap().fc_cube, Some(25.0 * MPA));
    // A615 Grade 75 was withdrawn (A615-20); A500-21 has one Grade C for round and rectangular HSS.
    assert!(lib().get("astm-a615-gr75").is_none());
    assert!((get("astm-a500-grc").material.fy - 50.0e3 * materials::PSI).abs() < 1.0);
}

#[test]
fn starter_sets_give_templates_library_grades() {
    for set in StarterSet::ALL {
        for id in set.ids() {
            assert!(lib().get(id).is_some(), "{set:?}: {id}");
        }
    }
    let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
    let steel_before = m.materials.find("STEEL").unwrap();
    let conc_before = m.materials.find("CONC").unwrap();
    let section_material = m.sections.iter().next().unwrap().1.material;
    materials::apply_starter_set(&mut m, StarterSet::Eurocode);
    assert_eq!(m.materials.find("S355"), Some(steel_before), "replaced in place");
    assert_eq!(m.materials.find("C30/37"), Some(conc_before));
    assert_eq!(m.sections.iter().next().unwrap().1.material, section_material);
    let rebar = m.materials.find("B500B").expect("rebar added");
    assert_eq!(m.materials[rebar].kind, MaterialKind::Rebar);
    assert_eq!(m.materials.len(), 3);

    let mut us = templates::space_frame(1, 6.0, 1, 6.0, 1, 3.5);
    materials::apply_starter_set(&mut us, StarterSet::UsCustomary);
    for n in ["f'c 4000 psi", "A992", "A615 Gr 60"] {
        assert!(us.materials.find(n).is_some(), "{n}");
    }
    assert_eq!(materials::fresh_name(&us, "A992"), "A992 (2)");
}
