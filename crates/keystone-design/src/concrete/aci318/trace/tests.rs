use super::super::beam::{
    design_flexure, design_flexure_traced, design_shear, design_shear_traced,
    design_torsion_rect, design_torsion_rect_traced,
};
use super::*;
use crate::common::trace::TraceStep;

fn mat() -> ConcreteMaterial {
    ConcreteMaterial::new(28.0e6, 4700.0 * 28f64.sqrt() * 1e6, 420.0e6, 420.0e6, 1.0)
}

/// Placeholders resolve to inputs and every input is used.
fn assert_resolved(t: &CheckTrace) {
    for step in t.steps() {
        if let TraceStep::Value {
            expression, inputs, ..
        } = step
        {
            let filled = crate::common::trace::substitute(expression, inputs, |_| "#".into());
            assert!(
                !filled.contains('{') && !filled.contains('}'),
                "{expression}"
            );
            let mut rest = expression.as_str();
            while let Some(a) = rest.find('{') {
                let b = rest[a..].find('}').unwrap();
                let name = &rest[a + 1..a + b];
                assert!(
                    inputs.iter().any(|i| i.symbol == name),
                    "{{{name}}} in {expression}"
                );
                rest = &rest[a + b + 1..];
            }
            for i in inputs {
                assert!(
                    expression.contains(&format!("{{{}}}", i.symbol)),
                    "{} in {expression}",
                    i.symbol
                );
            }
        }
    }
}

fn value(t: &CheckTrace, symbol: &str) -> f64 {
    t.steps()
        .filter_map(|s| match s {
            TraceStep::Value {
                symbol: sy, value, ..
            } if sy == symbol => Some(*value),
            _ => None,
        })
        .last()
        .unwrap_or_else(|| panic!("no {symbol}"))
}

#[test]
fn recorder_passes_values_through() {
    let mut off = Rec::off();
    assert_eq!(
        off.value(
            "c",
            "t",
            "x",
            "{a}",
            &[("a", 2.0, U::Length)],
            2.0,
            U::Length
        ),
        2.0
    );
    assert!(!off.check("c", "t", "x", 2.0, Comparison::Less, 1.0));
    let mut t = CheckTrace::new("t");
    let mut on = sheet(&mut t, "s");
    assert_eq!(on.given("c", "t", "a", 3.0, U::Length), 3.0);
    on.note(|| "n".into());
    assert_eq!(t.sections[0].steps.len(), 2);
}

#[test]
fn traced_flexure_equals_untraced() {
    let m = mat();
    // Singly, doubly, ineffective compression steel, minimum governing, no 4/3 rule.
    for (mu, d_prime, four_thirds, failing) in [
        (300.0e3, 0.06, true, false),
        (750.0e3, 0.06, true, false),
        (750.0e3, 0.25, true, true),
        (20.0e3, 0.06, true, false),
        (20.0e3, 0.06, false, false),
        (3200.0e3, 0.06, true, true),
    ] {
        let plain = design_flexure(0.3, 0.54, d_prime, mu, &m, four_thirds, 0.04);
        let mut t = CheckTrace::new("flexure");
        let traced = design_flexure_traced(
            0.3,
            0.54,
            d_prime,
            mu,
            &m,
            four_thirds,
            0.04,
            &mut sheet(&mut t, "Flexure"),
        );
        assert_eq!(plain, traced);
        assert_resolved(&t);
        assert_eq!(t.all_passed(), traced.failure.is_none(), "Mu = {mu}");
        assert_eq!(traced.failure.is_some(), failing, "Mu = {mu}");
        assert_eq!(value(&t, "As,req"), traced.as_required);
        assert_eq!(value(&t, "As,min"), traced.as_min);
        if traced.doubly && !failing {
            assert_eq!(value(&t, "A's"), traced.as_compression);
            assert_eq!(value(&t, "f's"), traced.fs_compression);
        }
    }
}

#[test]
fn traced_shear_and_torsion_equal_untraced() {
    let m = mat();
    for (vu, nu, tu) in [
        (40.0e3, 0.0, 0.0),
        (300.0e3, 500.0e3, 5.0e3),
        (300.0e3, -200.0e3, 20.0e3),
        (600.0e3, 0.0, 60.0e3),
    ] {
        let plain = design_shear(vu, nu, 0.18, 0.3, 0.54, &m);
        let mut t = CheckTrace::new("shear");
        let traced =
            design_shear_traced(vu, nu, 0.18, 0.3, 0.54, &m, &mut sheet(&mut t, "Shear"));
        assert_eq!(plain, traced);
        assert_eq!(value(&t, "Vc"), traced.vc);
        assert_eq!(value(&t, "Av/s,req"), traced.av_s_required);
        let tp = design_torsion_rect(tu, 0.3, 0.6, 0.21, 0.51, nu, &plain, &m);
        let tt = design_torsion_rect_traced(
            tu,
            0.3,
            0.6,
            0.21,
            0.51,
            nu,
            &traced,
            &m,
            &mut sheet(&mut t, "Torsion"),
        );
        assert_eq!(tp, tt);
        assert_eq!(value(&t, "φTth"), tt.phi_tth);
        if tt.required {
            assert_eq!(value(&t, "At/s"), tt.at_s);
            assert_eq!(value(&t, "Al"), tt.al);
        }
        assert_resolved(&t);
        assert_eq!(
            t.all_passed(),
            traced.failure.is_none() && tt.failure.is_none(),
            "Vu = {vu}"
        );
    }
}
