//! EN 1990 combinations: partial and combination factors, design situations.

use super::*;

pub(super) fn en_label(cat: ActionCategory) -> String {
    match cat {
        ActionCategory::Permanent => "G".into(),
        ActionCategory::Prestress => "P".into(),
        ActionCategory::Imposed(c) => format!("Q({})", c.letter()),
        ActionCategory::Live => "Q(B)".into(),
        ActionCategory::RoofLive => "Q(H)".into(),
        ActionCategory::Snow(_) => "S".into(),
        ActionCategory::Wind => "W".into(),
        ActionCategory::Temperature => "T".into(),
        ActionCategory::Seismic => "E".into(),
        ActionCategory::Accidental => "A".into(),
        ActionCategory::Other => "Qo".into(),
        ActionCategory::Notional { direction, .. } => format!("N{}", direction.label()),
    }
}

/// Variable-action groups of EN 1990 for the categories accepted by `keep`.
pub(super) fn en_groups(actions: &[Action], params: &En1990Params, keep: &dyn Fn(ActionCategory) -> bool, warnings: &mut Vec<String>) -> Vec<Group> {
    let labs = labels(actions, &|a| en_label(a.category));
    build_groups(actions, &labs, keep, &|c| params.psi(c), params.gamma_q, warnings)
}

pub(super) fn is_en_variable(c: ActionCategory) -> bool {
    !matches!(
        c,
        ActionCategory::Permanent
            | ActionCategory::Prestress
            | ActionCategory::Seismic
            | ActionCategory::Accidental
            | ActionCategory::Notional { .. }
    )
}

