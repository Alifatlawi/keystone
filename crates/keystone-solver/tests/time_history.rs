//! Verification of linear time history analysis against exact solutions of
//! single-degree-of-freedom oscillators and cross-checks between methods.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;
use std::f64::consts::PI;

const E: f64 = 200.0e9;

fn props(area: f64, i: f64) -> SectionProperties {
    SectionProperties {
        area,
        torsion: 1.0,
        i33: i,
        i22: i,
        ..Default::default()
    }
}

fn new_model(p: SectionProperties) -> (Model, SectionId) {
    let mut m = Model::new("time history");
    let mat = m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: 0.3,
        alpha: 1.2e-5,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    });
    let sec = m
        .sections
        .insert(FrameSection::new("S", mat, SectionShape::General(p)));
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    (m, sec)
}

/// Massless cantilever column of height `l` and bending stiffness `ei` with a
/// lumped mass on top: one lateral DOF with k = 3EI/l³ (plus a very stiff axial mode).
fn sdof(l: f64, mass: f64, ei: f64) -> (Model, JointId, f64, f64) {
    let (mut m, sec) = new_model(props(1.0e3, ei / E));
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, l]);
    m.joints[base].restraint = restraint::FIXED;
    m.joints[top].mass = [mass, mass, mass, 0.0, 0.0, 0.0];
    m.add_frame(base, top, sec);
    let k = 3.0 * ei / l.powi(3);
    (m, top, k, (k / mass).sqrt())
}

fn modal_case(m: &mut Model, modes: usize) -> CaseId {
    m.cases.insert(LoadCase {
        name: "MODAL".into(),
        kind: LoadCaseKind::Modal {
            modes,
            use_pdelta: false,
        },
    })
}

fn function(m: &mut Model, name: &str, kind: TimeFunctionKind) -> TimeFunctionId {
    m.time_functions.insert(TimeFunction {
        name: name.into(),
        kind,
    })
}

fn th_case(
    m: &mut Model,
    name: &str,
    method: TimeHistoryMethod,
    loads: Vec<TimeHistoryLoad>,
    steps: usize,
    dt: f64,
) -> CaseId {
    m.cases.insert(LoadCase {
        name: name.into(),
        kind: LoadCaseKind::LinearTimeHistory {
            method,
            loads,
            steps,
            dt,
        },
    })
}

fn modal_method(modal_case: CaseId, damping: f64) -> TimeHistoryMethod {
    TimeHistoryMethod::ModalSuperposition {
        modal_case,
        damping,
    }
}

fn ground(direction: usize, function: TimeFunctionId, scale: f64) -> TimeHistoryLoad {
    TimeHistoryLoad {
        source: TimeHistorySource::GroundAcceleration { direction },
        function,
        scale,
    }
}

fn pattern(p: PatternId, function: TimeFunctionId, scale: f64) -> TimeHistoryLoad {
    TimeHistoryLoad {
        source: TimeHistorySource::Pattern(p),
        function,
        scale,
    }
}

fn th(r: &AnalysisResults, case: CaseId) -> &TimeHistoryResult {
    r.time_history(case).expect("time history result")
}

fn history(r: &TimeHistoryResult, joint: JointId, dof: usize) -> Vec<f64> {
    r.joint_histories[&joint].iter().map(|v| v[dof]).collect()
}

fn peak_abs(values: &[f64]) -> f64 {
    values.iter().fold(0.0, |m, v| m.max(v.abs()))
}

fn assert_close(actual: f64, expected: f64, rel: f64, what: &str) {
    let err = (actual - expected).abs() / expected.abs().max(1e-300);
    assert!(
        err <= rel,
        "{what}: got {actual:.9e}, expected {expected:.9e} (rel err {err:.2e})"
    );
    println!("{what}: got {actual:.6e}, expected {expected:.6e} (rel err {err:.1e})");
}

// ---- (a) suddenly applied constant load ---------------------------------------------------

