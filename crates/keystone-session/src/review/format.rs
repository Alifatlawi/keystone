//! Numbers in display units and the text, Markdown and JSON forms of a review.

use super::{Category, ModelReview, RANGES_NOTE, Status};
use keystone_core::check::ObjectRef;
use keystone_core::{Model, Quantity, UnitSystem};
use serde_json::{Value, json};

/// A number with about four significant digits, never with an exponent.
pub fn num(v: f64) -> String {
    if !v.is_finite() {
        return if v.is_nan() { "n/a".into() } else if v > 0.0 { "∞".into() } else { "-∞".into() };
    }
    let a = v.abs();
    if a == 0.0 {
        return "0".into();
    }
    if !(1.0e-3..1.0e7).contains(&a) {
        return keystone_core::units::fmt_sig(v, 4);
    }
    let decimals = (3 - a.log10().floor() as i32).clamp(0, 6) as usize;
    let s = format!("{v:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// `si` in display units with its unit label ("12.5 kN/m²"; ratios as
/// percentages when `q` is dimensionless and marked by the caller).
pub fn quantity(u: &UnitSystem, q: Quantity, si: f64) -> String {
    match q {
        Quantity::Dimensionless => num(si),
        Quantity::Time => format!("{} s", num(si)),
        _ => format!("{} {}", num(u.to_display(q, si)), u.label(q)),
    }
}

/// A fraction as a percentage ("0.12 %").
pub fn percent(f: f64) -> String {
    if f.abs() < 1e-12 {
        return "0 %".into();
    }
    format!("{} %", num(100.0 * f))
}

/// SI unit of a quantity (for JSON output).
pub fn si_unit(q: Quantity) -> &'static str {
    match q {
        Quantity::Length | Quantity::SectionDimension | Quantity::Displacement => "m",
        Quantity::Force => "N",
        Quantity::Moment => "N·m",
        Quantity::Stress | Quantity::Pressure => "Pa",
        Quantity::ForcePerLength | Quantity::TranslationalStiffness => "N/m",
        Quantity::Area | Quantity::SectionArea => "m²",
        Quantity::SectionModulus => "m³",
        Quantity::Inertia => "m⁴",
        Quantity::WarpingConstant => "m⁶",
        Quantity::UnitWeight => "N/m³",
        Quantity::MassDensity => "kg/m³",
        Quantity::Mass => "kg",
        Quantity::MassMomentOfInertia => "kg·m²",
        Quantity::RotationalStiffness => "N·m/rad",
        Quantity::RotationalStiffnessPerLength => "N·m/rad/m",
        Quantity::TemperatureChange => "°C",
        Quantity::ThermalCoefficient => "1/°C",
        Quantity::Curvature => "1/m",
        Quantity::Angle | Quantity::Rotation => "rad",
        Quantity::Time => "s",
        Quantity::Frequency => "Hz",
        Quantity::Dimensionless => "",
    }
}

fn object_label(model: &Model, o: &ObjectRef) -> String {
    match *o {
        ObjectRef::Joint(j) => format!("joint {}", model.joints.name_of(j)),
        ObjectRef::Frame(f) => format!("frame {}", model.frames.name_of(f)),
        ObjectRef::Area(a) => format!("area {}", model.areas.name_of(a)),
    }
}

/// "joints 3, 4; frames 12" (at most `cap` names, then "and N more").
pub fn objects_line(model: &Model, objects: &[ObjectRef], cap: usize) -> String {
    let mut names: Vec<String> = objects.iter().take(cap).map(|o| object_label(model, o)).collect();
    if objects.len() > cap {
        names.push(format!("and {} more", objects.len() - cap));
    }
    names.join(", ")
}

pub fn text(r: &ModelReview, model: &Model) -> String {
    let mut out = format!("Model review: {} ({})\n", r.title, r.units);
    if !r.analysed {
        out.push_str("No analysis results: the checks that need them are notes.\n");
    }
    for c in Category::ALL {
        let items: Vec<_> = r.category(c).collect();
        if items.is_empty() {
            continue;
        }
        out.push_str(&format!("\n{}\n", c.label()));
        for i in items {
            out.push_str(&format!("  [{}] {}: {}\n", i.status.tag(), i.title, i.message));
            if !i.objects.is_empty() && i.status != Status::Pass {
                out.push_str(&format!("         objects: {}\n", objects_line(model, &i.objects, 8)));
            }
        }
    }
    out.push_str(&format!("\n{RANGES_NOTE}\n\nSummary: {}\n", r.summary()));
    out
}

fn md_escape(s: &str) -> String {
    s.replace('|', "\\|")
}

pub fn markdown(r: &ModelReview, model: &Model) -> String {
    let mut out = format!("# Model review: {}\n\n", md_escape(&r.title));
    out.push_str(&format!("Units: {}. Result: {}.\n\n", r.units, r.summary()));
    if !r.analysed {
        out.push_str("> No analysis results: the checks that need them are listed as notes.\n\n");
    }
    for c in Category::ALL {
        let items: Vec<_> = r.category(c).collect();
        if items.is_empty() {
            continue;
        }
        out.push_str(&format!("## {}\n\n| Status | Check | Finding |\n|---|---|---|\n", c.label()));
        for i in items {
            let mut finding = md_escape(&i.message);
            if !i.objects.is_empty() && i.status != Status::Pass {
                finding.push_str(&format!(" (objects: {})", md_escape(&objects_line(model, &i.objects, 8))));
            }
            out.push_str(&format!("| **{}** | {} | {} |\n", i.status.tag(), md_escape(&i.title), finding));
        }
        out.push('\n');
    }
    out.push_str(&format!("_{RANGES_NOTE}_\n"));
    out
}

pub fn json(r: &ModelReview, model: &Model) -> Value {
    let [f, w, n, p] = r.counts();
    let items: Vec<Value> = r
        .items
        .iter()
        .map(|i| {
            let objects: Vec<Value> = i
                .objects
                .iter()
                .map(|o| match *o {
                    ObjectRef::Joint(j) => json!({"type": "joint", "name": model.joints.name_of(j)}),
                    ObjectRef::Frame(f) => json!({"type": "frame", "name": model.frames.name_of(f)}),
                    ObjectRef::Area(a) => json!({"type": "area", "name": model.areas.name_of(a)}),
                })
                .collect();
            let values: Vec<Value> = i
                .values
                .iter()
                .map(|v| json!({"label": v.label, "value": if v.value.is_finite() { json!(v.value) } else { Value::Null }, "unit": si_unit(v.quantity)}))
                .collect();
            json!({
                "id": i.id,
                "category": i.category.key(),
                "status": i.status.key(),
                "title": i.title,
                "message": i.message,
                "values": values,
                "objects": objects,
            })
        })
        .collect();
    json!({
        "model": r.title,
        "units": r.units.to_string(),
        "analysed": r.analysed,
        "summary": {"fail": f, "warn": w, "note": n, "pass": p},
        "note": RANGES_NOTE,
        "items": items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_four_significant_digits() {
        assert_eq!(num(1234.567), "1235");
        assert_eq!(num(12.3456), "12.35");
        assert_eq!(num(0.012345), "0.01235");
        assert_eq!(num(-2.5), "-2.5");
        assert_eq!(num(0.0), "0");
        assert_eq!(num(1.0e-9), "0.000000001");
        assert_eq!(num(2.5e9), "2500000000");
        assert_eq!(percent(0.9), "90 %");
    }
}
