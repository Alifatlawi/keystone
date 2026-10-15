//! Load-combination generators (Phase 7 combination wizard).
//!
//! The generators turn a list of [`Action`]s (load cases tagged with an action
//! category) into ordinary [`Combination`]s following the EN 1990 design
//! situations (persistent/transient by 6.10 or 6.10a/b, accidental, seismic,
//! SLS characteristic/frequent/quasi-permanent) or the ASCE 7 strength (LRFD)
//! and allowable-stress (ASD) basic combinations.
//!
//! Partial factors and combination factors are inputs (the "nationally
//! determined parameters"), with the recommended values as defaults.
//!
//! Conventions:
//! * all `Permanent` and `Prestress` actions act together;
//! * every imposed / snow / other action is an independent variable action;
//! * the actions of one category among Wind, Temperature, Seismic and
//!   Accidental are alternatives (never simultaneous), each in both signs when
//!   [`Action::both_signs`] is set;
//! * by default every accompanying variable action is present in a combination
//!   (the usual practice); `all_subsets` enumerates every subset instead.

use crate::ids::ComboId;
use crate::loads::{Combination, ComboItem, ComboType, NotionalDirection, ResultSource};
use crate::model::Model;
use std::collections::HashSet;

// ---- actions ---------------------------------------------------------------------------------

/// EN 1990 Table A1.1 category of an imposed (live) load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImposedCategory {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
}

impl ImposedCategory {
    pub const ALL: [ImposedCategory; 8] = [Self::A, Self::B, Self::C, Self::D, Self::E, Self::F, Self::G, Self::H];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn letter(self) -> &'static str {
        ["A", "B", "C", "D", "E", "F", "G", "H"][self.index()]
    }

    pub fn description(self) -> &'static str {
        [
            "A residential",
            "B offices",
            "C congregation areas",
            "D shopping areas",
            "E storage",
            "F traffic, vehicles <= 30 kN",
            "G traffic, vehicles 30-160 kN",
            "H roofs",
        ][self.index()]
    }
}

/// Site altitude class for the snow combination factors of EN 1990.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnowSite {
    /// Altitude of 1000 m a.s.l. or less.
    Low,
    /// Altitude above 1000 m a.s.l. (or Finland, Iceland, Norway, Sweden).
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionCategory {
    /// Dead load (EN G, ASCE D).
    Permanent,
    Prestress,
    /// Imposed load of an EN 1990 category (ASCE: roof category H is Lr, others L).
    Imposed(ImposedCategory),
    /// ASCE live load L (EN 1990: treated as category B).
    Live,
    /// ASCE roof live load Lr (EN 1990: treated as category H).
    RoofLive,
    Snow(SnowSite),
    Wind,
    Temperature,
    /// Seismic action (static case or response spectrum / time history case).
    Seismic,
    /// Accidental design action (EN 1990 only).
    Accidental,
    /// Other variable action (EN 1990: own factors; ASCE: rain R).
    Other,
    /// Notional load (AISC 360-16 C2.2b) derived from the gravity action
    /// `gravity`, acting in `direction`. In ASCE combinations it takes the
    /// factor of its gravity action, in both signs; EN 1990 leaves it out.
    Notional { gravity: ResultSource, direction: NotionalDirection },
}

impl ActionCategory {
    /// Whether the action is normally applied in both directions.
    pub fn default_both_signs(self) -> bool {
        matches!(self, Self::Wind | Self::Seismic | Self::Temperature | Self::Notional { .. })
    }

    pub fn label(self) -> String {
        match self {
            Self::Permanent => "Permanent (G)".into(),
            Self::Prestress => "Prestress (P)".into(),
            Self::Imposed(c) => format!("Imposed {}", c.description()),
            Self::Live => "Live (L)".into(),
            Self::RoofLive => "Roof live (Lr)".into(),
            Self::Snow(SnowSite::Low) => "Snow (<= 1000 m)".into(),
            Self::Snow(SnowSite::High) => "Snow (> 1000 m)".into(),
            Self::Wind => "Wind (W)".into(),
            Self::Temperature => "Temperature (T)".into(),
            Self::Seismic => "Seismic (E)".into(),
            Self::Accidental => "Accidental (A)".into(),
            Self::Other => "Other variable".into(),
            Self::Notional { direction, .. } => format!("Notional (N{})", direction.label()),
        }
    }

    /// Every category offered in a picker.
    pub fn all() -> Vec<ActionCategory> {
        let mut v = vec![Self::Permanent, Self::Prestress];
        v.extend(ImposedCategory::ALL.map(Self::Imposed));
        v.extend([
            Self::Live,
            Self::RoofLive,
            Self::Snow(SnowSite::Low),
            Self::Snow(SnowSite::High),
            Self::Wind,
            Self::Temperature,
            Self::Seismic,
            Self::Accidental,
            Self::Other,
        ]);
        v
    }

    fn is_alternative_kind(self) -> bool {
        matches!(self, Self::Wind | Self::Temperature | Self::Seismic | Self::Accidental)
    }
}

/// One load case (or combination) entering the generated combinations.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub name: String,
    pub source: ResultSource,
    pub category: ActionCategory,
    /// Generate the action with both signs (wind, seismic, temperature).
    pub both_signs: bool,
}

