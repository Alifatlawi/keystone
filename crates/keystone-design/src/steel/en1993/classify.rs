//! Cross-section classification, EN 1993-1-1 5.5 and Table 5.2.
//!
//! Classes depend on the stress distribution, so a section is classified for
//! a given set of design actions (NEd, My,Ed, Mz,Ed). Each compression part is
//! classified from its width-to-thickness ratio c/t against limits scaled by
//! ε = √(235 MPa / fy):
//!
//! * internal parts (webs, RHS walls): class 1/2 limits from the plastic
//!   compressed fraction α, class 3 limit from the elastic stress ratio ψ;
//! * outstand flanges: class 1/2 limits 9ε / 10ε (the α = 1 form, which is the
//!   most restrictive), class 3 limit 14ε in uniform compression or 21ε·√kσ
//!   with kσ from EN 1993-1-5 Table 4.2 under a stress gradient;
//! * circular hollow sections: d/t against 50ε², 70ε², 90ε².
//!
//! Widths follow Keystone's fillet-free plate model: rolled I and channel webs
//! use c = h − 2tf and flange outstands c = (b − tw)/2 (I) or b − tw (channel);
//! RHS walls use the Table 5.2 approximation c = b − 3t.
//!
//! The elastic ψ comes from σ = N/A ± My·z/Iy ± Mz·y/Iz at the element ends,
//! evaluated for both signs of each moment (the worst case is kept). The
//! plastic α of a web bent in its own plane is found from the plastic
//! neutral axis of the section loaded proportionally to (NEd, MEd); when the
//! out-of-plane moment also stresses the element (RHS walls, channel webs)
//! α = 1 is used, which is conservative.

use crate::steel::en1993::effective::{k_sigma_outstand_root, k_sigma_outstand_tip};
use crate::steel::section::{SteelSection, SteelShape};
use serde::Serialize;

/// ε = √(235 MPa / fy) (Table 5.2), with fy in Pa.
pub fn epsilon(fy: f64) -> f64 {
    (235.0e6 / fy).sqrt()
}

/// Cross-section class (EN 1993-1-1 5.5.2). Ordered from best to worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum SectionClass {
    Class1,
    Class2,
    Class3,
    Class4,
}

impl SectionClass {
    pub fn number(self) -> u8 {
        match self {
            Self::Class1 => 1,
            Self::Class2 => 2,
            Self::Class3 => 3,
            Self::Class4 => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Class1 => "Class 1",
            Self::Class2 => "Class 2",
            Self::Class3 => "Class 3",
            Self::Class4 => "Class 4",
        }
    }

    /// Class 1 or 2: plastic resistance may be used.
    pub fn is_plastic(self) -> bool {
        self <= Self::Class2
    }
}

/// Kind of compression part (Table 5.2 sheet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PartKind {
    Internal,
    Outstand,
    CircularHollow,
}

/// Classification of one compression part.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PartClass {
    /// "web", "flange", "flange outstand", "wall".
    pub element: &'static str,
    pub kind: PartKind,
    /// c/t (or d/t for circular hollow sections).
    pub c_t: f64,
    /// Plastic compressed fraction α of the part (1 for outstands and CHS).
    pub alpha: f64,
    /// Elastic stress ratio ψ (1 for uniform compression).
    pub psi: f64,
    /// Class 1, 2 and 3 limits on c/t.
    pub limits: [f64; 3],
    pub class: SectionClass,
}

/// Classification of a cross-section for one set of actions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ec3Classification {
    pub epsilon: f64,
    pub parts: Vec<PartClass>,
    /// Highest (least favourable) class of any compression part (5.5.2(6)).
    pub class: SectionClass,
}

impl Ec3Classification {
    pub fn part(&self, element: &str) -> Option<&PartClass> {
        self.parts.iter().find(|p| p.element == element)
    }
}

