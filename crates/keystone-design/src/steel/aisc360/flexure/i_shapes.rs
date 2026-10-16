//! Flexure of I-shapes and channels: F2 to F5 about the major axis, F6
//! about the minor axis.

use crate::steel::section::{SteelSection, SteelShape};
use crate::steel::aisc360::classify::{Classification, ElementClass};
use crate::common::trace::TraceUnit;
use std::f64::consts::PI;
use super::*;

use TraceUnit as U;

/// Major-axis (M3) flexure of I-shapes and channels: F2 to F5.
pub(super) fn major_i(
    sec: &SteelSection,
    class: &Classification,
    lb: f64,
    cb: f64,
    tr: &mut Tr,
) -> Result<FlexureStrength, String> {
    let (d, bf, tf, tw, is_channel) = match sec.shape {
        SteelShape::I { d, bf, tf, tw } => (d, bf, tf, tw, false),
        SteelShape::Channel { d, bf, tf, tw } => (d, bf, tf, tw, true),
        _ => unreachable!(),
    };
    let p = &sec.props;
    let (e, fy) = (sec.e, sec.fy);
    let sx = p.s33;
    let flange = Classification::element(&class.flexure_33, "flange").expect("flange classified");
    let web = Classification::element(&class.flexure_33, "web").expect("web classified");
    let mut limits = Limits::new();

    if is_channel && (flange.class != ElementClass::Compact || web.class != ElementClass::Compact) {
        return Err(
            "channel with noncompact or slender elements in major-axis flexure: not supported"
                .into(),
        );
    }
    let ef = [(E_FY[0].0, e, E_FY[0].1), (E_FY[1].0, fy, E_FY[1].1)];
    let mp = tr.value(
        "F2-1",
        "Plastic moment about axis 3",
        "Mp",
        "{Fy}·{Z33}",
        &[("Fy", fy, U::Stress), ("Z33", p.z33, U::SectionModulus)],
        fy * p.z33,
        U::Moment,
    );
    let ho = tr.value(
        "F2",
        "Distance between the flange centroids",
        "ho",
        "{d} − {tf}",
        &[("d", d, U::Length), ("tf", tf, U::Length)],
        d - tf,
        U::Length,
    );
    let fl_in = flange_inputs(&flange);

    match web.class {
        ElementClass::Compact | ElementClass::Nonslender => {
            // F2 (compact) / F3 (noncompact or slender flange), compact web.
            tr.note(|| {
                if flange.class == ElementClass::Compact {
                    "Compact web and flanges: yielding and lateral-torsional buckling apply (F2)."
                        .into()
                } else {
                    "Compact web with a noncompact or slender flange: F3 applies, i.e. the F2 \
                     limit states plus flange local buckling."
                        .into()
                }
            });
            limits.add(yielding(tr, "F2-1", "Mp", mp), "F2-1 yielding", "Mn,Y");
            let ry = tr.value(
                "F2-5",
                "Radius of gyration about axis 2",
                "r22",
                "√({I22}/{A})",
                &[("I22", p.i22, U::Inertia), ("A", p.area, U::Area)],
                sec.r22(),
                U::Length,
            );
            let lp = tr.value(
                "F2-5",
                "Limiting unbraced length for the plastic moment",
                "Lp",
                "1.76·{r22}·√({E}/{Fy})",
                &[("r22", ry, U::Length), ef[0], ef[1]],
                1.76 * ry * sec.root_e_fy(),
                U::Length,
            ); // F2-5
            let c = if is_channel {
                tr.value(
                    "F2-8b",
                    "Torsional coefficient of a channel",
                    "c",
                    "{ho}/2·√({I22}/{Cw})",
                    &[
                        ("ho", ho, U::Length),
                        ("I22", p.i22, U::Inertia),
                        ("Cw", sec.cw, U::Warping),
                    ],
                    ho / 2.0 * (p.i22 / sec.cw).sqrt(),
                    U::Dimensionless,
                )
            } else {
                tr.value(
                    "F2-8a",
                    "Torsional coefficient of a doubly symmetric I-shape",
                    "c",
                    "1",
                    &[],
                    1.0,
                    U::Dimensionless,
                )
            }; // F2-8
            let rts = tr.value(
                "F2-7",
                "Effective radius of gyration for lateral-torsional buckling",
                "rts",
                "√(√({I22}·{Cw})/{S33})",
                &[
                    ("I22", p.i22, U::Inertia),
                    ("Cw", sec.cw, U::Warping),
                    ("S33", sx, U::SectionModulus),
                ],
                ((p.i22 * sec.cw).sqrt() / sx).sqrt(),
                U::Length,
            ); // F2-7
            let jc = tr.value(
                "F2-6",
                "Torsional stiffness term",
                "Jc/(S33·ho)",
                "{J}·{c}/({S33}·{ho})",
                &[
                    ("J", p.torsion, U::Inertia),
                    ("c", c, U::Dimensionless),
                    ("S33", sx, U::SectionModulus),
                    ("ho", ho, U::Length),
                ],
                p.torsion * c / (sx * ho),
                U::Dimensionless,
            );
            let k = tr.value(
                "F2-6",
                "Stress ratio at 0.7Fy",
                "0.7Fy/E",
                "0.7·{Fy}/{E}",
                &[ef[1], ef[0]],
                0.7 * fy / e,
                U::Dimensionless,
            );
            let lr = tr.value(
                "F2-6",
                "Limiting unbraced length for inelastic lateral-torsional buckling",
                "Lr",
                "1.95·{rts}/({0.7Fy/E})·√({Jc/(S33·ho)} + √(({Jc/(S33·ho)})² + 6.76·({0.7Fy/E})²))",
                &[
                    ("rts", rts, U::Length),
                    ("0.7Fy/E", k, U::Dimensionless),
                    ("Jc/(S33·ho)", jc, U::Dimensionless),
                ],
                1.95 * rts / k * (jc + (jc * jc + 6.76 * k * k).sqrt()).sqrt(),
                U::Length,
            ); // F2-6
            ltb_range_note(tr, lb, lp, lr, "F2-2", "F2-3");
            if lb > lp {
                if lb <= lr {
                    let mr = tr.value(
                        "F2-2",
                        "Moment at the end of the inelastic range",
                        "0.7FyS33",
                        "0.7·{Fy}·{S33}",
                        &[("Fy", fy, U::Stress), ("S33", sx, U::SectionModulus)],
                        0.7 * fy * sx,
                        U::Moment,
                    );
                    limits.add(
                        tr.value(
                            "F2-2",
                            "Nominal strength for inelastic lateral-torsional buckling",
                            "Mn,LTB",
                            "min({Cb}·[{Mp} − ({Mp} − {0.7FyS33})·({Lb} − {Lp})/({Lr} − {Lp})], {Mp})",
                            &[
                                ("Cb", cb, U::Dimensionless),
                                ("Mp", mp, U::Moment),
                                ("0.7FyS33", mr, U::Moment),
                                ("Lb", lb, U::Length),
                                ("Lp", lp, U::Length),
                                ("Lr", lr, U::Length),
                            ],
                            ltb_linear(cb, mp, mr, lb, lp, lr).min(mp),
                            U::Moment,
                        ),
                        "F2-2 LTB (inelastic)",
                        "Mn,LTB",
                    );
                } else {
                    let s = tr.value(
                        "F2-4",
                        "Slenderness for lateral-torsional buckling",
                        "Lb/rts",
                        "{Lb}/{rts}",
                        &[("Lb", lb, U::Length), ("rts", rts, U::Length)],
                        lb / rts,
                        U::Dimensionless,
                    );
                    let fcr = tr.value(
                        "F2-4",
                        "Elastic lateral-torsional buckling stress",
                        "Fcr,LTB",
                        "{Cb}·π²·{E}/({Lb/rts})²·√(1 + 0.078·({Jc/(S33·ho)})·({Lb/rts})²)",
                        &[
                            ("Cb", cb, U::Dimensionless),
                            ef[0],
                            ("Lb/rts", s, U::Dimensionless),
                            ("Jc/(S33·ho)", jc, U::Dimensionless),
                        ],
                        cb * PI * PI * e / (s * s) * (1.0 + 0.078 * jc * s * s).sqrt(),
                        U::Stress,
                    ); // F2-4
                    limits.add(
                        tr.value(
                            "F2-3",
                            "Nominal strength for elastic lateral-torsional buckling",
                            "Mn,LTB",
                            "min({Fcr,LTB}·{S33}, {Mp})",
                            &[
                                ("Fcr,LTB", fcr, U::Stress),
                                ("S33", sx, U::SectionModulus),
                                ("Mp", mp, U::Moment),
                            ],
                            (fcr * sx).min(mp),
                            U::Moment,
                        ),
                        "F2-3 LTB (elastic)",
                        "Mn,LTB",
                    );
                }
            }
            match flange.class {
                ElementClass::Noncompact => limits.add(
                    tr.value(
                        "F3-1",
                        "Nominal strength for flange local buckling (noncompact flange)",
                        "Mn,FLB",
                        "{Mp} − ({Mp} − 0.7·{Fy}·{S33})·({λf} − {λp,f})/({λr,f} − {λp,f})",
                        &[
                            ("Mp", mp, U::Moment),
                            ("Fy", fy, U::Stress),
                            ("S33", sx, U::SectionModulus),
                            fl_in[0],
                            fl_in[1],
                            fl_in[2],
                        ],
                        lb_linear(
                            mp,
                            0.7 * fy * sx,
                            flange.ratio,
                            flange.lambda_p.unwrap_or(0.0),
                            flange.lambda_r,
                        ),
                        U::Moment,
                    ),
                    "F3-1 flange local buckling",
                    "Mn,FLB",
                ),
                ElementClass::Slender => {
                    let h = sec.web_height();
                    let kc = tr.value(
                        "F3-2",
                        "Flange buckling coefficient (kept within 0.35 to 0.76)",
                        "kc",
                        "4/√({h}/{tw})",
                        &[("h", h, U::Length), ("tw", tw, U::Length)],
                        kc_factor(h / tw),
                        U::Dimensionless,
                    );
                    limits.add(
                        tr.value(
                            "F3-2",
                            "Nominal strength for flange local buckling (slender flange)",
                            "Mn,FLB",
                            "0.9·{E}·{kc}·{S33}/{λf}²",
                            &[
                                ef[0],
                                ("kc", kc, U::Dimensionless),
                                ("S33", sx, U::SectionModulus),
                                fl_in[0],
                            ],
                            0.9 * e * kc * sx / (flange.ratio * flange.ratio),
                            U::Moment,
                        ),
                        "F3-2 flange local buckling",
                        "Mn,FLB",
                    );
                }
                _ => {}
            }
            Ok(result(mp, Some(lp), Some(lr), &limits, tr))
        }
        ElementClass::Noncompact => {
            // F4: doubly symmetric I with a noncompact web (Sxt = Sxc, Iyc/Iy = 0.5).
            tr.note(|| {
                "Noncompact web: compression-flange yielding, lateral-torsional buckling and \
                 flange local buckling per F4 (equal flanges, so Sxc = Sxt = S33)."
                    .into()
            });
            let myc = tr.value(
                "F4",
                "Yield moment of the compression flange",
                "Myc",
                "{Fy}·{S33}",
                &[("Fy", fy, U::Stress), ("S33", sx, U::SectionModulus)],
                fy * sx,
                U::Moment,
            );
            let mp_cap = tr.value(
                "F4-9",
                "Plastic moment, not above 1.6Myc",
                "Mp'",
                "min({Mp}, 1.6·{Myc})",
                &[("Mp", mp, U::Moment), ("Myc", myc, U::Moment)],
                mp.min(1.6 * myc),
                U::Moment,
            );
            let hc = tr.value(
                "F4",
                "Web height in compression, twice (centroid to inside of flange)",
                "hc",
                "{d} − 2·{tf}",
                &[("d", d, U::Length), ("tf", tf, U::Length)],
                sec.web_height(),
                U::Length,
            );
            let lambda_w = tr.value(
                "F4-9",
                "Web slenderness",
                "λw",
                "{hc}/{tw}",
                &[("hc", hc, U::Length), ("tw", tw, U::Length)],
                hc / tw,
                U::Dimensionless,
            );
            let (lpw, lrw) = (web.lambda_p.unwrap_or(0.0), web.lambda_r);
            // Web plastification factor (F4-9b; λw > λpw here by classification).
            let rpc = tr.value(
                "F4-9b",
                "Web plastification factor",
                "Rpc",
                "min({Mp'}/{Myc} − ({Mp'}/{Myc} − 1)·({λw} − {λp,w})/({λr,w} − {λp,w}), {Mp'}/{Myc})",
                &[
                    ("Mp'", mp_cap, U::Moment),
                    ("Myc", myc, U::Moment),
                    ("λw", lambda_w, U::Dimensionless),
                    ("λp,w", lpw, U::Dimensionless),
                    ("λr,w", lrw, U::Dimensionless),
                ],
                lb_linear(mp_cap / myc, 1.0, lambda_w, lpw, lrw).min(mp_cap / myc),
                U::Dimensionless,
            );
            let fl = tr.value(
                "F4-6a",
                "Flange stress at the end of the inelastic range (Sxt/Sxc = 1)",
                "FL",
                "0.7·{Fy}",
                &[("Fy", fy, U::Stress)],
                0.7 * fy,
                U::Stress,
            ); // Sxt/Sxc = 1 ≥ 0.7
            let aw = tr.value(
                "F4-12",
                "Web-to-compression-flange area ratio",
                "aw",
                "{hc}·{tw}/({bf}·{tf})",
                &[
                    ("hc", hc, U::Length),
                    ("tw", tw, U::Length),
                    ("bf", bf, U::Length),
                    ("tf", tf, U::Length),
                ],
                hc * tw / (bf * tf),
                U::Dimensionless,
            );
            let rt = tr.value(
                "F4-11",
                "Effective radius of gyration for lateral-torsional buckling",
                "rt",
                "{bf}/√(12·(1 + {aw}/6))",
                &[("bf", bf, U::Length), ("aw", aw, U::Dimensionless)],
                bf / (12.0 * (1.0 + aw / 6.0)).sqrt(),
                U::Length,
            );
            let lp = tr.value(
                "F4-7",
                "Limiting unbraced length for compression-flange yielding",
                "Lp",
                "1.1·{rt}·√({E}/{Fy})",
                &[("rt", rt, U::Length), ef[0], ef[1]],
                1.1 * rt * sec.root_e_fy(),
                U::Length,
            );
            let jt = tr.value(
                "F4-8",
                "Torsional stiffness term",
                "J/(S33·ho)",
                "{J}/({S33}·{ho})",
                &[
                    ("J", p.torsion, U::Inertia),
                    ("S33", sx, U::SectionModulus),
                    ("ho", ho, U::Length),
                ],
                p.torsion / (sx * ho),
                U::Dimensionless,
            );
            let k = tr.value(
                "F4-8",
                "Stress ratio at FL",
                "FL/E",
                "{FL}/{E}",
                &[("FL", fl, U::Stress), ef[0]],
                fl / e,
                U::Dimensionless,
            );
            let lr = tr.value(
                "F4-8",
                "Limiting unbraced length for inelastic lateral-torsional buckling",
                "Lr",
                "1.95·{rt}/({FL/E})·√({J/(S33·ho)} + √(({J/(S33·ho)})² + 6.76·({FL/E})²))",
                &[
                    ("rt", rt, U::Length),
                    ("FL/E", k, U::Dimensionless),
                    ("J/(S33·ho)", jt, U::Dimensionless),
                ],
                1.95 * rt / k * (jt + (jt * jt + 6.76 * k * k).sqrt()).sqrt(),
                U::Length,
            );
            let m_cfy = tr.value(
                "F4-1",
                "Nominal strength for compression-flange yielding",
                "Mn,CFY",
                "{Rpc}·{Myc}",
                &[("Rpc", rpc, U::Dimensionless), ("Myc", myc, U::Moment)],
                rpc * myc,
                U::Moment,
            );
            limits.add(m_cfy, "F4-1 compression flange yielding", "Mn,CFY");
            ltb_range_note(tr, lb, lp, lr, "F4-2", "F4-3");
            if lb > lp {
                if lb <= lr {
                    limits.add(
                        tr.value(
                            "F4-2",
                            "Nominal strength for inelastic lateral-torsional buckling",
                            "Mn,LTB",
                            "min({Cb}·[{Mn,CFY} − ({Mn,CFY} − {FL}·{S33})·({Lb} − {Lp})/({Lr} − {Lp})], {Mn,CFY})",
                            &[
                                ("Cb", cb, U::Dimensionless),
                                ("Mn,CFY", m_cfy, U::Moment),
                                ("FL", fl, U::Stress),
                                ("S33", sx, U::SectionModulus),
                                ("Lb", lb, U::Length),
                                ("Lp", lp, U::Length),
                                ("Lr", lr, U::Length),
                            ],
                            ltb_linear(cb, m_cfy, fl * sx, lb, lp, lr).min(m_cfy),
                            U::Moment,
                        ),
                        "F4.2 LTB (inelastic)",
                        "Mn,LTB",
                    );
                } else {
                    let s = tr.value(
                        "F4-5",
                        "Slenderness for lateral-torsional buckling",
                        "Lb/rt",
                        "{Lb}/{rt}",
                        &[("Lb", lb, U::Length), ("rt", rt, U::Length)],
                        lb / rt,
                        U::Dimensionless,
                    );
                    let fcr = tr.value(
                        "F4-5",
                        "Elastic lateral-torsional buckling stress",
                        "Fcr,LTB",
                        "{Cb}·π²·{E}/({Lb/rt})²·√(1 + 0.078·({J/(S33·ho)})·({Lb/rt})²)",
                        &[
                            ("Cb", cb, U::Dimensionless),
                            ef[0],
                            ("Lb/rt", s, U::Dimensionless),
                            ("J/(S33·ho)", jt, U::Dimensionless),
                        ],
                        cb * PI * PI * e / (s * s) * (1.0 + 0.078 * jt * s * s).sqrt(),
                        U::Stress,
                    );
                    limits.add(
                        tr.value(
                            "F4-3",
                            "Nominal strength for elastic lateral-torsional buckling",
                            "Mn,LTB",
                            "min({Fcr,LTB}·{S33}, {Mn,CFY})",
                            &[
                                ("Fcr,LTB", fcr, U::Stress),
                                ("S33", sx, U::SectionModulus),
                                ("Mn,CFY", m_cfy, U::Moment),
                            ],
                            (fcr * sx).min(m_cfy),
                            U::Moment,
                        ),
                        "F4.2 LTB (elastic)",
                        "Mn,LTB",
                    );
                }
            }
            match flange.class {
                ElementClass::Noncompact => limits.add(
                    tr.value(
                        "F4-13",
                        "Nominal strength for flange local buckling (noncompact flange)",
                        "Mn,FLB",
                        "{Mn,CFY} − ({Mn,CFY} − {FL}·{S33})·({λf} − {λp,f})/({λr,f} − {λp,f})",
                        &[
                            ("Mn,CFY", m_cfy, U::Moment),
                            ("FL", fl, U::Stress),
                            ("S33", sx, U::SectionModulus),
                            fl_in[0],
                            fl_in[1],
                            fl_in[2],
                        ],
                        lb_linear(
                            m_cfy,
                            fl * sx,
                            flange.ratio,
                            flange.lambda_p.unwrap_or(0.0),
                            flange.lambda_r,
                        ),
                        U::Moment,
                    ),
                    "F4.3 flange local buckling",
                    "Mn,FLB",
                ),
                ElementClass::Slender => {
                    let kc = tr.value(
                        "F4-14",
                        "Flange buckling coefficient (kept within 0.35 to 0.76)",
                        "kc",
                        "4/√({λw})",
                        &[("λw", lambda_w, U::Dimensionless)],
                        kc_factor(lambda_w),
                        U::Dimensionless,
                    );
                    limits.add(
                        tr.value(
                            "F4-14",
                            "Nominal strength for flange local buckling (slender flange)",
                            "Mn,FLB",
                            "0.9·{E}·{kc}·{S33}/{λf}²",
                            &[
                                ef[0],
                                ("kc", kc, U::Dimensionless),
                                ("S33", sx, U::SectionModulus),
                                fl_in[0],
                            ],
                            0.9 * e * kc * sx / (flange.ratio * flange.ratio),
                            U::Moment,
                        ),
                        "F4.3 flange local buckling",
                        "Mn,FLB",
                    );
                }
                _ => {}
            }
            Ok(result(mp, Some(lp), Some(lr), &limits, tr))
        }
        ElementClass::Slender => {
            // F5: doubly symmetric I with a slender web.
            tr.note(|| {
                "Slender web: the plate-girder provisions of F5 apply, with the bending \
                 strength reduction factor Rpg."
                    .into()
            });
            let hc = tr.value(
                "F5",
                "Web height in compression",
                "hc",
                "{d} − 2·{tf}",
                &[("d", d, U::Length), ("tf", tf, U::Length)],
                sec.web_height(),
                U::Length,
            );
            let aw = tr.value(
                "F4-12",
                "Web-to-compression-flange area ratio (not above 10)",
                "aw",
                "min({hc}·{tw}/({bf}·{tf}), 10)",
                &[
                    ("hc", hc, U::Length),
                    ("tw", tw, U::Length),
                    ("bf", bf, U::Length),
                    ("tf", tf, U::Length),
                ],
                (hc * tw / (bf * tf)).min(10.0),
                U::Dimensionless,
            );
            let rpg = tr.value(
                "F5-6",
                "Bending strength reduction factor (not above 1)",
                "Rpg",
                "min(1 − {aw}/(1200 + 300·{aw})·({hc}/{tw} − 5.7·√({E}/{Fy})), 1)",
                &[
                    ("aw", aw, U::Dimensionless),
                    ("hc", hc, U::Length),
                    ("tw", tw, U::Length),
                    ef[0],
                    ef[1],
                ],
                (1.0 - aw / (1200.0 + 300.0 * aw) * (hc / tw - 5.7 * sec.root_e_fy())).min(1.0),
                U::Dimensionless,
            ); // F5-6
            let rt = tr.value(
                "F4-11",
                "Effective radius of gyration for lateral-torsional buckling",
                "rt",
                "{bf}/√(12·(1 + {aw}/6))",
                &[("bf", bf, U::Length), ("aw", aw, U::Dimensionless)],
                bf / (12.0 * (1.0 + aw / 6.0)).sqrt(),
                U::Length,
            );
            let lp = tr.value(
                "F4-7",
                "Limiting unbraced length for compression-flange yielding",
                "Lp",
                "1.1·{rt}·√({E}/{Fy})",
                &[("rt", rt, U::Length), ef[0], ef[1]],
                1.1 * rt * sec.root_e_fy(),
                U::Length,
            );
            let lr = tr.value(
                "F5-5",
                "Limiting unbraced length for inelastic lateral-torsional buckling",
                "Lr",
                "π·{rt}·√({E}/(0.7·{Fy}))",
                &[("rt", rt, U::Length), ef[0], ef[1]],
                PI * rt * (e / (0.7 * fy)).sqrt(),
                U::Length,
            );
            limits.add(
                tr.value(
                    "F5-1",
                    "Nominal strength for compression-flange yielding",
                    "Mn,CFY",
                    "{Rpg}·{Fy}·{S33}",
                    &[
                        ("Rpg", rpg, U::Dimensionless),
                        ("Fy", fy, U::Stress),
                        ("S33", sx, U::SectionModulus),
                    ],
                    rpg * fy * sx,
                    U::Moment,
                ),
                "F5-1 compression flange yielding",
                "Mn,CFY",
            );
            ltb_range_note(tr, lb, lp, lr, "F5-3", "F5-4");
            if lb > lp {
                let (fcr, eq) = if lb <= lr {
                    (
                        tr.value(
                            "F5-3",
                            "Critical stress for inelastic lateral-torsional buckling",
                            "Fcr,LTB",
                            "{Cb}·({Fy} − 0.3·{Fy}·({Lb} − {Lp})/({Lr} − {Lp}))",
                            &[
                                ("Cb", cb, U::Dimensionless),
                                ("Fy", fy, U::Stress),
                                ("Lb", lb, U::Length),
                                ("Lp", lp, U::Length),
                                ("Lr", lr, U::Length),
                            ],
                            cb * (fy - 0.3 * fy * (lb - lp) / (lr - lp)),
                            U::Stress,
                        ),
                        "F5.2 LTB (inelastic)",
                    )
                } else {
                    (
                        tr.value(
                            "F5-4",
                            "Critical stress for elastic lateral-torsional buckling",
                            "Fcr,LTB",
                            "{Cb}·π²·{E}/({Lb}/{rt})²",
                            &[
                                ("Cb", cb, U::Dimensionless),
                                ef[0],
                                ("Lb", lb, U::Length),
                                ("rt", rt, U::Length),
                            ],
                            cb * PI * PI * e / (lb / rt).powi(2),
                            U::Stress,
                        ),
                        "F5.2 LTB (elastic)",
                    )
                };
                limits.add(
                    tr.value(
                        "F5-2",
                        "Nominal strength for lateral-torsional buckling (Fcr not above Fy)",
                        "Mn,LTB",
                        "{Rpg}·min({Fcr,LTB}, {Fy})·{S33}",
                        &[
                            ("Rpg", rpg, U::Dimensionless),
                            ("Fcr,LTB", fcr, U::Stress),
                            ("Fy", fy, U::Stress),
                            ("S33", sx, U::SectionModulus),
                        ],
                        rpg * fcr.min(fy) * sx,
                        U::Moment,
                    ),
                    eq,
                    "Mn,LTB",
                );
            }
            let flb = match flange.class {
                ElementClass::Noncompact => Some(tr.value(
                    "F5-8",
                    "Critical stress for flange local buckling (noncompact flange)",
                    "Fcr,FLB",
                    "{Fy} − 0.3·{Fy}·({λf} − {λp,f})/({λr,f} − {λp,f})",
                    &[("Fy", fy, U::Stress), fl_in[0], fl_in[1], fl_in[2]],
                    fy - 0.3 * fy * (flange.ratio - flange.lambda_p.unwrap_or(0.0))
                        / (flange.lambda_r - flange.lambda_p.unwrap_or(0.0)),
                    U::Stress,
                )),
                ElementClass::Slender => {
                    let kc = tr.value(
                        "F5-9",
                        "Flange buckling coefficient (kept within 0.35 to 0.76)",
                        "kc",
                        "4/√({hc}/{tw})",
                        &[("hc", hc, U::Length), ("tw", tw, U::Length)],
                        kc_factor(hc / tw),
                        U::Dimensionless,
                    );
                    Some(tr.value(
                        "F5-9",
                        "Critical stress for flange local buckling (slender flange)",
                        "Fcr,FLB",
                        "0.9·{E}·{kc}/{λf}²",
                        &[ef[0], ("kc", kc, U::Dimensionless), fl_in[0]],
                        0.9 * e * kc / (flange.ratio * flange.ratio),
                        U::Stress,
                    ))
                }
                _ => None,
            };
            if let Some(fcr) = flb {
                limits.add(
                    tr.value(
                        "F5-7",
                        "Nominal strength for flange local buckling",
                        "Mn,FLB",
                        "{Rpg}·{Fcr,FLB}·{S33}",
                        &[
                            ("Rpg", rpg, U::Dimensionless),
                            ("Fcr,FLB", fcr, U::Stress),
                            ("S33", sx, U::SectionModulus),
                        ],
                        rpg * fcr * sx,
                        U::Moment,
                    ),
                    "F5.3 flange local buckling",
                    "Mn,FLB",
                );
            }
            Ok(result(mp, Some(lp), Some(lr), &limits, tr))
        }
    }
}

