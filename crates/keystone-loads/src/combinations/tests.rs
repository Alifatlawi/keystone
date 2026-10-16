use super::*;
use keystone_core::{CaseId, ComboType, Model, NotionalDirection, ResultSource};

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

/// ASCE 7-22 2.3.1 and 2.3.6 with strength-level snow: S takes 0.3 beside
/// 0.5Lr (combinations 2 and 4), 1.0 beside 1.6Lr (3) and 0.15 with seismic (6).
#[test]
fn asce_lrfd_basic_combinations() {
    let g = generate_asce7(&asce_actions(), &lrfd());
    assert_eq!(factors(&g, "LRFD 1: 1.4D"), vec![(0, 1.4)]);
    assert_eq!(factors(&g, "LRFD 2: 1.2D + 1.6L + 0.5Lr"), vec![(0, 1.2), (1, 1.6), (2, 0.5)]);
    assert_eq!(factors(&g, "LRFD 2: 1.2D + 1.6L + 0.3S"), vec![(0, 1.2), (1, 1.6), (3, 0.3)]);
    assert_eq!(factors(&g, "LRFD 3: 1.2D + 1.6Lr + 1.0L"), vec![(0, 1.2), (1, 1.0), (2, 1.6)]);
    assert_eq!(factors(&g, "LRFD 3: 1.2D + 1.0S + 1.0L"), vec![(0, 1.2), (1, 1.0), (3, 1.0)]);
    assert_eq!(factors(&g, "LRFD 3: 1.2D + 1.0S + 0.5W"), vec![(0, 1.2), (3, 1.0), (4, 0.5)]);
    assert_eq!(factors(&g, "LRFD 3: 1.2D + 1.6Lr - 0.5W"), vec![(0, 1.2), (2, 1.6), (4, -0.5)]);
    assert_eq!(factors(&g, "LRFD 4: 1.2D + 1.0W + 1.0L + 0.5Lr"), vec![(0, 1.2), (1, 1.0), (2, 0.5), (4, 1.0)]);
    assert_eq!(factors(&g, "LRFD 4: 1.2D - 1.0W + 1.0L + 0.3S"), vec![(0, 1.2), (1, 1.0), (3, 0.3), (4, -1.0)]);
    assert_eq!(factors(&g, "LRFD 5: 0.9D + 1.0W"), vec![(0, 0.9), (4, 1.0)]);
    assert_eq!(factors(&g, "LRFD 5: 0.9D - 1.0W"), vec![(0, 0.9), (4, -1.0)]);
    assert_eq!(factors(&g, "LRFD 6: 1.2D + 1.0E + 1.0L + 0.15S"), vec![(0, 1.2), (1, 1.0), (3, 0.15), (5, 1.0)]);
    assert_eq!(factors(&g, "LRFD 7: 0.9D + 1.0E"), vec![(0, 0.9), (5, 1.0)]);
    assert_eq!(factors(&g, "LRFD 7: 0.9D - 1.0E"), vec![(0, 0.9), (5, -1.0)]);
    // 1 + 2 (2: Lr or S) + 2 (3 with L) + 4 (3 with ±W) + 4 (4: ±W, Lr or S) + 2 + 2 + 2.
    assert_eq!(g.combos.len(), 1 + 2 + 2 + 4 + 4 + 2 + 2 + 2, "{:#?}", names(&g));
    assert!(g.combos.iter().all(|c| c.group == "LRFD"));
    // Never two of Lr, S in one combination ("Lr or S or R").
    assert!(g.combos.iter().all(|c| c.combo.items.iter().filter(|i| i.source == src(2) || i.source == src(3)).count() <= 1));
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
    assert_eq!(factors(&all, "LRFD 5: 0.9D + 1.0W - 0.9NY(D)"), vec![(0, 0.9), (4, 1.0), (12, -0.9)]);
    assert_eq!(all.combos.len(), 4 + 4 + 2 * 4 + 2 * 4);
    // EN 1990 adds them to the ULS persistent combinations as sway
    // imperfections (see en_sway_imperfections_in_uls_combinations).
    let en = generate_en1990(&actions, &En1990Options::default());
    assert!(en.combos.iter().filter(|c| c.group == "SLS").all(|c| c.combo.items.iter().all(|i| !matches!(i.source, ResultSource::Case(c) if c.0 >= 10))));
    assert!(en.warnings.iter().any(|w| w.contains("Sway imperfection")));
}