/// Generates the EN 1990 combinations selected in `opts` for `actions`.
pub fn generate_en1990(actions: &[Action], opts: &En1990Options) -> Generated {
    let p = &opts.params;
    let mut sink = Sink::new(opts.max_combos);
    let mut warnings = Vec::new();
    if !actions.iter().any(|a| a.category == ActionCategory::Permanent) {
        warnings.push("No permanent action is defined; the combinations contain variable actions only.".to_string());
    }
    if actions.iter().any(|a| matches!(a.category, ActionCategory::Notional { .. })) {
        warnings.push(
            "Sway imperfection (notional) cases are added to the ULS persistent and transient combinations with the factor of their \
             gravity case, one direction at a time in both signs (EN 1993-1-1 5.3.2(8)); the seismic, accidental and SLS combinations leave them out."
                .to_string(),
        );
    }
    let uls_from = sink.out.len();
    let variable = en_groups(actions, p, &is_en_variable, &mut warnings);
    let gq = |g: &Group| g.gamma_q;
    let gq_psi0 = |g: &Group| g.gamma_q * g.psi.psi0;
    let sub = opts.all_subsets;
    let base = |g: f64| permanent_terms(actions, g, p.gamma_p);
    // Variants with favourable permanent action: wind leading, only other lateral actions accompany.
    let lateral_only = |g: &Group| if g.is_lateral() { g.gamma_q * g.psi.psi0 } else { 0.0 };
    let is_wind = |g: &Group| g.is_wind();
    let has_wind = variable.iter().any(Group::is_wind);
    let inf_variants = opts.favourable_permanent && has_wind && p.gamma_g_inf != p.gamma_g_sup;

    if opts.persistent {
        match opts.uls_method {
            UlsMethod::Eq610 => {
                sink.begin("ULS", "6.10", "ULS 6.10");
                sink.push(base(p.gamma_g_sup));
                run(&mut sink, &Situation { base: base(p.gamma_g_sup), groups: &variable, lead: true, lead_ok: &always, lead_factor: &gq, acc_factor: &gq_psi0, subsets: sub });
                if inf_variants {
                    run(&mut sink, &Situation { base: base(p.gamma_g_inf), groups: &variable, lead: true, lead_ok: &is_wind, lead_factor: &gq, acc_factor: &lateral_only, subsets: sub });
                }
            }
            UlsMethod::Eq610ab => {
                sink.begin("ULS", "6.10a", "ULS 6.10a");
                sink.push(base(p.gamma_g_sup));
                run(&mut sink, &Situation { base: base(p.gamma_g_sup), groups: &variable, lead: false, lead_ok: &always, lead_factor: &one, acc_factor: &gq_psi0, subsets: sub });
                if !variable.is_empty() {
                    sink.begin("ULS", "6.10b", "ULS 6.10b");
                    run(&mut sink, &Situation { base: base(p.xi * p.gamma_g_sup), groups: &variable, lead: true, lead_ok: &always, lead_factor: &gq, acc_factor: &gq_psi0, subsets: sub });
                    if inf_variants {
                        run(&mut sink, &Situation { base: base(p.gamma_g_inf), groups: &variable, lead: true, lead_ok: &is_wind, lead_factor: &gq, acc_factor: &lateral_only, subsets: sub });
                    }
                }
            }
        }
    }

    if !super::imperfection::add_sway_variants(&mut sink.out, uls_from, actions, sink.max) {
        sink.truncated = true;
    }

    // Seismic (6.12b): G + P + AEd + sum(psi2 Q); AEd is one of the seismic
    // cases in both signs, or the directional combination of the X and Y
    // cases (EN 1998-1 4.3.3.5.1).
    if opts.seismic {
        let groups = en_groups(actions, p, &|c| c == ActionCategory::Seismic, &mut warnings);
        let seismic = seismic_options(&groups, opts.seismic_directions, &mut sink);
        let psi2 = |g: &Group| g.psi.psi2;
        sink.begin("ULS", "6.12b", "ULS 6.12b");
        for o in &seismic {
            let mut b = base(1.0);
            b.extend(o.scaled(1.0));
            run(&mut sink, &Situation { base: b, groups: &variable, lead: false, lead_ok: &always, lead_factor: &one, acc_factor: &psi2, subsets: false });
        }
    }

    // Accidental (6.11b): G + P + Ad + psi1,1 Q1 (or psi2,1) + sum(psi2,i Qi).
    if opts.accidental {
        let acc = en_groups(actions, p, &|c| c == ActionCategory::Accidental, &mut warnings);
        let psi2 = |g: &Group| g.psi.psi2;
        let lead_psi = |g: &Group| if opts.accidental_frequent_leading { g.psi.psi1 } else { g.psi.psi2 };
        sink.begin("ULS", "6.11b", "ULS 6.11b");
        for ag in &acc {
            for o in &ag.options {
                let mut b = base(1.0);
                b.extend(o.scaled(1.0));
                run(&mut sink, &Situation { base: b, groups: &variable, lead: true, lead_ok: &always, lead_factor: &lead_psi, acc_factor: &psi2, subsets: false });
            }
        }
    }

    // Serviceability.
    let sls_base = || base(1.0);
    let one_f = |_: &Group| 1.0;
    let psi0 = |g: &Group| g.psi.psi0;
    let psi1 = |g: &Group| g.psi.psi1;
    let psi2 = |g: &Group| g.psi.psi2;
    if opts.sls_characteristic {
        sink.begin("SLS", "char", "SLS char");
        run(&mut sink, &Situation { base: sls_base(), groups: &variable, lead: true, lead_ok: &always, lead_factor: &one_f, acc_factor: &psi0, subsets: sub });
    }
    if opts.sls_frequent {
        sink.begin("SLS", "freq", "SLS freq");
        run(&mut sink, &Situation { base: sls_base(), groups: &variable, lead: true, lead_ok: &always, lead_factor: &psi1, acc_factor: &psi2, subsets: sub });
    }
    if opts.sls_quasi_permanent {
        sink.begin("SLS", "qp", "SLS qp");
        run(&mut sink, &Situation { base: sls_base(), groups: &variable, lead: false, lead_ok: &always, lead_factor: &one, acc_factor: &psi2, subsets: false });
    }
    sink.finish(warnings)
}
