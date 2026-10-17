//! EN 1992-1-1 design input: the Nationally Determined Parameters (NDPs)
//! and the design material derived from them.
//!
//! Every NDP is an explicit field whose default is the value recommended in
//! the Eurocode NOTEs; a National Annex may set different values. The NDPs
//! are model-wide; per-member data (covers, bars, effective lengths, creep
//! ratio, …) comes from [`ConcreteDesignParams`](crate::concrete::aci318::ConcreteDesignParams),
//! shared with the ACI 318-19 design.

use serde::{Deserialize, Serialize};

/// Modulus of elasticity of reinforcing steel Es (3.2.7(4)), Pa.
pub const ES: f64 = 200.0e9;

/// Second-order method of slender columns (EN 1992-1-1 5.8.5 (1) (a), (b)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SecondOrderMethod {
    /// Nominal curvature (5.8.8): the default, used before the nominal
    /// stiffness method existed.
    #[default]
    NominalCurvature,
    /// Nominal stiffness (5.8.7) with the moment magnification factor of 5.8.7.3.
    NominalStiffness,
}

impl SecondOrderMethod {
    pub const ALL: [Self; 2] = [Self::NominalCurvature, Self::NominalStiffness];

    pub fn is_default(&self) -> bool {
        *self == Self::NominalCurvature
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::NominalCurvature => "Nominal curvature (5.8.8)",
            Self::NominalStiffness => "Nominal stiffness (5.8.7)",
        }
    }
}

/// EN 1992-1-1 Nationally Determined Parameters (recommended values by default).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ec2Ndp {
    /// γc, persistent and transient design situations (2.4.2.4(1), Table 2.1N); 1.5.
    pub gamma_c: f64,
    /// γs, persistent and transient design situations (2.4.2.4(1), Table 2.1N); 1.15.
    pub gamma_s: f64,
    /// αcc, long-term effects on the compressive strength (3.1.6(1)); 1.0.
    pub alpha_cc: f64,
    /// αct, long-term effects on the tensile strength (3.1.6(2)); 1.0.
    pub alpha_ct: f64,
    /// CRd,c = `crd_c`/γc (6.2.2(1)); 0.18.
    pub crd_c: f64,
    /// k1 of the axial-stress term of VRd,c (6.2.2(1)); 0.15.
    pub k1: f64,
    /// Lower limit of cot θ for the strut inclination (6.2.3(2), 6.7N); 1.0.
    pub cot_theta_min: f64,
    /// Upper limit of cot θ (6.2.3(2), 6.7N); 2.5.
    pub cot_theta_max: f64,
    /// Coefficient a of the strength reduction factor ν = a·(1 − fck/250)
    /// for concrete cracked in shear (6.2.2(6), 6.6N); 0.6. Also used for ν1 (6.2.3(3)).
    pub nu_coefficient: f64,
    /// Minimum shear reinforcement ρw,min = `rho_w_min`·√fck/fyk (9.2.2(5), 9.5N); 0.08.
    pub rho_w_min: f64,
    /// Beam minimum longitudinal steel As,min = max(`as_min_fctm`·fctm/fyk, `as_min_floor`)·bt·d (9.2.1.1(1), 9.1N); 0.26.
    pub as_min_fctm: f64,
    /// See `as_min_fctm`; 0.0013.
    pub as_min_floor: f64,
    /// Beam maximum tension or compression steel As,max = `as_max`·Ac (9.2.1.1(3)); 0.04.
    pub as_max: f64,
    /// Column minimum steel As,min = max(`col_as_min_axial`·NEd/fyd, `col_as_min_floor`·Ac) (9.5.2(2)); 0.10.
    pub col_as_min_axial: f64,
    /// See `col_as_min_axial`; 0.002.
    pub col_as_min_floor: f64,
    /// Column maximum steel As,max = `col_as_max`·Ac outside laps (9.5.2(3)); 0.04.
    pub col_as_max: f64,
    /// Basic inclination θ0 of the geometric imperfection (5.2(5)); 1/200.
    pub theta_0: f64,
    /// Factor of the slenderness limit λlim = `lambda_lim`·A·B·C/√n (5.8.3.1(1)); 20.
    pub lambda_lim: f64,
    /// Largest neutral-axis depth xu/d of a beam designed without
    /// redistribution, concrete up to C50/60 (5.6.3(2)); 0.45.
    pub xu_d_max: f64,
    /// As `xu_d_max` for C55/67 and above; 0.35.
    pub xu_d_max_high: f64,
    /// γcE of the design modulus Ecd = Ecm/γcE of the nominal-stiffness
    /// method (5.8.6(3), 5.8.7.2(2)); 1.2.
    pub gamma_ce: f64,
}

