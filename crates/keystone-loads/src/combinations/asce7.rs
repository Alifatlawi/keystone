//! ASCE 7-22 strength (LRFD, 2.3.1 and 2.3.6) and allowable-stress (ASD,
//! 2.4.1 and 2.4.5) basic combinations.

use keystone_core::{NotionalDirection, ResultSource};
use super::*;

/// The ASCE label of a category.
fn asce_label(c: ActionCategory) -> String {
    match c {
        ActionCategory::Permanent => "D".into(),
        ActionCategory::RoofLive | ActionCategory::Imposed(ImposedCategory::H) => "Lr".into(),
        ActionCategory::Snow(_) => "S".into(),
        ActionCategory::Wind => "W".into(),
        ActionCategory::Seismic => "E".into(),
        ActionCategory::Other => "R".into(),
        ActionCategory::Temperature => "T".into(),
        ActionCategory::Prestress => "P".into(),
        ActionCategory::Accidental => "A".into(),
        ActionCategory::Notional { direction, .. } => format!("N{}", direction.label()),
        ActionCategory::Live | ActionCategory::Imposed(_) => "L".into(),
    }
}

fn is_live(c: ActionCategory) -> bool {
    matches!(c, ActionCategory::Live | ActionCategory::Imposed(_)) && c != ActionCategory::Imposed(ImposedCategory::H)
}

fn is_roof_or_rain(c: ActionCategory) -> bool {
    matches!(c, ActionCategory::RoofLive | ActionCategory::Imposed(ImposedCategory::H) | ActionCategory::Other)
}

/// The live load options: every live action is present; an action group of
/// alternatives contributes one of its cases at a time.
fn live_options(groups: &[Group]) -> Vec<Opt> {
    let mut out = vec![Opt { terms: Vec::new() }];
    for g in groups {
        out = out.iter().flat_map(|o| g.options.iter().map(move |x| Opt { terms: o.terms.iter().chain(&x.terms).cloned().collect() })).collect();
    }
    out.retain(|o| !o.terms.is_empty());
    out
}

fn flat(groups: &[Group]) -> Vec<Opt> {
    groups.iter().flat_map(|g| g.options.iter().cloned()).collect()
}

/// One slot of a combination formula: the options of a load (with their
/// factor) of which one is taken, alternatives of several loads taken
/// together (as in "0.5(Lr or R) or 0.3S"), or nothing when there are none.
struct Slot<'a> {
    alts: Vec<(&'a [Opt], f64)>,
    /// The combination exists only with one of these options.
    required: bool,
}

fn alt(opts: &[Opt], factor: f64) -> (&[Opt], f64) {
    (opts, factor)
}

fn req<'a>(alts: Vec<(&'a [Opt], f64)>) -> Slot<'a> {
    Slot { alts, required: true }
}

fn opt<'a>(alts: Vec<(&'a [Opt], f64)>) -> Slot<'a> {
    Slot { alts, required: false }
}

/// Every combination of `base` with one choice per slot; `out` gets each.
/// Returns false once `out` asks to stop.
fn expand(base: Vec<Term>, slots: &[Slot], out: &mut dyn FnMut(Vec<Term>) -> bool) -> bool {
    let Some((first, rest)) = slots.split_first() else { return out(base) };
    let choices: Vec<(&Opt, f64)> = first.alts.iter().flat_map(|(opts, f)| opts.iter().map(move |o| (o, *f))).collect();
    if choices.is_empty() {
        return if first.required { true } else { expand(base, rest, out) };
    }
    for (o, f) in choices {
        let mut t = base.clone();
        t.extend(o.scaled(f));
        if !expand(t, rest, out) {
            return false;
        }
    }
    true
}