#[test]
fn en_sway_imperfections_in_uls_combinations() {
    // G, Q (category B) and W with sway imperfection cases (EN 1993-1-1
    // 5.3.2) of G and Q in X (sources 10, 11) and of G in Y (12).
    let imp = |name: &str, s: usize, of: usize, direction| Action::new(name, src(s), ActionCategory::Notional { gravity: src(of), direction });
    let actions = vec![
        Action::new("G", src(0), ActionCategory::Permanent),
        Action::new("Q", src(1), ActionCategory::Imposed(ImposedCategory::B)),
        Action::new("W", src(2), ActionCategory::Wind),
        imp("IGX", 10, 0, NotionalDirection::X),
        imp("IQX", 11, 1, NotionalDirection::X),
        imp("IGY", 12, 0, NotionalDirection::Y),
    ];
    let opts = En1990Options { seismic: false, accidental: false, ..Default::default() };
    let g = generate_en1990(&actions, &opts);
    // 6.10, G alone: one variant per direction and sign with the factor of G (1.35).
    assert_eq!(factors(&g, "ULS 6.10: 1.35G + 1.35ImpX(G)"), vec![(0, 1.35), (10, 1.35)]);
    assert_eq!(factors(&g, "ULS 6.10: 1.35G - 1.35ImpX(G)"), vec![(0, 1.35), (10, -1.35)]);
    assert_eq!(factors(&g, "ULS 6.10: 1.35G + 1.35ImpY(G)"), vec![(0, 1.35), (12, 1.35)]);
    assert!(!has(&g, "ULS 6.10: 1.35G"), "the combination without imperfection is replaced");
    // Q leading, W accompanying (ψ0 = 0.6): the imperfection of Q takes 1.5, that of G 1.35;
    // Y has no imperfection of Q.
    assert_eq!(
        factors(&g, "ULS 6.10: 1.35G + 1.5Q(B) + 0.9W + 1.35ImpX(G) + 1.5ImpX(Q(B))"),
        vec![(0, 1.35), (1, 1.5), (2, 0.9), (10, 1.35), (11, 1.5)]
    );
    assert_eq!(factors(&g, "ULS 6.10: 1.35G + 1.5Q(B) + 0.9W - 1.35ImpY(G)"), vec![(0, 1.35), (1, 1.5), (2, 0.9), (12, -1.35)]);
    // Favourable G (1.0) with wind leading.
    assert_eq!(factors(&g, "ULS 6.10: 1.0G + 1.5W - 1.0ImpX(G)"), vec![(0, 1.0), (2, 1.5), (10, -1.0)]);
    // Every ULS combination has exactly one imperfection direction; SLS none.
    for c in &g.combos {
        let dirs = [10u32, 11, 12].iter().filter(|&&s| c.combo.items.iter().any(|i| i.source == src(s as usize))).count();
        if c.group == "ULS" {
            assert!(dirs >= 1, "{}", c.combo.name);
            let x = c.combo.items.iter().any(|i| i.source == src(10) || i.source == src(11));
            let y = c.combo.items.iter().any(|i| i.source == src(12));
            assert!(x != y, "one direction at a time: {}", c.combo.name);
        } else {
            assert_eq!(dirs, 0, "{}", c.combo.name);
        }
    }
    // Four variants (X±, Y±) of each ULS combination without imperfections.
    let plain = generate_en1990(&actions[..3], &opts);
    assert_eq!(g.count_in("ULS"), 4 * plain.count_in("ULS"));
    assert_eq!(g.count_in("SLS"), plain.count_in("SLS"));
}