impl Default for Ec2Ndp {
    fn default() -> Self {
        Self {
            gamma_c: 1.5,
            gamma_s: 1.15,
            alpha_cc: 1.0,
            alpha_ct: 1.0,
            crd_c: 0.18,
            k1: 0.15,
            cot_theta_min: 1.0,
            cot_theta_max: 2.5,
            nu_coefficient: 0.6,
            rho_w_min: 0.08,
            as_min_fctm: 0.26,
            as_min_floor: 0.0013,
            as_max: 0.04,
            col_as_min_axial: 0.10,
            col_as_min_floor: 0.002,
            col_as_max: 0.04,
            theta_0: 1.0 / 200.0,
            lambda_lim: 20.0,
            xu_d_max: 0.45,
            xu_d_max_high: 0.35,
            gamma_ce: 1.2,
        }
    }
}

impl Ec2Ndp {
    pub fn validate(&self) -> Result<(), String> {
        let positive = |v: f64, what: &str| {
            if v > 0.0 && v.is_finite() {
                Ok(())
            } else {
                Err(format!("{what} must be positive"))
            }
        };
        positive(self.gamma_c, "γc")?;
        positive(self.gamma_s, "γs")?;
        positive(self.alpha_cc, "αcc")?;
        positive(self.alpha_ct, "αct")?;
        positive(self.crd_c, "CRd,c·γc")?;
        positive(self.nu_coefficient, "ν coefficient")?;
        positive(self.rho_w_min, "ρw,min coefficient")?;
        positive(self.as_max, "As,max/Ac")?;
        positive(self.col_as_max, "column As,max/Ac")?;
        positive(self.lambda_lim, "λlim factor")?;
        positive(self.xu_d_max, "xu/d limit")?;
        positive(self.xu_d_max_high, "xu/d limit (high strength)")?;
        positive(self.gamma_ce, "γcE")?;
        if !(self.k1 >= 0.0 && self.as_min_fctm >= 0.0 && self.as_min_floor >= 0.0) {
            return Err("k1 and the As,min coefficients must be zero or positive".into());
        }
        if !(self.col_as_min_axial >= 0.0 && self.col_as_min_floor >= 0.0 && self.theta_0 >= 0.0) {
            return Err("column As,min coefficients and θ0 must be zero or positive".into());
        }
        if !(self.alpha_cc <= 1.0 && self.alpha_ct <= 1.0) {
            return Err("αcc and αct must not exceed 1.0".into());
        }
        if !(self.cot_theta_min >= 1.0 && self.cot_theta_max >= self.cot_theta_min && self.cot_theta_max <= 3.0) {
            return Err("cot θ limits must satisfy 1 ≤ min ≤ max ≤ 3".into());
        }
        if !(self.xu_d_max < 1.0 && self.xu_d_max_high < 1.0) {
            return Err("xu/d limits must be below 1".into());
        }
        if self.col_as_min_floor >= self.col_as_max {
            return Err("column As,min/Ac must be below As,max/Ac".into());
        }
        Ok(())
    }
}

