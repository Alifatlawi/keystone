//! Sparse symmetric storage and the sparse supernodal LDLᵀ solver (roadmap P2).
//!
//! The matrix is stored as its upper triangle in compressed columns
//! ([`SparsePattern`] + values), built directly from the element connectivity.
//! The factorisation is the `faer` crate's: an approximate minimum degree
//! ordering, a supernodal (or, for very sparse factors, simplicial) symbolic
//! analysis that is computed once per pattern ([`SparseSymbolic`]) and reused
//! by every factorisation with that pattern (P-Delta iterations, the time
//! history effective stiffness), and a numeric LDLᵀ whose dense supernode
//! kernels run on all cores.
//!
//! `faer` stops only on a pivot that is exactly zero or not finite; negative
//! and tiny pivots go through. The pivot checks of [`super::factorization`] are
//! therefore applied here to D, in elimination order, and mapped back to the
//! analysis' equation numbers.

use super::factorization::{
    ConditionWarning, FactorDiagnostics, Factorization, Inertia, Pivot, PivotProblem, SolverKind, classify_pivot,
};
use super::skyline::Skyline;
use faer::dyn_stack::{MemBuffer, MemStack};
use faer::linalg::cholesky::ldlt::factor::{LdltError, LdltParams, LdltRegularization};
use faer::sparse::linalg::cholesky::{
    CholeskySymbolicParams, LdltRef, SymbolicCholesky, SymbolicCholeskyRaw, SymmetricOrdering, factorize_symbolic_cholesky,
    supernodal::SupernodalLdltRef,
};
use faer::sparse::linalg::SupernodalThreshold;
use faer::sparse::{SparseColMatRef, SymbolicSparseColMatRef};
use faer::{Conj, MatMut, Par, Side, Spec};
use rayon::prelude::*;
use std::sync::Arc;

/// Systems smaller than this are factorised and solved on one thread (the
/// threading overhead would dominate).
const PARALLEL_FROM: usize = 5_000;

/// Right-hand sides solved together by one thread in `solve_many` (4: the
/// 12-mode iteration of a 100k-equation frame takes 7 s instead of 11 to 14 s
/// with single vectors; at 10k equations the width makes no difference).
const SOLVE_BLOCK: usize = 4;

/// Upper-triangle pattern in compressed columns: rows sorted, the diagonal
/// always present and last in its column.
#[derive(Debug, Clone, PartialEq)]
pub struct SparsePattern {
    n: usize,
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
}

impl SparsePattern {
    /// Pattern of a matrix whose equations come in groups (the equations of a
    /// joint, including diaphragm master equations its DOFs follow):
    /// `group_eqs[g]` lists group g's equations (sorted, no duplicates) and
    /// `neighbours[g]` the groups coupled to g by an element, g itself
    /// included. Every equation pair of two coupled groups is in the pattern,
    /// as is every diagonal entry.
    pub fn from_groups(n: usize, group_eqs: &[Vec<usize>], neighbours: &[Vec<usize>]) -> Self {
        // Pass 1: entries per column, duplicates included.
        let mut count = vec![1usize; n];
        for (b, eqs) in group_eqs.iter().enumerate() {
            for &a in &neighbours[b] {
                let rows = &group_eqs[a];
                for &q in eqs {
                    count[q] += rows.partition_point(|&p| p <= q);
                }
            }
        }
        let mut start = Vec::with_capacity(n + 1);
        let mut total = 0;
        for &c in &count {
            start.push(total);
            total += c;
        }
        start.push(total);
        // Pass 2: fill.
        let mut buffer = vec![0usize; total];
        let mut next = start.clone();
        for q in 0..n {
            buffer[next[q]] = q;
            next[q] += 1;
        }
        for (b, eqs) in group_eqs.iter().enumerate() {
            for &a in &neighbours[b] {
                let rows = &group_eqs[a];
                for &q in eqs {
                    let k = rows.partition_point(|&p| p <= q);
                    buffer[next[q]..next[q] + k].copy_from_slice(&rows[..k]);
                    next[q] += k;
                }
            }
        }
        // Sort and deduplicate every column in parallel, then compact.
        let mut columns: Vec<&mut [usize]> = Vec::with_capacity(n);
        let mut rest = buffer.as_mut_slice();
        for &c in &count {
            let (head, tail) = rest.split_at_mut(c);
            columns.push(head);
            rest = tail;
        }
        let lengths: Vec<usize> = columns
            .par_iter_mut()
            .map(|col| {
                col.sort_unstable();
                let mut len = 0;
                for i in 0..col.len() {
                    if len == 0 || col[i] != col[len - 1] {
                        col[len] = col[i];
                        len += 1;
                    }
                }
                len
            })
            .collect();
        let mut col_ptr = Vec::with_capacity(n + 1);
        let mut row_idx = Vec::with_capacity(lengths.iter().sum());
        col_ptr.push(0);
        for q in 0..n {
            row_idx.extend_from_slice(&buffer[start[q]..start[q] + lengths[q]]);
            col_ptr.push(row_idx.len());
        }
        Self { n, col_ptr, row_idx }
    }