#[test]
fn step_load_peak_is_twice_static_undamped_and_matches_damped_closed_form() {
    let (l, mass, ei, f) = (4.0, 2.0e4, 5.0e6, 1.0e3);
    for zeta in [0.0f64, 0.05] {
        let (mut m, top, k, omega) = sdof(l, mass, ei);
        let modal = modal_case(&mut m, 2);
        let p = m.add_pattern("PUSH", PatternType::Other, 0.0);
        m.add_joint_load(p, top, [f, 0.0, 0.0, 0.0, 0.0, 0.0]);
        // A true step: f(t) = 1 from t = 0.
        let step = function(
            &mut m,
            "STEP",
            TimeFunctionKind::Points {
                points: vec![[0.0, 1.0], [1.0e3, 1.0]],
            },
        );
        let wd = omega * (1.0 - zeta * zeta).sqrt();
        let t_peak = PI / wd;
        let dt = t_peak / 100.0;
        let steps = 400;
        let ms = th_case(
            &mut m,
            "MS",
            modal_method(modal, zeta),
            vec![pattern(p, step, 1.0)],
            steps,
            dt,
        );
        let rayleigh = RayleighDamping {
            mass_coeff: 2.0 * zeta * omega,
            stiffness_coeff: 0.0,
        };
        let di = th_case(
            &mut m,
            "DI",
            TimeHistoryMethod::average_acceleration(rayleigh),
            vec![pattern(p, step, 1.0)],
            steps,
            dt,
        );
        let r = analyze(&m).unwrap();
        let expected = f / k * (1.0 + (-zeta * PI / (1.0 - zeta * zeta).sqrt()).exp());
        let label = format!("step load peak, zeta = {zeta}");
        assert_close(
            th(&r, ms).max.displacements[&top][0],
            expected,
            1e-9,
            &format!("{label} (modal)"),
        );
        assert_close(
            th(&r, di).max.displacements[&top][0],
            expected,
            1e-3,
            &format!("{label} (direct)"),
        );
        // The peak occurs at t = π/ωd and the base shear envelope is k·u.
        let h = history(th(&r, ms), top, 0);
        let n_peak = h
            .iter()
            .enumerate()
            .fold((0, 0.0), |b, (n, &v)| if v > b.1 { (n, v) } else { b })
            .0;
        assert_eq!(n_peak, 100, "peak at t = pi/wd");
        assert_close(
            th(&r, ms).min.base_reaction[0],
            -k * expected,
            1e-8,
            &format!("{label} base shear"),
        );
    }
}

// ---- (b) harmonic base acceleration -------------------------------------------------------

#[test]
fn harmonic_base_acceleration_reaches_steady_state_amplification() {
    let (l, mass, ei, zeta) = (3.0, 1.0e4, 4.0e6, 0.05);
    let accel_g = 0.1;
    for (ratio, cycles) in [(1.0, 30.0), (0.5, 15.0), (2.0, 60.0)] {
        let (mut m, top, _, omega) = sdof(l, mass, ei);
        let modal = modal_case(&mut m, 2);
        let forcing_period = 2.0 * PI / (ratio * omega);
        let sine = function(
            &mut m,
            "SINE",
            TimeFunctionKind::Sine {
                period: forcing_period,
                amplitude: 1.0,
                cycles,
            },
        );
        let per_cycle = 100;
        let dt = forcing_period / per_cycle as f64;
        let steps = (cycles as usize) * per_cycle;
        let ms = th_case(
            &mut m,
            "MS",
            modal_method(modal, zeta),
            vec![ground(0, sine, accel_g)],
            steps,
            dt,
        );
        let r = analyze(&m).unwrap();
        let u = history(th(&r, ms), top, 0);
        let last = &u[u.len() - 2 * per_cycle..];
        let a = accel_g * GRAVITY;
        let expected = a
            / (omega * omega)
            / ((1.0 - ratio * ratio).powi(2) + (2.0 * zeta * ratio).powi(2)).sqrt();
        assert_close(
            peak_abs(last),
            expected,
            0.01,
            &format!("steady-state amplitude, r = {ratio}"),
        );
        if ratio == 1.0 {
            // Direct integration with the same damping at resonance.
            let rayleigh = RayleighDamping {
                mass_coeff: 2.0 * zeta * omega,
                stiffness_coeff: 0.0,
            };
            let di = th_case(
                &mut m,
                "DI",
                TimeHistoryMethod::average_acceleration(rayleigh),
                vec![ground(0, sine, accel_g)],
                steps,
                dt,
            );
            let r = analyze(&m).unwrap();
            let u = history(th(&r, di), top, 0);
            assert_close(
                peak_abs(&u[u.len() - 2 * per_cycle..]),
                expected,
                0.01,
                "steady-state amplitude at resonance (direct)",
            );
        }
    }
}

