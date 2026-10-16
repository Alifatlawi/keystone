//! EN 1990 combinations: partial and combination factors, design situations.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Psi {
    pub psi0: f64,
    pub psi1: f64,
    pub psi2: f64,
}

impl Psi {
    pub const fn new(psi0: f64, psi1: f64, psi2: f64) -> Self {
        Self { psi0, psi1, psi2 }
    }
}

/// Partial and combination factors of EN 1990 (recommended values by default).
#[derive(Debug, Clone, PartialEq)]
pub struct En1990Params {
    pub gamma_g_sup: f64,
    pub gamma_g_inf: f64,
    pub gamma_q: f64,
    pub gamma_p: f64,
    pub xi: f64,
    /// Table A1.1 imposed loads A..H.
    pub imposed: [Psi; 8],
    pub snow_low: Psi,
    pub snow_high: Psi,
    pub wind: Psi,
    pub temperature: Psi,
    pub other: Psi,
}

impl Default for En1990Params {
    fn default() -> Self {
        Self {
            gamma_g_sup: 1.35,
            gamma_g_inf: 1.0,
            gamma_q: 1.5,
            gamma_p: 1.0,
            xi: 0.85,
            imposed: [
                Psi::new(0.7, 0.5, 0.3),
                Psi::new(0.7, 0.5, 0.3),
                Psi::new(0.7, 0.7, 0.6),
                Psi::new(0.7, 0.7, 0.6),
                Psi::new(1.0, 0.9, 0.8),
                Psi::new(0.7, 0.7, 0.6),
                Psi::new(0.7, 0.5, 0.3),
                Psi::new(0.0, 0.0, 0.0),
            ],
            snow_low: Psi::new(0.5, 0.2, 0.0),
            snow_high: Psi::new(0.7, 0.5, 0.2),
            wind: Psi::new(0.6, 0.2, 0.0),
            temperature: Psi::new(0.6, 0.5, 0.0),
            other: Psi::new(0.7, 0.5, 0.3),
        }
    }
}

impl En1990Params {
    /// The combination factors that apply to a variable action category.
    pub fn psi(&self, cat: ActionCategory) -> Psi {
        match cat {
            ActionCategory::Imposed(c) => self.imposed[c.index()],
            ActionCategory::Live => self.imposed[ImposedCategory::B.index()],
            ActionCategory::RoofLive => self.imposed[ImposedCategory::H.index()],
            ActionCategory::Snow(SnowSite::Low) => self.snow_low,
            ActionCategory::Snow(SnowSite::High) => self.snow_high,
            ActionCategory::Wind => self.wind,
            ActionCategory::Temperature => self.temperature,
            _ => self.other,
        }
    }

    /// The editable psi rows, labelled as in Table A1.1.
    pub fn psi_rows_mut(&mut self) -> Vec<(String, &mut Psi)> {
        let mut rows: Vec<(String, &mut Psi)> = Vec::new();
        for (c, p) in ImposedCategory::ALL.iter().zip(self.imposed.iter_mut()) {
            rows.push((format!("Imposed {}", c.description()), p));
        }
        rows.push(("Snow, altitude <= 1000 m".into(), &mut self.snow_low));
        rows.push(("Snow, altitude > 1000 m".into(), &mut self.snow_high));
        rows.push(("Wind".into(), &mut self.wind));
        rows.push(("Temperature".into(), &mut self.temperature));
        rows.push(("Other variable".into(), &mut self.other));
        rows
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UlsMethod {
    /// Expression 6.10.
    Eq610,
    /// 6.10a and 6.10b together.
    Eq610ab,
}

#[derive(Debug, Clone, PartialEq)]
pub struct En1990Options {
    pub params: En1990Params,
    pub uls_method: UlsMethod,
    /// ULS persistent and transient situations (STR).
    pub persistent: bool,
    /// Seismic situation, expression 6.12b.
    pub seismic: bool,
    /// Accidental situation, expression 6.11b.
    pub accidental: bool,
    pub sls_characteristic: bool,
    pub sls_frequent: bool,
    pub sls_quasi_permanent: bool,
    /// Add the favourable permanent action (gamma_G,inf) variants with wind leading.
    pub favourable_permanent: bool,
    /// Use psi_1 (true) or psi_2 for the leading variable action in the accidental situation.
    pub accidental_frequent_leading: bool,
    /// Enumerate every subset of accompanying actions instead of all present.
    pub all_subsets: bool,
    pub max_combos: usize,
}

impl Default for En1990Options {
    fn default() -> Self {
        Self {
            params: En1990Params::default(),
            uls_method: UlsMethod::Eq610,
            persistent: true,
            seismic: true,
            accidental: true,
            sls_characteristic: true,
            sls_frequent: true,
            sls_quasi_permanent: true,
            favourable_permanent: true,
            accidental_frequent_leading: true,
            all_subsets: false,
            max_combos: 500,
        }
    }
}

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
pub(super) fn en_groups(actions: &[Action], params: &En1990Params, keep: &dyn Fn(ActionCategory) -> bool) -> Vec<Group> {
    let labs = labels(actions, &|a| en_label(a.category));
    let mut groups: Vec<Group> = Vec::new();
    for (a, lab) in actions.iter().zip(&labs) {
        if !keep(a.category) {
            continue;
        }
        let opts = signed_options(a, lab);
        if a.category.is_alternative_kind() {
            if let Some(g) = groups.iter_mut().find(|g| g.cat == a.category) {
                g.options.extend(opts);
                continue;
            }
        }
        groups.push(Group { cat: a.category, psi: params.psi(a.category), gamma_q: params.gamma_q, options: opts });
    }
    groups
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
    let variable = en_groups(actions, p, &is_en_variable);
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

    // Seismic (6.12b): G + P + AEd + sum(psi2 Q), alternatives in both signs.
    if opts.seismic {
        let seismic = en_groups(actions, p, &|c| c == ActionCategory::Seismic);
        let psi2 = |g: &Group| g.psi.psi2;
        sink.begin("ULS", "6.12b", "ULS 6.12b");
        for sg in &seismic {
            for o in &sg.options {
                let mut b = base(1.0);
                b.push(term(o.source, o.sign, &o.label));
                run(&mut sink, &Situation { base: b, groups: &variable, lead: false, lead_ok: &always, lead_factor: &one, acc_factor: &psi2, subsets: false });
            }
        }
    }

    // Accidental (6.11b): G + P + Ad + psi1,1 Q1 (or psi2,1) + sum(psi2,i Qi).
    if opts.accidental {
        let acc = en_groups(actions, p, &|c| c == ActionCategory::Accidental);
        let psi2 = |g: &Group| g.psi.psi2;
        let lead_psi = |g: &Group| if opts.accidental_frequent_leading { g.psi.psi1 } else { g.psi.psi2 };
        sink.begin("ULS", "6.11b", "ULS 6.11b");
        for ag in &acc {
            for o in &ag.options {
                let mut b = base(1.0);
                b.push(term(o.source, o.sign, &o.label));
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