#[test]
fn asce_seismic_with_sds_rho_and_live_factor() {
    let o = Asce7Options { asd: false, sds: 0.5, rho: 1.3, live_factor: 0.5, ..Default::default() };
    let g = generate_asce7(&asce_actions(), &o);
    // 6: (1.2 + 0.2·0.5) D = 1.3D, ρ·E = 1.3E.
    assert_eq!(factors(&g, "LRFD 6: 1.3D + 1.3E + 0.5L + 0.15S"), vec![(0, 1.3), (1, 0.5), (3, 0.15), (5, 1.3)]);
    assert_eq!(factors(&g, "LRFD 6: 1.3D - 1.3E + 0.5L + 0.15S"), vec![(0, 1.3), (1, 0.5), (3, 0.15), (5, -1.3)]);
    // 7: (0.9 - 0.2·0.5) D = 0.8D.
    assert_eq!(factors(&g, "LRFD 7: 0.8D + 1.3E"), vec![(0, 0.8), (5, 1.3)]);
    assert_eq!(factors(&g, "LRFD 7: 0.8D - 1.3E"), vec![(0, 0.8), (5, -1.3)]);
    assert_eq!(factors(&g, "LRFD 4: 1.2D + 1.0W + 0.5L + 0.3S"), vec![(0, 1.2), (1, 0.5), (3, 0.3), (4, 1.0)]);
}

#[test]
fn asce_overstrength_combinations() {
    // ASCE 7-22 12.4.3: Emh = Ω0·QE replaces ρ·QE; Ev = 0.2·SDS·D stays.
    let o = Asce7Options { sds: 1.0, rho: 1.3, overstrength: Some(3.0), ..Default::default() };
    let g = generate_asce7(&asce_actions(), &o);
    assert_eq!(factors(&g, "LRFD 6Ω: 1.4D + 3.0E + 1.0L + 0.15S"), vec![(0, 1.4), (1, 1.0), (3, 0.15), (5, 3.0)]);
    assert_eq!(factors(&g, "LRFD 7Ω: 0.7D - 3.0E"), vec![(0, 0.7), (5, -3.0)]);
    // ASD: 1 + 0.14·1 = 1.14D with 0.7·3 = 2.1E; 1 + 0.105 = 1.105D with 0.525·3 = 1.575E.
    assert_eq!(factors(&g, "ASD 8Ω: 1.14D + 2.1E"), vec![(0, 1.14), (5, 2.1)]);
    assert_eq!(factors(&g, "ASD 9Ω: 1.105D + 1.575E + 0.75L + 0.1S"), vec![(0, 1.105), (1, 0.75), (3, 0.1), (5, 1.575)]);
    assert_eq!(factors(&g, "ASD 10Ω: 0.46D + 2.1E"), vec![(0, 0.46), (5, 2.1)]);
    assert_eq!(g.count_in("LRFD Ω0"), 2 + 2);
    assert_eq!(g.count_in("ASD Ω0"), 2 + 2 + 2);
    // The ordinary seismic combinations keep ρ.
    assert_eq!(factors(&g, "LRFD 7: 0.7D + 1.3E"), vec![(0, 0.7), (5, 1.3)]);
    assert!(g.combos.iter().all(|c| is_generated_name(&c.combo.name)));
    // Envelopes per group are recognised as generated too.
    let mut m = Model::new("t");
    let added = add_to_model(&mut m, &Generated { combos: g.combos[..0].to_vec(), aux: vec![], warnings: vec![] }, true);
    assert!(added.is_empty());
    assert!(is_generated_name("LRFD Ω0 ENVELOPE"));
    // Without seismic actions nothing is added.
    let none = generate_asce7(&asce_actions()[..5], &o);
    assert_eq!(none.count_in("LRFD Ω0"), 0);
}