impl Action {
    pub fn new(name: &str, source: ResultSource, category: ActionCategory) -> Self {
        Self { name: name.to_string(), source, category, both_signs: category.default_both_signs() }
    }
}

// ---- results ---------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedCombo {
    pub combo: Combination,
    /// Envelope group: "ULS", "SLS", "LRFD" or "ASD".
    pub group: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Generated {
    pub combos: Vec<GeneratedCombo>,
    pub warnings: Vec<String>,
}

impl Generated {
    pub fn combinations(&self) -> Vec<Combination> {
        self.combos.iter().map(|g| g.combo.clone()).collect()
    }

    pub fn count_in(&self, group: &str) -> usize {
        self.combos.iter().filter(|g| g.group == group).count()
    }
}

// ---- EN 1990 parameters ----------------------------------------------------------------------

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
}

impl Default for Asce7Options {
    fn default() -> Self {
        Self { lrfd: true, asd: true, sds: 0.0, rho: 1.0, live_factor: 1.0, max_combos: 500, notional_in_all: false }
    }
}

// ---- engine ----------------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Term {
    source: ResultSource,
    factor: f64,
    label: String,
}

fn term(source: ResultSource, factor: f64, label: &str) -> Term {
    Term { source, factor, label: label.to_string() }
}

fn fmt_factor(f: f64) -> String {
    let s = format!("{:.4}", f.abs());
    let s = s.trim_end_matches('0');
    if s.ends_with('.') { format!("{s}0") } else { s.to_string() }
}

fn expression(terms: &[Term]) -> String {
    let mut out = String::new();
    let mut last: Option<(String, i64)> = None;
    let mut first = true;
    for t in terms.iter().filter(|t| t.factor.abs() > 1e-12) {
        let key = (t.label.clone(), (t.factor * 1e6).round() as i64);
        if last.as_ref() == Some(&key) {
            continue; // several cases of one action (e.g. dead + superimposed dead)
        }
        last = Some(key);
        if t.factor < 0.0 {
            out.push_str(if first { "-" } else { " - " });
        } else if !first {
            out.push_str(" + ");
        }
        first = false;
        out.push_str(&fmt_factor(t.factor));
        out.push_str(&t.label);
    }
    out
}

struct Sink {
    out: Vec<GeneratedCombo>,
    seen: HashSet<(String, Vec<(ResultSource, i64)>)>,
    max: usize,
    truncated: bool,
    estimated: usize,
    group: String,
    tag: String,
    prefix: String,
}

impl Sink {
    fn new(max: usize) -> Self {
        Self {
            out: Vec::new(),
            seen: HashSet::new(),
            max: max.max(1),
            truncated: false,
            estimated: 0,
            group: String::new(),
            tag: String::new(),
            prefix: String::new(),
        }
    }

    fn begin(&mut self, group: &str, tag: &str, prefix: &str) {
        self.group = group.into();
        self.tag = tag.into();
        self.prefix = prefix.into();
    }

    /// Adds a combination; returns false once the limit is reached.
    fn push(&mut self, terms: Vec<Term>) -> bool {
        let mut items: Vec<ComboItem> = Vec::new();
        for t in &terms {
            match items.iter_mut().find(|i| i.source == t.source) {
                Some(i) => i.factor += t.factor,
                None => items.push(ComboItem { source: t.source, factor: t.factor }),
            }
        }
        items.retain(|i| i.factor.abs() > 1e-12);
        if items.is_empty() {
            return true;
        }
        let mut key: Vec<(ResultSource, i64)> = items.iter().map(|i| (i.source, (i.factor * 1e6).round() as i64)).collect();
        key.sort();
        let key = (self.tag.clone(), key);
        if self.seen.contains(&key) {
            return true;
        }
        if self.out.len() >= self.max {
            self.truncated = true;
            return false;
        }
        self.seen.insert(key);
        let name = format!("{}: {}", self.prefix, expression(&terms));
        self.out.push(GeneratedCombo { combo: Combination { name, kind: ComboType::LinearAdd, items }, group: self.group.clone() });
        true
    }

    fn finish(self, mut warnings: Vec<String>) -> Generated {
        if self.truncated {
            warnings.push(format!(
                "Stopped at the limit of {} combinations (about {} permutations requested). Raise the limit or reduce the number of variable actions.",
                self.max, self.estimated
            ));
        }
        Generated { combos: self.out, warnings }
    }
}

/// One option of a variable-action group: an action in one direction.
#[derive(Debug, Clone)]
struct Opt {
    source: ResultSource,
    sign: f64,
    label: String,
}

/// A variable action (or a set of mutually exclusive alternatives).
#[derive(Debug, Clone)]
struct Group {
    cat: ActionCategory,
    psi: Psi,
    gamma_q: f64,
    options: Vec<Opt>,
}

impl Group {
    fn is_wind(&self) -> bool {
        self.cat == ActionCategory::Wind
    }

    fn is_lateral(&self) -> bool {
        matches!(self.cat, ActionCategory::Wind | ActionCategory::Temperature)
    }
}

