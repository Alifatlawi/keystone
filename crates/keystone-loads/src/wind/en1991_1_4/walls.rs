//! EN 1991-1-4 wind forces on a building from the external pressures on its
//! vertical walls (5.3, 7.2.2).
//!
//! In short (paraphrased): the external pressure on a surface is
//! we = qp(ze)·cpe (5.1); the force on the structure is the sum of the
//! pressures times the reference areas, times cs·cd (5.5). For the walls of
//! a rectangular building cpe,10 of the windward wall (zone D) and the
//! leeward wall (zone E) come from Table 7.1 by h/d; the windward wall's
//! reference heights ze follow Figure 7.4. Where the windward and leeward
//! pressures are applied together, the lack of correlation between them may
//! be allowed for by 0.85 for h/d ≤ 1, 1 for h/d ≥ 5 (7.2.2(3)). Internal
//! pressures and the side-wall pressures (zones A–C) give no net force along
//! the wind. The leeward and side walls take the reference height as the
//! building height (7.2.2(1) note, recommended procedure). For buildings
//! susceptible to torsion, the recommended procedure of 7.1.2(2) note a) is
//! the pressure distribution of Figure 7.1: zone D varying linearly from zero
//! at one edge to its full value at the other, zone E uniform.

use super::profile::{self, HeightCase};
use super::structural;
use super::tables::{self, Zone};
use crate::seismic::Direction;
use crate::trace::{TraceSection, TraceUnit};
use crate::wind::common::{WindDirectionResult, WindStoreyForce, WindStoreys, shears};
use keystone_core::wind::{En1991Wind, StructuralFactor};