/// ASCE 7-22 2.4.1 and 2.4.5 (snow 0.7S, 0.75·0.7 = 0.525S, 0.1S with seismic).
#[test]
fn asce_asd_basic_combinations() {
    let o = Asce7Options { lrfd: false, sds: 0.5, ..Default::default() };
    let g = generate_asce7(&asce_actions(), &o);
    assert_eq!(factors(&g, "ASD 1: 1.0D"), vec![(0, 1.0)]);
    assert_eq!(factors(&g, "ASD 2: 1.0D + 1.0L"), vec![(0, 1.0), (1, 1.0)]);
    assert_eq!(factors(&g, "ASD 3: 1.0D + 1.0Lr"), vec![(0, 1.0), (2, 1.0)]);
    assert_eq!(factors(&g, "ASD 3: 1.0D + 0.7S"), vec![(0, 1.0), (3, 0.7)]);
    assert_eq!(factors(&g, "ASD 4: 1.0D + 0.75L + 0.525S"), vec![(0, 1.0), (1, 0.75), (3, 0.525)]);
    assert_eq!(factors(&g, "ASD 5: 1.0D - 0.6W"), vec![(0, 1.0), (4, -0.6)]);
    assert_eq!(factors(&g, "ASD 6: 1.0D + 0.45W + 0.75L + 0.75Lr"), vec![(0, 1.0), (1, 0.75), (2, 0.75), (4, 0.45)]);
    assert_eq!(factors(&g, "ASD 7: 0.6D + 0.6W"), vec![(0, 0.6), (4, 0.6)]);
    // 8: (1 + 0.14·0.5) D = 1.07D; 9: (1 + 0.105·0.5) D = 1.0525D; 10: (0.6 - 0.07) D = 0.53D.
    assert_eq!(factors(&g, "ASD 8: 1.07D + 0.7E"), vec![(0, 1.07), (5, 0.7)]);
    assert_eq!(factors(&g, "ASD 9: 1.0525D + 0.525E + 0.75L + 0.1S"), vec![(0, 1.0525), (1, 0.75), (3, 0.1), (5, 0.525)]);
    assert_eq!(factors(&g, "ASD 10: 0.53D - 0.7E"), vec![(0, 0.53), (5, -0.7)]);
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
    let (_, d) = m.add_pattern_with_case("D", keystone_core::PatternType::Dead, 1.0);
    let (_, l) = m.add_pattern_with_case("L", keystone_core::PatternType::Live, 0.0);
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
    assert!(m.validate().iter().all(|i| i.severity != keystone_core::Severity::Error));
    // Re-adding gets unique names; removing deletes only generated ones.
    let again = add_to_model(&mut m, &g, false);
    assert_eq!(again.len(), g.combos.len());
    let removed = remove_generated(&mut m);
    assert_eq!(removed, ids.len() + again.len());
    assert_eq!(m.combos.len(), 1);
    assert!(m.combos.contains(user));
    assert!(is_generated_name("ULS 6.10b: 1.35G") && is_generated_name("ASD ENVELOPE") && !is_generated_name("ULS notes"));
}

// ---- action groups ---------------------------------------------------------------------------

