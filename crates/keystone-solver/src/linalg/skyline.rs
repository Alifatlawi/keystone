//! Symmetric skyline (variable-band) storage with an LDLᵀ active-column solver.
//!
//! Column `j` stores rows `first[j]..=j` contiguously, so the factorisation's
//! inner loops are dot products over contiguous slices.

#[derive(Debug, Clone)]
pub struct Skyline {
    first: Vec<usize>,
    ptr: Vec<usize>,
    data: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PivotProblem {
    /// Zero or negative pivot: the structure is a mechanism (or has buckled).
    NonPositive { equation: usize, pivot: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConditionWarning {
    pub equation: usize,
    /// log10(original diagonal / pivot): digits of precision lost at this equation.
    pub digits_lost: f64,
}

/// Pivots losing more digits than this are treated as a mechanism.
const UNSTABLE_DIGITS: f64 = 11.0;
const WARN_DIGITS: f64 = 6.0;

impl Skyline {
    /// `first[j]` is the smallest row index with a non-zero in column `j` (≤ j).
    pub fn new(first: Vec<usize>) -> Self {
        let mut ptr = Vec::with_capacity(first.len() + 1);
        let mut total = 0;
        for (j, &f) in first.iter().enumerate() {
            debug_assert!(f <= j);
            ptr.push(total);
            total += j - f + 1;
        }
        ptr.push(total);
        Self { first, ptr, data: vec![0.0; total] }
    }

    pub fn size(&self) -> usize {
        self.first.len()
    }

    pub fn profile(&self) -> usize {
        self.data.len()
    }

    #[inline]
    fn index(&self, i: usize, j: usize) -> usize {
        debug_assert!(i <= j && i >= self.first[j]);
        self.ptr[j] + (i - self.first[j])
    }

    /// Adds `v` to entry (i, j); entries are symmetric so the order does not matter.
    #[inline]
    pub fn add(&mut self, i: usize, j: usize, v: f64) {
        let (i, j) = if i <= j { (i, j) } else { (j, i) };
        let k = self.index(i, j);
        self.data[k] += v;
    }

    pub fn diag(&self, j: usize) -> f64 {
        self.data[self.index(j, j)]
    }

    /// Multiplies every stored entry by `s` (unfactorised matrices only).
    pub fn scale(&mut self, s: f64) {
        self.data.iter_mut().for_each(|v| *v *= s);
    }

    /// In-place LDLᵀ factorisation.
    pub fn factor(&mut self) -> Result<Vec<ConditionWarning>, PivotProblem> {
        let n = self.size();
        let original: Vec<f64> = (0..n).map(|j| self.diag(j)).collect();
        let mut warnings = Vec::new();
        for j in 0..n {
            let fj = self.first[j];
            let pj = self.ptr[j];
            for i in fj..j {
                let fi = self.first[i];
                let k0 = fi.max(fj);
                if k0 < i {
                    let pi = self.ptr[i];
                    let s: f64 = self.data[pi + (k0 - fi)..pi + (i - fi)]
                        .iter()
                        .zip(&self.data[pj + (k0 - fj)..pj + (i - fj)])
                        .map(|(a, b)| a * b)
                        .sum();
                    self.data[pj + (i - fj)] -= s;
                }
            }
            let mut dj = self.data[pj + (j - fj)];
            for i in fj..j {
                let g = self.data[pj + (i - fj)];
                let di = self.data[self.ptr[i] + (i - self.first[i])];
                let l = g / di;
                self.data[pj + (i - fj)] = l;
                dj -= g * l;
            }
            let orig = original[j].abs().max(f64::MIN_POSITIVE);
            if !(dj > 0.0) {
                return Err(PivotProblem::NonPositive { equation: j, pivot: dj });
            }
            let digits = (orig / dj).log10();
            if digits >= UNSTABLE_DIGITS {
                return Err(PivotProblem::NonPositive { equation: j, pivot: dj });
            }
            if digits >= WARN_DIGITS {
                warnings.push(ConditionWarning { equation: j, digits_lost: digits });
            }
            self.data[pj + (j - fj)] = dj;
        }
        Ok(warnings)
    }

    /// Solves K x = b in place using a factorised matrix.
    pub fn solve(&self, b: &mut [f64]) {
        let n = self.size();
        assert_eq!(b.len(), n);
        for j in 0..n {
            let fj = self.first[j];
            let pj = self.ptr[j];
            let s: f64 = self.data[pj..pj + (j - fj)].iter().zip(&b[fj..j]).map(|(l, y)| l * y).sum();
            b[j] -= s;
        }
        for j in 0..n {
            b[j] /= self.data[self.ptr[j] + (j - self.first[j])];
        }
        for j in (0..n).rev() {
            let fj = self.first[j];
            let pj = self.ptr[j];
            let xj = b[j];
            if xj != 0.0 {
                for (bk, l) in b[fj..j].iter_mut().zip(&self.data[pj..pj + (j - fj)]) {
                    *bk -= l * xj;
                }
            }
        }
    }

    /// y = K x for an unfactorised matrix.
    pub fn multiply(&self, x: &[f64]) -> Vec<f64> {
        let n = self.size();
        let mut y = vec![0.0; n];
        for j in 0..n {
            let fj = self.first[j];
            let pj = self.ptr[j];
            for i in fj..j {
                let a = self.data[pj + (i - fj)];
                y[i] += a * x[j];
                y[j] += a * x[i];
            }
            y[j] += self.data[pj + (j - fj)] * x[j];
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_spd_system() {
        // Tridiagonal 2,-1 matrix with a skyline.
        let n = 6;
        let first: Vec<usize> = (0..n).map(|j: usize| j.saturating_sub(1)).collect();
        let mut k = Skyline::new(first);
        for j in 0..n {
            k.add(j, j, 2.0);
            if j > 0 {
                k.add(j - 1, j, -1.0);
            }
        }
        let x_true: Vec<f64> = (0..n).map(|i| i as f64 + 1.0).collect();
        let mut b = k.multiply(&x_true);
        k.factor().unwrap();
        k.solve(&mut b);
        for (a, e) in b.iter().zip(&x_true) {
            assert!((a - e).abs() < 1e-12);
        }
    }

    #[test]
    fn detects_singular() {
        let mut k = Skyline::new(vec![0, 0]);
        k.add(0, 0, 1.0);
        k.add(0, 1, -1.0);
        k.add(1, 1, 1.0);
        assert!(k.factor().is_err());
    }
}