pub fn compute(p: &En1991Wind, storeys: &WindStoreys, directions: &[Direction]) -> (TraceSection, Vec<WindDirectionResult>) {
    let n = TraceUnit::Dimensionless;
    let l = TraceUnit::Length;
    let pr = TraceUnit::Pressure;
    let vel = TraceUnit::Velocity;
    let mut g = TraceSection::new("EN 1991-1-4 wind on the building: parameters");
    let vb0 = g.input("4.2(1)", "Fundamental value of the basic wind velocity", "vb,0", p.vb0, vel);
    let cdir = g.input("4.2(2)", "Directional factor", "cdir", p.cdir, n);
    let cseason = g.input("4.2(2)", "Season factor", "cseason", p.cseason, n);
    let vb = g.value("4.1", "Basic wind velocity", "vb", "{cdir}·{cseason}·{vb,0}", &[("cdir", cdir, n), ("cseason", cseason, n), ("vb,0", vb0, vel)], profile::basic_velocity(p), vel);
    let (z0, zmin) = tables::terrain(p.terrain);
    g.note(format!("Terrain category {} ({}).", p.terrain.label(), p.terrain.description().to_lowercase()));
    g.input("Table 4.1", "Roughness length", "z0", z0, l);
    g.input("Table 4.1", "Minimum height", "zmin", zmin, l);
    let kr = g.value("4.5", "Terrain factor", "kr", "0.19·({z0}/0.05)^0.07", &[("z0", z0, l)], profile::terrain_factor(z0), n);
    let co = g.input("4.3.3", "Orography factor (constant over the height)", "co", p.co, n);
    let rho = g.input("4.5(1)", "Air density (kg/m³)", "ρ", p.rho, n);
    let ki = g.input("4.4(1)", "Turbulence factor", "kI", p.ki, n);
    g.value("4.10", "Basic velocity pressure", "qb", "0.5·{ρ}·({vb})²", &[("ρ", rho, n), ("vb", vb, vel)], 0.5 * rho * vb * vb, pr);
    let h = g.input("7.2.2", "Building height (top level above the ground; flat roof)", "h", storeys.height(), l);
    if h > tables::ZMAX {
        g.note("The profile of Section 4 is defined up to zmax = 200 m.");
    }
    let ph = profile::profile(p, h);
    g.value("4.4", "Roughness factor at h", "cr(h)", "{kr}·ln({z}/{z0})", &[("kr", kr, n), ("z", ph.z, l), ("z0", z0, l)], ph.cr, n);
    g.value("4.3", "Mean wind velocity at h", "vm(h)", "{cr}·{co}·{vb}", &[("cr", ph.cr, n), ("co", co, n), ("vb", vb, vel)], ph.vm, vel);
    g.value("4.7", "Turbulence intensity at h", "Iv(h)", "{kI}/({co}·ln({z}/{z0}))", &[("kI", ki, n), ("co", co, n), ("z", ph.z, l), ("z0", z0, l)], ph.iv, n);
    let qph = g.value(
        "4.8",
        "Peak velocity pressure at h",
        "qp(h)",
        "(1 + 7·{Iv})·0.5·{ρ}·({vm})²",
        &[("Iv", ph.iv, n), ("ρ", rho, n), ("vm", ph.vm, vel)],
        ph.qp,
        pr,
    );
    let given_cscd = match p.structural {
        StructuralFactor::Given(c) => Some(g.input("6.2", "Structural factor (given; 1 for h < 15 m and the other cases of 6.2(1))", "cscd", c, n)),
        StructuralFactor::Detailed { .. } => {
            g.note("Structural factor cs·cd by the detailed procedure (6.3.1, Annex B), per direction.");
            None
        }
    };
    g.note("Internal pressures act on the windward and leeward walls alike and the side-wall zones A–C act across the wind: neither gives a net force along the wind.");
    g.note("The leeward wall (zone E) uses qp at the building height h.");

    let mut out = Vec::new();
    for &d in directions {
        let dl = d.label();
        let mut tr = TraceSection::new(format!("EN 1991-1-4 wind along {dl}: storey forces"));
        let b = tr.input("7.2.2", "Crosswind dimension", "b", storeys.crosswind(d), l);
        let dd = tr.input("7.2.2", "Inwind dimension", "d", storeys.alongwind(d), l);
        let hd = tr.value("Table 7.1", "Ratio", "h/d", "{h}/{d}", &[("h", h, l), ("d", dd, l)], if dd > 0.0 { h / dd } else { 0.0 }, n);
        let case = profile::height_case(h, b);
        tr.note(match case {
            HeightCase::Low => "Figure 7.4, h ≤ b: the windward wall has one part with ze = h.".to_string(),
            HeightCase::Medium => format!("Figure 7.4, b < h ≤ 2b: windward wall ze = b = {b:.3} m up to z = b, ze = h above."),
            HeightCase::Tall => format!("Figure 7.4, h > 2b: ze = b up to z = b, ze = h from z = h − b = {:.3} m, strips between with ze at the top of each storey's part.", h - b),
        });
        let cscd = match (given_cscd, p.structural) {
            (Some(c), _) => c,
            (None, StructuralFactor::Detailed { n1, delta }) => structural::detailed_traced(p, b, h, n1[d.index()], delta[d.index()], &mut tr),
            (None, StructuralFactor::Given(c)) => c,
        };
        let e = tr.value("7.2.2(2)", "Zone extent (Figure 7.5)", "e", "min({b}, 2·{h})", &[("b", b, l), ("h", h, l)], b.min(2.0 * h), l);
        if e >= dd {
            tr.note("e ≥ d: the side walls have zones A and B only (Figure 7.5).");
        }
        let mut cpe = [0.0; 5];
        for z in Zone::ALL {
            cpe[z as usize] = tr.value("Table 7.1", &format!("External pressure coefficient, zone {}", z.label()), &format!("cpe,10,{}", z.label()), "cpe,10({h/d})", &[("h/d", hd, n)], tables::cpe10(z, hd), n);
        }
        if hd > 5.0 {
            tr.note("h/d > 5: Table 7.1 is used with the h/d = 5 values; the code points to 7.6–7.8 and 7.9.2 for the total wind loading.");
        }
        let (cd, ce) = (cpe[Zone::D as usize], cpe[Zone::E as usize]);
        let psi = if p.correlation {
            tr.value("7.2.2(3)", "Lack of correlation (0.85 for h/d ≤ 1, 1 for h/d ≥ 5)", "ψ", "ψ({h/d})", &[("h/d", hd, n)], tables::correlation_factor(hd), n)
        } else {
            tr.input("7.2.2(3)", "Lack of correlation not applied", "ψ", 1.0, n)
        };
        let wl = tr.value("5.1", "Leeward wall external pressure", "we,E", "{qp(h)}·{cpe,E}", &[("qp(h)", qph, pr), ("cpe,E", ce, n)], qph * ce, pr);
        tr.note("Storey force F = cs·cd·ψ·Σ (qp(ze)·cpe,D − we,E)·b·Δz over the parts of the storey's tributary wall.");
        let mut forces = Vec::new();
        for (i, st) in storeys.storeys.iter().enumerate() {
            let nm = &st.name;
            let width = st.width[d.index()];
            let [z1, z2] = st.zone;
            let parts = profile::windward_parts(h, b, z1, z2);
            let mut q_area = 0.0;
            for &(a, c, ze) in &parts {
                let pz = profile::profile(p, ze);
                let q = tr.value(
                    "4.8",
                    &format!("Storey {nm}: peak velocity pressure for z = {a:.3}…{c:.3} m, reference height ze = {ze:.3} m"),
                    &format!("qp,{nm}"),
                    "(1 + 7·{Iv})·0.5·{ρ}·({vm})²",
                    &[("Iv", pz.iv, n), ("ρ", rho, n), ("vm", pz.vm, vel)],
                    pz.qp,
                    pr,
                );
                q_area += q * (c - a);
            }
            let dz = z2 - z1;
            let qw = if dz > 0.0 { q_area / dz } else { qph };
            let ww = tr.value("5.1", &format!("Storey {nm}: windward wall external pressure"), &format!("we,D,{nm}"), "{qp}·{cpe,D}", &[("qp", qw, pr), ("cpe,D", cd, n)], qw * cd, pr);
            let f = tr.value(
                "5.5",
                &format!("Storey {nm} force"),
                &format!("F{nm}"),
                "{cscd}·{ψ}·({we,D} − ({we,E}))·{b}·{Δz}",
                &[("cscd", cscd, n), ("ψ", psi, n), ("we,D", ww, pr), ("we,E", wl, pr), ("b", width, l), ("Δz", dz, l)],
                cscd * psi * (ww - wl) * width * dz,
                TraceUnit::Force,
            );
            let (torsional_force, torsion) = if p.torsion {
                let ft = tr.value(
                    "7.1.2",
                    &format!("Storey {nm} force, Figure 7.1 distribution (zone D triangular)"),
                    &format!("FT{nm}"),
                    "{cscd}·(0.5·{we,D} − ({we,E}))·{b}·{Δz}",
                    &[("cscd", cscd, n), ("we,D", ww, pr), ("we,E", wl, pr), ("b", width, l), ("Δz", dz, l)],
                    cscd * (0.5 * ww - wl) * width * dz,
                    TraceUnit::Force,
                );
                let mt = tr.value(
                    "7.1.2",
                    &format!("Storey {nm} torsional moment of Figure 7.1 (zone D resultant at b/6 from the middle)"),
                    &format!("MT{nm}"),
                    "{cscd}·0.5·{we,D}·{b}·{Δz}·{b}/6",
                    &[("cscd", cscd, n), ("we,D", ww, pr), ("b", width, l), ("Δz", dz, l)],
                    cscd * 0.5 * ww * width * dz * width / 6.0,
                    TraceUnit::Moment,
                );
                (ft, mt)
            } else {
                (0.0, 0.0)
            };
            forces.push(WindStoreyForce {
                storey: i,
                name: nm.clone(),
                height: st.height,
                zone: st.zone,
                width,
                q_windward: qw,
                q_leeward: qph,
                p_windward: ww,
                p_leeward: wl,
                force: f,
                shear: 0.0,
                minimum: 0.0,
                torsional_force,
                envelope_torsion: 0.0,
                torsion,
            });
        }
        let below = match storeys.storeys.first() {
            Some(st) if st.zone[0] > 0.0 => {
                let q: f64 = profile::windward_parts(h, b, 0.0, st.zone[0]).iter().map(|&(a, c, ze)| profile::profile(p, ze).qp * (c - a)).sum();
                cscd * psi * (q * cd - wl * st.zone[0]) * st.width[d.index()]
            }
            _ => 0.0,
        };
        let f: Vec<f64> = forces.iter().map(|x| x.force).collect();
        for (x, s) in forces.iter_mut().zip(shears(&f)) {
            x.shear = s;
        }
        let total: f64 = f.iter().sum();
        let overturning: f64 = forces.iter().map(|x| x.force * x.height).sum();
        tr.input("", "Total storey force (base shear of the applied loads)", "ΣF", total, TraceUnit::Force);
        if below > 0.0 {
            tr.note(format!("The wind on the wall below z = {:.3} m ({:.2} kN) goes straight into the base and is not applied.", storeys.storeys[0].zone[0], below / 1e3));
        }
        // 5.3(4): friction may be neglected when the parallel surfaces are at most 4 × the perpendicular ones.
        let parallel = 2.0 * dd * h + dd * b;
        let perpendicular = 2.0 * b * h;
        if parallel > 4.0 * perpendicular {
            tr.note("The walls and roof parallel to the wind exceed 4 × the walls across it: friction forces (7.5) are not negligible (5.3(4)) and are not included.");
        }
        if p.torsion {
            tr.note("Torsion (7.1.2(2) note a), Figure 7.1): zone D varies linearly from 0 at one edge to we,D at the other, zone E is uniform; the lack-of-correlation factor is not applied to this distribution. Generated with the full edge on either side.");
        }
        out.push(WindDirectionResult { direction: d, crosswind: b, alongwind: dd, forces, base_shear: total, overturning, below, factor: cscd, trace: tr });
    }
    (g, out)
}