/// Design material of EN 1992-1-1 (SI: Pa, strains dimensionless).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ec2Material {
    /// Characteristic cylinder strength fck, Pa.
    pub fck: f64,
    /// Mean compressive strength fcm = fck + 8 MPa (Table 3.1).
    pub fcm: f64,
    /// Mean axial tensile strength fctm (Table 3.1).
    pub fctm: f64,
    /// Characteristic tensile strength fctk,0.05 = 0.7·fctm (Table 3.1).
    pub fctk005: f64,
    /// Design tensile strength fctd = αct·fctk,0.05/γc (3.1.6(2)).
    pub fctd: f64,
    /// Design compressive strength fcd = αcc·fck/γc (3.1.6(1)).
    pub fcd: f64,
    /// Modulus of elasticity of the concrete (from the model material), Pa.
    pub ecm: f64,
    pub fyk: f64,
    /// fyd = fyk/γs (3.2.7(2), horizontal top branch).
    pub fyd: f64,
    pub fywk: f64,
    pub fywd: f64,
    /// Parabola-rectangle law (3.1.7(1), Table 3.1): εc2, εcu2 and the exponent n.
    pub eps_c2: f64,
    pub eps_cu2: f64,
    pub n: f64,
    /// Bilinear / rectangular-block strains εc3, εcu3 (Table 3.1).
    pub eps_c3: f64,
    pub eps_cu3: f64,
    /// Rectangular stress block (3.1.7(3)): depth factor λ and strength factor η.
    pub lambda: f64,
    pub eta: f64,
    pub gamma_c: f64,
    pub gamma_s: f64,
    pub alpha_cc: f64,
    pub alpha_ct: f64,
}

impl Ec2Material {
    /// Material for concrete of strength `fck` and reinforcement of
    /// characteristic strengths `fyk` (longitudinal) and `fywk` (links).
    pub fn new(fck: f64, ecm: f64, fyk: f64, fywk: f64, ndp: &Ec2Ndp) -> Self {
        let f = fck / 1.0e6; // MPa
        let fcm = f + 8.0;
        // Table 3.1: fctm = 0.30·fck^(2/3) up to C50/60, 2.12·ln(1 + fcm/10) above.
        let fctm = if f <= 50.0 {
            0.30 * f.powf(2.0 / 3.0)
        } else {
            2.12 * (1.0 + fcm / 10.0).ln()
        };
        let high = f > 50.0;
        // Table 3.1 strains (per mille) and the exponent n.
        let r = ((90.0 - f) / 100.0).max(0.0).powi(4);
        let eps_c2 = if high { 2.0 + 0.085 * (f - 50.0).powf(0.53) } else { 2.0 };
        let eps_cu2 = if high { 2.6 + 35.0 * r } else { 3.5 };
        let n = if high { 1.4 + 23.4 * r } else { 2.0 };
        let eps_c3 = if high { 1.75 + 0.55 * (f - 50.0) / 40.0 } else { 1.75 };
        let eps_cu3 = eps_cu2;
        // 3.1.7(3): λ = 0.8 − (fck − 50)/400 and η = 1.0 − (fck − 50)/200 for 50 < fck ≤ 90 MPa.
        let (lambda, eta) = if high {
            (0.8 - (f - 50.0) / 400.0, 1.0 - (f - 50.0) / 200.0)
        } else {
            (0.8, 1.0)
        };
        let fctk005 = 0.7 * fctm;
        Self {
            fck,
            fcm: fcm * 1.0e6,
            fctm: fctm * 1.0e6,
            fctk005: fctk005 * 1.0e6,
            fctd: ndp.alpha_ct * fctk005 * 1.0e6 / ndp.gamma_c,
            fcd: ndp.alpha_cc * fck / ndp.gamma_c,
            ecm,
            fyk,
            fyd: fyk / ndp.gamma_s,
            fywk,
            fywd: fywk / ndp.gamma_s,
            eps_c2: eps_c2 / 1000.0,
            eps_cu2: eps_cu2 / 1000.0,
            n,
            eps_c3: eps_c3 / 1000.0,
            eps_cu3: eps_cu3 / 1000.0,
            lambda,
            eta,
            gamma_c: ndp.gamma_c,
            gamma_s: ndp.gamma_s,
            alpha_cc: ndp.alpha_cc,
            alpha_ct: ndp.alpha_ct,
        }
    }