/// Class 1, 2, 3 limits of an internal compression part. With α > 0.5 the
/// plastic limits are 396ε/(13α − 1) and 456ε/(13α − 1), otherwise 36ε/α and
/// 41.5ε/α; the elastic limit is 42ε/(0.67 + 0.33ψ) for ψ > −1 and
/// 62ε(1 − ψ)√(−ψ) for ψ ≤ −1. (These reduce to 33ε/38ε/42ε in uniform
/// compression and 72ε/83ε/124ε in pure bending.)
pub fn internal_limits(eps: f64, alpha: f64, psi: f64) -> [f64; 3] {
    let alpha = alpha.clamp(1e-9, 1.0);
    let (l1, l2) = if alpha > 0.5 {
        let d = 13.0 * alpha - 1.0;
        (396.0 * eps / d, 456.0 * eps / d)
    } else {
        (36.0 * eps / alpha, 41.5 * eps / alpha)
    };
    let l3 = if psi > -1.0 {
        42.0 * eps / (0.67 + 0.33 * psi)
    } else {
        62.0 * eps * (1.0 - psi) * (-psi).sqrt()
    };
    [l1, l2, l3]
}

/// Class limits and ψ of an outstand flange with compression stresses
/// `s_root` at the web and `s_tip` at the free edge (compression positive).
/// Returns `None` when the outstand is not in compression.
pub fn outstand_limits(eps: f64, s_root: f64, s_tip: f64) -> Option<([f64; 3], f64)> {
    let s1 = s_root.max(s_tip);
    if !(s1 > 0.0) {
        return None;
    }
    let (l3, psi) = if (s_root - s_tip).abs() <= 1e-9 * s1 {
        (14.0 * eps, 1.0)
    } else if s_tip > s_root {
        let psi = s_root / s_tip;
        (21.0 * eps * k_sigma_outstand_tip(psi).sqrt(), psi)
    } else {
        let psi = s_tip / s_root;
        (21.0 * eps * k_sigma_outstand_root(psi).sqrt(), psi)
    };
    Some(([9.0 * eps, 10.0 * eps, l3], psi))
}

/// Limits on d/t of a circular hollow section: 50ε², 70ε², 90ε².
pub fn chs_limits(eps: f64) -> [f64; 3] {
    let e2 = eps * eps;
    [50.0 * e2, 70.0 * e2, 90.0 * e2]
}

/// Class of a part with ratio `c_t` against the class 1/2/3 limits. A tiny
/// tolerance keeps ratios computed exactly at a limit in the lower class.
pub fn class_for(c_t: f64, limits: [f64; 3]) -> SectionClass {
    let within = |l: f64| c_t <= l * (1.0 + 1e-12);
    if within(limits[0]) {
        SectionClass::Class1
    } else if within(limits[1]) {
        SectionClass::Class2
    } else if within(limits[2]) {
        SectionClass::Class3
    } else {
        SectionClass::Class4
    }
}

/// Plastic compressed fraction α of a web of classification width `c` bent in
/// its own plane, for the section loaded proportionally to (N, M) up to its
/// plastic capacity. With the plastic neutral axis a distance e from the web
/// centre, the axial force is carried by a band 2e deep in `n_webs` webs of
/// thickness `t`: N = 2·n_webs·t·e·fy and M = Mpl − n_webs·t·e²·fy. With
/// r = N/M and X = Mpl/(n_webs·t·fy) this gives r·e² + 2e − r·X = 0, solved as
/// e = r·X / (1 + √(1 + r²·X)). Then α = (c/2 ± e)/c, + for compression.
pub fn plastic_alpha(n: f64, m: f64, mpl: f64, n_webs: f64, t: f64, fy: f64, c: f64) -> f64 {
    let m = m.abs();
    if m == 0.0 {
        return if n > 0.0 { 1.0 } else { 0.0 };
    }
    let r = n.abs() / m;
    let x = mpl / (n_webs * t * fy);
    let e = r * x / (1.0 + (1.0 + r * r * x).sqrt());
    (0.5 + n.signum() * e / c).clamp(0.0, 1.0)
}

/// One part to classify: two end points (v along local 2, w along local 3,
/// measured from the centroid) and the data for its plastic α.
struct Part {
    element: &'static str,
    kind: PartKind,
    c: f64,
    t: f64,
    /// Outstands: root then tip. Internal parts: the two ends.
    ends: [(f64, f64); 2],
    alpha: f64,
}

