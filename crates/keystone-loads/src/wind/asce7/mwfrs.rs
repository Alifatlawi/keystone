//! ASCE 7-22 directional procedure for the MWFRS of enclosed and partially
//! enclosed rigid (or flexible) buildings (Chapter 27, Part 1).
//!
//! In short (paraphrased): the velocity pressure at height z is
//! qz = 0.613·Kz·Kzt·Ke·V² (26.10-1, SI), qh at the mean roof height h. The
//! design pressure on a wall is p = q·Kd·G·Cp − qi·Kd·(GCpi) (27.3-1), with
//! q = qz on the windward wall and qh on the leeward wall, Cp from Figure
//! 27.3-1 (windward 0.8, leeward −0.5 … −0.2 from L/B, side walls −0.7), G
//! the gust-effect factor (26.11) and GCpi the internal pressure coefficient
//! (Table 26.13-1). The internal pressure acts on the windward and leeward
//! walls alike, so it cancels in the storey force:
//! F = (pwindward − pleeward)·B·Δz. Figure 27.3-8 gives four load cases
//! (full load in each direction; 75 % with an eccentricity of ±15 % of the
//! width; 75 % in both directions at once; 56.3 % in both with eccentricity),
//! and 27.1.5 a minimum of 16 lb/ft² on the wall area as a separate case.

use super::{gust, tables};
use crate::seismic::Direction;
use crate::trace::{TraceSection, TraceUnit};
use crate::wind::common::{WindDirectionResult, WindStoreyForce, WindStoreys, shears};
use keystone_core::wind::{Asce7Gust, Asce7Wind};