/// kc = 4/√(h/tw) bounded to [0.35, 0.76] (Table B4.1b note).
pub(super) fn kc_factor(h_tw: f64) -> f64 {
    (4.0 / h_tw.sqrt()).clamp(0.35, 0.76)
}

/// F6: minor-axis (M2) flexure of I-shapes and channels.
pub(super) fn minor_i(sec: &SteelSection, class: &Classification, tr: &mut Tr) -> FlexureStrength {
    let p = &sec.props;
    let fy = sec.fy;
    let sy = p.s22;
    tr.note(|| {
        "Bending about the minor axis (F6): yielding and flange local buckling; \
         lateral-torsional buckling does not occur."
            .into()
    });
    let mp = tr.value(
        "F6-1",
        "Plastic moment about axis 2",
        "Mp",
        "{Fy}·{Z22}",
        &[("Fy", fy, U::Stress), ("Z22", p.z22, U::SectionModulus)],
        fy * p.z22,
        U::Moment,
    );
    let mp_cap = tr.value(
        "F6-1",
        "Nominal strength for yielding (not above 1.6FyS22)",
        "Mn,Y",
        "min({Mp}, 1.6·{Fy}·{S22})",
        &[
            ("Mp", mp, U::Moment),
            ("Fy", fy, U::Stress),
            ("S22", sy, U::SectionModulus),
        ],
        mp.min(1.6 * fy * sy),
        U::Moment,
    ); // F6-1
    let flange = Classification::element(&class.flexure_22, "flange").expect("flange classified");
    let fl_in = flange_inputs(&flange);
    let mut limits = Limits::new();
    limits.add(mp_cap, "F6-1 yielding", "Mn,Y");
    match flange.class {
        ElementClass::Noncompact => limits.add(
            tr.value(
                "F6-2",
                "Nominal strength for flange local buckling (noncompact flange)",
                "Mn,FLB",
                "{Mn,Y} − ({Mn,Y} − 0.7·{Fy}·{S22})·({λf} − {λp,f})/({λr,f} − {λp,f})",
                &[
                    ("Mn,Y", mp_cap, U::Moment),
                    ("Fy", fy, U::Stress),
                    ("S22", sy, U::SectionModulus),
                    fl_in[0],
                    fl_in[1],
                    fl_in[2],
                ],
                lb_linear(
                    mp_cap,
                    0.7 * fy * sy,
                    flange.ratio,
                    flange.lambda_p.unwrap_or(0.0),
                    flange.lambda_r,
                ),
                U::Moment,
            ),
            "F6-2 flange local buckling",
            "Mn,FLB",
        ),
        ElementClass::Slender => {
            // F6-4: 0.69 in 360-16, 0.70 in 360-22.
            let k = f6_4_coefficient(tr.spec());
            let fcr = tr.value(
                "F6-4",
                "Critical stress for flange local buckling",
                "Fcr,FLB",
                &format!("{k:.2}·{{E}}/{{λf}}²"),
                &[("E", sec.e, U::Stress), fl_in[0]],
                k * sec.e / (flange.ratio * flange.ratio),
                U::Stress,
            ); // F6-4
            limits.add(
                tr.value(
                    "F6-3",
                    "Nominal strength for flange local buckling (slender flange)",
                    "Mn,FLB",
                    "{Fcr,FLB}·{S22}",
                    &[("Fcr,FLB", fcr, U::Stress), ("S22", sy, U::SectionModulus)],
                    fcr * sy,
                    U::Moment,
                ),
                "F6-3 flange local buckling",
                "Mn,FLB",
            );
        }
        _ => tr.note(|| "Compact flanges: flange local buckling does not apply.".into()),
    }
    result(mp, None, None, &limits, tr)
}