/// Classifies `sec` for axial force `n_ed` (compression positive) and moments
/// `my_ed` about y-y (local 3) and `mz_ed` about z-z (local 2).
pub fn classify(sec: &SteelSection, n_ed: f64, my_ed: f64, mz_ed: f64) -> Ec3Classification {
    let eps = epsilon(sec.fy);
    let p = &sec.props;
    let (my, mz) = (my_ed.abs(), mz_ed.abs());
    let fy = sec.fy;
    let mpl_y = p.z33 * fy;
    let mpl_z = p.z22 * fy;
    let mut parts: Vec<Part> = Vec::new();
    match sec.shape {
        SteelShape::I { d, bf, tf, tw } => {
            let c = (bf - tw) / 2.0;
            for v in [d / 2.0, -d / 2.0] {
                for s in [1.0, -1.0] {
                    parts.push(Part {
                        element: "flange outstand",
                        kind: PartKind::Outstand,
                        c,
                        t: tf,
                        ends: [(v, s * tw / 2.0), (v, s * bf / 2.0)],
                        alpha: 1.0,
                    });
                }
            }
            let hw = d - 2.0 * tf;
            parts.push(Part {
                element: "web",
                kind: PartKind::Internal,
                c: hw,
                t: tw,
                ends: [(hw / 2.0, 0.0), (-hw / 2.0, 0.0)],
                // The web lies on the z-z axis, so Mz does not stress it.
                alpha: plastic_alpha(n_ed, my, mpl_y, 1.0, tw, fy, hw),
            });
        }
        SteelShape::Channel { d, bf, tf, tw } => {
            // Centroid measured from the back of the web.
            let z_bar = (2.0 * bf * tf * bf / 2.0 + (d - 2.0 * tf) * tw * tw / 2.0) / p.area;
            for v in [d / 2.0, -d / 2.0] {
                parts.push(Part {
                    element: "flange outstand",
                    kind: PartKind::Outstand,
                    c: bf - tw,
                    t: tf,
                    ends: [(v, tw - z_bar), (v, bf - z_bar)],
                    alpha: 1.0,
                });
            }
            let hw = d - 2.0 * tf;
            let w = tw / 2.0 - z_bar;
            parts.push(Part {
                element: "web",
                kind: PartKind::Internal,
                c: hw,
                t: tw,
                ends: [(hw / 2.0, w), (-hw / 2.0, w)],
                alpha: if mz > 0.0 {
                    1.0
                } else {
                    plastic_alpha(n_ed, my, mpl_y, 1.0, tw, fy, hw)
                },
            });
        }
        SteelShape::Tube { d, b, tf, tw, .. } => {
            let (c_f, c_w) = sec.tube_flats();
            for v in [d / 2.0, -d / 2.0] {
                parts.push(Part {
                    element: "flange",
                    kind: PartKind::Internal,
                    c: c_f,
                    t: tf,
                    ends: [(v, c_f / 2.0), (v, -c_f / 2.0)],
                    // Bent in its own plane by Mz; My adds uniform stress.
                    alpha: if my > 0.0 {
                        1.0
                    } else {
                        plastic_alpha(n_ed, mz, mpl_z, 2.0, tf, fy, c_f)
                    },
                });
            }
            for w in [b / 2.0, -b / 2.0] {
                parts.push(Part {
                    element: "web",
                    kind: PartKind::Internal,
                    c: c_w,
                    t: tw,
                    ends: [(c_w / 2.0, w), (-c_w / 2.0, w)],
                    alpha: if mz > 0.0 {
                        1.0
                    } else {
                        plastic_alpha(n_ed, my, mpl_y, 2.0, tw, fy, c_w)
                    },
                });
            }
        }
        SteelShape::Pipe { od, t } => {
            let any_compression = n_ed > 0.0 || my > 0.0 || mz > 0.0;
            let limits = chs_limits(eps);
            let ratio = od / t;
            let class = if any_compression {
                class_for(ratio, limits)
            } else {
                SectionClass::Class1
            };
            return Ec3Classification {
                epsilon: eps,
                parts: vec![PartClass {
                    element: "wall",
                    kind: PartKind::CircularHollow,
                    c_t: ratio,
                    alpha: 1.0,
                    psi: 1.0,
                    limits,
                    class,
                }],
                class,
            };
        }
        SteelShape::Bar { .. } | SteelShape::Rod { .. } => {
            return Ec3Classification {
                epsilon: eps,
                parts: Vec::new(),
                class: SectionClass::Class1,
            };
        }
        // Not covered by the EN 1993-1-1 checks (rejected by `check_frame`).
        SteelShape::Angle { .. } | SteelShape::Tee { .. } | SteelShape::DoubleAngle { .. } => {
            return Ec3Classification {
                epsilon: eps,
                parts: Vec::new(),
                class: SectionClass::Class4,
            };
        }
    }

    let mut out: Vec<PartClass> = Vec::new();
    for part in &parts {
        for sy in [1.0, -1.0] {
            for sz in [1.0, -1.0] {
                // Compression-positive elastic stress at (v, w).
                let sigma =
                    |(v, w): (f64, f64)| n_ed / p.area + sy * my * v / p.i33 + sz * mz * w / p.i22;
                let (s0, s1) = (sigma(part.ends[0]), sigma(part.ends[1]));
                let c_t = part.c / part.t;
                let (limits, psi, alpha, class) = match part.kind {
                    PartKind::Outstand => match outstand_limits(eps, s0, s1) {
                        Some((limits, psi)) => (limits, psi, 1.0, class_for(c_t, limits)),
                        None => continue,
                    },
                    _ => {
                        let smax = s0.max(s1);
                        if !(smax > 0.0) || part.alpha <= 0.0 {
                            continue;
                        }
                        let psi = (s0.min(s1) / smax).max(-1e3);
                        let limits = internal_limits(eps, part.alpha, psi);
                        (limits, psi, part.alpha, class_for(c_t, limits))
                    }
                };
                let candidate = PartClass {
                    element: part.element,
                    kind: part.kind,
                    c_t,
                    alpha,
                    psi,
                    limits,
                    class,
                };
                match out.iter_mut().find(|q| q.element == part.element) {
                    Some(q) => {
                        if class > q.class || (class == q.class && limits[2] < q.limits[2]) {
                            *q = candidate;
                        }
                    }
                    None => out.push(candidate),
                }
            }
        }
    }
    let class = out
        .iter()
        .map(|p| p.class)
        .max()
        .unwrap_or(SectionClass::Class1);
    Ec3Classification {
        epsilon: eps,
        parts: out,
        class,
    }
}

