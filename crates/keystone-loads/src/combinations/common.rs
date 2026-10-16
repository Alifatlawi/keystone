//! Actions, generated combinations and the combination engine shared by the
//! codes: action groups (cases acting together or as alternatives) and the
//! directional combination of seismic cases.

use keystone_core::{Combination, ComboId, ComboItem, ComboType, ResultSource};
use std::collections::HashSet;


pub use keystone_core::loads::combination_settings::{
    ActionGroup, ActionRelation, Asce7Options, CaseAction, CombinationCode, CombinationSettings, En1990Options, En1990Params,
    PlanDirection, Psi, SeismicDirections, UlsMethod,
};
pub use keystone_core::{ActionCategory, ImposedCategory, SnowSite};

// ---- actions ---------------------------------------------------------------------------------

/// One load case (or combination) entering the generated combinations.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub name: String,
    pub source: ResultSource,
    pub category: ActionCategory,
    /// Generate the action with both signs (wind, seismic, temperature).
    pub both_signs: bool,
    /// The action group the case belongs to (name and relation); cases of
    /// one group form one action, acting together or as alternatives.
    pub group: Option<(String, ActionRelation)>,
    /// Horizontal direction of a seismic case, for the directional combination.
    pub direction: Option<PlanDirection>,
}

impl Action {
    pub fn new(name: &str, source: ResultSource, category: ActionCategory) -> Self {
        Self { name: name.to_string(), source, category, both_signs: category.default_both_signs(), group: None, direction: None }
    }

    pub fn in_group(mut self, name: &str, relation: ActionRelation) -> Self {
        self.group = Some((name.to_string(), relation));
        self
    }

    pub fn with_direction(mut self, d: PlanDirection) -> Self {
        self.direction = Some(d);
        self
    }

    pub fn with_signs(mut self, both: bool) -> Self {
        self.both_signs = both;
        self
    }
}

// ---- results ---------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedCombo {
    pub combo: Combination,
    /// Envelope group: "ULS", "SLS", "LRFD", "ASD", "LRFD Ω0" or "ASD Ω0".
    pub group: String,
}

/// Raw id of the first auxiliary combination; ids from here up in the items
/// of [`Generated::combos`] refer to [`Generated::aux`] until
/// [`add_to_model`] puts them into the model.
pub const AUX_BASE: u32 = 0xFFF0_0000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Generated {
    pub combos: Vec<GeneratedCombo>,
    /// Auxiliary combinations the generated ones refer to (the SRSS of the
    /// seismic directions), as `ComboId(AUX_BASE + index)`.
    pub aux: Vec<Combination>,
    pub warnings: Vec<String>,
}

impl Generated {
    pub fn combinations(&self) -> Vec<Combination> {
        self.combos.iter().map(|g| g.combo.clone()).collect()
    }

    pub fn count_in(&self, group: &str) -> usize {
        self.combos.iter().filter(|g| g.group == group).count()
    }

    /// The auxiliary combination behind a placeholder id.
    pub fn aux_of(&self, id: ComboId) -> Option<&Combination> {
        id.0.checked_sub(AUX_BASE).and_then(|k| self.aux.get(k as usize))
    }
}

// ---- engine ----------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub(super) struct Term {
    pub(super) source: ResultSource,
    pub(super) factor: f64,
    pub(super) label: String,
}

pub(super) fn term(source: ResultSource, factor: f64, label: &str) -> Term {
    Term { source, factor, label: label.to_string() }
}

pub(super) fn fmt_factor(f: f64) -> String {
    let s = format!("{:.4}", f.abs());
    let s = s.trim_end_matches('0');
    if s.ends_with('.') { format!("{s}0") } else { s.to_string() }
}