    /// fck in MPa.
    pub fn fck_mpa(&self) -> f64 {
        self.fck / 1.0e6
    }

    /// Design yield strain εyd = fyd/Es.
    pub fn eps_yd(&self) -> f64 {
        self.fyd / ES
    }

    /// Concrete stress of the parabola-rectangle diagram (3.1.7(1), 3.17):
    /// fcd·[1 − (1 − εc/εc2)^n] up to εc2, fcd up to εcu2 (also beyond, for
    /// numerical robustness), zero in tension.
    pub fn sigma_c(&self, eps: f64) -> f64 {
        if eps <= 0.0 {
            0.0
        } else if eps < self.eps_c2 {
            self.fcd * (1.0 - (1.0 - eps / self.eps_c2).powf(self.n))
        } else {
            self.fcd
        }
    }

    /// Reinforcement stress, elastic–perfectly plastic at ±fyd (3.2.7(2) b).
    pub fn sigma_s(&self, eps: f64) -> f64 {
        (ES * eps).clamp(-self.fyd, self.fyd)
    }

    /// Strength reduction factor for concrete cracked in shear,
    /// ν = a·(1 − fck/250) with fck in MPa (6.2.2(6)).
    pub fn nu(&self, ndp: &Ec2Ndp) -> f64 {
        ndp.nu_coefficient * (1.0 - self.fck_mpa() / 250.0)
    }

    /// Largest beam neutral-axis depth ratio xu/d (5.6.3(2)).
    pub fn xu_d_max(&self, ndp: &Ec2Ndp) -> f64 {
        if self.fck_mpa() <= 50.0 { ndp.xu_d_max } else { ndp.xu_d_max_high }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_3_1_values() {
        let ndp = Ec2Ndp::default();
        let m = Ec2Material::new(30.0e6, 33.0e9, 500.0e6, 500.0e6, &ndp);
        // fctm = 0.30·30^(2/3) = 2.8965 MPa; fcd = 30/1.5 = 20 MPa; fyd = 500/1.15 = 434.78 MPa.
        assert!((m.fctm / 1e6 - 2.8965).abs() < 1e-4);
        assert!((m.fcd - 20.0e6).abs() < 1e-6);
        assert!((m.fyd / 1e6 - 434.7826).abs() < 1e-4);
        assert_eq!((m.eps_c2, m.eps_cu2, m.n, m.lambda, m.eta), (0.002, 0.0035, 2.0, 0.8, 1.0));
        // C70/85: εc2 = 2.0 + 0.085·20^0.53 = 2.4159‰ (2.4‰ in Table 3.1),
        // εcu2 = 2.6 + 35·0.2⁴ = 2.656‰, n = 1.4 + 23.4·0.2⁴ = 1.43744, λ = 0.75,
        // η = 0.90, fctm = 2.12·ln(1 + 78/10) = 4.6106 MPa.
        let h = Ec2Material::new(70.0e6, 41.0e9, 500.0e6, 500.0e6, &ndp);
        assert!((h.eps_c2 * 1e3 - 2.4159).abs() < 1e-3, "{}", h.eps_c2);
        assert!((h.eps_cu2 * 1e3 - 2.656).abs() < 1e-9);
        assert!((h.n - 1.43744).abs() < 1e-9);
        assert!((h.lambda - 0.75).abs() < 1e-12 && (h.eta - 0.90).abs() < 1e-12);
        assert!((h.fctm / 1e6 - 4.6106).abs() < 1e-3);
        assert!(ndp.validate().is_ok());
    }
}