    pub fn size(&self) -> usize {
        self.n
    }

    /// Stored entries (upper triangle with the diagonal).
    pub fn nnz(&self) -> usize {
        self.row_idx.len()
    }

    /// Position of entry (i, j), i ≤ j, in the values.
    #[inline]
    fn position(&self, i: usize, j: usize) -> usize {
        let (a, b) = (self.col_ptr[j], self.col_ptr[j + 1]);
        match self.row_idx[a..b].binary_search(&i) {
            Ok(k) => a + k,
            Err(_) => panic!("entry ({i}, {j}) is not in the sparse pattern"),
        }
    }

    fn symbolic(&self) -> SymbolicSparseColMatRef<'_, usize> {
        SymbolicSparseColMatRef::new_checked(self.n, self.n, &self.col_ptr, None, &self.row_idx)
    }
}

/// Symmetric matrix stored as its upper triangle on a [`SparsePattern`].
#[derive(Debug, Clone)]
pub struct SparseSymmetric {
    pattern: Arc<SparsePattern>,
    values: Vec<f64>,
}

impl SparseSymmetric {
    pub fn new(pattern: Arc<SparsePattern>) -> Self {
        let values = vec![0.0; pattern.nnz()];
        Self { pattern, values }
    }

    pub fn size(&self) -> usize {
        self.pattern.n
    }

    /// Adds `v` to entry (i, j); entries are symmetric so the order does not matter.
    #[inline]
    pub fn add(&mut self, i: usize, j: usize, v: f64) {
        let (i, j) = if i <= j { (i, j) } else { (j, i) };
        let k = self.pattern.position(i, j);
        self.values[k] += v;
    }

    pub fn diag(&self, j: usize) -> f64 {
        self.values[self.pattern.col_ptr[j + 1] - 1]
    }

    /// The stored values (upper triangle by columns).
    #[cfg(test)]
    pub(crate) fn values(&self) -> &[f64] {
        &self.values
    }

    pub fn scale(&mut self, s: f64) {
        self.values.iter_mut().for_each(|v| *v *= s);
    }

    /// y = K x.
    pub fn multiply(&self, x: &[f64]) -> Vec<f64> {
        let p = &self.pattern;
        let mut y = vec![0.0; p.n];
        for j in 0..p.n {
            let (a, b) = (p.col_ptr[j], p.col_ptr[j + 1]);
            for k in a..b - 1 {
                let i = p.row_idx[k];
                let v = self.values[k];
                y[i] += v * x[j];
                y[j] += v * x[i];
            }
            y[j] += self.values[b - 1] * x[j];
        }
        y
    }

    /// The same matrix in skyline storage with the given column heights
    /// (which must cover the pattern).
    pub fn to_skyline(&self, first: &[usize]) -> Skyline {
        let p = &self.pattern;
        let mut k = Skyline::new(first.to_vec());
        for j in 0..p.n {
            for idx in p.col_ptr[j]..p.col_ptr[j + 1] {
                k.add(p.row_idx[idx], j, self.values[idx]);
            }
        }
        k
    }

