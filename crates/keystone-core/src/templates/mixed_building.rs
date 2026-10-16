use super::*;
use crate::groups::member_set::create_member_set;
use crate::groups::{Group, ObjectSet};
use crate::model::storeys::Storey;
use crate::{Releases, SectionList, ShellModifiers};
use crate::properties::section::PropertyModifiers;

/// Parameters of [`mixed_building`]. The defaults are the demo building.
#[derive(Debug, Clone, PartialEq)]
pub struct MixedBuilding {
    /// Bays along X and their span (m).
    pub bays_x: usize,
    pub bay_x: f64,
    /// Bays along Y and their span (m).
    pub bays_y: usize,
    pub bay_y: f64,
    /// Storey heights of the reinforced-concrete podium, bottom up (m).
    pub podium_heights: Vec<f64>,
    /// Number and height (m) of the steel storeys above the podium.
    pub steel_storeys: usize,
    pub steel_height: f64,
    /// Podium column side (square) and beam width × depth (m).
    pub podium_column: f64,
    pub podium_beam: [f64; 2],
    /// Target slab element size of the analysis-time mesh (m).
    pub mesh_size: f64,
}

impl Default for MixedBuilding {
    fn default() -> Self {
        Self {
            bays_x: 4,
            bay_x: 6.0,
            bays_y: 3,
            bay_y: 7.5,
            podium_heights: vec![4.5, 4.0],
            steel_storeys: 5,
            steel_height: 3.6,
            podium_column: 0.8,
            podium_beam: [0.5, 0.9],
            mesh_size: 1.0,
        }
    }
}

/// Names of the groups [`mixed_building`] makes, by structural role (the
/// session's builder reads them to set design parameters per role).
pub mod mixed_groups {
    pub const CONCRETE_COLUMNS: &str = "Podium columns";
    pub const CONCRETE_BEAMS: &str = "Podium beams";
    pub const STEEL_COLUMNS: &str = "Steel columns";
    /// Girders along X on the column lines: they carry the secondary beams at mid-span.
    pub const GIRDERS: &str = "Steel girders";
    /// Beams along Y on the column lines.
    pub const BEAMS: &str = "Steel beams";
    /// Infill beams along Y at mid-bay, framing into the girders.
    pub const SECONDARY: &str = "Secondary beams";
    pub const BRACES: &str = "Braces";
    pub const SLABS: &str = "Slabs";
}

/// Keystone's own steel shapes for the auto-select lists (proportions of
/// common rolled and hollow sections, not taken from any published table).
/// I-beams: (name, depth, flange width, flange thickness, web thickness).
const BEAM_SHAPES: [(&str, f64, f64, f64, f64); 9] = [
    ("I250x125", 0.250, 0.125, 0.0090, 0.0060),
    ("I300x150", 0.300, 0.150, 0.0107, 0.0071),
    ("I360x170", 0.360, 0.170, 0.0127, 0.0080),
    ("I400x180", 0.400, 0.180, 0.0135, 0.0086),
    ("I450x190", 0.450, 0.190, 0.0146, 0.0094),
    ("I500x200", 0.500, 0.200, 0.0160, 0.0102),
    ("I550x210", 0.550, 0.210, 0.0172, 0.0111),
    ("I600x220", 0.600, 0.220, 0.0190, 0.0120),
    ("I700x260", 0.700, 0.260, 0.0220, 0.0130),
];

/// H-columns: (name, depth, flange width, flange thickness, web thickness).
const COLUMN_SHAPES: [(&str, f64, f64, f64, f64); 8] = [
    ("H200x200", 0.200, 0.200, 0.0120, 0.0080),
    ("H250x250", 0.250, 0.250, 0.0140, 0.0090),
    ("H300x300", 0.300, 0.300, 0.0160, 0.0100),
    ("H300x300H", 0.310, 0.300, 0.0210, 0.0130),
    ("H350x350", 0.350, 0.350, 0.0190, 0.0120),
    ("H350x350H", 0.360, 0.350, 0.0250, 0.0150),
    ("H400x400", 0.400, 0.400, 0.0220, 0.0130),
    ("H400x400H", 0.414, 0.405, 0.0290, 0.0180),
];

