//! Openings in the edit tools: copied and mirrored with their areas, copied
//! alone into the areas they then overlap, moved with their areas.

use super::*;
use crate::groups::ObjectSet;
use crate::{AreaMesh, Material, MeshMethod, ShellKind, ShellSection};

/// A 6 × 4 m slab at z = 3 (meshed) with a 1 × 2 m opening at x 1…2, y 1…3,
/// and an unmeshed 4 × 4 m slab beside it at x 6…10.
fn slabs() -> (Model, AreaId, AreaId, OpeningId) {
    let mut m = Model::new("t");
    let mat = m.materials.insert(Material::concrete("C", 30e6));
    let ss = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    let tol = 1e-6;
    let area = |m: &mut Model, pts: &[[f64; 3]]| {
        let js = pts.iter().map(|&p| m.joint_at_or_add(p, tol)).collect();
        m.add_area(js, ss)
    };
    let a = area(&mut m, &[[0.0, 0.0, 3.0], [6.0, 0.0, 3.0], [6.0, 4.0, 3.0], [0.0, 4.0, 3.0]]);
    let b = area(&mut m, &[[6.0, 0.0, 3.0], [10.0, 0.0, 3.0], [10.0, 4.0, 3.0], [6.0, 4.0, 3.0]]);
    m.areas[a].mesh = Some(AreaMesh::new(MeshMethod::MaxSize { size: 0.5 }));
    let js = [[1.0, 1.0, 3.0], [2.0, 1.0, 3.0], [2.0, 3.0, 3.0], [1.0, 3.0, 3.0]].iter().map(|&p| m.add_joint(p)).collect();
    let o = m.add_opening(js);
    (m, a, b, o)
}

fn areas(ids: &[AreaId]) -> Selection {
    Selection { areas: ids.iter().copied().collect(), ..Default::default() }
}

fn errors(m: &Model) -> Vec<String> {
    m.validate().into_iter().filter(|i| i.severity == crate::Severity::Error).map(|i| i.message).collect()
}

#[test]
fn a_copied_area_takes_its_opening_and_mesh_along() {
    let (mut m, a, _, o) = slabs();
    let g = m.add_group("HOLES", &ObjectSet { openings: [o].into(), ..Default::default() });
    let opts = ReplicateOptions { copy_groups: true, ..Default::default() };
    // Two copies 10 m apart along Y.
    let new = replicate_linear(&mut m, &areas(&[a]), [0.0, 10.0, 0.0], 2, &opts);
    assert_eq!(new.areas.len(), 2);
    assert_eq!(new.openings.len(), 2, "each copy has its opening");
    for &c in &new.areas {
        assert_eq!(m.areas[c].mesh, m.areas[a].mesh, "the mesh setting is copied");
        let net = m.area_net(c).unwrap();
        // 24 m² less the 1 × 2 m opening.
        assert!((net.gross - 24.0).abs() < 1e-12 && (net.openings - 2.0).abs() < 1e-12, "{net:?}");
    }
    for &c in &new.openings {
        let pts = m.opening_points(c).unwrap();
        assert!(pts.iter().all(|p| p[1] >= 11.0 - 1e-9), "copied along Y: {pts:?}");
    }
    assert_eq!(m.groups[g].objects.openings.len(), 3, "the copies join the opening's groups");
    assert!(errors(&m).is_empty(), "{:?}", errors(&m));
    // Copying again onto the same place repeats nothing.
    let again = replicate_linear(&mut m, &areas(&[a]), [0.0, 10.0, 0.0], 1, &ReplicateOptions::default());
    assert!(again.areas.is_empty() && again.openings.is_empty());
}