    fn as_faer(&self) -> SparseColMatRef<'_, usize, f64> {
        SparseColMatRef::new(self.pattern.symbolic(), &self.values)
    }

    /// The stored values split into at most `count` blocks of consecutive
    /// columns with about the same number of entries each, for filling the
    /// blocks in parallel.
    pub(crate) fn column_blocks(&mut self, count: usize) -> Vec<ColumnBlock<'_>> {
        let p = &self.pattern;
        let per_block = p.nnz().div_ceil(count.max(1)).max(1);
        let mut blocks = Vec::new();
        let mut rest = self.values.as_mut_slice();
        let mut first = 0;
        while first < p.n {
            let start = p.col_ptr[first];
            // The first column end at or past `start + per_block`.
            let end = (p.col_ptr.partition_point(|&c| c < start + per_block)).clamp(first + 1, p.n);
            let (values, tail) = rest.split_at_mut(p.col_ptr[end] - start);
            rest = tail;
            blocks.push(ColumnBlock { pattern: p.clone(), first, end, offset: start, values });
            first = end;
        }
        blocks
    }
}

/// Columns `first..end` of a [`SparseSymmetric`] (see [`SparseSymmetric::column_blocks`]).
pub(crate) struct ColumnBlock<'a> {
    pattern: Arc<SparsePattern>,
    pub(crate) first: usize,
    pub(crate) end: usize,
    offset: usize,
    values: &'a mut [f64],
}

impl ColumnBlock<'_> {
    /// Adds `v` to entry (i, j), i ≤ j, of a column of this block.
    #[inline]
    pub(crate) fn add(&mut self, i: usize, j: usize, v: f64) {
        debug_assert!(i <= j && (self.first..self.end).contains(&j));
        let k = self.pattern.position(i, j) - self.offset;
        self.values[k] += v;
    }
}

/// Fill-reducing ordering and symbolic factorisation of one pattern.
#[derive(Debug)]
pub struct SparseSymbolic {
    symbolic: SymbolicCholesky<usize>,
}

impl SparseSymbolic {
    /// Ordering and symbolic factorisation; `faer` chooses a supernodal factor
    /// unless the factor is so sparse that a simplicial one is faster.
    pub fn analyse(pattern: &SparsePattern) -> Result<Self, String> {
        Self::analyse_with(pattern, SupernodalThreshold::AUTO)
    }

    fn analyse_with(pattern: &SparsePattern, threshold: SupernodalThreshold) -> Result<Self, String> {
        let params = CholeskySymbolicParams { supernodal_flop_ratio_threshold: threshold, ..Default::default() };
        let symbolic = factorize_symbolic_cholesky(pattern.symbolic(), Side::Upper, SymmetricOrdering::Amd, params)
            .map_err(|e| format!("sparse symbolic factorisation: {e:?}"))?;
        Ok(Self { symbolic })
    }

    /// Whether the factor is supernodal (else simplicial).
    pub fn is_supernodal(&self) -> bool {
        matches!(self.symbolic.raw(), SymbolicCholeskyRaw::Supernodal(_))
    }

    /// Numbers the factor L D Lᵀ stores.
    pub fn factor_entries(&self) -> usize {
        self.symbolic.len_val()
    }

    /// Elimination order: `order[k]` is the equation eliminated k-th.
    fn order(&self) -> Option<&[usize]> {
        self.symbolic.perm().map(|p| p.arrays().0)
    }

    fn par(&self) -> Par {
        if self.symbolic.nrows() >= PARALLEL_FROM { Par::rayon(0) } else { Par::Seq }
    }

    /// The pivots D in elimination order (only the first `count` are read).
    fn pivots(&self, values: &[f64], count: usize) -> Vec<f64> {
        let mut d = vec![0.0; self.symbolic.nrows()];
        match self.symbolic.raw() {
            SymbolicCholeskyRaw::Simplicial(s) => {
                // Column k of L D Lᵀ stores D[k] in place of L's unit diagonal, first.
                let col_ptr = s.col_ptr();
                for (k, dk) in d.iter_mut().enumerate().take(count) {
                    *dk = values[col_ptr[k]];
                }
            }
            SymbolicCholeskyRaw::Supernodal(s) => {
                let l = SupernodalLdltRef::new(s, values);
                for sn in 0..s.n_supernodes() {
                    let node = l.supernode(sn);
                    let start = node.start();
                    if start >= count {
                        break;
                    }
                    let block = node.val();
                    for j in 0..block.ncols() {
                        d[start + j] = block[(j, j)];
                    }
                }
            }
        }
        d
    }
}

