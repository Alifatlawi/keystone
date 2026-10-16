//! Drift and deflection summary: the results of the deflection and storey
//! drift checks when they have been run on the current analysis results.

use super::format::{num, percent};
use super::{Category, ReviewItem, Status};
use keystone_core::check::ObjectRef;
use keystone_core::{Model, Quantity};
use keystone_design::CheckStatus;
use keystone_design::common::serviceability::{DriftCheck, DriftCriterion, MemberDeflection};

pub(super) fn check(_model: &Model, deflections: Option<&[MemberDeflection]>, drift: Option<&DriftCheck>, out: &mut Vec<ReviewItem>) {
    let cat = Category::Serviceability;
    match deflections {
        None => out.push(ReviewItem::new(cat, "service.deflection", Status::Note, "Deflections", "Not run on these results (Design > Deflection check…).")),
        Some(rows) => {
            let checked: Vec<_> = rows.iter().filter(|r| r.source.is_some()).collect();
            let over: Vec<_> = rows.iter().filter(|r| r.status == CheckStatus::Overstressed).collect();
            let worst = checked.iter().max_by(|a, b| a.ratio.total_cmp(&b.ratio));
            let mut item = ReviewItem::new(
                cat,
                "service.deflection",
                if over.is_empty() { Status::Pass } else { Status::Fail },
                "Deflections",
                match worst {
                    Some(w) => format!(
                        "{} member(s) checked, {} over the limit; largest ratio {} ({}, L/{}, {}).",
                        checked.len(),
                        over.len(),
                        num(w.ratio),
                        w.frame_name,
                        num(w.divisor),
                        w.source_name
                    ),
                    None => "No member was checked.".into(),
                },
            );
            if let Some(w) = worst {
                item = item.value("Largest ratio", w.ratio, Quantity::Dimensionless);
            }
            let objects: Vec<ObjectRef> = if over.is_empty() { worst.map(|w| ObjectRef::Frame(w.frame)).into_iter().collect() } else { over.iter().map(|r| ObjectRef::Frame(r.frame)).collect() };
            out.push(item.objects(objects));
        }
    }
    match drift {
        None => out.push(ReviewItem::new(cat, "service.drift", Status::Note, "Storey drift", "Not run on these results (Design > Storey drift check…).")),
        Some(d) => {
            let over = d.storeys.iter().filter(|s| s.ratio > 1.0).count();
            let criterion = match d.criterion {
                DriftCriterion::Wind { limit_divisor } => format!("wind, H/{}", num(limit_divisor)),
                DriftCriterion::Seismic { cd, ie, allowable_ratio } => format!("seismic, Cd·δ/Ie with Cd = {}, Ie = {}, limit {}", num(cd), num(ie), percent(allowable_ratio)),
            };
            let message = match d.governing.and_then(|k| d.storeys.get(k)) {
                Some(g) => format!(
                    "{} storey result(s) ({criterion}), {over} over the limit; largest utilisation {} (storey {}, {}).",
                    d.storeys.len(),
                    num(g.ratio),
                    g.name,
                    g.source_name
                ),
                None => format!("No storey result ({criterion})."),
            };
            let mut item = ReviewItem::new(cat, "service.drift", if over == 0 { Status::Pass } else { Status::Fail }, "Storey drift", message);
            if let Some(g) = d.governing.and_then(|k| d.storeys.get(k)) {
                item = item.value("Largest utilisation", g.ratio, Quantity::Dimensionless);
            }
            out.push(item);
        }
    }
}
