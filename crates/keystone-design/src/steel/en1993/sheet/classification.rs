//! Check sheet: Classification of the cross-section parts (5.5, Table 5.2).

use super::*;

/// Classification width and thickness of a part.
pub(super) fn part_geometry(sec: &SteelSection, part: &PartClass) -> Option<(f64, f64)> {
    match (sec.shape, part.element) {
        (SteelShape::I { bf, tf, tw, .. }, "flange outstand") => Some(((bf - tw) / 2.0, tf)),
        (SteelShape::Channel { bf, tf, tw, .. }, "flange outstand") => Some((bf - tw, tf)),
        (SteelShape::I { d, tf, tw, .. } | SteelShape::Channel { d, tf, tw, .. }, "web") => {
            Some((d - 2.0 * tf, tw))
        }
        (SteelShape::Tube { tf, .. }, "flange") => Some((sec.tube_flats().0, tf)),
        (SteelShape::Tube { tw, .. }, "web") => Some((sec.tube_flats().1, tw)),
        (SteelShape::Pipe { od, t }, "wall") => Some((od, t)),
        _ => None,
    }
}

pub(super) fn classification(p: &PointInput) -> TraceSection {
    let c = p.classification;
    let eps = c.epsilon;
    let mut s = Sheet::new("Cross-section classification (5.5, Table 5.2)");
    s.note(
        "Parts are classified for the combination of NEd, My,Ed and Mz,Ed at this point. \
         Internal parts use the plastic compressed fraction α (from the plastic neutral axis \
         of the section loaded in proportion to the actions) for the class 1 and 2 limits and \
         the elastic stress ratio ψ for the class 3 limit; outstands use kσ of EN 1993-1-5 \
         Table 4.2 when the stress varies. The least favourable sign of each moment is kept.",
    );
    if c.parts.is_empty() {
        s.note(match p.sec.shape {
            SteelShape::Bar { .. } | SteelShape::Rod { .. } => {
                "Solid section: no local buckling, Class 1."
            }
            _ => "No part is in compression at this point: Class 1.",
        });
    }
    let eps_in = ("ε", eps, D);
    for part in &c.parts {
        let el = part.element;
        let ct_sym = if part.kind == PartKind::CircularHollow {
            "d/t"
        } else {
            "c/t"
        };
        match part_geometry(p.sec, part) {
            Some((w, th)) => {
                let wsym = if part.kind == PartKind::CircularHollow {
                    "d"
                } else {
                    "c"
                };
                let expr = format!("{{{wsym}}}/{{t}}");
                s.val(
                    "Table 5.2",
                    &format!("Slenderness of the {el}"),
                    ct_sym,
                    &expr,
                    &[(wsym, w, U::Length), ("t", th, U::Length)],
                    part.c_t,
                    D,
                );
            }
            None => {
                s.given(
                    "Table 5.2",
                    &format!("Slenderness of the {el}"),
                    ct_sym,
                    part.c_t,
                    D,
                );
            }
        }
        let [l1, l2, l3] = part.limits;
        match part.kind {
            PartKind::Internal => {
                s.given(
                    "Table 5.2",
                    &format!("Plastic compressed fraction of the {el}"),
                    "α",
                    part.alpha,
                    D,
                );
                s.given(
                    "Table 5.2",
                    &format!("Elastic stress ratio of the {el}"),
                    "ψ",
                    part.psi,
                    D,
                );
                let a_in = ("α", part.alpha, D);
                if part.alpha > 0.5 {
                    s.val(
                        "Table 5.2",
                        "Class 1 limit (α > 0.5)",
                        "limit 1",
                        "396·{ε}/(13·{α} − 1)",
                        &[eps_in, a_in],
                        l1,
                        D,
                    );
                    s.val(
                        "Table 5.2",
                        "Class 2 limit (α > 0.5)",
                        "limit 2",
                        "456·{ε}/(13·{α} − 1)",
                        &[eps_in, a_in],
                        l2,
                        D,
                    );
                } else {
                    s.val(
                        "Table 5.2",
                        "Class 1 limit (α ≤ 0.5)",
                        "limit 1",
                        "36·{ε}/{α}",
                        &[eps_in, a_in],
                        l1,
                        D,
                    );
                    s.val(
                        "Table 5.2",
                        "Class 2 limit (α ≤ 0.5)",
                        "limit 2",
                        "41.5·{ε}/{α}",
                        &[eps_in, a_in],
                        l2,
                        D,
                    );
                }
                let psi_in = ("ψ", part.psi, D);
                if part.psi > -1.0 {
                    s.val(
                        "Table 5.2",
                        "Class 3 limit (ψ > −1)",
                        "limit 3",
                        "42·{ε}/(0.67 + 0.33·{ψ})",
                        &[eps_in, psi_in],
                        l3,
                        D,
                    );
                } else {
                    s.val(
                        "Table 5.2",
                        "Class 3 limit (ψ ≤ −1)",
                        "limit 3",
                        "62·{ε}·(1 − {ψ})·√(−{ψ})",
                        &[eps_in, psi_in],
                        l3,
                        D,
                    );
                }
            }
            PartKind::Outstand => {
                s.val(
                    "Table 5.2",
                    "Class 1 limit (outstand)",
                    "limit 1",
                    "9·{ε}",
                    &[eps_in],
                    l1,
                    D,
                );
                s.val(
                    "Table 5.2",
                    "Class 2 limit (outstand)",
                    "limit 2",
                    "10·{ε}",
                    &[eps_in],
                    l2,
                    D,
                );
                if (l3 - 14.0 * eps).abs() <= 1e-12 * l3 {
                    s.note(format!("The {el} is in uniform compression (ψ = 1)."));
                    s.val(
                        "Table 5.2",
                        "Class 3 limit (uniform compression)",
                        "limit 3",
                        "14·{ε}",
                        &[eps_in],
                        l3,
                        D,
                    );
                } else {
                    let (k_tip, k_root) = (
                        k_sigma_outstand_tip(part.psi),
                        k_sigma_outstand_root(part.psi),
                    );
                    let tip = (21.0 * eps * k_tip.sqrt() - l3).abs()
                        <= (21.0 * eps * k_root.sqrt() - l3).abs();
                    let k = if tip { k_tip } else { k_root };
                    s.note(format!(
                        "Stress varies across the {el} (ψ = {:.3}); the larger compression is at the {} edge, \
                         so kσ comes from EN 1993-1-5 Table 4.2 for that case.",
                        part.psi,
                        if tip { "free" } else { "supported" }
                    ));
                    s.given("EN 1993-1-5 Table 4.2", "Buckling factor", "kσ", k, D);
                    s.val(
                        "Table 5.2",
                        "Class 3 limit (stress gradient)",
                        "limit 3",
                        "21·{ε}·√({kσ})",
                        &[eps_in, ("kσ", k, D)],
                        l3,
                        D,
                    );
                }
            }
            PartKind::CircularHollow => {
                s.val(
                    "Table 5.2",
                    "Class 1 limit (CHS)",
                    "limit 1",
                    "50·{ε}²",
                    &[eps_in],
                    l1,
                    D,
                );
                s.val(
                    "Table 5.2",
                    "Class 2 limit (CHS)",
                    "limit 2",
                    "70·{ε}²",
                    &[eps_in],
                    l2,
                    D,
                );
                s.val(
                    "Table 5.2",
                    "Class 3 limit (CHS)",
                    "limit 3",
                    "90·{ε}²",
                    &[eps_in],
                    l3,
                    D,
                );
            }
        }
        let r = part.c_t;
        let why = match part.class {
            SectionClass::Class1 => format!("{ct_sym} = {r:.2} ≤ {l1:.2}"),
            SectionClass::Class2 => format!("{l1:.2} < {ct_sym} = {r:.2} ≤ {l2:.2}"),
            SectionClass::Class3 => format!("{l2:.2} < {ct_sym} = {r:.2} ≤ {l3:.2}"),
            SectionClass::Class4 => format!("{ct_sym} = {r:.2} > {l3:.2}"),
        };
        s.note(format!("{el}: {why}, so {}.", part.class.label()));
    }
    s.note(format!(
        "Section class at this point: {} (the least favourable compression part, 5.5.2(6)).",
        c.class.label()
    ));
    let k = p.classes;
    s.note(format!(
        "Classes under single actions: compression {}, bending y-y {}, bending z-z {}. The \
         class in pure bending about y-y fixes Wy for lateral-torsional buckling; the class \
         under the segment design actions is used in 6.3.3.",
        k.compression.class.label(),
        k.bending_y.class.label(),
        k.bending_z.class.label()
    ));
    s.s
}
