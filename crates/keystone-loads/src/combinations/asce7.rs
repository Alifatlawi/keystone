//! ASCE 7 strength (LRFD) and allowable-stress (ASD) basic combinations.

use keystone_core::{NotionalDirection, ResultSource};
use super::*;

#[derive(Debug, Clone, PartialEq)]
pub struct Asce7Options {
    /// Strength design (LRFD) combinations, section 2.3.
    pub lrfd: bool,
    /// Allowable stress design combinations, section 2.4.
    pub asd: bool,
    /// Design spectral acceleration SDS for the vertical seismic effect 0.2 SDS D.
    pub sds: f64,
    /// Redundancy factor rho applied to the seismic action.
    pub rho: f64,
    /// Load factor on L in LRFD combinations 3, 4 and 5 (1.0; 0.5 where permitted).
    pub live_factor: f64,
    pub max_combos: usize,
    /// Add the notional loads to every combination, not only to the
    /// gravity-only ones (AISC 360-16 C2.2b(4): required when the ratio of
    /// second-order to first-order drift exceeds 1.7, and wanted with the
    /// τb = 1 option of C2.3(c)).
    pub notional_in_all: bool,
    /// Overstrength factor Ω0: also generate the seismic combinations with
    /// the seismic load effect including overstrength, Emh = Ω0·QE in place of
    /// ρ·QE (12.4.3), as their own groups ("LRFD Ω0", "ASD Ω0") for the
    /// elements the code requires them for.
    pub overstrength: Option<f64>,
}

impl Default for Asce7Options {
    fn default() -> Self {
        Self { lrfd: true, asd: true, sds: 0.0, rho: 1.0, live_factor: 1.0, max_combos: 500, notional_in_all: false, overstrength: None }
    }
}

/// An ASCE load alternative (one action in one direction).
pub(super) fn asce_alts(actions: &[Action], pick: &dyn Fn(ActionCategory) -> bool) -> Vec<Opt> {
    let labs = labels(actions, &|a| match a.category {
        ActionCategory::RoofLive | ActionCategory::Imposed(ImposedCategory::H) => "Lr".into(),
        ActionCategory::Snow(_) => "S".into(),
        ActionCategory::Wind => "W".into(),
        ActionCategory::Seismic => "E".into(),
        ActionCategory::Other => "R".into(),
        _ => "L".into(),
    });
    actions.iter().zip(&labs).filter(|(a, _)| pick(a.category)).flat_map(|(a, l)| signed_options(a, l)).collect()
}

pub(super) fn or_none(v: &[Opt]) -> Vec<Option<Opt>> {
    if v.is_empty() { vec![None] } else { v.iter().cloned().map(Some).collect() }
}

pub(super) fn scaled(o: &Opt, f: f64) -> Term {
    term(o.source, o.sign * f, &o.label)
}

