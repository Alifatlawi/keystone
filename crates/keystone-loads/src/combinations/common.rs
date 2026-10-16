//! Actions, generated combinations, the combination engine shared by the
//! codes, and adding generated combinations to a model.

use keystone_core::ComboId;
use keystone_core::{Combination, ComboItem, ComboType, NotionalDirection, ResultSource};
use keystone_core::Model;
use std::collections::HashSet;
use super::*;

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

    pub(super) fn is_alternative_kind(self) -> bool {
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
        Generated { combos: self.out, warnings }
    }
}

/// One option of a variable-action group: an action in one direction.
#[derive(Debug, Clone)]
pub(super) struct Opt {
    pub(super) source: ResultSource,
    pub(super) sign: f64,
    pub(super) label: String,
}

/// A variable action (or a set of mutually exclusive alternatives).
#[derive(Debug, Clone)]
pub(super) struct Group {
    pub(super) cat: ActionCategory,
    pub(super) psi: Psi,
    pub(super) gamma_q: f64,
    pub(super) options: Vec<Opt>,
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

pub(super) fn signed_options(a: &Action, label: &str) -> Vec<Opt> {
    let mut v = vec![Opt { source: a.source, sign: 1.0, label: label.to_string() }];
    if a.both_signs {
        v.push(Opt { source: a.source, sign: -1.0, label: label.to_string() });
    }
    v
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

pub(super) fn always(_: &Group) -> bool {
    true
}

pub(super) fn one(_: &Group) -> f64 {
    1.0
}

pub(super) const PREFIXES: [&str; 4] = ["ULS ", "SLS ", "LRFD ", "ASD "];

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