#[test]
fn a_mirrored_area_takes_its_opening_mirrored() {
    let (mut m, a, _, _) = slabs();
    // Mirror plane X = 20: the opening at x 1…2 goes to x 38…39.
    let new = replicate_mirror(&mut m, &areas(&[a]), MirrorPlane { point: [20.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0] }, &ReplicateOptions::default());
    let (&c, &oc) = (new.areas.first().unwrap(), new.openings.first().unwrap());
    let xs: Vec<f64> = m.opening_points(oc).unwrap().iter().map(|p| p[0]).collect();
    assert!(xs.iter().all(|&x| (x - 38.0).abs() < 1e-12 || (x - 39.0).abs() < 1e-12), "{xs:?}");
    assert_eq!(m.opening_areas(oc), vec![c]);
    let net = m.area_net(c).unwrap();
    assert!((net.net() - 22.0).abs() < 1e-12);
    // Centroid of the remaining area, mirrored: x = 40 − (24·3 − 2·1.5) / 22.
    assert!((net.centroid[0] - (40.0 - (72.0 - 3.0) / 22.0)).abs() < 1e-12, "{:?}", net.centroid);
    assert!(errors(&m).is_empty(), "{:?}", errors(&m));
}

#[test]
fn an_opening_copied_alone_lands_in_the_area_it_overlaps() {
    let (mut m, _, b, o) = slabs();
    assert!(m.areas[b].mesh.is_none());
    let one = Selection { openings: [o].into(), ..Default::default() };
    // 6 m along X: into the unmeshed slab beside, which gets the automatic mesh.
    let new = replicate_linear(&mut m, &one, [6.0, 0.0, 0.0], 1, &ReplicateOptions::default());
    let &c = new.openings.first().expect("copied");
    assert_eq!(m.opening_areas(c), vec![b]);
    assert!(m.areas[b].mesh.is_some(), "an area cut by an opening must be meshed");
    assert!((m.area_net(b).unwrap().net() - 14.0).abs() < 1e-12);
    // Out into empty space, or onto the opening just made: no copy.
    assert!(replicate_linear(&mut m, &one, [0.0, 20.0, 0.0], 1, &ReplicateOptions::default()).openings.is_empty());
    let half = replicate_linear(&mut m, &Selection { openings: [c].into(), ..Default::default() }, [0.5, 0.0, 0.0], 1, &ReplicateOptions::default());
    assert!(half.openings.is_empty(), "it would overlap the other opening");
    assert!(errors(&m).is_empty(), "{:?}", errors(&m));
}

#[test]
fn moving_an_area_moves_its_own_openings_only() {
    let (mut m, a, _, o) = slabs();
    move_objects(&mut m, &areas(&[a]), [0.0, 0.0, 1.0]);
    assert!(m.opening_points(o).unwrap().iter().all(|p| (p[2] - 4.0).abs() < 1e-12), "the opening moved with its slab");
    assert_eq!(m.opening_areas(o), vec![a]);
    // An opening across both slabs stays when only one of them moves.
    let (mut m, a, _, _) = slabs();
    let js = [[5.0, 1.0, 3.0], [7.0, 1.0, 3.0], [7.0, 2.0, 3.0], [5.0, 2.0, 3.0]].iter().map(|&p| m.add_joint(p)).collect();
    let across = m.add_opening(js);
    move_objects(&mut m, &areas(&[a]), [0.0, 0.0, 1.0]);
    assert!(m.opening_points(across).unwrap().iter().all(|p| (p[2] - 3.0).abs() < 1e-12));
    // Selected on its own, it moves.
    move_objects(&mut m, &Selection { openings: [across].into(), ..Default::default() }, [0.0, 0.5, 0.0]);
    assert!((m.opening_points(across).unwrap()[0][1] - 1.5).abs() < 1e-12);
}

#[test]
fn copying_a_storey_copies_its_openings() {
    let (mut m, _, _, _) = slabs();
    let sel = storey_selection(&m, 0.0, 3.0);
    assert_eq!(sel.openings.len(), 1);
    let new = replicate_linear(&mut m, &sel, [0.0, 0.0, 3.0], 1, &ReplicateOptions::default());
    assert_eq!(new.openings.len(), 1);
    assert_eq!(m.openings.len(), 2);
}