/// Generates the ASCE 7-22 LRFD (2.3) and ASD (2.4) basic combinations.
pub fn generate_asce7(actions: &[Action], opts: &Asce7Options) -> Generated {
    let mut sink = Sink::new(opts.max_combos);
    let mut warnings = Vec::new();
    let skipped: Vec<&str> = actions
        .iter()
        .filter(|a| matches!(a.category, ActionCategory::Temperature | ActionCategory::Prestress | ActionCategory::Accidental))
        .map(|a| a.name.as_str())
        .collect();
    if !skipped.is_empty() {
        warnings.push(format!("No basic ASCE 7 combination covers: {}. Add them by hand where required.", skipped.join(", ")));
    }
    if !actions.iter().any(|a| a.category == ActionCategory::Permanent) {
        warnings.push("No permanent action (D) is defined.".to_string());
    }
    let dead = |f: f64| -> Vec<Term> {
        actions.iter().filter(|a| a.category == ActionCategory::Permanent).map(|a| term(a.source, f, "D")).collect()
    };
    let live = |f: f64| -> Vec<Term> {
        actions
            .iter()
            .filter(|a| matches!(a.category, ActionCategory::Live | ActionCategory::Imposed(_)) && a.category != ActionCategory::Imposed(ImposedCategory::H))
            .map(|a| term(a.source, f, "L"))
            .collect()
    };
    let has_live = !live(1.0).is_empty();
    let lr_s_r = asce_alts(actions, &|c| matches!(c, ActionCategory::RoofLive | ActionCategory::Imposed(ImposedCategory::H) | ActionCategory::Snow(_) | ActionCategory::Other));
    let snow = asce_alts(actions, &|c| matches!(c, ActionCategory::Snow(_)));
    let wind = asce_alts(actions, &|c| c == ActionCategory::Wind);
    let quake = asce_alts(actions, &|c| c == ActionCategory::Seismic);
    let sds = opts.sds;
    let rho = opts.rho;
    let lf = opts.live_factor;
    let cat = |t: &[Vec<Term>]| t.iter().flatten().cloned().collect::<Vec<Term>>();
    let opt_term = |o: &Option<Opt>, f: f64| -> Vec<Term> { o.as_ref().map(|o| vec![scaled(o, f)]).unwrap_or_default() };
    // Notional loads (AISC 360-16 C2.2b): gravity-only combinations, or all of
    // them with `notional_in_all`, get one variant per direction and sign in
    // which every notional action takes the factor of its gravity action.
    let notional: Vec<(&Action, ResultSource, NotionalDirection)> = actions
        .iter()
        .filter_map(|a| match a.category {
            ActionCategory::Notional { gravity, direction } => Some((a, gravity, direction)),
            _ => None,
        })
        .collect();
    let mut directions: Vec<NotionalDirection> = notional.iter().map(|n| n.2).collect();
    directions.sort();
    directions.dedup();
    let variants = |terms: Vec<Term>, gravity_only: bool| -> Vec<Vec<Term>> {
        if notional.is_empty() || !(gravity_only || opts.notional_in_all) {
            return vec![terms];
        }
        let mut out = Vec::new();
        for &dir in &directions {
            let in_dir: Vec<_> = notional.iter().filter(|n| n.2 == dir).collect();
            let signs: &[f64] = if in_dir.iter().any(|n| n.0.both_signs) { &[1.0, -1.0] } else { &[1.0] };
            for &sign in signs {
                let mut t = terms.clone();
                for (action, gravity, _) in in_dir.iter().copied() {
                    let of_gravity: Vec<&Term> = terms.iter().filter(|x| x.source == *gravity).collect();
                    let factor: f64 = of_gravity.iter().map(|x| x.factor).sum();
                    if factor != 0.0 {
                        let label = format!("N{}({})", dir.label(), of_gravity[0].label);
                        t.push(term(action.source, sign * factor, &label));
                    }
                }
                out.push(t);
            }
        }
        out
    };

    if opts.lrfd {
        let go_with = |sink: &mut Sink, n: &str, terms: Vec<Term>, gravity_only: bool| {
            sink.begin("LRFD", "LRFD", &format!("LRFD {n}"));
            variants(terms, gravity_only).into_iter().all(|t| sink.push(t))
        };
        let go = |sink: &mut Sink, n: &str, terms: Vec<Term>| go_with(sink, n, terms, false);
        let grav = |sink: &mut Sink, n: &str, terms: Vec<Term>| go_with(sink, n, terms, true);
        'lrfd: {
            if !grav(&mut sink, "1", dead(1.4)) {
                break 'lrfd;
            }
            // 2: 1.2D + 1.6L + 0.5(Lr or S or R)
            if has_live || !lr_s_r.is_empty() {
                for x in or_none(&lr_s_r) {
                    if !grav(&mut sink, "2", cat(&[dead(1.2), live(1.6), opt_term(&x, 0.5)])) {
                        break 'lrfd;
                    }
                }
            }
            // 3: 1.2D + 1.6(Lr or S or R) + (L or 0.5W)
            for x in &lr_s_r {
                if has_live && !grav(&mut sink, "3", cat(&[dead(1.2), vec![scaled(x, 1.6)], live(lf)])) {
                    break 'lrfd;
                }
                for w in &wind {
                    if !go(&mut sink, "3", cat(&[dead(1.2), vec![scaled(x, 1.6)], vec![scaled(w, 0.5)]])) {
                        break 'lrfd;
                    }
                }
            }
            // 4: 1.2D + 1.0W + L + 0.5(Lr or S or R)
            for w in &wind {
                for x in or_none(&lr_s_r) {
                    if !go(&mut sink, "4", cat(&[dead(1.2), vec![scaled(w, 1.0)], live(lf), opt_term(&x, 0.5)])) {
                        break 'lrfd;
                    }
                }
            }
            // 5: (1.2 + 0.2SDS)D + rho E + L + 0.2S
            for e in &quake {
                for s in or_none(&snow) {
                    if !go(&mut sink, "5", cat(&[dead(1.2 + 0.2 * sds), vec![scaled(e, rho)], live(lf), opt_term(&s, 0.2)])) {
                        break 'lrfd;
                    }
                }
            }
            // 6: 0.9D + 1.0W
            for w in &wind {
                if !go(&mut sink, "6", cat(&[dead(0.9), vec![scaled(w, 1.0)]])) {
                    break 'lrfd;
                }
            }
            // 7: (0.9 - 0.2SDS)D + rho E
            for e in &quake {
                if !go(&mut sink, "7", cat(&[dead(0.9 - 0.2 * sds), vec![scaled(e, rho)]])) {
                    break 'lrfd;
                }
            }
        }
    }

    if opts.asd && !sink.truncated {
        let go_with = |sink: &mut Sink, n: &str, terms: Vec<Term>, gravity_only: bool| {
            sink.begin("ASD", "ASD", &format!("ASD {n}"));
            variants(terms, gravity_only).into_iter().all(|t| sink.push(t))
        };
        // Seismic terms follow ASCE 7 12.4.2.3 with E = rho*QE + 0.2*SDS*D (Ev included):
        // 0.7*0.2 = 0.14 on D, 0.75*0.7*0.2 = 0.105 on D with the 0.75 companion-load factor
        // (printed as 0.10 in the 7-16 text), 0.525 = 0.75*0.7 on E, and 0.6 - 0.14*SDS for uplift.
        let go = |sink: &mut Sink, n: &str, terms: Vec<Term>| go_with(sink, n, terms, false);
        let grav = |sink: &mut Sink, n: &str, terms: Vec<Term>| go_with(sink, n, terms, true);
        'asd: {
            if !grav(&mut sink, "1", dead(1.0)) {
                break 'asd;
            }
            if has_live && !grav(&mut sink, "2", cat(&[dead(1.0), live(1.0)])) {
                break 'asd;
            }
            for x in &lr_s_r {
                if !grav(&mut sink, "3", cat(&[dead(1.0), vec![scaled(x, 1.0)]])) {
                    break 'asd;
                }
            }
            if has_live || !lr_s_r.is_empty() {
                for x in or_none(&lr_s_r) {
                    if !grav(&mut sink, "4", cat(&[dead(1.0), live(0.75), opt_term(&x, 0.75)])) {
                        break 'asd;
                    }
                }
            }
            for w in &wind {
                if !go(&mut sink, "5", cat(&[dead(1.0), vec![scaled(w, 0.6)]])) {
                    break 'asd;
                }
            }
            for e in &quake {
                if !go(&mut sink, "5", cat(&[dead(1.0 + 0.14 * sds), vec![scaled(e, 0.7 * rho)]])) {
                    break 'asd;
                }
            }
            for w in &wind {
                for x in or_none(&lr_s_r) {
                    if !go(&mut sink, "6a", cat(&[dead(1.0), live(0.75), vec![scaled(w, 0.75 * 0.6)], opt_term(&x, 0.75)])) {
                        break 'asd;
                    }
                }
            }
            for e in &quake {
                for s in or_none(&snow) {
                    if !go(&mut sink, "6b", cat(&[dead(1.0 + 0.105 * sds), live(0.75), vec![scaled(e, 0.525 * rho)], opt_term(&s, 0.75)])) {
                        break 'asd;
                    }
                }
            }
            for w in &wind {
                if !go(&mut sink, "7", cat(&[dead(0.6), vec![scaled(w, 0.6)]])) {
                    break 'asd;
                }
            }
            for e in &quake {
                if !go(&mut sink, "8", cat(&[dead(0.6 - 0.14 * sds), vec![scaled(e, 0.7 * rho)]])) {
                    break 'asd;
                }
            }
        }
    }
    // Seismic combinations with overstrength (12.4.3): Ω0·QE in place of ρ·QE.
    if let Some(om) = opts.overstrength.filter(|_| !quake.is_empty() && !sink.truncated) {
        'over: {
            if opts.lrfd {
                sink.begin("LRFD Ω0", "LRFD Ω0", "LRFD 5Ω");
                for e in &quake {
                    for s in or_none(&snow) {
                        if !sink.push(cat(&[dead(1.2 + 0.2 * sds), vec![scaled(e, om)], live(lf), opt_term(&s, 0.2)])) {
                            break 'over;
                        }
                    }
                }
                sink.begin("LRFD Ω0", "LRFD Ω0", "LRFD 7Ω");
                for e in &quake {
                    if !sink.push(cat(&[dead(0.9 - 0.2 * sds), vec![scaled(e, om)]])) {
                        break 'over;
                    }
                }
            }
            if opts.asd {
                sink.begin("ASD Ω0", "ASD Ω0", "ASD 5Ω");
                for e in &quake {
                    if !sink.push(cat(&[dead(1.0 + 0.14 * sds), vec![scaled(e, 0.7 * om)]])) {
                        break 'over;
                    }
                }
                sink.begin("ASD Ω0", "ASD Ω0", "ASD 6bΩ");
                for e in &quake {
                    for s in or_none(&snow) {
                        if !sink.push(cat(&[dead(1.0 + 0.105 * sds), live(0.75), vec![scaled(e, 0.525 * om)], opt_term(&s, 0.75)])) {
                            break 'over;
                        }
                    }
                }
                sink.begin("ASD Ω0", "ASD Ω0", "ASD 8Ω");
                for e in &quake {
                    if !sink.push(cat(&[dead(0.6 - 0.14 * sds), vec![scaled(e, 0.7 * om)]])) {
                        break 'over;
                    }
                }
            }
        }
    }
    sink.finish(warnings)
}