pub(super) fn expression(terms: &[Term]) -> String {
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

pub(super) struct Sink {
    pub(super) out: Vec<GeneratedCombo>,
    pub(super) aux: Vec<Combination>,
    pub(super) seen: HashSet<(String, Vec<(ResultSource, i64)>)>,
    pub(super) max: usize,
    pub(super) truncated: bool,
    pub(super) estimated: usize,
    pub(super) group: String,
    pub(super) tag: String,
    pub(super) prefix: String,
}

impl Sink {
    pub(super) fn new(max: usize) -> Self {
        Self {
            out: Vec::new(),
            aux: Vec::new(),
            seen: HashSet::new(),
            max: max.max(1),
            truncated: false,
            estimated: 0,
            group: String::new(),
            tag: String::new(),
            prefix: String::new(),
        }
    }

    pub(super) fn begin(&mut self, group: &str, tag: &str, prefix: &str) {
        self.group = group.into();
        self.tag = tag.into();
        self.prefix = prefix.into();
    }

    /// Adds an auxiliary combination (reusing an identical one); returns its placeholder source.
    pub(super) fn aux(&mut self, name: String, kind: ComboType, items: Vec<ComboItem>) -> ResultSource {
        let k = match self.aux.iter().position(|c| c.kind == kind && c.items == items) {
            Some(k) => k,
            None => {
                self.aux.push(Combination { name, kind, items });
                self.aux.len() - 1
            }
        };
        ResultSource::Combo(ComboId(AUX_BASE + k as u32))
    }

    /// Adds a combination; returns false once the limit is reached.
    pub(super) fn push(&mut self, terms: Vec<Term>) -> bool {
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

    pub(super) fn finish(self, mut warnings: Vec<String>) -> Generated {
        if self.truncated {
            warnings.push(format!(
                "Stopped at the limit of {} combinations (about {} permutations requested). Raise the limit or reduce the number of variable actions.",
                self.max, self.estimated
            ));
        }
        Generated { combos: self.out, aux: self.aux, warnings }
    }
}

/// One term of an option: a case with its coefficient (sign, or 0.3 of a
/// seismic direction) and label.
#[derive(Debug, Clone)]
pub(super) struct OptTerm {
    pub(super) source: ResultSource,
    pub(super) coef: f64,
    pub(super) label: String,
}

/// One option of a variable action: the cases that act in it.
#[derive(Debug, Clone)]
pub(super) struct Opt {
    pub(super) terms: Vec<OptTerm>,
}

impl Opt {
    pub(super) fn single(source: ResultSource, coef: f64, label: &str) -> Self {
        Self { terms: vec![OptTerm { source, coef, label: label.to_string() }] }
    }

    /// The option's terms with the factor `f`.
    pub(super) fn scaled(&self, f: f64) -> Vec<Term> {
        self.terms.iter().map(|t| term(t.source, t.coef * f, &t.label)).collect()
    }

    fn times(&self, f: f64) -> Opt {
        Opt { terms: self.terms.iter().map(|t| OptTerm { coef: t.coef * f, ..t.clone() }).collect() }
    }

    fn joined(&self, other: &Opt) -> Opt {
        Opt { terms: self.terms.iter().chain(&other.terms).cloned().collect() }
    }
}

/// A variable action (one case, cases acting together, or alternatives).
#[derive(Debug, Clone)]
pub(super) struct Group {
    pub(super) cat: ActionCategory,
    pub(super) psi: Psi,
    pub(super) gamma_q: f64,
    pub(super) options: Vec<Opt>,
    /// Common horizontal direction of the cases (seismic).
    pub(super) direction: Option<PlanDirection>,
}

impl Group {
    pub(super) fn is_wind(&self) -> bool {
        self.cat == ActionCategory::Wind
    }

    pub(super) fn is_lateral(&self) -> bool {
        matches!(self.cat, ActionCategory::Wind | ActionCategory::Temperature)
    }
}

/// Labels that stay unique: an action whose base label is shared gets "[name]".
pub(super) fn labels(actions: &[Action], base: &dyn Fn(&Action) -> String) -> Vec<String> {
    let bases: Vec<String> = actions.iter().map(base).collect();
    bases
        .iter()
        .zip(actions)
        .map(|(b, a)| if bases.iter().filter(|x| *x == b).count() > 1 { format!("{b}[{}]", a.name) } else { b.clone() })
        .collect()
}

#[derive(PartialEq)]
enum Key {
    Named(String),
    /// Ungrouped cases of an alternative kind, by category and (seismic) direction.
    Category(ActionCategory, Option<PlanDirection>),
    Single(usize),
}

/// Sorts the actions accepted by `keep` into variable actions:
/// * cases of a named group with relation "together" form one action whose
///   option holds all of them (and its negative when any case has both signs);
/// * cases of a named group with relation "alternatives", and ungrouped cases
///   of an alternative kind (wind, temperature, seismic, accidental) of one
///   category, form one action whose options are the cases (in both signs
///   where set);
/// * every other case is an action of its own.
///
/// `warnings` receives a note when a group mixes categories (its first
/// case's category and factors are used).
pub(super) fn build_groups(
    actions: &[Action],
    labs: &[String],
    keep: &dyn Fn(ActionCategory) -> bool,
    psi: &dyn Fn(ActionCategory) -> Psi,
    gamma_q: f64,
    warnings: &mut Vec<String>,
) -> Vec<Group> {
    struct Building<'a> {
        key: Key,
        together: bool,
        members: Vec<(&'a Action, &'a str)>,
    }
    let mut building: Vec<Building> = Vec::new();
    for (k, (a, lab)) in actions.iter().zip(labs).enumerate() {
        if !keep(a.category) {
            continue;
        }
        let (key, together) = match &a.group {
            Some((name, rel)) => (Key::Named(name.clone()), *rel == ActionRelation::Together),
            None if a.category.is_alternative_kind() => (Key::Category(a.category, a.direction), false),
            None => (Key::Single(k), false),
        };
        match building.iter_mut().find(|b| b.key == key) {
            Some(b) => b.members.push((a, lab)),
            None => building.push(Building { key, together, members: vec![(a, lab)] }),
        }
    }
    let mut groups = Vec::new();
    for b in building {
        let cat = b.members[0].0.category;
        if let Key::Named(name) = &b.key {
            if b.members.iter().any(|(a, _)| a.category != cat) {
                warnings.push(format!(
                    "Action group '{name}' mixes categories; the factors of {} (its first case) are used for all of its cases.",
                    cat.label()
                ));
            }
        }
        let options = if b.together {
            // One label for the whole group: "Q(B)[LIVE]".
            let label = match &b.key {
                Key::Named(name) => format!("{}[{name}]", b.members[0].1.split('[').next().unwrap_or_default()),
                _ => b.members[0].1.to_string(),
            };
            let all = Opt { terms: b.members.iter().map(|(a, _)| OptTerm { source: a.source, coef: 1.0, label: label.clone() }).collect() };
            if b.members.iter().any(|(a, _)| a.both_signs) { vec![all.clone(), all.times(-1.0)] } else { vec![all] }
        } else {
            b.members.iter().flat_map(|(a, l)| signed_options(a, l)).collect()
        };
        let d0 = b.members[0].0.direction;
        let direction = if b.members.iter().all(|(a, _)| a.direction == d0) { d0 } else { None };
        groups.push(Group { cat, psi: psi(cat), gamma_q, options, direction });
    }
    groups
}

pub(super) fn signed_options(a: &Action, label: &str) -> Vec<Opt> {
    let mut v = vec![Opt::single(a.source, 1.0, label)];
    if a.both_signs {
        v.push(Opt::single(a.source, -1.0, label));
    }
    v
}

/// The options of the seismic action: the seismic groups as alternatives,
/// or, with a directional rule and cases in both X and Y, every X option
/// combined with every Y option (100 % + 30 % both ways, or their SRSS as an
/// auxiliary combination). Groups without a direction stay alternatives.
pub(super) fn seismic_options(groups: &[Group], rule: SeismicDirections, sink: &mut Sink) -> Vec<Opt> {
    let of = |d: Option<PlanDirection>| -> Vec<&Opt> { groups.iter().filter(|g| g.direction == d).flat_map(|g| &g.options).collect() };
    let (x, y) = (of(Some(PlanDirection::X)), of(Some(PlanDirection::Y)));
    if rule == SeismicDirections::Alternatives || x.is_empty() || y.is_empty() {
        return groups.iter().flat_map(|g| g.options.iter().cloned()).collect();
    }
    let mut out = Vec::new();
    match rule {
        SeismicDirections::Percent30 => {
            for a in &x {
                for b in &y {
                    out.push(a.joined(&b.times(0.3)));
                    out.push(a.times(0.3).joined(b));
                }
            }
        }
        SeismicDirections::Srss => {
            // SRSS takes absolute values: one option per pair of cases, signs dropped.
            let unsigned = |v: &[&Opt]| -> Vec<Opt> {
                let mut u: Vec<Opt> = Vec::new();
                for o in v {
                    let pos = o.times(o.terms[0].coef.signum());
                    if !u.iter().any(|w| same_terms(w, &pos)) {
                        u.push(pos);
                    }
                }
                u
            };
            let names = |o: &Opt| o.terms.iter().map(|t| t.label.clone()).collect::<Vec<_>>().join("+");
            for a in unsigned(&x) {
                for b in unsigned(&y) {
                    let component = |o: &Opt, sink: &mut Sink| -> ResultSource {
                        if o.terms.len() == 1 && o.terms[0].coef == 1.0 {
                            return o.terms[0].source;
                        }
                        let items = o.terms.iter().map(|t| ComboItem { source: t.source, factor: t.coef }).collect();
                        sink.aux(format!("SEISMIC SUM: {}", names(o)), ComboType::LinearAdd, items)
                    };
                    let (sa, sb) = (component(&a, sink), component(&b, sink));
                    let label = format!("E(SRSS {}, {})", names(&a), names(&b));
                    let items = vec![ComboItem { source: sa, factor: 1.0 }, ComboItem { source: sb, factor: 1.0 }];
                    let src = sink.aux(format!("SEISMIC SRSS: {}, {}", names(&a), names(&b)), ComboType::Srss, items);
                    out.push(Opt::single(src, 1.0, &label));
                }
            }
        }
        SeismicDirections::Alternatives => unreachable!(),
    }
    out.extend(groups.iter().filter(|g| g.direction.is_none()).flat_map(|g| g.options.iter().cloned()));
    out
}

fn same_terms(a: &Opt, b: &Opt) -> bool {
    a.terms.len() == b.terms.len() && a.terms.iter().zip(&b.terms).all(|(p, q)| p.source == q.source && (p.coef - q.coef).abs() < 1e-12)
}

/// Permanent and prestress terms with the given factors.
pub(super) fn permanent_terms(actions: &[Action], g: f64, p: f64) -> Vec<Term> {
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
pub(super) fn product(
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
pub(super) struct Situation<'a> {
    pub(super) base: Vec<Term>,
    pub(super) groups: &'a [Group],
    /// Enumerate each group (accepted by `lead_ok` with a non-zero factor) as the leading action.
    pub(super) lead: bool,
    pub(super) lead_ok: &'a dyn Fn(&Group) -> bool,
    /// Coefficient of the leading / accompanying action before its sign (0 drops it).
    pub(super) lead_factor: &'a dyn Fn(&Group) -> f64,
    pub(super) acc_factor: &'a dyn Fn(&Group) -> f64,
    pub(super) subsets: bool,
}

pub(super) fn run(sink: &mut Sink, s: &Situation) {
    let n = s.groups.len();
    let acc_active: Vec<bool> = s.groups.iter().map(|g| (s.acc_factor)(g).abs() > 1e-12).collect();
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
                        terms.extend(g.options[lo].scaled((s.lead_factor)(g)));
                    } else if let Some(o) = choice[i] {
                        terms.extend(g.options[o].scaled((s.acc_factor)(g)));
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

pub(super) fn always(_: &Group) -> bool {
    true
}

pub(super) fn one(_: &Group) -> f64 {
    1.0
}