/// Square hollow sections: (name, width, wall thickness).
const BRACE_SHAPES: [(&str, f64, f64); 9] = [
    ("SHS100x6", 0.100, 0.0060),
    ("SHS120x6", 0.120, 0.0060),
    ("SHS140x8", 0.140, 0.0080),
    ("SHS160x8", 0.160, 0.0080),
    ("SHS180x10", 0.180, 0.0100),
    ("SHS200x10", 0.200, 0.0100),
    ("SHS220x12", 0.220, 0.0120),
    ("SHS250x12", 0.250, 0.0120),
    ("SHS300x12", 0.300, 0.0120),
];

/// Plate stiffness factors (m11 along X, m22 along Y, m12) of the steel
/// floors' slab areas, on top of the cracked section's 0.25 (see
/// [`mixed_building`]).
pub const DECK_BENDING: [f64; 3] = [0.2, 0.02, 0.02];

/// Major-axis stiffness factor of the steel beams for composite action (see [`mixed_building`]).
pub const COMPOSITE_I33: f64 = 2.0;

fn shape_list(m: &mut Model, list: &str, sections: Vec<(String, SectionShape)>, material: MaterialId) -> SectionListId {
    let ids: Vec<SectionId> = sections.into_iter().map(|(n, s)| m.sections.insert(FrameSection::new(n, material, s))).collect();
    m.section_lists.insert(SectionList { name: list.into(), sections: ids })
}