/// A sparse LDLᵀ factorisation.
pub struct SparseLdlt {
    symbolic: Arc<SparseSymbolic>,
    values: Vec<f64>,
    diagnostics: FactorDiagnostics,
}

impl SparseLdlt {
    /// Factorises `k` (which must have the pattern `symbolic` was made from)
    /// and checks every pivot like the skyline does.
    pub fn factor(k: &SparseSymmetric, symbolic: Arc<SparseSymbolic>) -> Result<Self, PivotProblem> {
        let n = k.size();
        let sym = &symbolic.symbolic;
        let par = symbolic.par();
        let params: Spec<LdltParams, f64> = Default::default();
        let mut values = vec![0.0; sym.len_val()];
        let mut mem = MemBuffer::new(sym.factorize_numeric_ldlt_scratch::<f64>(par, params));
        let result = sym
            .factorize_numeric_ldlt(
                &mut values,
                k.as_faer(),
                Side::Upper,
                LdltRegularization::default(),
                par,
                MemStack::new(&mut mem),
                params,
            )
            .map(|_| ());
        drop(mem);
        // Pivots before a zero (or non-finite) one are complete.
        let complete = match result {
            Ok(()) => n,
            Err(LdltError::ZeroPivot { index }) => index,
        };
        let d = symbolic.pivots(&values, complete);
        let order = symbolic.order();
        let equation = |k: usize| order.map_or(k, |o| o[k]);
        let mut warnings = Vec::new();
        let mut inertia = Inertia::default();
        for (step, &pivot) in d.iter().enumerate().take(complete) {
            let eq = equation(step);
            match classify_pivot(k.diag(eq), pivot) {
                Pivot::Mechanism => return Err(PivotProblem::NonPositive { equation: eq, pivot }),
                Pivot::IllConditioned(digits) => warnings.push(ConditionWarning { equation: eq, digits_lost: digits }),
                Pivot::Fine => {}
            }
            inertia.positive += 1;
        }
        if complete < n {
            return Err(PivotProblem::NonPositive { equation: equation(complete), pivot: 0.0 });
        }
        warnings.sort_by_key(|w| w.equation);
        Ok(Self { symbolic, values, diagnostics: FactorDiagnostics { warnings, inertia } })
    }

    /// Signs of all pivots of a factorisation that may be indefinite (no
    /// mechanism check): for Sturm sequence counts in buckling and eigenvalue
    /// shifts. `None` when a pivot is exactly zero.
    pub fn inertia_of(k: &SparseSymmetric, symbolic: &SparseSymbolic) -> Option<Inertia> {
        let sym = &symbolic.symbolic;
        let par = symbolic.par();
        let params: Spec<LdltParams, f64> = Default::default();
        let mut values = vec![0.0; sym.len_val()];
        let mut mem = MemBuffer::new(sym.factorize_numeric_ldlt_scratch::<f64>(par, params));
        sym.factorize_numeric_ldlt(
            &mut values,
            k.as_faer(),
            Side::Upper,
            LdltRegularization::default(),
            par,
            MemStack::new(&mut mem),
            params,
        )
        .ok()?;
        let mut inertia = Inertia::default();
        for d in symbolic.pivots(&values, k.size()) {
            if d > 0.0 {
                inertia.positive += 1;
            } else if d < 0.0 {
                inertia.negative += 1;
            } else {
                inertia.zero += 1;
            }
        }
        Some(inertia)
    }

    fn solve_columns(&self, data: &mut [f64], columns: usize, par: Par) {
        let n = self.size();
        let sym = &self.symbolic.symbolic;
        let mut mem = MemBuffer::new(sym.solve_in_place_scratch::<f64>(columns, par));
        let rhs = MatMut::from_column_major_slice_mut(data, n, columns);
        LdltRef::new(sym, &self.values).solve_in_place_with_conj(Conj::No, rhs, par, MemStack::new(&mut mem));
    }
}