/// Classification in uniform compression.
pub fn classify_compression(sec: &SteelSection) -> Ec3Classification {
    classify(sec, 1.0, 0.0, 0.0)
}

/// Classification in pure bending about y-y (local 3).
pub fn classify_bending_y(sec: &SteelSection) -> Ec3Classification {
    classify(sec, 0.0, 1.0, 0.0)
}

/// Classification in pure bending about z-z (local 2).
pub fn classify_bending_z(sec: &SteelSection) -> Ec3Classification {
    classify(sec, 0.0, 0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_limits_reduce_to_the_pure_cases() {
        let l = internal_limits(1.0, 1.0, 1.0);
        assert!((l[0] - 33.0).abs() < 1e-12 && (l[1] - 38.0).abs() < 1e-12);
        assert!((l[2] - 42.0).abs() < 1e-12);
        let l = internal_limits(1.0, 0.5, -1.0);
        assert!((l[0] - 72.0).abs() < 1e-12 && (l[1] - 83.0).abs() < 1e-12);
        assert!((l[2] - 124.0).abs() < 1e-12);
    }

    #[test]
    fn plastic_alpha_limits() {
        // Pure bending → 0.5; pure compression → 1.
        assert_eq!(plastic_alpha(0.0, 5.0, 10.0, 1.0, 0.01, 1.0, 0.4), 0.5);
        assert_eq!(plastic_alpha(3.0, 0.0, 10.0, 1.0, 0.01, 1.0, 0.4), 1.0);
        // Tension shrinks the compressed part.
        assert!(plastic_alpha(-3.0, 5.0, 10.0, 1.0, 0.01, 1.0, 0.4) < 0.5);
    }
}