/// Generates the ASCE 7-22 LRFD (2.3.1, 2.3.6) and ASD (2.4.1, 2.4.5) basic combinations.
///
/// Snow loads are the strength-level loads of ASCE 7-22 chapter 7, so S
/// takes 1.0 where Lr and R take 1.6 (LRFD 3), 0.3 where they take 0.5
/// (LRFD 2 and 4), 0.15 in the seismic combination 6, and 0.7 of the ASD
/// factors of Lr and R in ASD 3, 4 and 6, and 0.1 in ASD 9.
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
    if opts.seismic_directions == SeismicDirections::Srss {
        warnings.push("ASCE 7-22 12.5.1.2 combines the directions 100 % + 30 %; the SRSS of the directions is an EN 1998-1 rule.".to_string());
    }
    let labs = labels(actions, &|a| asce_label(a.category));
    let none_psi = |_: ActionCategory| Psi::new(0.0, 0.0, 0.0);
    let mut class = |keep: &dyn Fn(ActionCategory) -> bool| build_groups(actions, &labs, keep, &none_psi, 1.0, &mut warnings);
    let live_groups = class(&is_live);
    let lr_r = flat(&class(&is_roof_or_rain));
    let snow = flat(&class(&|c| matches!(c, ActionCategory::Snow(_))));
    let wind = flat(&class(&|c| c == ActionCategory::Wind));
    let quake_groups = class(&|c| c == ActionCategory::Seismic);
    let live = live_options(&live_groups);
    let quake = seismic_options(&quake_groups, opts.seismic_directions, &mut sink);
    let dead = |f: f64| -> Vec<Term> {
        actions.iter().filter(|a| a.category == ActionCategory::Permanent).map(|a| term(a.source, f, "D")).collect()
    };
    let sds = opts.sds;
    let rho = opts.rho;
    let lf = opts.live_factor;
    let has_live = !live.is_empty();
    let has_roof_snow_rain = !lr_r.is_empty() || !snow.is_empty();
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
    // Emits one numbered combination formula; false once the limit is reached.
    let emit = |sink: &mut Sink, set: &str, n: &str, base: Vec<Term>, slots: &[Slot], gravity_only: bool| -> bool {
        // "LRFD Ω0" combinations are named "LRFD 6Ω: …".
        sink.begin(set, set, &format!("{} {n}", set.split(' ').next().unwrap_or(set)));
        expand(base, slots, &mut |terms| variants(terms, gravity_only).into_iter().all(|t| sink.push(t)))
    };

    if opts.lrfd {
        let set = "LRFD";
        'lrfd: {
            // 1: 1.4D
            if !emit(&mut sink, set, "1", dead(1.4), &[], true) {
                break 'lrfd;
            }
            // 2: 1.2D + 1.6L + 0.5(Lr or R) or 0.3S
            if (has_live || has_roof_snow_rain)
                && !emit(&mut sink, set, "2", dead(1.2), &[opt(vec![alt(&live, 1.6)]), opt(vec![alt(&lr_r, 0.5), alt(&snow, 0.3)])], true)
            {
                break 'lrfd;
            }
            // 3: 1.2D + 1.6(Lr or R) or 1.0S, + (L or 0.5W)
            let x3 = vec![(lr_r.as_slice(), 1.6), (snow.as_slice(), 1.0)];
            if has_live && !emit(&mut sink, set, "3", dead(1.2), &[req(x3.clone()), req(vec![alt(&live, lf)])], true) {
                break 'lrfd;
            }
            if !emit(&mut sink, set, "3", dead(1.2), &[req(x3), req(vec![alt(&wind, 0.5)])], false) {
                break 'lrfd;
            }
            // 4: 1.2D + 1.0W + L + 0.5(Lr or R) or 0.3S
            if !emit(&mut sink, set, "4", dead(1.2), &[req(vec![alt(&wind, 1.0)]), opt(vec![alt(&live, lf)]), opt(vec![alt(&lr_r, 0.5), alt(&snow, 0.3)])], false) {
                break 'lrfd;
            }
            // 5: 0.9D + 1.0W
            if !emit(&mut sink, set, "5", dead(0.9), &[req(vec![alt(&wind, 1.0)])], false) {
                break 'lrfd;
            }
            // 6 (2.3.6): 1.2D + Ev + Eh + L + 0.15S, Ev = 0.2 SDS D, Eh = ρ QE
            if !emit(&mut sink, set, "6", dead(1.2 + 0.2 * sds), &[req(vec![alt(&quake, rho)]), opt(vec![alt(&live, lf)]), opt(vec![alt(&snow, 0.15)])], false) {
                break 'lrfd;
            }
            // 7 (2.3.6): 0.9D - Ev + Eh
            emit(&mut sink, set, "7", dead(0.9 - 0.2 * sds), &[req(vec![alt(&quake, rho)])], false);
        }
    }

    if opts.asd && !sink.truncated {
        let set = "ASD";
        // Seismic terms follow 2.4.5 with E = rho*QE + 0.2*SDS*D (Ev included):
        // 0.7*0.2 = 0.14 on D, 0.525*0.2 = 0.105 on D with the 0.75 companion-load factor,
        // and 0.6 - 0.14*SDS for uplift.
        'asd: {
            // 1: D
            if !emit(&mut sink, set, "1", dead(1.0), &[], true) {
                break 'asd;
            }
            // 2: D + L
            if has_live && !emit(&mut sink, set, "2", dead(1.0), &[req(vec![alt(&live, 1.0)])], true) {
                break 'asd;
            }
            // 3: D + (Lr or R) or 0.7S
            if !emit(&mut sink, set, "3", dead(1.0), &[req(vec![alt(&lr_r, 1.0), alt(&snow, 0.7)])], true) {
                break 'asd;
            }
            // 4: D + 0.75L + 0.75(Lr or R) or 0.525S (0.75 x 0.7)
            if (has_live || has_roof_snow_rain)
                && !emit(&mut sink, set, "4", dead(1.0), &[opt(vec![alt(&live, 0.75)]), opt(vec![alt(&lr_r, 0.75), alt(&snow, 0.525)])], true)
            {
                break 'asd;
            }
            // 5: D + 0.6W
            if !emit(&mut sink, set, "5", dead(1.0), &[req(vec![alt(&wind, 0.6)])], false) {
                break 'asd;
            }
            // 6: D + 0.75L + 0.75(0.6W) + 0.75(Lr or R) or 0.525S
            if !emit(&mut sink, set, "6", dead(1.0), &[req(vec![alt(&wind, 0.45)]), opt(vec![alt(&live, 0.75)]), opt(vec![alt(&lr_r, 0.75), alt(&snow, 0.525)])], false) {
                break 'asd;
            }
            // 7: 0.6D + 0.6W
            if !emit(&mut sink, set, "7", dead(0.6), &[req(vec![alt(&wind, 0.6)])], false) {
                break 'asd;
            }
            // 8 (2.4.5): D + 0.7Ev + 0.7Eh
            if !emit(&mut sink, set, "8", dead(1.0 + 0.14 * sds), &[req(vec![alt(&quake, 0.7 * rho)])], false) {
                break 'asd;
            }
            // 9 (2.4.5): D + 0.525Ev + 0.525Eh + 0.75L + 0.1S
            if !emit(&mut sink, set, "9", dead(1.0 + 0.105 * sds), &[req(vec![alt(&quake, 0.525 * rho)]), opt(vec![alt(&live, 0.75)]), opt(vec![alt(&snow, ASD9_SNOW)])], false) {
                break 'asd;
            }
            // 10 (2.4.5): 0.6D - 0.7Ev + 0.7Eh
            emit(&mut sink, set, "10", dead(0.6 - 0.14 * sds), &[req(vec![alt(&quake, 0.7 * rho)])], false);
        }
    }
    // Seismic combinations with overstrength (12.4.3): Ω0·QE in place of ρ·QE.
    if let Some(om) = opts.overstrength.filter(|_| !quake.is_empty() && !sink.truncated) {
        'over: {
            if opts.lrfd {
                if !emit(&mut sink, "LRFD Ω0", "6Ω", dead(1.2 + 0.2 * sds), &[req(vec![alt(&quake, om)]), opt(vec![alt(&live, lf)]), opt(vec![alt(&snow, 0.15)])], false) {
                    break 'over;
                }
                if !emit(&mut sink, "LRFD Ω0", "7Ω", dead(0.9 - 0.2 * sds), &[req(vec![alt(&quake, om)])], false) {
                    break 'over;
                }
            }
            if opts.asd {
                if !emit(&mut sink, "ASD Ω0", "8Ω", dead(1.0 + 0.14 * sds), &[req(vec![alt(&quake, 0.7 * om)])], false) {
                    break 'over;
                }
                if !emit(&mut sink, "ASD Ω0", "9Ω", dead(1.0 + 0.105 * sds), &[req(vec![alt(&quake, 0.525 * om)]), opt(vec![alt(&live, 0.75)]), opt(vec![alt(&snow, ASD9_SNOW)])], false) {
                    break 'over;
                }
                emit(&mut sink, "ASD Ω0", "10Ω", dead(0.6 - 0.14 * sds), &[req(vec![alt(&quake, 0.7 * om)])], false);
            }
        }
    }
    sink.finish(warnings)
}

/// Snow factor of ASD combination 9 (2.4.5): 0.1S in ASCE 7-22 (0.75S in
/// 7-16, before snow loads became strength level). Source: ICC "Demystifying
/// Loads, 2024 IBC / ASCE 7-22" (EC-85122); to be confirmed against the
/// printed standard.
const ASD9_SNOW: f64 = 0.1;