/// Two live cases in a group "acting together" are one action: both lead
/// with γQ = 1.5 or both accompany with γQ·ψ0 = 1.05; in a group of
/// alternatives only one of them is present at a time.
#[test]
fn en_action_groups_together_and_alternatives() {
    let actions = |rel| {
        vec![
            Action::new("G", src(0), ActionCategory::Permanent),
            Action::new("L1", src(1), ActionCategory::Imposed(ImposedCategory::B)).in_group("LIVE", rel),
            Action::new("L2", src(2), ActionCategory::Imposed(ImposedCategory::B)).in_group("LIVE", rel),
            Action::new("S", src(3), ActionCategory::Snow(SnowSite::Low)),
        ]
    };
    let o = En1990Options { favourable_permanent: false, ..uls_only(UlsMethod::Eq610) };
    let g = generate_en1990(&actions(ActionRelation::Together), &o);
    // G alone, live leading, snow leading.
    assert_eq!(g.combos.len(), 3, "{:#?}", names(&g));
    assert_eq!(factors(&g, "ULS 6.10: 1.35G + 1.5Q(B)[LIVE] + 0.75S"), vec![(0, 1.35), (1, 1.5), (2, 1.5), (3, 0.75)]);
    assert_eq!(factors(&g, "ULS 6.10: 1.35G + 1.05Q(B)[LIVE] + 1.5S"), vec![(0, 1.35), (1, 1.05), (2, 1.05), (3, 1.5)]);
    let g = generate_en1990(&actions(ActionRelation::Alternatives), &o);
    // G alone; live leading (L1 or L2) with snow; snow leading with L1 or L2.
    assert_eq!(g.combos.len(), 1 + 2 + 2, "{:#?}", names(&g));
    assert_eq!(factors(&g, "ULS 6.10: 1.35G + 1.5Q(B)[L2] + 0.75S"), vec![(0, 1.35), (2, 1.5), (3, 0.75)]);
    assert_eq!(factors(&g, "ULS 6.10: 1.35G + 1.05Q(B)[L1] + 1.5S"), vec![(0, 1.35), (1, 1.05), (3, 1.5)]);
    assert!(g.combos.iter().all(|c| !(c.combo.items.iter().any(|i| i.source == src(1)) && c.combo.items.iter().any(|i| i.source == src(2)))));
    // Without groups the two live cases are independent actions (the default).
    let mut free = actions(ActionRelation::Together);
    free.iter_mut().for_each(|a| a.group = None);
    let g = generate_en1990(&free, &o);
    assert_eq!(factors(&g, "ULS 6.10: 1.35G + 1.5Q(B)[L1] + 1.05Q(B)[L2] + 0.75S"), vec![(0, 1.35), (1, 1.5), (2, 1.05), (3, 0.75)]);
}

/// ASCE: live load parts that are alternatives give one LRFD 2 per part; two
/// wind cases grouped "together" act together in each sign.
#[test]
fn asce_action_groups() {
    let a = vec![
        Action::new("D", src(0), ActionCategory::Permanent),
        Action::new("L1", src(1), ActionCategory::Live).in_group("PATTERN LIVE", ActionRelation::Alternatives),
        Action::new("L2", src(2), ActionCategory::Live).in_group("PATTERN LIVE", ActionRelation::Alternatives),
        Action::new("WA", src(3), ActionCategory::Wind).in_group("WIND", ActionRelation::Together),
        Action::new("WB", src(4), ActionCategory::Wind).in_group("WIND", ActionRelation::Together),
    ];
    let g = generate_asce7(&a, &lrfd());
    assert_eq!(factors(&g, "LRFD 2: 1.2D + 1.6L[L1]"), vec![(0, 1.2), (1, 1.6)]);
    assert_eq!(factors(&g, "LRFD 2: 1.2D + 1.6L[L2]"), vec![(0, 1.2), (2, 1.6)]);
    assert_eq!(factors(&g, "LRFD 5: 0.9D + 1.0W[WIND]"), vec![(0, 0.9), (3, 1.0), (4, 1.0)]);
    assert_eq!(factors(&g, "LRFD 5: 0.9D - 1.0W[WIND]"), vec![(0, 0.9), (3, -1.0), (4, -1.0)]);
    // 4: ±W with L1 or L2.
    assert_eq!(g.combos.iter().filter(|c| c.combo.name.starts_with("LRFD 4")).count(), 4);
    assert_eq!(g.combos.len(), 1 + 2 + 4 + 2, "{:#?}", names(&g));
}