// ---- (c) free vibration -------------------------------------------------------------------

fn mean_period(times: &[f64], u: &[f64], after: f64) -> f64 {
    let mut ups = Vec::new();
    for n in 1..u.len() {
        if times[n - 1] >= after && u[n - 1] < 0.0 && u[n] >= 0.0 {
            ups.push(times[n - 1] + (times[n] - times[n - 1]) * (-u[n - 1]) / (u[n] - u[n - 1]));
        }
    }
    assert!(ups.len() >= 3, "not enough cycles");
    (ups.last().unwrap() - ups[0]) / (ups.len() - 1) as f64
}

#[test]
fn free_vibration_after_a_pulse_has_the_natural_period() {
    let (l, mass, ei, f) = (4.0, 2.0e4, 5.0e6, 5.0e3);
    let (mut m, top, _, omega) = sdof(l, mass, ei);
    let period = 2.0 * PI / omega;
    let modal = modal_case(&mut m, 2);
    let p = m.add_pattern("PULSE", PatternType::Other, 0.0);
    m.add_joint_load(p, top, [f, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let pulse = function(
        &mut m,
        "PULSE",
        TimeFunctionKind::Points {
            points: vec![[0.0, 0.0], [0.05, 1.0], [0.1, 0.0]],
        },
    );
    let dt = period / 400.0;
    let steps = 400 * 6;
    let ms = th_case(
        &mut m,
        "MS",
        modal_method(modal, 0.0),
        vec![pattern(p, pulse, 1.0)],
        steps,
        dt,
    );
    let di = th_case(
        &mut m,
        "DI",
        TimeHistoryMethod::average_acceleration(RayleighDamping::default()),
        vec![pattern(p, pulse, 1.0)],
        steps,
        dt,
    );
    let r = analyze(&m).unwrap();
    for (case, what) in [
        (ms, "free vibration period (modal)"),
        (di, "free vibration period (direct)"),
    ] {
        let res = th(&r, case);
        let measured = mean_period(&res.times, &history(res, top, 0), 0.2);
        assert_close(measured, period, 1e-4, what);
    }
}

// ---- (d) modal superposition and direct integration agree ------------------------------------

/// Single-bay, two-storey plane frame with lumped floor masses.
fn two_storey_frame() -> (Model, Vec<JointId>, Vec<FrameId>) {
    let (mut m, col) = new_model(props(0.01, 2.0e-5));
    let beam_mat = m.sections[col].material;
    let beam = m.sections.insert(FrameSection::new(
        "B",
        beam_mat,
        SectionShape::General(props(0.01, 4.0e-5)),
    ));
    let (w, h, mass) = (6.0, 3.5, 1.2e4);
    let mut levels = Vec::new();
    for k in 0..3 {
        let z = k as f64 * h;
        levels.push([m.add_joint([0.0, 0.0, z]), m.add_joint([w, 0.0, z])]);
    }
    for j in levels[0] {
        m.joints[j].restraint = restraint::FIXED;
    }
    let mut columns = Vec::new();
    for k in 1..3 {
        for side in 0..2 {
            columns.push(m.add_frame(levels[k - 1][side], levels[k][side], col));
            m.joints[levels[k][side]].mass = [mass, mass, mass, 0.0, 0.0, 0.0];
        }
        m.add_frame(levels[k][0], levels[k][1], beam);
    }
    (m, vec![levels[1][0], levels[2][0]], columns)
}

/// A short synthetic accelerogram (in g) sampled every 0.01 s.
fn synthetic_record() -> TimeFunctionKind {
    let dt = 0.01;
    let values = (0..300)
        .map(|n| {
            let t = n as f64 * dt;
            let envelope = if t < 0.5 {
                t / 0.5
            } else if t < 2.0 {
                1.0
            } else {
                (-(t - 2.0) * 2.0).exp()
            };
            envelope
                * (0.30 * (2.0 * PI * t / 0.35).sin()
                    + 0.18 * (2.0 * PI * t / 0.13 + 1.0).sin()
                    + 0.12 * (2.0 * PI * t / 0.9 + 2.0).sin())
        })
        .collect();
    TimeFunctionKind::Table { dt, values }
}

#[test]
fn modal_and_direct_integration_agree_on_a_two_storey_frame() {
    let (mut m, floors, columns) = two_storey_frame();
    let modal = modal_case(&mut m, 8);
    // Lateral periods from a modal run, for the Rayleigh coefficients.
    let r0 = analyze(&m).unwrap();
    let modes = &r0.modal(modal).unwrap().modes;
    let mut lateral: Vec<f64> = modes
        .iter()
        .filter(|md| md.mass_ratio[0] > 1e-3)
        .map(|md| md.period)
        .collect();
    lateral.sort_by(|a, b| b.partial_cmp(a).unwrap());
    assert!(lateral.len() >= 2);
    let zeta = 0.05;
    let rayleigh = RayleighDamping::from_periods(lateral[0], lateral[1], zeta);

    let record = function(&mut m, "SYNTH", synthetic_record());
    let (dt, steps) = (0.002, 2000);
    let ms = th_case(
        &mut m,
        "MS",
        modal_method(modal, zeta),
        vec![ground(0, record, 1.0)],
        steps,
        dt,
    );
    let di = th_case(
        &mut m,
        "DI",
        TimeHistoryMethod::average_acceleration(rayleigh),
        vec![ground(0, record, 1.0)],
        steps,
        dt,
    );
    let r = analyze(&m).unwrap();
    let (a, b) = (th(&r, ms), th(&r, di));
    let peak = |res: &TimeHistoryResult, f: &dyn Fn(&StaticResult) -> f64| {
        f(&res.max).abs().max(f(&res.min).abs())
    };
    let roof = |s: &StaticResult| s.displacements[&floors[1]][0];
    let first = |s: &StaticResult| s.displacements[&floors[0]][0];
    let shear = |s: &StaticResult| s.base_reaction[0];
    let moment = |s: &StaticResult| s.frames[&columns[0]].forces[0][5];
    assert_close(
        peak(b, &roof),
        peak(a, &roof),
        0.01,
        "roof displacement, direct vs modal",
    );
    assert_close(
        peak(b, &first),
        peak(a, &first),
        0.01,
        "first floor displacement, direct vs modal",
    );
    assert_close(
        peak(b, &shear),
        peak(a, &shear),
        0.01,
        "base shear, direct vs modal",
    );
    assert_close(
        peak(b, &moment),
        peak(a, &moment),
        0.01,
        "column base moment, direct vs modal",
    );
    // Histories agree too (not just peaks).
    let ha = history(a, floors[1], 0);
    let hb = history(b, floors[1], 0);
    let diff = ha
        .iter()
        .zip(&hb)
        .fold(0.0f64, |d, (x, y)| d.max((x - y).abs()));
    assert!(
        diff < 0.01 * peak_abs(&ha),
        "roof histories differ by {diff:e}"
    );
    // HHT-alpha with mild numerical damping stays close for the low modes.
    let hht = th_case(
        &mut m,
        "HHT",
        TimeHistoryMethod::hht(rayleigh, -0.05),
        vec![ground(0, record, 1.0)],
        steps,
        dt,
    );
    let r = analyze(&m).unwrap();
    assert_close(
        peak(th(&r, hht), &roof),
        peak(a, &roof),
        0.01,
        "roof displacement, HHT vs modal",
    );
}

// ---- (e) envelope against the response spectrum of the same record ----------------------------

/// Exact peak relative displacement of an SDOF oscillator under the piecewise-linear
/// ground acceleration `a(t)`, integrated independently with fine RK4 sub-steps.
fn sdof_spectral_displacement(omega: f64, zeta: f64, a: &dyn Fn(f64) -> f64, duration: f64) -> f64 {
    let h = 2.0e-4;
    let n = (duration / h).ceil() as usize;
    let (mut u, mut v, mut peak) = (0.0f64, 0.0f64, 0.0f64);
    let acc = |t: f64, u: f64, v: f64| -a(t) - 2.0 * zeta * omega * v - omega * omega * u;
    for k in 0..n {
        let t = k as f64 * h;
        let (k1u, k1v) = (v, acc(t, u, v));
        let (k2u, k2v) = (
            v + 0.5 * h * k1v,
            acc(t + 0.5 * h, u + 0.5 * h * k1u, v + 0.5 * h * k1v),
        );
        let (k3u, k3v) = (
            v + 0.5 * h * k2v,
            acc(t + 0.5 * h, u + 0.5 * h * k2u, v + 0.5 * h * k2v),
        );
        let (k4u, k4v) = (v + h * k3v, acc(t + h, u + h * k3u, v + h * k3v));
        u += h / 6.0 * (k1u + 2.0 * k2u + 2.0 * k3u + k4u);
        v += h / 6.0 * (k1v + 2.0 * k2v + 2.0 * k3v + k4v);
        peak = peak.max(u.abs());
    }
    peak
}

#[test]
fn ground_motion_envelope_is_bounded_by_the_records_spectrum() {
    let (l, mass, ei, zeta) = (3.0, 1.0e4, 4.0e6, 0.05);
    let (mut m, top, k, omega) = sdof(l, mass, ei);
    let modal = modal_case(&mut m, 2);
    let record = synthetic_record();
    let duration = 6.0;
    let sd = sdof_spectral_displacement(omega, zeta, &|t| record.value(t) * GRAVITY, duration);
    let sa_g = omega * omega * sd / GRAVITY;
    let f = function(&mut m, "SYNTH", record);
    let spectrum = m.spectra.insert(SpectrumFunction {
        name: "EXACT".into(),
        kind: SpectrumKind::UserDefined {
            points: vec![[0.0, sa_g]],
        },
    });
    let rs = m.cases.insert(LoadCase {
        name: "RS".into(),
        kind: LoadCaseKind::ResponseSpectrum {
            modal_case: modal,
            loads: vec![SpectrumLoad {
                direction: 0,
                function: spectrum,
                scale: 1.0,
            }],
            modal_combination: ModalCombination::Cqc,
            directional_combination: DirectionalCombination::Srss,
            damping: zeta,
        },
    });
    let ms = th_case(
        &mut m,
        "MS",
        modal_method(modal, zeta),
        vec![ground(0, f, 1.0)],
        600,
        0.01,
    );
    let r = analyze(&m).unwrap();
    let rs_u = r.spectrum(rs).unwrap().max.displacements[&top][0];
    let rs_v = r.spectrum(rs).unwrap().max.base_reaction[0];
    let t = th(&r, ms);
    let th_u = t.max.displacements[&top][0].max(-t.min.displacements[&top][0]);
    let th_v = t.max.base_reaction[0].max(-t.min.base_reaction[0]);
    println!("spectral displacement {sd:.6e}; RS {rs_u:.6e}; TH {th_u:.6e}");
    assert!(th_u <= rs_u * (1.0 + 1e-6), "TH {th_u} exceeds RS {rs_u}");
    assert!(
        th_v <= rs_v * (1.0 + 1e-6),
        "TH base shear {th_v} exceeds RS {rs_v}"
    );
    // Output every 0.01 s samples the peak closely.
    assert_close(th_u, rs_u, 5e-3, "TH peak vs exact spectral displacement");
    assert_close(rs_v, k * sd, 1e-8, "RS base shear = k Sd");
}

// ---- (f) combinations ----------------------------------------------------------------------

#[test]
fn time_history_envelopes_enter_combinations() {
    let (mut m, top, _, omega) = sdof(4.0, 2.0e4, 5.0e6);
    let modal = modal_case(&mut m, 2);
    let (dead, dead_case) = m.add_pattern_with_case("D", PatternType::Dead, 0.0);
    m.add_joint_load(dead, top, [2.0e3, 0.0, -1.0e4, 0.0, 0.0, 0.0]);
    let f = function(
        &mut m,
        "SINE",
        TimeFunctionKind::Sine {
            period: 2.0 * PI / omega,
            amplitude: 1.0,
            cycles: 3.0,
        },
    );
    let thc = th_case(
        &mut m,
        "TH",
        modal_method(modal, 0.05),
        vec![ground(0, f, 0.2)],
        600,
        0.01,
    );
    let add = m.add_combo(
        "D+TH",
        ComboType::LinearAdd,
        &[
            (ResultSource::Case(dead_case), 1.0),
            (ResultSource::Case(thc), 1.0),
        ],
    );
    let env = m.add_combo(
        "ENV",
        ComboType::Envelope,
        &[
            (ResultSource::Case(dead_case), 1.0),
            (ResultSource::Case(thc), 1.0),
        ],
    );
    let r = analyze(&m).unwrap();
    let d = match &r.cases[&dead_case] {
        CaseResult::Static(s) => s.displacements[&top][0],
        _ => unreachable!(),
    };
    let t = th(&r, thc);
    let (tmax, tmin) = (t.max.displacements[&top][0], t.min.displacements[&top][0]);
    assert!(tmax > 0.0 && tmin < 0.0);
    let c = &r.combos[&add];
    assert_close(c.max.displacements[&top][0], d + tmax, 1e-12, "D+TH max");
    assert_close(c.min.displacements[&top][0], d + tmin, 1e-12, "D+TH min");
    let e = &r.combos[&env];
    assert_close(
        e.max.displacements[&top][0],
        d.max(tmax),
        1e-12,
        "envelope max",
    );
    assert_close(
        e.min.displacements[&top][0],
        d.min(tmin),
        1e-12,
        "envelope min",
    );
    // The case's envelope() is what tables, diagrams and the CLI use.
    let (emax, emin) = r.envelope(ResultSource::Case(thc)).unwrap();
    assert_eq!(emax.displacements[&top][0], tmax);
    assert_eq!(emin.displacements[&top][0], tmin);
}

// ---- member loads and model maintenance ------------------------------------------------------

#[test]
fn slowly_applied_member_load_reaches_the_static_solution() {
    // Fixed-fixed beam with a uniform load ramped on slowly and heavily damped.
    let (mut m, sec) = new_model(props(0.01, 1.0e-4));
    let (l, n, w, mass) = (6.0, 6, 5.0e3, 500.0);
    let joints: Vec<JointId> = (0..=n)
        .map(|k| m.add_joint([l * k as f64 / n as f64, 0.0, 0.0]))
        .collect();
    for pair in joints.windows(2) {
        m.add_frame(pair[0], pair[1], sec);
    }
    m.joints[joints[0]].restraint = restraint::FIXED;
    m.joints[joints[n]].restraint = restraint::FIXED;
    for &j in &joints[1..n] {
        m.joints[j].mass = [mass, mass, mass, 0.0, 0.0, 0.0];
    }
    let (p, static_case) = m.add_pattern_with_case("UDL", PatternType::Live, 0.0);
    for fid in m.frames.ids().collect::<Vec<_>>() {
        m.add_frame_load(p, fid, FrameLoadKind::uniform(LoadDirection::Gravity, w));
    }
    let modal = modal_case(&mut m, 10);
    let r0 = analyze(&m).unwrap();
    let t1 = r0.modal(modal).unwrap().modes[0].period;
    let ramp = function(
        &mut m,
        "RAMP",
        TimeFunctionKind::Ramp {
            rise_time: 20.0 * t1,
            amplitude: 1.0,
        },
    );
    let dt = t1 / 50.0;
    let steps = 50 * 30;
    let ms = th_case(
        &mut m,
        "MS",
        modal_method(modal, 0.5),
        vec![pattern(p, ramp, 1.0)],
        steps,
        dt,
    );
    let rayleigh = RayleighDamping::from_periods(t1, t1 / 10.0, 0.5);
    let di = th_case(
        &mut m,
        "DI",
        TimeHistoryMethod::average_acceleration(rayleigh),
        vec![pattern(p, ramp, 1.0)],
        steps,
        dt,
    );
    let r = analyze(&m).unwrap();
    let s = match &r.cases[&static_case] {
        CaseResult::Static(s) => s,
        _ => unreachable!(),
    };
    let first = m.frames.first_id().unwrap();
    let mid = joints[n / 2];
    let end_moment = s.frames[&first].forces[0][5];
    assert_close(end_moment, -w * l * l / 12.0, 1e-9, "static end moment");
    for (case, label) in [(ms, "modal"), (di, "direct")] {
        let t = th(&r, case);
        assert_close(
            t.min.frames[&first].forces[0][5],
            end_moment,
            5e-3,
            &format!("end moment ({label})"),
        );
        assert_close(
            t.min.displacements[&mid][2],
            s.displacements[&mid][2],
            5e-3,
            &format!("midspan deflection ({label})"),
        );
        assert_close(
            t.max.reactions[&joints[0]][2],
            s.reactions[&joints[0]][2],
            5e-3,
            &format!("support reaction ({label})"),
        );
        // Mid-element station: the locked (span load) part of the recovery.
        let st = &t.min.frames[&first].forces;
        let sm = &s.frames[&first].forces;
        assert_close(
            st[st.len() / 2][5],
            sm[sm.len() / 2][5],
            5e-3,
            &format!("span moment ({label})"),
        );
    }
}

#[test]
fn deleting_a_modal_case_or_pattern_cascades_to_time_history_cases() {
    let (mut m, top, _, _) = sdof(4.0, 2.0e4, 5.0e6);
    let modal = modal_case(&mut m, 2);
    let p = m.add_pattern("P", PatternType::Other, 0.0);
    m.add_joint_load(p, top, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let f = function(
        &mut m,
        "RAMP",
        TimeFunctionKind::Ramp {
            rise_time: 0.1,
            amplitude: 1.0,
        },
    );
    let ms = th_case(
        &mut m,
        "MS",
        modal_method(modal, 0.05),
        vec![ground(0, f, 1.0)],
        10,
        0.01,
    );
    let di = th_case(
        &mut m,
        "DI",
        TimeHistoryMethod::average_acceleration(RayleighDamping::default()),
        vec![pattern(p, f, 1.0), ground(0, f, 1.0)],
        10,
        0.01,
    );
    assert!(m.time_function_in_use(f));
    assert!(m.validate().iter().all(|i| i.severity != Severity::Error));
    m.delete_pattern(p);
    match &m.cases[di].kind {
        LoadCaseKind::LinearTimeHistory { loads, .. } => assert_eq!(loads.len(), 1),
        _ => unreachable!(),
    }
    m.delete_case(modal);
    assert!(m.cases.get(ms).is_none());
    assert!(m.cases.get(di).is_some());
    // Bad parameters are reported.
    if let LoadCaseKind::LinearTimeHistory { steps, method, .. } = &mut m.cases[di].kind {
        *steps = 0;
        *method = TimeHistoryMethod::DirectIntegration {
            damping: RayleighDamping::default(),
            gamma: 0.4,
            beta: 0.25,
            alpha: -0.5,
        };
    }
    let errors = m
        .validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .count();
    assert_eq!(errors, 3);
}