/// Labels that stay unique: an action whose base label is shared gets "[name]".
fn labels(actions: &[Action], base: &dyn Fn(&Action) -> String) -> Vec<String> {
    let bases: Vec<String> = actions.iter().map(base).collect();
    bases
        .iter()
        .zip(actions)
        .map(|(b, a)| if bases.iter().filter(|x| *x == b).count() > 1 { format!("{b}[{}]", a.name) } else { b.clone() })
        .collect()
}

fn signed_options(a: &Action, label: &str) -> Vec<Opt> {
    let mut v = vec![Opt { source: a.source, sign: 1.0, label: label.to_string() }];
    if a.both_signs {
        v.push(Opt { source: a.source, sign: -1.0, label: label.to_string() });
    }
    v
}

fn en_label(cat: ActionCategory) -> String {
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
fn en_groups(actions: &[Action], params: &En1990Params, keep: &dyn Fn(ActionCategory) -> bool) -> Vec<Group> {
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

fn is_en_variable(c: ActionCategory) -> bool {
    !matches!(
        c,
        ActionCategory::Permanent
            | ActionCategory::Prestress
            | ActionCategory::Seismic
            | ActionCategory::Accidental
            | ActionCategory::Notional { .. }
    )
}

/// Permanent and prestress terms with the given factors.
fn permanent_terms(actions: &[Action], g: f64, p: f64) -> Vec<Term> {
    actions
        .iter()
        .filter_map(|a| match a.category {
            ActionCategory::Permanent => Some(term(a.source, g, "G")),
            ActionCategory::Prestress => Some(term(a.source, p, "P")),
            _ => None,
        })
        .collect()
}

/// Cartesian product of the accompanying choices; the callback returns false to stop.
fn product(
    groups: &[Group],
    active: &[bool],
    skip: Option<usize>,
    subsets: bool,
    idx: usize,
    cur: &mut Vec<Option<usize>>,
    f: &mut dyn FnMut(&[Option<usize>]) -> bool,
) -> bool {
    if idx == groups.len() {
        return f(cur);
    }
    if Some(idx) == skip || !active[idx] {
        cur[idx] = None;
        return product(groups, active, skip, subsets, idx + 1, cur, f);
    }
    if subsets {
        cur[idx] = None;
        if !product(groups, active, skip, subsets, idx + 1, cur, f) {
            return false;
        }
    }
    for o in 0..groups[idx].options.len() {
        cur[idx] = Some(o);
        if !product(groups, active, skip, subsets, idx + 1, cur, f) {
            return false;
        }
    }
    true
}

/// How a situation combines the variable groups.
struct Situation<'a> {
    base: Vec<Term>,
    groups: &'a [Group],
    /// Enumerate each group (accepted by `lead_ok` with a non-zero factor) as the leading action.
    lead: bool,
    lead_ok: &'a dyn Fn(&Group) -> bool,
    /// Coefficient of the leading / accompanying action before its sign (0 drops it).
    lead_factor: &'a dyn Fn(&Group) -> f64,
    acc_factor: &'a dyn Fn(&Group) -> f64,
    subsets: bool,
}

fn run(sink: &mut Sink, s: &Situation) {
    let n = s.groups.len();
    let acc_active: Vec<bool> = s.groups.iter().map(|g| (s.acc_factor)(g).abs() > 1e-12).collect();
    let acc_term = |g: &Group, o: &Opt| term(o.source, o.sign * (s.acc_factor)(g), &o.label);
    let lead_term = |g: &Group, o: &Opt| term(o.source, o.sign * (s.lead_factor)(g), &o.label);
    let leads: Vec<usize> =
        if s.lead { (0..n).filter(|&i| (s.lead_ok)(&s.groups[i]) && (s.lead_factor)(&s.groups[i]).abs() > 1e-12).collect() } else { Vec::new() };
    let lead_choices: Vec<Option<usize>> = if leads.is_empty() { vec![None] } else { leads.iter().map(|&i| Some(i)).collect() };
    for lead_group in lead_choices {
        let lead_opts = lead_group.map_or(1, |g| s.groups[g].options.len());
        for lo in 0..lead_opts {
            // size of the accompanying product, for the permutation estimate
            let mut est = 1usize;
            for (i, g) in s.groups.iter().enumerate() {
                if Some(i) != lead_group && acc_active[i] {
                    est = est.saturating_mul(g.options.len() + usize::from(s.subsets));
                }
            }
            sink.estimated = sink.estimated.saturating_add(est);
            let mut cur = vec![None; n];
            let mut stop = false;
            product(s.groups, &acc_active, lead_group, s.subsets, 0, &mut cur, &mut |choice| {
                let mut terms = s.base.clone();
                for (i, g) in s.groups.iter().enumerate() {
                    if Some(i) == lead_group {
                        terms.push(lead_term(g, &g.options[lo]));
                    } else if let Some(o) = choice[i] {
                        terms.push(acc_term(g, &g.options[o]));
                    }
                }
                let ok = sink.push(terms);
                stop = !ok;
                ok
            });
            if stop || sink.truncated {
                return;
            }
        }
    }
}

fn always(_: &Group) -> bool {
    true
}

fn one(_: &Group) -> f64 {
    1.0
}

// ---- EN 1990 ---------------------------------------------------------------------------------

/// Generates the EN 1990 combinations selected in `opts` for `actions`.
pub fn generate_en1990(actions: &[Action], opts: &En1990Options) -> Generated {
    let p = &opts.params;
    let mut sink = Sink::new(opts.max_combos);
    let mut warnings = Vec::new();
    if !actions.iter().any(|a| a.category == ActionCategory::Permanent) {
        warnings.push("No permanent action is defined; the combinations contain variable actions only.".to_string());
    }
    if actions.iter().any(|a| matches!(a.category, ActionCategory::Notional { .. })) {
        warnings.push("Notional loads (AISC 360 direct analysis) are not part of the EN 1990 combinations; they were left out.".to_string());
    }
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

// ---- ASCE 7 ----------------------------------------------------------------------------------

/// An ASCE load alternative (one action in one direction).
fn asce_alts(actions: &[Action], pick: &dyn Fn(ActionCategory) -> bool) -> Vec<Opt> {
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

fn or_none(v: &[Opt]) -> Vec<Option<Opt>> {
    if v.is_empty() { vec![None] } else { v.iter().cloned().map(Some).collect() }
}

fn scaled(o: &Opt, f: f64) -> Term {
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
    sink.finish(warnings)
}

// ---- adding to a model -----------------------------------------------------------------------

const PREFIXES: [&str; 4] = ["ULS ", "SLS ", "LRFD ", "ASD "];

/// True for names the generators produce (prefix and a colon, or an envelope).
pub fn is_generated_name(name: &str) -> bool {
    PREFIXES.iter().any(|p| name.starts_with(p) && (name.contains(": ") || name.ends_with(" ENVELOPE")))
}

/// Deletes the combinations a generator created earlier; returns how many.
pub fn remove_generated(model: &mut Model) -> usize {
    let ids: Vec<ComboId> = model.combos.iter().filter(|(_, c)| is_generated_name(&c.name)).map(|(id, _)| id).collect();
    for &id in &ids {
        model.delete_combo(id);
    }
    ids.len()
}

/// Adds the generated combinations, plus one envelope per group when requested.
/// Returns the ids of the added combinations (envelopes last).
pub fn add_to_model(model: &mut Model, generated: &Generated, envelope: bool) -> Vec<ComboId> {
    let mut added = Vec::new();
    let mut groups: Vec<(String, Vec<ComboId>)> = Vec::new();
    for g in &generated.combos {
        let mut c = g.combo.clone();
        c.name = model.combos.unique_name(&c.name);
        let id = model.combos.insert(c);
        added.push(id);
        match groups.iter_mut().find(|(n, _)| *n == g.group) {
            Some((_, ids)) => ids.push(id),
            None => groups.push((g.group.clone(), vec![id])),
        }
    }
    if envelope {
        for (group, ids) in groups.iter().filter(|(_, ids)| ids.len() > 1) {
            let name = model.combos.unique_name(&format!("{group} ENVELOPE"));
            let items: Vec<(ResultSource, f64)> = ids.iter().map(|&id| (ResultSource::Combo(id), 1.0)).collect();
            added.push(model.add_combo(&name, ComboType::Envelope, &items));
        }
    }
    added
}

// ---- tests -----------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::CaseId;

    fn src(n: usize) -> ResultSource {
        ResultSource::Case(CaseId(n as u32))
    }

    fn names(g: &Generated) -> Vec<String> {
        g.combos.iter().map(|c| c.combo.name.clone()).collect()
    }

    fn has(g: &Generated, name: &str) -> bool {
        g.combos.iter().any(|c| c.combo.name == name)
    }

    fn factors(g: &Generated, name: &str) -> Vec<(u32, f64)> {
        let c = g.combos.iter().find(|c| c.combo.name == name).unwrap_or_else(|| panic!("missing {name}; have {:#?}", names(g)));
        let mut v: Vec<(u32, f64)> = c
            .combo
            .items
            .iter()
            .map(|i| match i.source {
                ResultSource::Case(c) => (c.0, (i.factor * 1e6).round() / 1e6),
                _ => panic!("combo source"),
            })
            .collect();
        v.sort_by_key(|x| x.0);
        v
    }

    fn en_actions() -> Vec<Action> {
        vec![
            Action::new("G", src(0), ActionCategory::Permanent),
            Action::new("Q", src(1), ActionCategory::Imposed(ImposedCategory::B)),
            Action::new("W", src(2), ActionCategory::Wind),
            Action::new("S", src(3), ActionCategory::Snow(SnowSite::Low)),
        ]
    }

    fn uls_only(method: UlsMethod) -> En1990Options {
        En1990Options {
            uls_method: method,
            seismic: false,
            accidental: false,
            sls_characteristic: false,
            sls_frequent: false,
            sls_quasi_permanent: false,
            ..Default::default()
        }
    }

    #[test]
    fn en_610_exact_factor_sets() {
        let g = generate_en1990(&en_actions(), &uls_only(UlsMethod::Eq610));
        // G only, 2 imposed/snow leads x 2 wind signs, 2 wind leads, 2 favourable variants.
        assert_eq!(g.combos.len(), 1 + 2 * 2 + 2 + 2, "{:#?}", names(&g));
        assert!(g.warnings.is_empty());
        assert_eq!(factors(&g, "ULS 6.10: 1.35G"), vec![(0, 1.35)]);
        assert_eq!(
            factors(&g, "ULS 6.10: 1.35G + 1.5Q(B) + 0.9W + 0.75S"),
            vec![(0, 1.35), (1, 1.5), (2, 0.9), (3, 0.75)]
        );
        assert_eq!(
            factors(&g, "ULS 6.10: 1.35G + 1.05Q(B) - 0.9W + 1.5S"),
            vec![(0, 1.35), (1, 1.05), (2, -0.9), (3, 1.5)]
        );
        assert_eq!(factors(&g, "ULS 6.10: 1.35G + 1.05Q(B) + 1.5W + 0.75S"), vec![(0, 1.35), (1, 1.05), (2, 1.5), (3, 0.75)]);
        assert_eq!(factors(&g, "ULS 6.10: 1.0G + 1.5W"), vec![(0, 1.0), (2, 1.5)]);
        assert_eq!(factors(&g, "ULS 6.10: 1.0G - 1.5W"), vec![(0, 1.0), (2, -1.5)]);
    }

    #[test]
    fn en_610a_610b_exact_factor_sets() {
        let g = generate_en1990(&en_actions(), &uls_only(UlsMethod::Eq610ab));
        assert_eq!(g.combos.len(), 3 + 6 + 2, "{:#?}", names(&g));
        // 6.10a: no leading action, psi0 on everything.
        assert_eq!(factors(&g, "ULS 6.10a: 1.35G"), vec![(0, 1.35)]);
        assert_eq!(factors(&g, "ULS 6.10a: 1.35G + 1.05Q(B) + 0.9W + 0.75S"), vec![(0, 1.35), (1, 1.05), (2, 0.9), (3, 0.75)]);
        assert!(has(&g, "ULS 6.10a: 1.35G + 1.05Q(B) - 0.9W + 0.75S"));
        // 6.10b: xi * 1.35 = 1.1475, leading variable with its full factor.
        assert_eq!(factors(&g, "ULS 6.10b: 1.1475G + 1.5Q(B) + 0.9W + 0.75S"), vec![(0, 1.1475), (1, 1.5), (2, 0.9), (3, 0.75)]);
        assert_eq!(factors(&g, "ULS 6.10b: 1.1475G + 1.05Q(B) - 0.9W + 1.5S"), vec![(0, 1.1475), (1, 1.05), (2, -0.9), (3, 1.5)]);
        assert_eq!(factors(&g, "ULS 6.10b: 1.1475G + 1.05Q(B) - 1.5W + 0.75S"), vec![(0, 1.1475), (1, 1.05), (2, -1.5), (3, 0.75)]);
        assert!(has(&g, "ULS 6.10b: 1.0G + 1.5W"));
        assert_eq!(g.count_in("ULS"), g.combos.len());
    }

    #[test]
    fn en_ndp_edits_change_factors() {
        let mut o = uls_only(UlsMethod::Eq610);
        o.params.gamma_g_sup = 1.2;
        o.params.gamma_q = 1.6;
        o.params.wind.psi0 = 0.5;
        o.favourable_permanent = false;
        let g = generate_en1990(&en_actions(), &o);
        assert_eq!(g.combos.len(), 1 + 4 + 2);
        assert_eq!(factors(&g, "ULS 6.10: 1.2G + 1.6Q(B) + 0.8W + 0.8S"), vec![(0, 1.2), (1, 1.6), (2, 0.8), (3, 0.8)]);
    }

    #[test]
    fn en_seismic_and_accidental() {
        let mut a = en_actions();
        a.push(Action::new("EX", src(4), ActionCategory::Seismic));
        a.push(Action::new("A", src(5), ActionCategory::Accidental));
        let g = generate_en1990(&a, &En1990Options { persistent: false, ..Default::default() });
        // psi2: Q 0.3, W 0, S 0 -> wind and snow vanish.
        assert_eq!(factors(&g, "ULS 6.12b: 1.0G + 1.0E + 0.3Q(B)"), vec![(0, 1.0), (1, 0.3), (4, 1.0)]);
        assert_eq!(factors(&g, "ULS 6.12b: 1.0G - 1.0E + 0.3Q(B)"), vec![(0, 1.0), (1, 0.3), (4, -1.0)]);
        assert_eq!(g.combos.iter().filter(|c| c.combo.name.starts_with("ULS 6.12b")).count(), 2);
        // Accidental: leading psi1, others psi2. Q lead: 0.5Q (+ no W/S since psi2 = 0).
        assert_eq!(factors(&g, "ULS 6.11b: 1.0G + 1.0A + 0.5Q(B)"), vec![(0, 1.0), (1, 0.5), (5, 1.0)]);
        // Wind leading (psi1 = 0.2) with Q at psi2.
        assert_eq!(factors(&g, "ULS 6.11b: 1.0G + 1.0A + 0.3Q(B) + 0.2W"), vec![(0, 1.0), (1, 0.3), (2, 0.2), (5, 1.0)]);
    }

    #[test]
    fn en_serviceability_sets() {
        let g = generate_en1990(&en_actions(), &En1990Options { persistent: false, seismic: false, accidental: false, ..Default::default() });
        assert_eq!(factors(&g, "SLS char: 1.0G + 1.0Q(B) + 0.6W + 0.5S"), vec![(0, 1.0), (1, 1.0), (2, 0.6), (3, 0.5)]);
        assert_eq!(factors(&g, "SLS freq: 1.0G + 0.5Q(B)"), vec![(0, 1.0), (1, 0.5)]);
        assert_eq!(factors(&g, "SLS freq: 1.0G + 0.3Q(B) + 0.2S"), vec![(0, 1.0), (1, 0.3), (3, 0.2)]);
        // Quasi-permanent: wind and low-altitude snow have psi2 = 0.
        assert_eq!(factors(&g, "SLS qp: 1.0G + 0.3Q(B)"), vec![(0, 1.0), (1, 0.3)]);
        assert_eq!(g.combos.iter().filter(|c| c.combo.name.starts_with("SLS qp")).count(), 1);
        assert_eq!(g.count_in("SLS"), g.combos.len());
        // High-altitude snow has psi2 = 0.2.
        let mut a = en_actions();
        a[3].category = ActionCategory::Snow(SnowSite::High);
        let g = generate_en1990(&a, &En1990Options { persistent: false, seismic: false, accidental: false, ..Default::default() });
        assert!(has(&g, "SLS qp: 1.0G + 0.3Q(B) + 0.2S"));
    }

    #[test]
    fn en_duplicate_labels_and_dedup() {
        let a = vec![
            Action::new("D1", src(0), ActionCategory::Permanent),
            Action::new("D2", src(1), ActionCategory::Permanent),
            Action::new("L1", src(2), ActionCategory::Imposed(ImposedCategory::B)),
            Action::new("L2", src(3), ActionCategory::Imposed(ImposedCategory::B)),
        ];
        let g = generate_en1990(&a, &uls_only(UlsMethod::Eq610));
        let n = names(&g);
        let mut dedup = n.clone();
        dedup.sort();
        dedup.dedup();
        assert_eq!(n.len(), dedup.len());
        assert_eq!(factors(&g, "ULS 6.10: 1.35G + 1.5Q(B)[L1] + 1.05Q(B)[L2]"), vec![(0, 1.35), (1, 1.35), (2, 1.5), (3, 1.05)]);
        // Two permanent cases share one "1.35G" in the name.
        assert!(has(&g, "ULS 6.10: 1.35G"));
    }

    #[test]
    fn en_subsets_and_limit_warning() {
        let mut o = uls_only(UlsMethod::Eq610);
        o.all_subsets = true;
        let g = generate_en1990(&en_actions(), &o);
        assert!(has(&g, "ULS 6.10: 1.35G + 1.5Q(B)"));
        assert!(g.combos.len() > 9);
        let many: Vec<Action> = std::iter::once(Action::new("G", src(0), ActionCategory::Permanent))
            .chain((1..9).map(|i| Action::new(&format!("Q{i}"), src(i), ActionCategory::Imposed(ImposedCategory::A))))
            .collect();
        let mut o = uls_only(UlsMethod::Eq610);
        o.all_subsets = true;
        o.max_combos = 100;
        let g = generate_en1990(&many, &o);
        assert_eq!(g.combos.len(), 100);
        assert_eq!(g.warnings.len(), 1);
        assert!(g.warnings[0].contains("limit of 100"));
    }

    fn asce_actions() -> Vec<Action> {
        vec![
            Action::new("D", src(0), ActionCategory::Permanent),
            Action::new("L", src(1), ActionCategory::Live),
            Action::new("Lr", src(2), ActionCategory::RoofLive),
            Action::new("S", src(3), ActionCategory::Snow(SnowSite::Low)),
            Action::new("W", src(4), ActionCategory::Wind),
            Action::new("E", src(5), ActionCategory::Seismic),
        ]
    }

    fn lrfd() -> Asce7Options {
        Asce7Options { asd: false, ..Default::default() }
    }

    #[test]
    fn asce_lrfd_basic_combinations() {
        let g = generate_asce7(&asce_actions(), &lrfd());
        assert_eq!(factors(&g, "LRFD 1: 1.4D"), vec![(0, 1.4)]);
        assert_eq!(factors(&g, "LRFD 2: 1.2D + 1.6L + 0.5Lr"), vec![(0, 1.2), (1, 1.6), (2, 0.5)]);
        assert_eq!(factors(&g, "LRFD 2: 1.2D + 1.6L + 0.5S"), vec![(0, 1.2), (1, 1.6), (3, 0.5)]);
        assert_eq!(factors(&g, "LRFD 3: 1.2D + 1.6Lr + 1.0L"), vec![(0, 1.2), (1, 1.0), (2, 1.6)]);
        assert_eq!(factors(&g, "LRFD 3: 1.2D + 1.6S + 0.5W"), vec![(0, 1.2), (3, 1.6), (4, 0.5)]);
        assert_eq!(factors(&g, "LRFD 3: 1.2D + 1.6S - 0.5W"), vec![(0, 1.2), (3, 1.6), (4, -0.5)]);
        assert_eq!(factors(&g, "LRFD 4: 1.2D + 1.0W + 1.0L + 0.5Lr"), vec![(0, 1.2), (1, 1.0), (2, 0.5), (4, 1.0)]);
        assert_eq!(factors(&g, "LRFD 4: 1.2D - 1.0W + 1.0L + 0.5S"), vec![(0, 1.2), (1, 1.0), (3, 0.5), (4, -1.0)]);
        assert_eq!(factors(&g, "LRFD 5: 1.2D + 1.0E + 1.0L + 0.2S"), vec![(0, 1.2), (1, 1.0), (3, 0.2), (5, 1.0)]);
        assert_eq!(factors(&g, "LRFD 6: 0.9D + 1.0W"), vec![(0, 0.9), (4, 1.0)]);
        assert_eq!(factors(&g, "LRFD 6: 0.9D - 1.0W"), vec![(0, 0.9), (4, -1.0)]);
        assert_eq!(factors(&g, "LRFD 7: 0.9D + 1.0E"), vec![(0, 0.9), (5, 1.0)]);
        assert_eq!(factors(&g, "LRFD 7: 0.9D - 1.0E"), vec![(0, 0.9), (5, -1.0)]);
        // 1 + 2 + (2 x (1 + 2) = 6) + (2 x 2 = 4 with 2 signs and 2 snow/roof) ... counted by group.
        assert_eq!(g.combos.len(), 1 + 2 + 6 + 4 + 2 + 2 + 2, "{:#?}", names(&g));
        assert!(g.combos.iter().all(|c| c.group == "LRFD"));
    }

    #[test]
    fn asce_notional_loads_in_gravity_combinations() {
        // D, L and W with notional cases of D and L in X (sources 10, 11) and
        // of D in Y (12).
        let notional = |name: &str, s: usize, of: usize, direction| {
            Action::new(name, src(s), ActionCategory::Notional { gravity: src(of), direction })
        };
        let actions = vec![
            Action::new("D", src(0), ActionCategory::Permanent),
            Action::new("L", src(1), ActionCategory::Live),
            Action::new("W", src(4), ActionCategory::Wind),
            notional("NDX", 10, 0, NotionalDirection::X),
            notional("NLX", 11, 1, NotionalDirection::X),
            notional("NDY", 12, 0, NotionalDirection::Y),
        ];
        let g = generate_asce7(&actions, &lrfd());
        // Gravity-only combinations: one variant per direction and sign, each
        // notional case with the factor of its gravity case.
        assert_eq!(factors(&g, "LRFD 1: 1.4D + 1.4NX(D)"), vec![(0, 1.4), (10, 1.4)]);
        assert_eq!(factors(&g, "LRFD 1: 1.4D - 1.4NX(D)"), vec![(0, 1.4), (10, -1.4)]);
        assert_eq!(factors(&g, "LRFD 1: 1.4D - 1.4NY(D)"), vec![(0, 1.4), (12, -1.4)]);
        assert_eq!(factors(&g, "LRFD 2: 1.2D + 1.6L + 1.2NX(D) + 1.6NX(L)"), vec![(0, 1.2), (1, 1.6), (10, 1.2), (11, 1.6)]);
        assert_eq!(factors(&g, "LRFD 2: 1.2D + 1.6L + 1.2NY(D)"), vec![(0, 1.2), (1, 1.6), (12, 1.2)]);
        assert!(!g.combos.iter().any(|c| c.combo.name == "LRFD 1: 1.4D"), "plain gravity combination replaced");
        // Combinations with lateral load keep no notional load (C2.2b(4)).
        assert_eq!(factors(&g, "LRFD 4: 1.2D + 1.0W + 1.0L"), vec![(0, 1.2), (1, 1.0), (4, 1.0)]);
        // 4 variants of LRFD 1 and 2; LRFD 4 and 6 in two signs of W.
        assert_eq!(g.combos.len(), 4 + 4 + 2 + 2, "{:#?}", names(&g));
        // Notional loads in every combination when requested.
        let all = generate_asce7(&actions, &Asce7Options { notional_in_all: true, ..lrfd() });
        assert_eq!(factors(&all, "LRFD 6: 0.9D + 1.0W - 0.9NY(D)"), vec![(0, 0.9), (4, 1.0), (12, -0.9)]);
        assert_eq!(all.combos.len(), 4 + 4 + 2 * 4 + 2 * 4);
        // EN 1990 leaves them out with a warning.
        let en = generate_en1990(&actions, &En1990Options::default());
        assert!(en.combos.iter().all(|c| c.combo.items.iter().all(|i| !matches!(i.source, ResultSource::Case(c) if c.0 >= 10))));
        assert!(en.warnings.iter().any(|w| w.contains("Notional")));
    }

    #[test]
    fn asce_seismic_with_sds_rho_and_live_factor() {
        let o = Asce7Options { asd: false, sds: 0.5, rho: 1.3, live_factor: 0.5, ..Default::default() };
        let g = generate_asce7(&asce_actions(), &o);
        assert_eq!(factors(&g, "LRFD 5: 1.3D + 1.3E + 0.5L + 0.2S"), vec![(0, 1.3), (1, 0.5), (3, 0.2), (5, 1.3)]);
        assert_eq!(factors(&g, "LRFD 5: 1.3D - 1.3E + 0.5L + 0.2S"), vec![(0, 1.3), (1, 0.5), (3, 0.2), (5, -1.3)]);
        assert_eq!(factors(&g, "LRFD 7: 0.8D + 1.3E"), vec![(0, 0.8), (5, 1.3)]);
        assert_eq!(factors(&g, "LRFD 7: 0.8D - 1.3E"), vec![(0, 0.8), (5, -1.3)]);
        assert_eq!(factors(&g, "LRFD 4: 1.2D + 1.0W + 0.5L + 0.5S"), vec![(0, 1.2), (1, 0.5), (3, 0.5), (4, 1.0)]);
    }

    #[test]
    fn asce_asd_basic_combinations() {
        let o = Asce7Options { lrfd: false, sds: 0.5, ..Default::default() };
        let g = generate_asce7(&asce_actions(), &o);
        assert_eq!(factors(&g, "ASD 1: 1.0D"), vec![(0, 1.0)]);
        assert_eq!(factors(&g, "ASD 2: 1.0D + 1.0L"), vec![(0, 1.0), (1, 1.0)]);
        assert_eq!(factors(&g, "ASD 3: 1.0D + 1.0Lr"), vec![(0, 1.0), (2, 1.0)]);
        assert_eq!(factors(&g, "ASD 4: 1.0D + 0.75L + 0.75S"), vec![(0, 1.0), (1, 0.75), (3, 0.75)]);
        assert_eq!(factors(&g, "ASD 5: 1.0D - 0.6W"), vec![(0, 1.0), (4, -0.6)]);
        assert_eq!(factors(&g, "ASD 5: 1.07D + 0.7E"), vec![(0, 1.07), (5, 0.7)]);
        assert_eq!(factors(&g, "ASD 6a: 1.0D + 0.75L + 0.45W + 0.75Lr"), vec![(0, 1.0), (1, 0.75), (2, 0.75), (4, 0.45)]);
        assert_eq!(factors(&g, "ASD 6b: 1.0525D + 0.75L + 0.525E + 0.75S"), vec![(0, 1.0525), (1, 0.75), (3, 0.75), (5, 0.525)]);
        assert_eq!(factors(&g, "ASD 7: 0.6D + 0.6W"), vec![(0, 0.6), (4, 0.6)]);
        assert_eq!(factors(&g, "ASD 8: 0.53D - 0.7E"), vec![(0, 0.53), (5, -0.7)]);
        assert!(g.combos.iter().all(|c| c.group == "ASD"));
    }

    #[test]
    fn asce_skips_uncovered_actions_and_limits() {
        let mut a = asce_actions();
        a.push(Action::new("T", src(6), ActionCategory::Temperature));
        let g = generate_asce7(&a, &Asce7Options::default());
        assert!(g.warnings.iter().any(|w| w.contains('T')));
        assert!(g.combos.iter().all(|c| c.combo.items.iter().all(|i| i.source != src(6))));
        let g = generate_asce7(&a, &Asce7Options { max_combos: 10, ..Default::default() });
        assert_eq!(g.combos.len(), 10);
        assert!(g.warnings.iter().any(|w| w.contains("limit of 10")));
    }

    #[test]
    fn add_remove_and_envelopes() {
        let mut m = Model::new("t");
        let (_, d) = m.add_pattern_with_case("D", crate::loads::PatternType::Dead, 1.0);
        let (_, l) = m.add_pattern_with_case("L", crate::loads::PatternType::Live, 0.0);
        let user = m.add_combo("MY COMBO", ComboType::LinearAdd, &[(ResultSource::Case(d), 1.0)]);
        let a = vec![
            Action::new("D", ResultSource::Case(d), ActionCategory::Permanent),
            Action::new("L", ResultSource::Case(l), ActionCategory::Imposed(ImposedCategory::B)),
        ];
        let g = generate_en1990(&a, &En1990Options::default());
        let ids = add_to_model(&mut m, &g, true);
        assert_eq!(ids.len(), g.combos.len() + 2);
        assert!(m.combos.find("ULS ENVELOPE").is_some() && m.combos.find("SLS ENVELOPE").is_some());
        let uls_env = m.combos[m.combos.find("ULS ENVELOPE").unwrap()].clone();
        assert_eq!(uls_env.kind, ComboType::Envelope);
        assert_eq!(uls_env.items.len(), g.count_in("ULS"));
        assert!(m.validate().iter().all(|i| i.severity != crate::model::Severity::Error));
        // Re-adding gets unique names; removing deletes only generated ones.
        let again = add_to_model(&mut m, &g, false);
        assert_eq!(again.len(), g.combos.len());
        let removed = remove_generated(&mut m);
        assert_eq!(removed, ids.len() + again.len());
        assert_eq!(m.combos.len(), 1);
        assert!(m.combos.contains(user));
        assert!(is_generated_name("ULS 6.10b: 1.35G") && is_generated_name("ASD ENVELOPE") && !is_generated_name("ULS notes"));
    }
}