#[test]
fn mixed_categories_in_a_group_warn() {
    let a = vec![
        Action::new("G", src(0), ActionCategory::Permanent),
        Action::new("L1", src(1), ActionCategory::Imposed(ImposedCategory::A)).in_group("Q", ActionRelation::Together),
        Action::new("L2", src(2), ActionCategory::Imposed(ImposedCategory::E)).in_group("Q", ActionRelation::Together),
    ];
    let g = generate_en1990(&a, &uls_only(UlsMethod::Eq610));
    assert!(g.warnings.iter().any(|w| w.contains("mixes categories")), "{:?}", g.warnings);
}

// ---- seismic directions ----------------------------------------------------------------------

fn spectral(name: &str, s: usize, d: PlanDirection) -> Action {
    Action::new(name, src(s), ActionCategory::Seismic).with_signs(false).with_direction(d)
}

/// EN 1998-1 4.3.3.5.1(3), expressions 4.18 / 4.19: EEdx + 0.30 EEdy and
/// 0.30 EEdx + EEdy, in the seismic situation 6.12b.
#[test]
fn en_seismic_100_30_of_spectral_cases() {
    let a = vec![
        Action::new("G", src(0), ActionCategory::Permanent),
        Action::new("Q", src(1), ActionCategory::Imposed(ImposedCategory::B)),
        spectral("RSX", 5, PlanDirection::X),
        spectral("RSY", 6, PlanDirection::Y),
    ];
    let only_seismic = En1990Options {
        persistent: false,
        accidental: false,
        sls_characteristic: false,
        sls_frequent: false,
        sls_quasi_permanent: false,
        ..Default::default()
    };
    // Alternatives: one direction at a time (the old behaviour).
    let g = generate_en1990(&a, &only_seismic);
    assert_eq!(factors(&g, "ULS 6.12b: 1.0G + 1.0E[RSX] + 0.3Q(B)"), vec![(0, 1.0), (1, 0.3), (5, 1.0)]);
    assert_eq!(g.combos.len(), 2);
    let o = En1990Options { seismic_directions: SeismicDirections::Percent30, ..only_seismic.clone() };
    let g = generate_en1990(&a, &o);
    assert_eq!(g.combos.len(), 2, "{:#?}", names(&g));
    assert_eq!(factors(&g, "ULS 6.12b: 1.0G + 1.0E[RSX] + 0.3E[RSY] + 0.3Q(B)"), vec![(0, 1.0), (1, 0.3), (5, 1.0), (6, 0.3)]);
    assert_eq!(factors(&g, "ULS 6.12b: 1.0G + 0.3E[RSX] + 1.0E[RSY] + 0.3Q(B)"), vec![(0, 1.0), (1, 0.3), (5, 0.3), (6, 1.0)]);
    // SRSS (4.3.3.5.1(2)): one auxiliary SRSS combination of the two cases.
    let o = En1990Options { seismic_directions: SeismicDirections::Srss, ..only_seismic };
    let g = generate_en1990(&a, &o);
    assert_eq!(g.aux.len(), 1);
    assert_eq!(g.aux[0].kind, ComboType::Srss);
    assert_eq!(g.aux[0].items.iter().map(|i| (i.source, i.factor)).collect::<Vec<_>>(), vec![(src(5), 1.0), (src(6), 1.0)]);
    assert_eq!(g.combos.len(), 1);
    let c = &g.combos[0].combo;
    assert!(c.items.contains(&keystone_core::ComboItem { source: ResultSource::Combo(keystone_core::ComboId(AUX_BASE)), factor: 1.0 }));
    // Added to a model, the placeholder becomes the real SRSS combination.
    let mut m = Model::new("t");
    let ids = add_to_model(&mut m, &g, false);
    let srss = ids[0];
    assert_eq!(m.combos[srss].kind, ComboType::Srss);
    assert!(m.combos[ids[1]].items.iter().any(|i| i.source == ResultSource::Combo(srss)));
    assert!(is_generated_name(&m.combos[srss].name));
}

