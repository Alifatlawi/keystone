//! EN 1991-1-3:2003 (+AC:2009, +A1:2015) snow loads on roofs, persistent and
//! transient design situations (5.2(3)a): s = μi·Ce·Ct·sk (5.2(3), Eq. 5.1).
//!
//! * Table 5.2 / Figure 5.1: μ1 = 0.8 for 0° ≤ α ≤ 30°, 0.8·(60 − α)/30
//!   for 30° < α < 60°, 0 for α ≥ 60°; not below 0.8 where snow fences,
//!   other obstructions or a parapet at the lower edge keep the snow from
//!   sliding off (5.3.2(2), 5.3.3(3)).
//! * Monopitch roofs (5.3.2, Figure 5.2): μ1(α) for the undrifted and the
//!   drifted arrangement alike (one pattern).
//! * Duopitch roofs (5.3.3, Figure 5.3): case (i) undrifted μ1(α1) and
//!   μ1(α2); cases (ii) and (iii) drifted, half of μ1 on one side.
//! * Flat roofs are monopitch roofs with α = 0.
//!
//! sk is the National Annex value for the site (Annex C maps are not built
//! in); Ce and Ct are inputs with the recommended values offered.

use super::profile::{Piece, Profile};
use super::roof::{RoofGeometry, Shape};
use super::{SnowPattern, TraceSection, TraceUnit};
use keystone_core::snow::{En1991Snow, SnowRoof};

/// Snow load shape coefficient μ1 of Table 5.2 for a pitch α (degrees).
pub fn mu1(alpha: f64) -> f64 {
    if alpha <= 30.0 {
        0.8
    } else if alpha < 60.0 {
        0.8 * (60.0 - alpha) / 30.0
    } else {
        0.0
    }
}

/// μ1 with the 0.8 floor where the snow cannot slide off (5.3.2(2), 5.3.3(3)).
pub fn mu1_roof(alpha: f64, obstructed: bool) -> f64 {
    let m = mu1(alpha);
    if obstructed { m.max(0.8) } else { m }
}

/// The recommended exposure coefficients of Table 5.1 with their topography.
pub const EXPOSURE: [(&str, f64, &str); 3] = [
    ("Windswept", 0.8, "flat unobstructed areas exposed on all sides without, or little, shelter afforded by terrain, higher construction works or trees"),
    ("Normal", 1.0, "areas where there is no significant removal of snow by wind on construction work, because of terrain, other construction works or trees"),
    ("Sheltered", 1.2, "areas in which the construction work being considered is considerably lower than the surrounding terrain or surrounded by high trees and/or surrounded by higher construction works"),
];