impl Factorization for SparseLdlt {
    fn kind(&self) -> SolverKind {
        SolverKind::Sparse
    }

    fn size(&self) -> usize {
        self.symbolic.symbolic.nrows()
    }

    fn stored_entries(&self) -> usize {
        self.values.len()
    }

    fn diagnostics(&self) -> &FactorDiagnostics {
        &self.diagnostics
    }

    fn solve(&self, b: &mut [f64]) {
        assert_eq!(b.len(), self.size());
        self.solve_columns(b, 1, Par::Seq);
    }

    /// The right-hand sides in blocks of [`SOLVE_BLOCK`], solved in parallel;
    /// each block at once (matrix-matrix kernels in the supernodes). The
    /// blocks do not depend on the number of threads, so neither do the results.
    fn solve_many(&self, bs: &mut [Vec<f64>]) {
        let n = self.size();
        if bs.is_empty() {
            return;
        }
        let per_block = SOLVE_BLOCK;
        bs.par_chunks_mut(per_block).for_each(|block| {
            let mut data: Vec<f64> = Vec::with_capacity(n * block.len());
            for b in block.iter() {
                assert_eq!(b.len(), n);
                data.extend_from_slice(b);
            }
            self.solve_columns(&mut data, block.len(), Par::Seq);
            for (b, x) in block.iter_mut().zip(data.chunks_exact(n)) {
                b.copy_from_slice(x);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linalg::factorization::SkylineFactor;

    /// Tridiagonal 2, -1 matrix (one equation per group, chain coupling).
    fn chain(n: usize) -> SparseSymmetric {
        let groups: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
        let neighbours: Vec<Vec<usize>> =
            (0..n).map(|i| (i.saturating_sub(1)..(i + 2).min(n)).collect()).collect();
        let pattern = Arc::new(SparsePattern::from_groups(n, &groups, &neighbours));
        assert_eq!(pattern.nnz(), 2 * n - 1);
        let mut k = SparseSymmetric::new(pattern);
        for j in 0..n {
            k.add(j, j, 2.0);
            if j > 0 {
                k.add(j, j - 1, -1.0);
            }
        }
        k
    }

    fn factor(k: &SparseSymmetric) -> Result<SparseLdlt, PivotProblem> {
        let symbolic = Arc::new(SparseSymbolic::analyse(&k.pattern).unwrap());
        SparseLdlt::factor(k, symbolic)
    }

    #[test]
    fn solves_spd_system() {
        let k = chain(7);
        let x_true: Vec<f64> = (0..7).map(|i| i as f64 + 1.0).collect();
        let b = k.multiply(&x_true);
        let f = factor(&k).unwrap();
        let mut x = b.clone();
        f.solve(&mut x);
        for (a, e) in x.iter().zip(&x_true) {
            assert!((a - e).abs() < 1e-12);
        }
        let mut many = vec![b.clone(), b.iter().map(|v| 2.0 * v).collect()];
        f.solve_many(&mut many);
        for (a, e) in many[1].iter().zip(&x_true) {
            assert!((a - 2.0 * e).abs() < 1e-12);
        }
        assert_eq!(f.diagnostics().inertia, Inertia { positive: 7, negative: 0, zero: 0 });
    }

    #[test]
    fn detects_singular() {
        // Free-free bar: [1 -1; -1 1].
        let groups = vec![vec![0], vec![1]];
        let neighbours = vec![vec![0, 1], vec![0, 1]];
        let mut k = SparseSymmetric::new(Arc::new(SparsePattern::from_groups(2, &groups, &neighbours)));
        k.add(0, 0, 1.0);
        k.add(0, 1, -1.0);
        k.add(1, 1, 1.0);
        assert!(matches!(factor(&k), Err(PivotProblem::NonPositive { .. })));
    }

    #[test]
    fn counts_negative_pivots() {
        // 2 - σ on the diagonal: shifted past the lowest eigenvalue of the chain.
        let mut k = chain(5);
        let lowest = 2.0 - 2.0 * (std::f64::consts::PI / 6.0).cos();
        for j in 0..5 {
            k.add(j, j, -(lowest + 0.01));
        }
        let symbolic = SparseSymbolic::analyse(&k.pattern).unwrap();
        let inertia = SparseLdlt::inertia_of(&k, &symbolic).unwrap();
        assert_eq!(inertia, Inertia { positive: 4, negative: 1, zero: 0 });
    }

    /// 5-point Laplacian on an m × m grid (+ `shift` on the diagonal).
    fn grid(m: usize, shift: f64) -> SparseSymmetric {
        let n = m * m;
        let groups: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
        let neighbours: Vec<Vec<usize>> = (0..n)
            .map(|i| {
                let (r, c) = (i / m, i % m);
                let mut v = vec![i];
                if r > 0 {
                    v.push(i - m);
                }
                if r + 1 < m {
                    v.push(i + m);
                }
                if c > 0 {
                    v.push(i - 1);
                }
                if c + 1 < m {
                    v.push(i + 1);
                }
                v.sort_unstable();
                v
            })
            .collect();
        let mut k = SparseSymmetric::new(Arc::new(SparsePattern::from_groups(n, &groups, &neighbours)));
        for i in 0..n {
            k.add(i, i, 4.0 + shift);
            if i % m + 1 < m {
                k.add(i, i + 1, -1.0);
            }
            if i + m < n {
                k.add(i, i + m, -1.0);
            }
        }
        k
    }

    #[test]
    fn supernodal_and_simplicial_factors_agree_with_the_skyline() {
        let m = 30;
        let k = grid(m, 0.0);
        let first: Vec<usize> = (0..m * m).map(|j: usize| j.saturating_sub(m)).collect();
        let reference = SkylineFactor::factor(k.to_skyline(&first)).unwrap();
        let b: Vec<f64> = (0..m * m).map(|i| ((i * 7) % 11) as f64 - 5.0).collect();
        let mut expected = b.clone();
        reference.solve(&mut expected);
        for threshold in [SupernodalThreshold::FORCE_SUPERNODAL, SupernodalThreshold::FORCE_SIMPLICIAL] {
            let symbolic = Arc::new(SparseSymbolic::analyse_with(&k.pattern, threshold).unwrap());
            assert_eq!(symbolic.is_supernodal(), threshold.0 == 0.0);
            let f = SparseLdlt::factor(&k, symbolic.clone()).unwrap();
            let mut x = b.clone();
            f.solve(&mut x);
            for (a, e) in x.iter().zip(&expected) {
                assert!((a - e).abs() <= 1e-12 * e.abs().max(1.0), "{a} {e}");
            }
            // Pivots: shifted below the lowest eigenvalue (2·(2 − 2cos(π/31)) ≈ 0.0205),
            // exactly one is negative; the mechanism check stops there.
            let shifted = grid(m, -0.03);
            let inertia = SparseLdlt::inertia_of(&shifted, &symbolic).unwrap();
            assert_eq!(inertia, Inertia { positive: m * m - 1, negative: 1, zero: 0 });
            assert!(SparseLdlt::factor(&shifted, symbolic).is_err());
        }
    }

    #[test]
    fn converts_to_skyline() {
        let k = chain(6);
        let first: Vec<usize> = (0..6).map(|j: usize| j.saturating_sub(1)).collect();
        let s = k.to_skyline(&first);
        let x: Vec<f64> = (0..6).map(|i| (i * i) as f64).collect();
        assert_eq!(s.multiply(&x), k.multiply(&x));
    }

    #[test]
    fn groups_couple_every_equation_pair() {
        // Two joints with two equations each, coupled; a third one alone.
        let groups = vec![vec![0, 3], vec![1, 2], vec![4]];
        let neighbours = vec![vec![0, 1], vec![0, 1], vec![2]];
        let p = SparsePattern::from_groups(5, &groups, &neighbours);
        assert_eq!(p.col_ptr, vec![0, 1, 3, 6, 10, 11]);
        assert_eq!(p.row_idx, vec![0, 0, 1, 0, 1, 2, 0, 1, 2, 3, 4]);
    }
}
