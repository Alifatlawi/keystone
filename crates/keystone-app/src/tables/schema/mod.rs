//! The input tables: their columns, the model object behind each row, and the
//! conversion of objects to cells and of edited cells back to objects.
//!
//! Edits work on a copy of the row's object ([`Obj`]): cells are set one at a
//! time (each may fail), the object is checked as a whole ([`validate`]) and
//! only then written back to the model ([`put`] / [`insert`]). That keeps
//! every edit atomic and lets the table editor apply it as one undoable step.

use super::parse::*;
use keystone_core::*;
use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap};

use Quantity as Q;

mod cells;
mod columns;
mod edit;
mod objects;
mod rows;
mod table_id;
pub use cells::*;
pub use columns::*;
pub use edit::*;
pub use objects::*;
pub use rows::*;
pub use table_id::*;

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        templates::portal_frame_2d(2, 6.0, 1, 3.5)
    }

    #[test]
    fn columns_match_cells() {
        let m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 1);
        let ctx = Ctx::new(&m);
        for t in Category::ALL.iter().flat_map(|c| c.tables()) {
            for row in build_rows(&ctx, *t) {
                assert_eq!(row.cells.len(), columns(*t).len(), "{t:?}");
            }
            for c in columns(*t) {
                let h = c.header(&ctx.units);
                assert!(
                    h.chars().all(|ch| (ch as u32) < 256 || ch == '…'),
                    "{h:?} is not Latin-1"
                );
            }
        }
    }

    #[test]
    fn joint_cells_round_trip() {
        let m = model();
        let ctx = Ctx::new(&m);
        let (id, j) = m.joints.iter().next().unwrap();
        let key = RowKey::Joint(id);
        let mut obj = get(&m, key).unwrap();
        let before = cells(&ctx, &obj);
        assert_eq!(before[0], j.name);
        set_cell(
            &ctx,
            TableId::Joints,
            Some(key),
            &mut obj,
            1,
            "250 cm",
            None,
        )
        .unwrap();
        set_cell(&ctx, TableId::Joints, Some(key), &mut obj, 4, "no", None).unwrap();
        // Formulas (in display units) are accepted too.
        set_cell(
            &ctx,
            TableId::Joints,
            Some(key),
            &mut obj,
            3,
            "(2 + 1.5) * 2",
            None,
        )
        .unwrap();
        let Obj::Joint(nj) = &obj else { panic!() };
        assert_eq!(nj.position[2], 7.0);
        assert!(set_cell(&ctx, TableId::Joints, Some(key), &mut obj, 3, "2 +", None).is_err());
        let Obj::Joint(nj) = &obj else { panic!() };
        assert_eq!(nj.position[0], 2.5);
        assert!(!nj.restraint[0]);
        // Bad input leaves the object as it was.
        let copy = obj.clone();
        assert!(set_cell(&ctx, TableId::Joints, Some(key), &mut obj, 2, "two", None).is_err());
        assert_eq!(obj, copy);
        // Names stay unique.
        let other = m.joints.values().nth(1).unwrap().name.clone();
        assert!(
            set_cell(&ctx, TableId::Joints, Some(key), &mut obj, 0, &other, None)
                .unwrap_err()
                .contains("already used")
        );
        set_cell(&ctx, TableId::Joints, Some(key), &mut obj, 0, &j.name, None).unwrap();
    }

    #[test]
    fn frame_edits_are_validated() {
        let m = model();
        let ctx = Ctx::new(&m);
        let (id, f) = m.frames.iter().next().unwrap();
        let mut obj = get(&m, RowKey::Frame(id)).unwrap();
        let ji = m.joints.name_of(f.joint_i).to_string();
        set_cell(
            &ctx,
            TableId::Frames,
            Some(RowKey::Frame(id)),
            &mut obj,
            2,
            &ji,
            None,
        )
        .unwrap();
        assert!(validate(&ctx, &obj).unwrap_err().contains("different"));
        assert!(
            set_cell(&ctx, TableId::Frames, None, &mut obj, 3, "NOPE", None)
                .unwrap_err()
                .contains("is not one of")
        );
    }

    #[test]
    fn section_shape_and_dimensions() {
        let m = model();
        let ctx = Ctx::new(&m);
        let id = m.sections.first_id().unwrap();
        let mut obj = get(&m, RowKey::Section(id)).unwrap();
        set_cell(
            &ctx,
            TableId::FrameSections,
            Some(RowKey::Section(id)),
            &mut obj,
            2,
            "rectangle",
            None,
        )
        .unwrap();
        set_cell(
            &ctx,
            TableId::FrameSections,
            Some(RowKey::Section(id)),
            &mut obj,
            3,
            "600 mm",
            None,
        )
        .unwrap();
        let Obj::Section(s) = &obj else { panic!() };
        assert!(
            matches!(s.shape, SectionShape::Rectangle { depth, .. } if (depth - 0.6).abs() < 1e-12)
        );
        assert!(
            set_cell(
                &ctx,
                TableId::FrameSections,
                None,
                &mut obj,
                5,
                "0.02",
                None
            )
            .unwrap_err()
            .contains("has no")
        );
        assert!(set_cell(&ctx, TableId::FrameSections, None, &mut obj, 5, "", None).is_ok());
        // Corner radius column: tubes only.
        assert!(set_cell(&ctx, TableId::FrameSections, None, &mut obj, 7, "10 mm", None).is_err());
        set_cell(&ctx, TableId::FrameSections, None, &mut obj, 2, "tube", None).unwrap();
        set_cell(&ctx, TableId::FrameSections, None, &mut obj, 7, "16 mm", None).unwrap();
        let Obj::Section(s) = &obj else { panic!() };
        assert!(
            matches!(s.shape, SectionShape::Tube { corner_radius, .. } if (corner_radius - 0.016).abs() < 1e-12)
        );
        assert!(validate(&ctx, &obj).is_ok());
        set_cell(&ctx, TableId::FrameSections, None, &mut obj, 3, "-1", None).unwrap();
        assert!(validate(&ctx, &obj).is_err());
    }

    #[test]
    fn combination_items() {
        let mut m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.5);
        // The fixed combinations of the templates before T-E (see legacy_test_combinations).
        templates::legacy_test_combinations(&mut m);
        let ctx = Ctx::new(&m);
        let (id, _) = m.combos.iter().next().unwrap();
        let key = RowKey::Combo(id);
        let mut obj = get(&m, key).unwrap();
        let dead = m
            .cases
            .iter()
            .find(|(_, c)| c.is_static())
            .unwrap()
            .1
            .name
            .clone();
        set_cell(
            &ctx,
            TableId::Combos,
            Some(key),
            &mut obj,
            2,
            &format!("1.35 {dead}; 2*{dead}"),
            None,
        )
        .unwrap();
        let Obj::Combo(c) = &obj else { panic!() };
        assert_eq!(c.items.len(), 2);
        assert_eq!(c.items[0].factor, 1.35);
        assert_eq!(cells(&ctx, &obj)[2], format!("1.35*{dead}; 2*{dead}"));
        let own = m.combos[id].name.clone();
        assert!(
            set_cell(
                &ctx,
                TableId::Combos,
                Some(key),
                &mut obj,
                2,
                &format!("1 {own}"),
                None
            )
            .unwrap_err()
            .contains("itself")
        );
        assert!(
            set_cell(
                &ctx,
                TableId::Combos,
                Some(key),
                &mut obj,
                2,
                "1 MODAL",
                None
            )
            .unwrap_err()
            .contains("modal")
        );
    }

    #[test]
    fn frame_load_types() {
        let mut m = model();
        let p = m.patterns.first_id().unwrap();
        let f = m.frames.first_id().unwrap();
        m.add_frame_load(p, f, FrameLoadKind::uniform(LoadDirection::Gravity, 10.0e3));
        let k = m.frame_loads.len() - 1;
        let ctx = Ctx::new(&m);
        let key = RowKey::FrameLoad(k);
        let mut obj = get(&m, key).unwrap();
        assert_eq!(cells(&ctx, &obj)[6], "10");
        assert_eq!(cells(&ctx, &obj)[8], "kN/m");
        set_cell(
            &ctx,
            TableId::FrameLoads,
            Some(key),
            &mut obj,
            2,
            "Point",
            None,
        )
        .unwrap();
        set_cell(
            &ctx,
            TableId::FrameLoads,
            Some(key),
            &mut obj,
            6,
            "25",
            None,
        )
        .unwrap();
        assert!(set_cell(&ctx, TableId::FrameLoads, Some(key), &mut obj, 7, "3", None).is_err());
        let c = cells(&ctx, &obj);
        assert_eq!(
            (c[2].as_str(), c[6].as_str(), c[8].as_str()),
            ("Point", "25", "kN")
        );
    }

    #[test]
    fn delete_cascades() {
        let mut m = model();
        let j = m.joints.iter().find(|(_, j)| !j.is_supported()).unwrap().0;
        let p = m.patterns.first_id().unwrap();
        m.add_joint_load(p, j, [1.0; 6]);
        let frames = m.frames.len();
        delete_rows(&mut m, &[RowKey::Joint(j)]);
        assert!(m.frames.len() < frames);
        assert!(m.joint_loads.iter().all(|l| l.joint != j));
    }

    #[test]
    fn corners_are_ordered() {
        let mut m = Model::new("t");
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let b = m.add_joint([1.0, 0.0, 0.0]);
        let c = m.add_joint([1.0, 1.0, 0.0]);
        let d = m.add_joint([0.0, 1.0, 0.0]);
        let mut js = vec![a, c, b, d];
        order_corners(&m, &mut js);
        let pts: Vec<[f64; 3]> = js.iter().map(|&j| m.joints[j].position).collect();
        assert!((polygon_area(&pts) - 1.0).abs() < 1e-12);
    }
}