/// Static equivalent-lateral-force cases in X and Y with both signs:
/// ±EX ± 0.3EY and ±0.3EX ± EY (8 directional combinations per formula);
/// with accidental-eccentricity variants each X case meets each Y case.
#[test]
fn asce_static_seismic_100_30() {
    let a = vec![
        Action::new("D", src(0), ActionCategory::Permanent),
        Action::new("EX", src(5), ActionCategory::Seismic).with_direction(PlanDirection::X),
        Action::new("EY", src(6), ActionCategory::Seismic).with_direction(PlanDirection::Y),
    ];
    let o = Asce7Options { asd: false, seismic_directions: SeismicDirections::Percent30, ..Default::default() };
    let g = generate_asce7(&a, &o);
    assert_eq!(g.combos.iter().filter(|c| c.combo.name.starts_with("LRFD 7")).count(), 8, "{:#?}", names(&g));
    assert_eq!(factors(&g, "LRFD 7: 0.9D + 1.0E[EX] - 0.3E[EY]"), vec![(0, 0.9), (5, 1.0), (6, -0.3)]);
    assert_eq!(factors(&g, "LRFD 7: 0.9D - 0.3E[EX] + 1.0E[EY]"), vec![(0, 0.9), (5, -0.3), (6, 1.0)]);
    // Without the rule: EX and EY alternatives, 4 per formula.
    let g = generate_asce7(&a, &Asce7Options { asd: false, ..Default::default() });
    assert_eq!(g.combos.iter().filter(|c| c.combo.name.starts_with("LRFD 7")).count(), 4);
    // Eccentricity variants: EX+e, EX-e, EY+e, EY-e.
    let a = vec![
        Action::new("D", src(0), ActionCategory::Permanent),
        Action::new("EX+e", src(5), ActionCategory::Seismic).with_direction(PlanDirection::X),
        Action::new("EX-e", src(6), ActionCategory::Seismic).with_direction(PlanDirection::X),
        Action::new("EY+e", src(7), ActionCategory::Seismic).with_direction(PlanDirection::Y),
        Action::new("EY-e", src(8), ActionCategory::Seismic).with_direction(PlanDirection::Y),
    ];
    let g = generate_asce7(&a, &o);
    // 4 X options x 4 Y options x 2 (which one is 100 %).
    assert_eq!(g.combos.iter().filter(|c| c.combo.name.starts_with("LRFD 7")).count(), 32);
    assert!(g.combos.iter().all(|c| c.combo.items.len() <= 3));
    // SRSS of directions is not an ASCE procedure: generated on request, with a warning.
    let g = generate_asce7(&a, &Asce7Options { seismic_directions: SeismicDirections::Srss, ..o });
    assert!(g.warnings.iter().any(|w| w.contains("12.5.1.2")));
    // Signs drop under SRSS: 2 X cases x 2 Y cases.
    assert_eq!(g.aux.len(), 4);
}

/// A seismic case without a direction stays an alternative of the
/// directional combinations; with only one direction present they are alternatives.
#[test]
fn seismic_directions_need_both_directions() {
    let a = vec![
        Action::new("D", src(0), ActionCategory::Permanent),
        spectral("RSX", 5, PlanDirection::X),
        Action::new("TH", src(9), ActionCategory::Seismic).with_signs(false),
    ];
    let o = Asce7Options { asd: false, seismic_directions: SeismicDirections::Percent30, ..Default::default() };
    let g = generate_asce7(&a, &o);
    assert_eq!(g.combos.iter().filter(|c| c.combo.name.starts_with("LRFD 7")).count(), 2);
    assert!(has(&g, "LRFD 7: 0.9D + 1.0E[RSX]") && has(&g, "LRFD 7: 0.9D + 1.0E[TH]"));
}