/// Mixed steel–concrete office building: a reinforced-concrete podium with a
/// concentrically braced steel frame on top (the demo model of the
/// workflow: `keystone new mixed`, `keystone new mixed --complete`, and
/// `verification/mixed.ksm`).
///
/// **Geometry** (defaults, [`MixedBuilding`]): 4 × 3 bays of 6 m (X) by
/// 7.5 m (Y), 24 m × 22.5 m in plan; two podium storeys of 4.5 m and 4.0 m,
/// then five steel storeys of 3.6 m (26.5 m to the roof). Columns stand at
/// every grid intersection and are fixed at the base.
///
/// **Podium** (storeys 1–2): reinforced concrete C30 (f'c = 30 MPa,
/// Ec = 4700√f'c), columns 800×800, beams 500×900 on every grid line and a
/// 0.25 m slab, all monolithic (no releases). The podium is sized for
/// stiffness rather than strength: it must not be a soft storey under the
/// much stiffer braced steel storeys (ASCE 7-22 Table 12.3-2, type 1a, which
/// would rule out the equivalent lateral force procedure, Table 12.6-1), so
/// its members need little more than minimum reinforcement. Cracked-section
/// stiffness by ACI 318-19 6.6.3.1.1 as property modifiers: columns
/// 0.70 Ig, beams 0.35 Ig, slab bending 0.25; beam torsion 0.1 J
/// (compatibility torsion of the edge beams, 22.7.3.2). The reinforcement
/// (fy = 420 MPa) is a design parameter, not a material of the analysis.
///
/// **Steel superstructure** (storeys 3–7, fy = 345 MPa, A992-like): H-columns
/// continuous through the floors and spliced every two storeys (member sets
/// of two storeys from the bottom, a single storey at the top), standing on
/// the podium columns at level 2 (continuous there; a real base plate is
/// between pinned and fixed). Girders along X on the column lines carry one
/// secondary beam at mid-span; the secondary beams and the beams on the
/// column lines along Y span 7.5 m. Every steel beam has simple (shear)
/// connections: moment releases about both axes at the columns and girders,
/// torsion kept. A beam that a secondary beam or a brace frames into at
/// mid-span is drawn as two frames joined there and designed as one member
/// (a member set). The lateral system is inverted-V (chevron) braces of
/// square hollow sections in the two end bays of every façade, pinned at
/// both ends, landing on the podium columns.
///
/// **Steel floors**: a 0.15 m normal-weight concrete slab on metal deck
/// (shell, membrane + plate, at the beam centroid), cracked like the podium
/// slab (0.25). The deck ribs span X between the beams along Y (3 m), so each
/// slab area carries plate modifiers m11 = 0.2 (along the ribs), m22 =
/// m12 = 0.02 ([`DECK_BENDING`]): the slab hands the floor load to the beams
/// and does not carry it past them to the columns by two-way plate action (a
/// solid cracked 150 mm plate spanning 6–7.5 m is stiffer than the bare
/// beams and would take most of their load). The beams act compositely with
/// the slab for stiffness, I33 × 2 ([`COMPOSITE_I33`], about the effective
/// inertia of a partially composite section, AISC 360-16 Commentary I3.2),
/// and are designed conservatively as bare steel.
///
/// **Floors**: one slab area per bay, meshed at analysis time (the Auto
/// method, about `mesh_size` elements following the grid and the beams); one
/// rigid diaphragm per floor; storeys "Storey 1" … "Storey 7". Groups name
/// the structural roles ([`mixed_groups`]).
///
/// **Sections**: steel members have auto-select lists of Keystone's own
/// shapes (`BEAMS` for girders and beams, `COLUMNS`, `BRACES`); the
/// starting sections are mid-range (heavier columns lower down).
///
/// **Loads**: DEAD (self weight × 1, superimposed dead 1.5 kN/m² on every
/// slab, including a 0.5 kN/m² partition allowance, façade 6 kN/m on the
/// perimeter beams of every floor and 3 kN/m at the roof for the parapet and
/// half a storey of cladding); LIVE 2.5 kN/m² on the office floors and
/// 4.0 kN/m² on the podium floors (lobby / retail); LROOF 1.0 kN/m² roof live.
/// The mass comes from DEAD only (no element self mass, so the self weight
/// is counted once): ASCE 7-22 12.7.2 effective seismic weight for an
/// office, with the partition allowance in the superimposed dead load and no
/// storage live load.
///
/// **Cases**: DEAD, LIVE, LROOF; MODAL with 5 modes: the two translational
/// modes in each direction and the first torsional mode reach more than
/// 90 % of the mass in X and Y; above them come the vertical modes of the
/// slabs (about 0.2 s), which carry no horizontal mass and would only slow
/// the eigensolver down. RSX and RSY use the ASCE 7 design spectrum
/// SDS = 0.8, SD1 = 0.4, TL = 8 s, scaled by Ie/R = 1/6 (special
/// concentrically braced frames), for comparison (not scaled to the ELF
/// base shear, 12.9.1.4, and not in the design combinations). Basic gravity
/// combinations 1.4D and 1.2D + 1.6L + 0.5Lr; the session's builder
/// (`keystone_session::demo`) replaces them with the full ASCE 7-22 LRFD set
/// after generating the seismic (ELF) and wind loads.
///
/// **Engineering notes**: a concrete moment-frame podium under a braced
/// steel frame is a vertical combination of systems (ASCE 7-22 12.2.3); the
/// two-stage analysis of 12.2.3.2 is not implemented, so the whole building
/// is analysed with the R, Ω0 and Cd of the steel braced frame and the
/// podium needs engineering judgement (its own R and ρ, special moment frame
/// detailing to ACI 318-19 Chapter 18).
pub fn mixed_building(p: &MixedBuilding) -> Model {
    let (nx, ny) = (p.bays_x.max(1), p.bays_y.max(1));
    let (dx, dy) = (p.bay_x, p.bay_y);
    let podium = p.podium_heights.len();
    let storeys = podium + p.steel_storeys;
    let mut m = Model::new("Mixed steel-concrete building");

    // Materials and sections.
    let conc = m.materials.insert(Material::concrete("C30", 30.0e6));
    let steel = m.materials.insert(Material::steel("S345", 345.0e6, 450.0e6));
    let cracked = |i: f64, torsion: f64| PropertyModifiers { i22: i, i33: i, torsion, ..PropertyModifiers::ONE };
    let mm = |v: f64| (v * 1000.0).round() as i64;
    let (c, [bw, bd]) = (p.podium_column, p.podium_beam);
    let mut col_section = FrameSection::new(format!("C{}x{}", mm(c), mm(c)), conc, SectionShape::Rectangle { depth: c, width: c });
    col_section.modifiers = cracked(0.70, 1.0);
    let conc_col = m.sections.insert(col_section);
    let mut beam_section = FrameSection::new(format!("B{}x{}", mm(bw), mm(bd)), conc, SectionShape::Rectangle { depth: bd, width: bw });
    beam_section.modifiers = cracked(0.35, 0.1);
    let conc_beam = m.sections.insert(beam_section);
    let i_shape = |&(n, d, b, tf, tw): &(&str, f64, f64, f64, f64)| {
        (n.to_string(), SectionShape::ISection { depth: d, flange_width: b, flange_thickness: tf, web_thickness: tw })
    };
    let beam_list = shape_list(&mut m, "BEAMS", BEAM_SHAPES.iter().map(i_shape).collect(), steel);
    for &id in &m.section_lists[beam_list].sections.clone() {
        m.sections[id].modifiers.i33 = COMPOSITE_I33;
    }
    let col_list = shape_list(&mut m, "COLUMNS", COLUMN_SHAPES.iter().map(i_shape).collect(), steel);
    let tube = |&(n, b, t): &(&str, f64, f64)| {
        (n.to_string(), SectionShape::Tube { depth: b, width: b, flange_thickness: t, web_thickness: t, corner_radius: 2.0 * t })
    };
    let brace_list = shape_list(&mut m, "BRACES", BRACE_SHAPES.iter().map(tube).collect(), steel);
    let slab_section = |name: &str, t: f64, bending: f64| {
        let mut s = ShellSection::new(name, conc, ShellKind::Shell, t);
        s.bending_modifier = bending;
        s
    };
    let podium_slab = m.shell_sections.insert(slab_section("SLAB250", 0.25, 0.25));
    let steel_slab = m.shell_sections.insert(slab_section("SLAB150", 0.15, 0.25));

    // Patterns and cases. Mass from DEAD only.
    let (dead, dead_case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    let (live, live_case) = m.add_pattern_with_case("LIVE", PatternType::Live, 0.0);
    let (roof_live, roof_case) = m.add_pattern_with_case("LROOF", PatternType::RoofLive, 0.0);
    m.options.mass_source.element_self_mass = false;
    m.options.mass_source.patterns = vec![PatternFactor { pattern: dead, factor: 1.0 }];
    m.options.area_mesh = AreaMesh::new(MeshMethod::Auto { size: p.mesh_size });

    // Levels and grid.
    let mut z = vec![0.0];
    for k in 0..storeys {
        let h = if k < podium { p.podium_heights[k] } else { p.steel_height };
        z.push(z[k] + h);
    }
    m.grid = GridSystem { x: (0..=nx).map(|i| i as f64 * dx).collect(), y: (0..=ny).map(|j| j as f64 * dy).collect(), z: z.clone() };

    let mut ids = vec![vec![vec![JointId(0); storeys + 1]; ny + 1]; nx + 1];
    for (i, plane) in ids.iter_mut().enumerate() {
        for (j, col) in plane.iter_mut().enumerate() {
            for (k, id) in col.iter_mut().enumerate() {
                *id = m.add_joint([i as f64 * dx, j as f64 * dy, z[k]]);
            }
            m.joints[col[0]].restraint = restraint::FIXED;
        }
    }
    let mut groups: Vec<(&str, [u8; 3], ObjectSet)> = vec![
        (mixed_groups::CONCRETE_COLUMNS, [150, 150, 150], ObjectSet::default()),
        (mixed_groups::CONCRETE_BEAMS, [180, 180, 170], ObjectSet::default()),
        (mixed_groups::STEEL_COLUMNS, [60, 110, 200], ObjectSet::default()),
        (mixed_groups::GIRDERS, [40, 160, 160], ObjectSet::default()),
        (mixed_groups::BEAMS, [90, 170, 90], ObjectSet::default()),
        (mixed_groups::SECONDARY, [150, 200, 90], ObjectSet::default()),
        (mixed_groups::BRACES, [220, 90, 60], ObjectSet::default()),
        (mixed_groups::SLABS, [200, 200, 220], ObjectSet::default()),
    ];
    let add_to = |groups: &mut Vec<(&str, [u8; 3], ObjectSet)>, name: &str, f: FrameId| {
        groups.iter_mut().find(|g| g.0 == name).expect("group").2.frames.insert(f);
    };
    let section_named = |m: &Model, name: &str| m.sections.find(name).expect("section");

    // Columns: concrete in the podium, steel above with two-storey tiers.
    let steel_col_section = |m: &Model, k: usize| {
        // k = 0 is the first steel storey.
        let from_top = p.steel_storeys - 1 - k;
        section_named(m, if from_top >= 4 { "H350x350" } else if from_top >= 2 { "H300x300" } else { "H250x250" })
    };
    for i in 0..=nx {
        for j in 0..=ny {
            let mut tier: Vec<FrameId> = Vec::new();
            for k in 0..storeys {
                if k < podium {
                    let f = m.add_frame(ids[i][j][k], ids[i][j][k + 1], conc_col);
                    add_to(&mut groups, mixed_groups::CONCRETE_COLUMNS, f);
                } else {
                    let s = steel_col_section(&m, k - podium);
                    let f = m.add_frame(ids[i][j][k], ids[i][j][k + 1], s);
                    m.frames[f].auto_select = Some(col_list);
                    add_to(&mut groups, mixed_groups::STEEL_COLUMNS, f);
                    tier.push(f);
                    if tier.len() == 2 || k + 1 == storeys {
                        if tier.len() == 2 {
                            create_member_set(&mut m, &tier.iter().copied().collect(), None).expect("column tier");
                        }
                        tier.clear();
                    }
                }
            }
        }
    }

    // Floors.
    let perimeter = |a: [usize; 2], b: [usize; 2]| (a[0] == b[0] && (a[0] == 0 || a[0] == nx)) || (a[1] == b[1] && (a[1] == 0 || a[1] == ny));
    let mut storey_list = Vec::new();
    for k in 1..=storeys {
        let concrete = k <= podium;
        let roof = k == storeys;
        let facade = if roof { 3.0e3 } else { 6.0e3 };
        let girder = section_named(&m, "I400x180");
        let secondary = section_named(&m, "I360x170");
        // Beams on the grid lines. A steel beam that a secondary beam or a
        // brace frames into at mid-span is two frames (one member set),
        // pinned at the columns and continuous at mid-span.
        let end_bays = |n: usize| if n > 1 { vec![0, n - 1] } else { vec![0] };
        let braced_y = |i: usize, j: usize| (i == 0 || i == nx) && end_bays(ny).contains(&j);
        let line_beam = |m: &mut Model, groups: &mut Vec<(&str, [u8; 3], ObjectSet)>, a: [usize; 2], b: [usize; 2], along_x: bool| {
            let (ja, jb) = (ids[a[0]][a[1]][k], ids[b[0]][b[1]][k]);
            let mut frames = Vec::new();
            if concrete {
                let f = m.add_frame(ja, jb, conc_beam);
                add_to(groups, mixed_groups::CONCRETE_BEAMS, f);
                frames.push(f);
            } else {
                let split = along_x || braced_y(a[0], a[1]);
                let pins = |i: bool, j: bool| Releases { i: [false, false, false, false, i, i], j: [false, false, false, false, j, j] };
                if split {
                    let (pa, pb) = (m.joints[ja].position, m.joints[jb].position);
                    let mid = m.add_joint(std::array::from_fn(|c| 0.5 * (pa[c] + pb[c])));
                    frames.push(m.add_frame(ja, mid, girder));
                    frames.push(m.add_frame(mid, jb, girder));
                    m.frames[frames[0]].releases = pins(true, false);
                    m.frames[frames[1]].releases = pins(false, true);
                } else {
                    frames.push(m.add_frame(ja, jb, girder));
                    m.frames[frames[0]].releases = Releases::PINNED;
                }
                for &f in &frames {
                    m.frames[f].auto_select = Some(beam_list);
                    add_to(groups, if along_x { mixed_groups::GIRDERS } else { mixed_groups::BEAMS }, f);
                }
                if frames.len() == 2 {
                    create_member_set(m, &frames.iter().copied().collect(), None).expect("beam set");
                }
            }
            if perimeter(a, b) {
                for &f in &frames {
                    m.add_frame_load(dead, f, FrameLoadKind::uniform(LoadDirection::Gravity, facade));
                }
            }
        };
        for j in 0..=ny {
            for i in 0..nx {
                line_beam(&mut m, &mut groups, [i, j], [i + 1, j], true);
            }
        }
        for i in 0..=nx {
            for j in 0..ny {
                line_beam(&mut m, &mut groups, [i, j], [i, j + 1], false);
            }
        }
        if !concrete {
            // Secondary beams at mid-span of the girders.
            for i in 0..nx {
                for j in 0..ny {
                    let x = (i as f64 + 0.5) * dx;
                    let f = m.add_frame_between([x, j as f64 * dy, z[k]], [x, (j + 1) as f64 * dy, z[k]], secondary);
                    m.frames[f].releases = Releases::PINNED;
                    m.frames[f].auto_select = Some(beam_list);
                    add_to(&mut groups, mixed_groups::SECONDARY, f);
                }
            }
            // Chevron braces below this floor in the end bays of every façade.
            let brace = section_named(&m, "SHS180x10");
            let chevron = |m: &mut Model, groups: &mut Vec<(&str, [u8; 3], ObjectSet)>, a: [f64; 3], b: [f64; 3]| {
                let top = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, z[k]];
                for foot in [a, b] {
                    let f = m.add_frame_between(foot, top, brace);
                    m.frames[f].releases = Releases::PINNED;
                    m.frames[f].auto_select = Some(brace_list);
                    add_to(groups, mixed_groups::BRACES, f);
                }
            };
            for j in [0, ny] {
                for i in end_bays(nx) {
                    let y = j as f64 * dy;
                    chevron(&mut m, &mut groups, [i as f64 * dx, y, z[k - 1]], [(i + 1) as f64 * dx, y, z[k - 1]]);
                }
            }
            for i in [0, nx] {
                for j in end_bays(ny) {
                    let x = i as f64 * dx;
                    chevron(&mut m, &mut groups, [x, j as f64 * dy, z[k - 1]], [x, (j + 1) as f64 * dy, z[k - 1]]);
                }
            }
        }
        // Slabs and their loads.
        let slab = if concrete { podium_slab } else { steel_slab };
        for i in 0..nx {
            for j in 0..ny {
                let a = m.add_area(vec![ids[i][j][k], ids[i + 1][j][k], ids[i + 1][j + 1][k], ids[i][j + 1][k]], slab);
                if !concrete {
                    let [m11, m22, m12] = DECK_BENDING;
                    m.areas[a].modifiers = Some(ShellModifiers { m11, m22, m12, ..ShellModifiers::ONE });
                }
                groups.iter_mut().find(|g| g.0 == mixed_groups::SLABS).expect("slabs").2.areas.insert(a);
                let uniform = |v: f64| AreaLoadKind::Uniform { direction: LoadDirection::Gravity, value: v };
                m.add_area_load(dead, a, uniform(1.5e3));
                if roof {
                    m.add_area_load(roof_live, a, uniform(1.0e3));
                } else {
                    m.add_area_load(live, a, uniform(if concrete { 4.0e3 } else { 2.5e3 }));
                }
            }
        }
        // One rigid diaphragm per floor.
        let dia = m.diaphragms.insert(Diaphragm { name: format!("D{k}") });
        for (_, jt) in m.joints.iter_mut() {
            if (jt.position[2] - z[k]).abs() < 1e-6 {
                jt.diaphragm = Some(dia);
            }
        }
        storey_list.push(Storey { name: format!("Storey {k}"), elevation: z[k], height: z[k] - z[k - 1], diaphragm: Some(dia), similar_to: None });
    }
    m.set_storeys(storey_list);
    for (name, color, objects) in groups {
        m.groups.insert(Group { name: name.into(), color, objects });
    }

    // Modal, response spectrum and basic gravity combinations.
    let modal = m.cases.insert(LoadCase { name: "MODAL".into(), kind: LoadCaseKind::Modal { modes: 5, use_pdelta: false } });
    let f = m.spectra.insert(SpectrumFunction { name: "ASCE7-22".into(), kind: SpectrumKind::Asce7 { sds: 0.8, sd1: 0.4, tl: 8.0 } });
    for (name, direction) in [("RSX", 0), ("RSY", 1)] {
        m.cases.insert(LoadCase {
            name: name.into(),
            kind: LoadCaseKind::ResponseSpectrum {
                modal_case: modal,
                loads: vec![SpectrumLoad { direction, function: f, scale: 1.0 / 6.0 }],
                modal_combination: ModalCombination::Cqc,
                directional_combination: DirectionalCombination::Srss,
                damping: 0.05,
            },
        });
    }
    let (d, l, lr) = (ResultSource::Case(dead_case), ResultSource::Case(live_case), ResultSource::Case(roof_case));
    let c1 = m.add_combo("1.4D", ComboType::LinearAdd, &[(d, 1.4)]);
    let c2 = m.add_combo("1.2D+1.6L+0.5Lr", ComboType::LinearAdd, &[(d, 1.2), (l, 1.6), (lr, 0.5)]);
    m.add_combo("ENVELOPE", ComboType::Envelope, &[(ResultSource::Combo(c1), 1.0), (ResultSource::Combo(c2), 1.0)]);
    m
}