/// Parameters, per-roof traces and the patterns (load arrangements).
pub fn compute(p: &En1991Snow, roofs: &[(&SnowRoof, &RoofGeometry)]) -> (TraceSection, Vec<TraceSection>, Vec<SnowPattern>) {
    let mut par = TraceSection::new("EN 1991-1-3 parameters");
    let d = TraceUnit::Dimensionless;
    let sk = par.input("4.1 / NA", "Characteristic ground snow load", "sk", p.sk, TraceUnit::Pressure);
    let ce = par.input("5.2(7), Table 5.1", "Exposure coefficient", "Ce", p.ce, d);
    let ct = par.input("5.2(8)", "Thermal coefficient", "Ct", p.ct, d);
    par.note(format!(
        "Site for the combination factors (EN 1990 Table A1.1): {}.",
        match p.site() {
            keystone_core::SnowSite::High => "altitude above 1000 m or Finland, Iceland, Norway, Sweden (ψ0 = 0.70, ψ1 = 0.50, ψ2 = 0.20)",
            keystone_core::SnowSite::Low => "altitude 1000 m or less (ψ0 = 0.50, ψ1 = 0.20, ψ2 = 0)",
        }
    ));
    par.note("Persistent and transient design situations; exceptional snow loads and exceptional drifts (Annexes A, B) are not generated.");
    let base = ce * ct * sk;

    // μ1 per side and the loads.
    let mut traces = Vec::new();
    let mut sides: Vec<Vec<(f64, f64)>> = Vec::new(); // per roof: (μ1, s) per side
    for (roof, g) in roofs {
        let mut tr = TraceSection::new(format!("Roof {}: {}", roof.name, g.shape.label().to_lowercase()));
        let clause = match g.shape {
            Shape::Flat | Shape::Monopitch => "5.3.2, Table 5.2",
            Shape::Duopitch => "5.3.3, Table 5.2",
        };
        let mut v = Vec::new();
        for (k, s) in g.sides.iter().enumerate() {
            let sym = if g.sides.len() > 1 { format!("α{}", k + 1) } else { "α".into() };
            let a = tr.input("", &format!("Pitch, {}", s.name), &sym, s.pitch, d);
            let m = mu1(a);
            let msym = format!("μ1({sym})");
            let m = if a <= 30.0 {
                tr.value(clause, "Snow load shape coefficient (0° ≤ α ≤ 30°)", &msym, "0.8", &[], m, d)
            } else if a < 60.0 {
                tr.value(clause, "Snow load shape coefficient (30° < α < 60°)", &msym, "0.8·(60 − {α})/30", &[("α", a, d)], m, d)
            } else {
                tr.value(clause, "Snow load shape coefficient (α ≥ 60°)", &msym, "0", &[], m, d)
            };
            let m = if roof.obstructed && m < 0.8 {
                tr.note("Snow fences, obstructions or a parapet at the eaves: μ1 not below 0.8 (5.3.2(2), 5.3.3(3)).");
                tr.value("5.3.3(3)", "Shape coefficient, snow kept from sliding", &msym, "0.8", &[], 0.8, d)
            } else {
                m
            };
            let s_load = tr.value("5.2(3), Eq. 5.1", &format!("Roof snow load, {}", s.name), &format!("s({sym})"), "{μ1}·{Ce}·{Ct}·{sk}", &[
                ("μ1", m, d),
                ("Ce", ce, d),
                ("Ct", ct, d),
                ("sk", sk, TraceUnit::Pressure),
            ], m * base, TraceUnit::Pressure);
            v.push((m, s_load));
        }
        if g.shape == Shape::Duopitch {
            tr.note("Drifted cases (ii) and (iii): half of μ1 on one slope, μ1 on the other (Figure 5.3).");
        } else {
            tr.note("Monopitch and flat roofs: the same arrangement for undrifted and drifted snow (5.3.2(3)).");
        }
        traces.push(tr);
        sides.push(v);
    }

    // Arrangements: (i) everywhere, then the drifted cases of each duopitch roof.
    let side_piece = |g: &RoofGeometry, k: usize, mu: f64, factor: f64, what: &str, clause: &str| {
        let s = &g.sides[k];
        Piece::uniform(s.u, factor * mu * base, factor * mu, what.to_string(), clause.to_string())
    };
    let undrifted = |r: usize| {
        let g = roofs[r].1;
        let clause = if g.shape == Shape::Duopitch { "5.3.3, Fig. 5.3 (i)" } else { "5.3.2, Fig. 5.2" };
        Profile::new((0..g.sides.len()).map(|k| side_piece(g, k, sides[r][k].0, 1.0, "μ1·Ce·Ct·sk", clause)).collect())
    };
    let mut patterns = vec![SnowPattern {
        suffix: String::new(),
        title: "Undrifted".into(),
        clause: "5.3.2 / 5.3.3 case (i)".into(),
        profiles: (0..roofs.len()).map(undrifted).collect(),
    }];
    let named = roofs.len() > 1;
    for (r, (roof, g)) in roofs.iter().enumerate() {
        if g.shape != Shape::Duopitch {
            continue;
        }
        for (case, half) in [("ii", 0usize), ("iii", 1usize)] {
            let mut profiles: Vec<Profile> = (0..roofs.len()).map(undrifted).collect();
            profiles[r] = Profile::new(
                (0..2)
                    .map(|k| {
                        let f = if k == half { 0.5 } else { 1.0 };
                        let what = if k == half { "0.5·μ1·Ce·Ct·sk" } else { "μ1·Ce·Ct·sk" };
                        side_piece(g, k, sides[r][k].0, f, what, &format!("5.3.3, Fig. 5.3 ({case})"))
                    })
                    .collect(),
            );
            let lower = &g.sides[half].name;
            patterns.push(SnowPattern {
                suffix: if named { format!("-{}-{case}", roof.name) } else { format!("-{case}") },
                title: format!("Drifted ({case}){}: half on the {lower}", if named { format!(", roof {}", roof.name) } else { String::new() }),
                clause: format!("5.3.3 case ({case})"),
                profiles,
            });
        }
    }
    (par, traces, patterns)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_5_2() {
        assert_eq!(mu1(0.0), 0.8);
        assert_eq!(mu1(30.0), 0.8);
        assert!((mu1(45.0) - 0.4).abs() < 1e-12);
        assert_eq!(mu1(60.0), 0.0);
        assert_eq!(mu1(70.0), 0.0);
        assert_eq!(mu1_roof(70.0, true), 0.8);
        assert_eq!(mu1_roof(70.0, false), 0.0);
    }
}