/// The parameters (one trace section) and the storey forces per direction.
/// `parapet` is the parapet height hp above the top level (m), 0 for none
/// (27.3.4: pp = qp·Kd·(GCpn), +1.5 windward and −1.0 leeward parapet, on
/// the top storey).
pub fn compute(p: &Asce7Wind, storeys: &WindStoreys, directions: &[Direction], parapet: f64) -> (TraceSection, Vec<WindDirectionResult>) {
    let n = TraceUnit::Dimensionless;
    let l = TraceUnit::Length;
    let pr = TraceUnit::Pressure;
    let mut g = TraceSection::new("ASCE 7-22 directional procedure (MWFRS): parameters");
    let v = g.input("26.5.1", "Basic wind speed (Hazard Tool)", "V", p.v, TraceUnit::Velocity);
    g.note(format!("V = {:.1} mph.", p.v / tables::MPH));
    let c = tables::exposure_constants(p.exposure);
    g.note(format!("Exposure {} (26.7.3): α = {}, zg = {} ft (Table 26.11-1).", p.exposure.label(), c.alpha, c.zg_ft));
    let kzt = g.input("26.8.2", "Topographic factor", "Kzt", p.kzt, n);
    let kd = g.input("Table 26.6-1", "Wind directionality factor (MWFRS of buildings: 0.85)", "Kd", p.kd, n);
    let ke = match p.ke {
        Some(ke) => g.input("26.9", "Ground elevation factor (given; 1 is always permitted)", "Ke", ke, n),
        None => g.value(
            "Table 26.9-1",
            "Ground elevation factor",
            "Ke",
            "e^(−0.0000362·{ze[ft]})",
            &[("ze[ft]", p.ground_elevation / tables::FOOT, n)],
            tables::ground_elevation_factor(p.ground_elevation),
            n,
        ),
    };
    let h = g.input("26.2", "Mean roof height (top level above the ground; flat roof)", "h", storeys.height(), l);
    let kh = g.value(
        "Table 26.10-1",
        "Velocity pressure exposure coefficient at h",
        "Kh",
        "2.41·({z[ft]}/{zg})^(2/{α})",
        &[("z[ft]", (h / tables::FOOT).max(tables::KZ_LOWER_FT), n), ("zg", c.zg_ft, n), ("α", c.alpha, n)],
        tables::kz(p.exposure, h),
        n,
    );
    let qh = g.value(
        "26.10-1",
        "Velocity pressure at h",
        "qh",
        "0.613·{Kh}·{Kzt}·{Ke}·({V})²",
        &[("Kh", kh, n), ("Kzt", kzt, n), ("Ke", ke, n), ("V", v, TraceUnit::Velocity)],
        tables::velocity_pressure(kh, kzt, ke, v),
        pr,
    );
    let rigid_g = match p.gust {
        Asce7Gust::Rigid => Some(g.input("26.11.1", "Gust-effect factor, rigid building", "G", 0.85, n)),
        Asce7Gust::Given(gv) => Some(g.input("26.11", "Gust-effect factor (given)", "G", gv, n)),
        Asce7Gust::RigidCalculated => {
            g.note("Rigid building: the gust-effect factor G (26.11.4) is computed per direction.");
            None
        }
        Asce7Gust::Flexible { .. } => {
            g.note("Flexible building: the gust-effect factor Gf (26.11.5) is computed per direction.");
            None
        }
    };
    let gcpi = g.input("Table 26.13-1", &format!("Internal pressure coefficient ({})", p.enclosure.label().to_lowercase()), "GCpi", tables::gcpi(p.enclosure), n);
    g.value(
        "27.3-1",
        "Internal pressure term (qi = qh), acting with both signs",
        "qi·Kd·GCpi",
        "{qh}·{Kd}·{GCpi}",
        &[("qh", qh, pr), ("Kd", kd, n), ("GCpi", gcpi, n)],
        qh * kd * gcpi,
        pr,
    );
    g.note("The internal pressure acts on the windward and the leeward wall alike and cancels in the storey forces.");
    if p.minimum {
        g.input("27.1.5", "Minimum design wind pressure on the wall area (16 lb/ft²)", "pmin", tables::MINIMUM_WALL_PRESSURE, pr);
        g.note("27.1.5: the roof area projected on a vertical plane is taken as zero (flat roof).");
    }

    let mut out = Vec::new();
    for &d in directions {
        let dl = d.label();
        let mut tr = TraceSection::new(format!("ASCE 7-22 wind along {dl}: storey forces"));
        let b = tr.input("26.2", "Building dimension normal to the wind", "B", storeys.crosswind(d), l);
        let len = tr.input("26.2", "Building dimension parallel to the wind", "L", storeys.alongwind(d), l);
        let ratio = if b > 0.0 { len / b } else { 0.0 };
        tr.value("Fig. 27.3-1", "Ratio", "L/B", "{L}/{B}", &[("L", len, l), ("B", b, l)], ratio, n);
        let cpw = tr.input("Fig. 27.3-1", "Windward wall pressure coefficient", "Cp,w", tables::CP_WINDWARD, n);
        let cpl = tr.value("Fig. 27.3-1", "Leeward wall pressure coefficient (−0.5 for L/B ≤ 1, −0.3 at 2, −0.2 for ≥ 4)", "Cp,l", "Cp({L/B})", &[("L/B", ratio, n)], tables::cp_leeward(ratio), n);
        tr.input("Fig. 27.3-1", "Side wall pressure coefficient (no net force along the wind)", "Cp,s", tables::CP_SIDE, n);
        let gd = match (rigid_g, p.gust) {
            (Some(gv), _) => gv,
            (None, Asce7Gust::Flexible { n1, damping }) => gust::flexible(p, h, b, len, n1[d.index()], damping, &mut tr),
            (None, Asce7Gust::RigidCalculated) => gust::rigid_traced(p, h, b, &mut tr),
            (None, _) => 0.85,
        };
        let pl = tr.value("27.3-1", "Leeward wall external pressure", "pl", "{qh}·{Kd}·{G}·{Cp,l}", &[("qh", qh, pr), ("Kd", kd, n), ("G", gd, n), ("Cp,l", cpl, n)], qh * kd * gd * cpl, pr);
        tr.note("Storey force F = (pw − pl)·B·Δz with pw = q̄z·Kd·G·Cp,w, q̄z from the mean of Kz over the storey's tributary wall z1…z2.");
        let mut forces = Vec::new();
        for (i, st) in storeys.storeys.iter().enumerate() {
            let nm = &st.name;
            let [z1, z2] = st.zone;
            let width = st.width[d.index()];
            let kz = tr.value(
                "Table 26.10-1",
                &format!("Storey {nm}: mean Kz over z = {z1:.3}…{z2:.3} m"),
                &format!("K̄z,{nm}"),
                "mean Kz({z1}…{z2})",
                &[("z1", z1, l), ("z2", z2, l)],
                tables::kz_mean(p.exposure, z1, z2),
                n,
            );
            let qz = tables::velocity_pressure(kz, kzt, ke, v);
            tr.value("26.10-1", &format!("Storey {nm}: velocity pressure"), &format!("q̄z,{nm}"), "0.613·{K̄z}·{Kzt}·{Ke}·({V})²", &[("K̄z", kz, n), ("Kzt", kzt, n), ("Ke", ke, n), ("V", v, TraceUnit::Velocity)], qz, pr);
            let pw = tr.value("27.3-1", &format!("Storey {nm}: windward wall external pressure"), &format!("pw,{nm}"), "{q̄z}·{Kd}·{G}·{Cp,w}", &[("q̄z", qz, pr), ("Kd", kd, n), ("G", gd, n), ("Cp,w", cpw, n)], qz * kd * gd * cpw, pr);
            let f = tr.value(
                "27.3-1",
                &format!("Storey {nm} force"),
                &format!("F{nm}"),
                "({pw} − ({pl}))·{B}·{Δz}",
                &[("pw", pw, pr), ("pl", pl, pr), ("B", width, l), ("Δz", z2 - z1, l)],
                (pw - pl) * width * (z2 - z1),
                TraceUnit::Force,
            );
            let minimum = if p.minimum {
                tr.value("27.1.5", &format!("Storey {nm} minimum force"), &format!("Fmin,{nm}"), "{pmin}·{B}·{Δz}", &[("pmin", tables::MINIMUM_WALL_PRESSURE, pr), ("B", width, l), ("Δz", z2 - z1, l)], tables::MINIMUM_WALL_PRESSURE * width * (z2 - z1), TraceUnit::Force)
            } else {
                0.0
            };
            forces.push(WindStoreyForce {
                storey: i,
                name: nm.clone(),
                height: st.height,
                zone: st.zone,
                width,
                q_windward: qz,
                q_leeward: qh,
                p_windward: pw,
                p_leeward: pl,
                force: f,
                shear: 0.0,
                minimum,
                torsional_force: f,
                envelope_torsion: 0.0,
                torsion: f * 0.15 * width,
            });
        }
        if parapet > 0.0 {
            if let Some(top) = forces.last_mut() {
                let zp = h + parapet;
                let kp = tables::kz(p.exposure, zp);
                let qp = tr.value("26.10-1", "Velocity pressure at the top of the parapet", "qp", "0.613·Kz({z})·{Kzt}·{Ke}·({V})²", &[("z", zp, l), ("Kzt", kzt, n), ("Ke", ke, n), ("V", v, TraceUnit::Velocity)], tables::velocity_pressure(kp, kzt, ke, v), pr);
                let fp = tr.value(
                    "27.3-3",
                    &format!("Parapet force on storey {} (windward GCpn = +1.5, leeward −1.0, 27.3.4)", top.name),
                    "Fp",
                    "{qp}·{Kd}·(1.5 + 1.0)·{hp}·{B}",
                    &[("qp", qp, pr), ("Kd", kd, n), ("hp", parapet, l), ("B", top.width, l)],
                    qp * kd * 2.5 * parapet * top.width,
                    TraceUnit::Force,
                );
                top.force += fp;
                top.torsional_force = top.force;
                top.torsion = top.force * 0.15 * top.width;
            }
        }
        // Wind on the wall below the lowest zone goes straight into the base.
        let below = match storeys.storeys.first() {
            Some(st) if st.zone[0] > 0.0 => {
                let kz = tables::kz_mean(p.exposure, 0.0, st.zone[0]);
                let pw = tables::velocity_pressure(kz, kzt, ke, v) * kd * gd * cpw;
                (pw - pl) * st.width[d.index()] * st.zone[0]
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
        if p.minimum {
            let fmin: f64 = forces.iter().map(|x| x.minimum).sum();
            tr.note(format!(
                "27.1.5: the minimum load ({:.2} kN) {} the design wind load ({:.2} kN) on the same wall area; it is generated as a separate case.",
                fmin / 1e3,
                if fmin > total { "exceeds" } else { "is below" },
                total / 1e3
            ));
        }
        let e = tr.value("Fig. 27.3-8", "Eccentricity of cases 2 and 4", "e", "0.15·{B}", &[("B", b, l)], 0.15 * b, l);
        tr.note(format!(
            "Cases 2 and 4: torsional moment per storey Mt = ±0.75·F·e (case 2) or ±0.563·(Fx·ex + Fy·ey) (case 4), with e = 0.15 × the storey's loaded width ({:.3} m here for the building).",
            e
        ));
        out.push(WindDirectionResult { direction: d, crosswind: b, alongwind: len, forces, base_shear: total, overturning, below, factor: gd, trace: tr });
    }
    (g, out)
}
