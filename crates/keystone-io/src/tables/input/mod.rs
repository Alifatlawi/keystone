//! The input tables: their columns, the model object behind each row, and the
//! conversion of objects to cells and of edited cells back to objects.
//!
//! Edits work on a copy of the row's object ([`Obj`]): cells are set one at a
//! time (each may fail), the object is checked as a whole ([`validate`]) and
//! only then written back to the model ([`put`] / [`insert`]). That keeps
//! every edit atomic and lets the table editor apply it as one undoable step.

pub mod parse;
pub mod paste;
use parse::*;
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
                // Latin-1 plus the superscripts of cm⁴ / cm⁶ (the desktop
                // app's fallback font has them; files are UTF-8 as for ²).
                assert!(
                    h.chars().all(|ch| (ch as u32) < 256 || matches!(ch, '…' | '⁴' | '⁶')),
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

    /// Frames table: cardinal point (number, name or both), joint offsets in
    /// global or local axes and "transform stiffness"; the insertion point
    /// is the one Assign › Insertion point sets.
    #[test]
    fn insertion_points_in_the_frames_table() {
        let m = model();
        let ctx = Ctx::new(&m);
        let id = m.frames.first_id().unwrap();
        let key = Some(RowKey::Frame(id));
        let mut obj = get(&m, RowKey::Frame(id)).unwrap();
        let c = cells(&ctx, &obj);
        assert_eq!(&c[10..], ["10 Centroid", "Global", "0", "0", "0", "0", "0", "0", "Yes"]);
        let set = |obj: &mut Obj, col: usize, text: &str| set_cell(&ctx, TableId::Frames, key, obj, col, text, None);
        set(&mut obj, 10, "8").unwrap();
        let Obj::Frame(f) = &obj else { panic!() };
        assert_eq!(f.insertion.cardinal, CardinalPoint::TopCenter);
        set(&mut obj, 10, "shear centre").unwrap();
        set(&mut obj, 10, "Top center").unwrap();
        assert!(set(&mut obj, 10, "12").unwrap_err().contains("not a cardinal point"));
        set(&mut obj, 11, "Local").unwrap();
        set(&mut obj, 14, "150 mm").unwrap();
        set(&mut obj, 15, "-0.2").unwrap();
        set(&mut obj, 18, "no").unwrap();
        let Obj::Frame(f) = &obj else { panic!() };
        assert_eq!(f.insertion.cardinal, CardinalPoint::TopCenter);
        assert!(f.insertion.local && !f.insertion.transform_stiffness);
        assert_eq!((f.insertion.offset_i, f.insertion.offset_j), ([0.0, 0.0, 0.15], [-0.2, 0.0, 0.0]));
        assert_eq!(&cells(&ctx, &obj)[10..12], ["8 Top centre", "Local"]);
        assert_eq!(choices(&m, TableId::Frames, 10).len(), 11);
    }

    /// Joints table: the constraints column lists and sets the joint's
    /// constraints by name.
    #[test]
    fn constraints_column_in_the_joints_table() {
        let mut m = model();
        let body = m.constraints.insert(JointConstraint { name: "BODY1".into(), kind: ConstraintKind::default_of(0) });
        let eq = m.constraints.insert(JointConstraint { name: "EQ1".into(), kind: ConstraintKind::default_of(5) });
        let j = m.joints.first_id().unwrap();
        m.joints[j].constraints = vec![body];
        let ctx = Ctx::new(&m);
        let mut obj = get(&m, RowKey::Joint(j)).unwrap();
        assert_eq!(cells(&ctx, &obj)[11], "BODY1");
        set_cell(&ctx, TableId::Joints, Some(RowKey::Joint(j)), &mut obj, 11, "BODY1; eq1, BODY1", None).unwrap();
        let Obj::Joint(nj) = &obj else { panic!() };
        assert_eq!(nj.constraints, vec![body, eq]);
        assert_eq!(cells(&ctx, &obj)[11], "BODY1, EQ1");
        set_cell(&ctx, TableId::Joints, Some(RowKey::Joint(j)), &mut obj, 11, "", None).unwrap();
        let Obj::Joint(nj) = &obj else { panic!() };
        assert!(nj.constraints.is_empty());
        assert!(set_cell(&ctx, TableId::Joints, Some(RowKey::Joint(j)), &mut obj, 11, "NOPE", None).is_err());
    }

    #[test]
    fn list_loads_are_one_row_and_free_loads_are_edited() {
        let mut m = model();
        let p = m.patterns.first_id().unwrap();
        let frames: BTreeSet<FrameId> = m.frames.ids().take(3).collect();
        let before = build_rows(&Ctx::new(&m), TableId::FrameLoads).len();
        let load = FrameLoad::new(p, FrameId(0), FrameLoadKind::uniform(LoadDirection::Gravity, 1.0e3));
        m.assign_frame_loads_listed(&frames, p, std::slice::from_ref(&load), AssignMode::Add);
        let ctx = Ctx::new(&m);
        let rows = build_rows(&ctx, TableId::FrameLoads);
        assert_eq!(rows.len(), before + 1, "three copies, one row");
        let row = rows.last().unwrap();
        let names: Vec<&str> = frames.iter().map(|&f| m.frames.name_of(f)).collect();
        assert_eq!(row.cells[1], keystone_core::frame_list_text(&m, &frames.iter().copied().collect::<Vec<_>>()), "{names:?}");
        // Editing the row's value edits every copy.
        let mut obj = get(&m, row.key).unwrap();
        set_cell(&ctx, TableId::FrameLoads, Some(row.key), &mut obj, 6, "2", None).unwrap();
        let mut m2 = m.clone();
        put(&mut m2, row.key, obj);
        let edited = m2.frame_loads.iter().filter(|l| l.list.is_some()).map(|l| l.kind.clone()).collect::<Vec<_>>();
        assert_eq!(edited.len(), 3);
        assert!(edited.windows(2).all(|w| w[0] == w[1]) && edited[0] != load.kind);
        // Deleting the row deletes all three.
        delete_rows(&mut m2, &[row.key]);
        assert!(m2.frame_loads.iter().all(|l| l.list.is_none()));

        // Free loads: a table of their own; values, rotation and comment edit.
        let mut l = FreeLoad::new(p, FreePlane::XY, FreeShape::Rectangle { from: [0.0, 0.0], to: [2.0, 1.0] }, [3.0e3, 0.0], LoadDirection::Gravity);
        l.comment = "pad".into();
        m.free_loads.push(l);
        let ctx = Ctx::new(&m);
        assert!(TableId::FreeLoads.is_shown(&m) && !TableId::FreeLoads.can_add());
        let rows = build_rows(&ctx, TableId::FreeLoads);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cells.len(), columns(TableId::FreeLoads).len());
        let mut obj = get(&m, rows[0].key).unwrap();
        set_cell(&ctx, TableId::FreeLoads, Some(rows[0].key), &mut obj, 7, "30", None).unwrap();
        set_cell(&ctx, TableId::FreeLoads, Some(rows[0].key), &mut obj, 10, "equipment", None).unwrap();
        assert!(set_cell(&ctx, TableId::FreeLoads, Some(rows[0].key), &mut obj, 5, "1", None).is_err(), "a uniform load has one value");
        validate(&ctx, &obj).unwrap();
        put(&mut m, rows[0].key, obj);
        assert_eq!(m.free_loads[0].rotation, 30.0);
        assert_eq!(m.free_loads[0].comment, "equipment");
        delete_rows(&mut m, &[rows[0].key]);
        assert!(m.free_loads.is_empty());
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
    fn storey_and_section_cut_tables() {
        let mut m = templates::slab_building(1, 6.0, 1, 5.0, 2, 3.5, 1);
        assert!(!TableId::Storeys.is_shown(&m) && !TableId::SectionCuts.is_shown(&m) && !TableId::GeneratedLoads.is_shown(&m));
        m.storeys.insert(Storey { name: "L1".into(), elevation: 3.5, height: 3.5, diaphragm: None, similar_to: None });
        let g = m.add_group("CORE", &Default::default());
        m.section_cuts.insert(SectionCut::horizontal("BASE", 0.0));
        assert!(TableId::Storeys.is_shown(&m) && TableId::SectionCuts.is_shown(&m));
        let ctx = Ctx::new(&m);
        // Storeys: elevation, height and diaphragm are edited and checked.
        let rows = build_rows(&ctx, TableId::Storeys);
        assert_eq!(rows[0].cells, vec!["L1", "3.5", "3.5", ""]);
        let key = rows[0].key;
        let mut obj = get(&m, key).unwrap();
        set_cell(&ctx, TableId::Storeys, Some(key), &mut obj, 2, "4000 mm", None).unwrap();
        let Obj::Storey(s) = &obj else { panic!() };
        assert_eq!(s.height, 4.0);
        set_cell(&ctx, TableId::Storeys, Some(key), &mut obj, 2, "-1", None).unwrap();
        assert!(validate(&ctx, &obj).unwrap_err().contains("height"));
        // Section cuts: a plane cut turned into a group cut and back.
        let key = build_rows(&ctx, TableId::SectionCuts)[0].key;
        let mut obj = get(&m, key).unwrap();
        assert_eq!(cells(&ctx, &obj)[1], "Plane");
        set_cell(&ctx, TableId::SectionCuts, Some(key), &mut obj, 6, "1.75", None).unwrap();
        assert!(set_cell(&ctx, TableId::SectionCuts, Some(key), &mut obj, 2, "CORE", None).unwrap_err().contains("plane cut"));
        set_cell(&ctx, TableId::SectionCuts, Some(key), &mut obj, 1, "Group", None).unwrap();
        let Obj::SectionCut(c) = &obj else { panic!() };
        assert_eq!(c.definition, CutDefinition::Group { group: g, reverse: false });
        set_cell(&ctx, TableId::SectionCuts, Some(key), &mut obj, 3, "yes", None).unwrap();
        assert_eq!(cells(&ctx, &obj)[2], "CORE");
        set_cell(&ctx, TableId::SectionCuts, Some(key), &mut obj, 1, "Plane", None).unwrap();
        set_cell(&ctx, TableId::SectionCuts, Some(key), &mut obj, 9, "0", None).unwrap();
        assert!(validate(&ctx, &obj).unwrap_err().contains("normal"));
        // New rows and deleting them.
        let new = new_default(&ctx, TableId::Storeys, None).unwrap();
        let Obj::Storey(s) = &new else { panic!() };
        assert_eq!((s.elevation, s.height), (7.0, 3.5));
        let mut m2 = m.clone();
        delete_rows(&mut m2, &[key]);
        assert!(m2.section_cuts.is_empty());
        // Generated loads are read-only.
        m.wind = Some(keystone_core::loads::wind::WindLoads::new(keystone_core::loads::wind::WindCode::En1991_1_4(Default::default())));
        let ctx = Ctx::new(&m);
        assert!(TableId::GeneratedLoads.is_shown(&m) && !TableId::GeneratedLoads.can_add() && !TableId::GeneratedLoads.can_delete());
        let rows = build_rows(&ctx, TableId::GeneratedLoads);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cells[0], "Wind");
        let mut obj = get(&m, rows[0].key).unwrap();
        assert!(set_cell(&ctx, TableId::GeneratedLoads, Some(rows[0].key), &mut obj, 1, "x", None).is_err());
        assert!(TableId::Storeys.keeps_results() && !TableId::Joints.keeps_results());
    }

    #[test]
    fn groups_table() {
        let mut m = templates::slab_building(1, 6.0, 1, 5.0, 2, 3.5, 1);
        let frames: Vec<FrameId> = m.frames.ids().collect();
        let g = m.add_group("CORE", &keystone_core::groups::ObjectSet { frames: frames[..2].iter().copied().collect(), ..Default::default() });
        let ctx = Ctx::new(&m);
        let rows = build_rows(&ctx, TableId::Groups);
        assert_eq!(rows.len(), 1);
        let names = |ids: &[FrameId]| ids.iter().map(|&f| m.frames.name_of(f).to_string()).collect::<Vec<_>>().join(", ");
        assert_eq!(rows[0].cells, vec!["CORE".to_string(), "#E69F00".into(), String::new(), names(&frames[..2]), String::new(), String::new(), String::new(), String::new(), "2 frames".into()]);
        // Colour, members (any separators), errors naming the missing object.
        let key = rows[0].key;
        let mut obj = get(&m, key).unwrap();
        set_cell(&ctx, TableId::Groups, Some(key), &mut obj, 1, "0, 114, 178", None).unwrap();
        set_cell(&ctx, TableId::Groups, Some(key), &mut obj, 3, &format!("{} {}; {}", m.frames.name_of(frames[2]), m.frames.name_of(frames[3]), m.frames.name_of(frames[0])), None).unwrap();
        let area = m.areas.first_id().unwrap();
        set_cell(&ctx, TableId::Groups, Some(key), &mut obj, 4, m.areas.name_of(area), None).unwrap();
        let err = set_cell(&ctx, TableId::Groups, Some(key), &mut obj, 2, "NOPE", None).unwrap_err();
        assert!(err.contains("no joint 'NOPE'"), "{err}");
        assert!(set_cell(&ctx, TableId::Groups, Some(key), &mut obj, 1, "orange", None).unwrap_err().contains("#RRGGBB"));
        assert!(set_cell(&ctx, TableId::Groups, Some(key), &mut obj, 8, "x", None).is_err(), "the summary is computed");
        let Obj::Group(edited) = &obj else { panic!() };
        assert_eq!(edited.color, [0, 114, 178]);
        assert_eq!(edited.objects.frames, [frames[0], frames[2], frames[3]].into());
        assert_eq!(edited.objects.areas, [area].into());
        assert_eq!(edit::parse_colour("#00ff7F").unwrap(), [0, 255, 127]);
        put(&mut m, key, obj);
        assert_eq!(m.groups[g].objects.frames.len(), 3);
        // A new row from the selection; a group used by a section cut cannot be deleted.
        let ctx = Ctx::new(&m);
        let sel = keystone_core::edit::Selection { joints: [m.joints.first_id().unwrap()].into(), ..Default::default() };
        let new = rows_to_add(&ctx, TableId::Groups, &sel, None, None, None).unwrap();
        let Obj::Group(n) = &new[0] else { panic!() };
        assert_eq!((n.name.as_str(), n.objects.joints.len()), ("G1", 1));
        assert!(delete_blocker(&m, key).is_none());
        m.section_cuts.insert(SectionCut { definition: CutDefinition::Group { group: g, reverse: false }, ..SectionCut::horizontal("CUT", 0.0) });
        assert!(delete_blocker(&m, key).is_some());
        assert!(TableId::Groups.keeps_results() && TableId::Groups.is_shown(&m));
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

    /// A one-storey 6 × 5 m bay with pattern FLOOR and its corners at z = 3.5.
    fn bay() -> (Model, PatternId, Vec<JointId>) {
        let mut m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.5);
        let p = m.add_pattern("FLOOR", PatternType::Live, 0.0);
        let js = [[6.0, 5.0], [0.0, 0.0], [6.0, 0.0], [0.0, 5.0]].iter().map(|q| m.joint_at([q[0], q[1], 3.5], 1e-9).unwrap()).collect();
        (m, p, js)
    }

    #[test]
    fn floor_load_area_table() {
        let (mut m, _, js) = bay();
        assert!(TableId::LoadAreas.is_shown(&m) && TableId::LoadAreas.can_add() && TableId::LoadAreas.can_delete());
        // A new row from the selected corners (put in order around the area).
        let sel = keystone_core::edit::Selection { joints: js.iter().copied().collect(), ..Default::default() };
        let objs = {
            let ctx = Ctx::new(&m);
            assert!(rows_to_add(&ctx, TableId::LoadAreas, &Default::default(), None, None, None).unwrap_err().contains("corner joints"));
            rows_to_add(&ctx, TableId::LoadAreas, &sel, None, None, None).unwrap()
        };
        let key = insert(&mut m, objs.into_iter().next().unwrap());
        let ctx = Ctx::new(&m);
        let mut obj = get(&m, key).unwrap();
        assert!(validate(&ctx, &obj).is_ok());
        // Distribution, span angle and loads ("pattern pressure [direction] [projected]").
        set_cell(&ctx, TableId::LoadAreas, Some(key), &mut obj, 2, "One-way", None).unwrap();
        set_cell(&ctx, TableId::LoadAreas, Some(key), &mut obj, 3, "90", None).unwrap();
        set_cell(&ctx, TableId::LoadAreas, Some(key), &mut obj, 4, "FLOOR 3; DEAD 2 Local 3; LIVE 1.5 projected", None).unwrap();
        let Obj::LoadArea(a) = &obj else { panic!() };
        assert_eq!(a.distribution, Distribution::OneWay { angle: 90.0 });
        assert_eq!(a.loads.len(), 3);
        assert_eq!((a.loads[0].value, a.loads[0].direction), (3e3, LoadDirection::Gravity));
        assert_eq!(a.loads[1].direction, LoadDirection::Local3);
        assert!(a.loads[2].projected);
        let c = cells(&ctx, &obj);
        assert_eq!(c[2..5], ["One-way".to_string(), "90".into(), "FLOOR 3; DEAD 2 Local 3; LIVE 1.5 projected".into()]);
        assert_eq!(c[5], "30", "the area in m²");
        assert!(set_cell(&ctx, TableId::LoadAreas, Some(key), &mut obj, 4, "NOPE 3", None).unwrap_err().contains("NOPE"));
        assert!(set_cell(&ctx, TableId::LoadAreas, Some(key), &mut obj, 4, "FLOOR linear 1/2/3", None).unwrap_err().contains("Define"));
        // A linear load written as shown passes through unchanged.
        let lin = LoadAreaLoad::varying(m.patterns.find("FLOOR").unwrap(), LinearPressure::along_axis(0, 0.0, 2e3, 6.0, 8e3), LoadDirection::Gravity);
        if let Obj::LoadArea(a) = &mut obj {
            a.loads = vec![lin.clone()];
        }
        let shown = cells(&ctx, &obj)[4].clone();
        assert_eq!(shown, "FLOOR linear 2/8/2");
        set_cell(&ctx, TableId::LoadAreas, Some(key), &mut obj, 4, &format!("{shown}; DEAD 1"), None).unwrap();
        let Obj::LoadArea(a) = &obj else { panic!() };
        assert_eq!(a.loads[0], lin);
        // Corners that do not make an area are refused.
        set_cell(&ctx, TableId::LoadAreas, Some(key), &mut obj, 1, &format!("{}, {}", m.joints.name_of(js[0]), m.joints.name_of(js[1])), None).unwrap();
        assert!(validate(&ctx, &obj).is_err());
        // Deleting the row deletes the load area.
        delete_rows(&mut m, &[key]);
        assert!(m.load_areas.is_empty());
    }

    /// A tapered section lists its properties at both ends and its shapes
    /// at joint i and j; a uniform one says so.
    #[test]
    fn tapered_sections_show_both_ends() {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material::steel("S355", 355e6, 490e6));
        let mut s = FrameSection::new("HAUNCH", mat, SectionShape::Rectangle { depth: 0.6, width: 0.3 });
        s.taper = Some(keystone_core::properties::taper::Taper::linear(SectionShape::Rectangle { depth: 0.3, width: 0.3 }));
        let tapered = m.sections.insert(s);
        let plain = m.sections.insert(FrameSection::new("R", mat, SectionShape::Rectangle { depth: 0.5, width: 0.3 }));
        let ctx = Ctx::new(&m);
        let cell = |id: SectionId| cells(&ctx, &get(&m, RowKey::Section(id)).unwrap());
        let (t, p) = (cell(tapered), cell(plain));
        assert_eq!(t.len(), columns(TableId::FrameSections).len());
        let u = m.display_units;
        // A = 0.18 m² at joint i, 0.09 m² at joint j.
        let area = |v: f64| fmt_quantity(v, Q::Area, &u);
        assert_eq!(t[8], format!("{} … {}", area(0.18), area(0.09)));
        let dim = |v: f64| u.format(Q::SectionDimension, v);
        let lbl = u.label(Q::SectionDimension);
        assert_eq!(t[11], format!("Tapered: {} × {} to {} × {} {lbl} (1 segment)", dim(0.6), dim(0.3), dim(0.3), dim(0.3)));
        assert_eq!(p[11], "Uniform");
        assert!(!p[8].contains('…'));
    }

    #[test]
    fn openings_table_and_group_column() {
        // The 6 × 5 m bay with a slab, and four joints of a 1 × 2 m hole in it.
        let (mut m, _, js) = bay();
        let mat = m.materials.first_id().unwrap();
        let ss = m.shell_sections.insert(ShellSection::new("SLAB", mat, ShellKind::Shell, 0.2));
        let mut corners = js.clone();
        order_corners(&m, &mut corners);
        let slab = m.add_area(corners, ss);
        let hole: Vec<JointId> = [[1.0, 1.0], [2.0, 1.0], [2.0, 3.0], [1.0, 3.0]].iter().map(|q| m.add_joint([q[0], q[1], 3.5])).collect();
        assert!(!TableId::Openings.is_shown(&m), "shown once the model has openings");
        let sel = keystone_core::edit::Selection { joints: hole.iter().copied().collect(), ..Default::default() };
        let objs = {
            let ctx = Ctx::new(&m);
            assert!(rows_to_add(&ctx, TableId::Openings, &Default::default(), None, None, None).unwrap_err().contains("corner joints"));
            rows_to_add(&ctx, TableId::Openings, &sel, None, None, None).unwrap()
        };
        assert!(validate(&Ctx::new(&m), &objs[0]).is_ok());
        let key = insert(&mut m, objs.into_iter().next().unwrap());
        m.mesh_cut_areas();
        assert!(TableId::Openings.is_shown(&m) && m.areas[slab].mesh.is_some());
        let ctx = Ctx::new(&m);
        let rows = build_rows(&ctx, TableId::Openings);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cells.len(), columns(TableId::Openings).len());
        let name = |j: JointId| m.joints.name_of(j).to_string();
        assert_eq!(rows[0].cells[2], "Rectangle 1 × 2", "{:?}", rows[0].cells);
        assert_eq!(rows[0].cells[3], "2", "the area in m²");
        assert_eq!(rows[0].cells[4], m.areas[slab].name, "the areas it cuts");
        assert_eq!(rows[0].obj, Some(ObjRef::Opening(m.openings.ids().next().unwrap())), "rows are the openings themselves");
        // Three of the corners: a triangle, still an opening.
        let mut obj = get(&m, key).unwrap();
        set_cell(&ctx, TableId::Openings, Some(key), &mut obj, 1, &format!("{}, {}, {}", name(hole[0]), name(hole[1]), name(hole[2])), None).unwrap();
        assert!(validate(&ctx, &obj).is_ok());
        assert_eq!(cells(&ctx, &obj)[2], "Polygon (3 corners)");
        // Two corners, a bow tie and an unknown joint are refused.
        set_cell(&ctx, TableId::Openings, Some(key), &mut obj, 1, &format!("{}, {}", name(hole[0]), name(hole[1])), None).unwrap();
        assert!(validate(&ctx, &obj).is_err());
        let bow = format!("{}, {}, {}, {}", name(hole[0]), name(hole[2]), name(hole[1]), name(hole[3]));
        set_cell(&ctx, TableId::Openings, Some(key), &mut obj, 1, &bow, None).unwrap();
        assert!(validate(&ctx, &obj).unwrap_err().contains("cross"));
        assert!(set_cell(&ctx, TableId::Openings, Some(key), &mut obj, 1, "NOPE, 1, 2", None).is_err());
        // A second opening overlapping the first is refused.
        let other: Vec<JointId> = [[1.5, 2.0], [3.0, 2.0], [3.0, 4.0]].iter().map(|q| m.add_joint([q[0], q[1], 3.5])).collect();
        let ctx = Ctx::new(&m);
        let mut new = new_default(&ctx, TableId::Openings, None).unwrap();
        if let Obj::Opening(o) = &mut new {
            o.joints = other;
        }
        assert!(validate(&ctx, &new).unwrap_err().contains("overlaps opening"), "{:?}", validate(&ctx, &new));
        // Groups list openings in their own column.
        let RowKey::Opening(oid) = key else { panic!() };
        let g = m.add_group("HOLES", &Default::default());
        let ctx = Ctx::new(&m);
        let gkey = RowKey::Group(g);
        let mut gobj = get(&m, gkey).unwrap();
        set_cell(&ctx, TableId::Groups, Some(gkey), &mut gobj, 7, &m.openings[oid].name, None).unwrap();
        assert!(set_cell(&ctx, TableId::Groups, Some(gkey), &mut gobj, 7, "99", None).unwrap_err().contains("no opening"));
        let c = cells(&ctx, &gobj);
        assert_eq!((c[7].as_str(), c[8].as_str()), (m.openings[oid].name.as_str(), "1 opening"));
        put(&mut m, gkey, gobj);
        // Deleting the row deletes the opening and takes it out of the group.
        delete_rows(&mut m, &[key]);
        assert!(m.openings.is_empty() && m.groups[g].objects.is_empty());
    }

    #[test]
    fn generated_load_rows_are_read_only() {
        let (mut m, p, js) = bay();
        m.frame_loads.retain(|_| false);
        let mut js = js;
        order_corners(&m, &mut js);
        let la = m.add_load_area(js, Distribution::TwoWay, vec![LoadAreaLoad::uniform(p, 3e3, LoadDirection::Gravity)]);
        keystone_loads::area_to_frame::update(&mut m);
        assert!(!m.frame_loads.is_empty());
        let name = m.load_areas[la].name.clone();
        // A snow pattern with an ordinary-looking load: the generator owns it.
        let (s, _) = m.add_pattern_with_case("S", PatternType::Snow, 0.0);
        let mut snow = keystone_core::loads::snow::SnowLoads::new(keystone_core::loads::snow::SnowCode::En1991_1_3(Default::default()));
        snow.patterns.push(s);
        m.snow = Some(snow);
        let f = m.frames.ids().next().unwrap();
        m.frame_loads.push(FrameLoad::new(s, f, FrameLoadKind::uniform(LoadDirection::Gravity, 1e3)));
        let ctx = Ctx::new(&m);
        let rows = build_rows(&ctx, TableId::FrameLoads);
        let generated = rows.iter().find(|r| row_owner(&m, r.key) == Some(LoadOwner::LoadArea(la))).expect("a floor load row");
        assert!(generated.cells[9].contains(&format!("generated: floor load area {name}")), "{:?}", generated.cells);
        let mut obj = get(&m, generated.key).unwrap();
        let err = set_cell(&ctx, TableId::FrameLoads, Some(generated.key), &mut obj, 6, "5", None).unwrap_err();
        assert!(err.contains("generated by floor load area") && err.contains("Disconnect"), "{err}");
        assert!(delete_blocker(&m, generated.key).is_some());
        let snow_row = rows.iter().find(|r| row_owner(&m, r.key) == Some(LoadOwner::Snow)).expect("the snow row");
        assert!(snow_row.cells[9].contains("generated: snow loads"));
        // No new loads in a generated pattern, by Add row, by editing or by pasting.
        let sel = keystone_core::edit::Selection { frames: [f].into(), ..Default::default() };
        assert!(rows_to_add(&ctx, TableId::FrameLoads, &sel, Some(s), None, None).unwrap_err().contains("snow loads"));
        let mut new = rows_to_add(&ctx, TableId::FrameLoads, &sel, Some(p), None, None).unwrap().remove(0);
        assert!(set_cell(&ctx, TableId::FrameLoads, None, &mut new, 0, "S", None).is_err());
        let text = format!("Pattern\tFrame\tValue start\nS\t{}\t7\n", m.frames.name_of(f));
        let plan = super::paste::plan_paste(&ctx, TableId::FrameLoads, &text).unwrap();
        assert!(plan.ops.is_empty() && plan.report.skipped[0].contains("snow loads"), "{:?}", plan.report);
        // Ordinary rows stay editable.
        let plain = m.add_pattern("OWN", PatternType::Other, 0.0);
        m.frame_loads.push(FrameLoad::new(plain, f, FrameLoadKind::uniform(LoadDirection::Gravity, 1e3)));
        let key = RowKey::FrameLoad(m.frame_loads.len() - 1);
        assert_eq!(row_owner(&m, key), None);
        assert!(delete_blocker(&m, key).is_none());
    }
}
