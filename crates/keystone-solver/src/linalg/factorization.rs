//! The factorisation interface every analysis uses (roadmap P2).
//!
//! An analysis assembles a [`SymmetricMatrix`] in the storage of the chosen
//! solver ([`SolverKind`]), factorises it once and then solves through the
//! [`Factorization`] trait: static and P-Delta cases, the direct analysis
//! method, the shift-free subspace iteration of modal cases (and so response
//! spectrum and modal time history), and the effective stiffness of direct
//! integration time history.
//!
//! Both solvers check every pivot the same way: a pivot that is zero, negative
//! or has lost [`UNSTABLE_DIGITS`] digits against the original diagonal is a
//! mechanism (or buckling); one that has lost [`WARN_DIGITS`] digits is
//! reported as ill-conditioning. Pivots depend on the elimination order, so
//! the two solvers can name different equations of the same mechanism; see
//! `Prepared::factor_checked` for how the analysis keeps its messages the same.

use super::skyline::Skyline;
use super::sparse::{SparseLdlt, SparseSymbolic, SparseSymmetric};
use keystone_core::EquationSolver;
use rayon::prelude::*;
use std::sync::Arc;

/// Pivots losing this many digits or more are treated as a mechanism.
pub const UNSTABLE_DIGITS: f64 = 11.0;
/// Pivots losing this many digits or more are reported as ill-conditioning.
pub const WARN_DIGITS: f64 = 6.0;

/// Below this many equations `EquationSolver::Auto` uses the skyline: there the
/// whole analysis takes the same time with either solver (within a few
/// percent; the factorisation is a millisecond or less) and the skyline is the
/// reference. Above it the sparse solver pulls ahead quickly: measured on the
/// generated frames and slab buildings of `keystone-bench` (all static cases),
/// equal at about 1,000 equations, 1.3 times faster at 1,500, 2 to 2.5 times at
/// 2,500 to 3,500, 4 to 5 times at 5,000 and 15 times at 10,000 (see
/// `bench/README.md`).
pub const AUTO_SPARSE_FROM: usize = 1_000;

/// Which solver produced a factorisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolverKind {
    /// Skyline LDLᵀ in the analysis' equation order (reverse Cuthill-McKee).
    Skyline,
    /// Sparse supernodal LDLᵀ with an approximate minimum degree ordering.
    Sparse,
}

impl SolverKind {
    /// The solver for a system of `equations` equations under `option`.
    pub fn choose(option: EquationSolver, equations: usize) -> Self {
        match option {
            EquationSolver::Skyline => Self::Skyline,
            EquationSolver::Sparse => Self::Sparse,
            EquationSolver::Auto if equations < AUTO_SPARSE_FROM => Self::Skyline,
            EquationSolver::Auto => Self::Sparse,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Skyline => "skyline",
            Self::Sparse => "sparse",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PivotProblem {
    /// Zero or negative pivot, or one that lost [`UNSTABLE_DIGITS`] digits: the
    /// structure is a mechanism (or has buckled). `equation` is in the
    /// analysis' numbering, whatever order the solver eliminated in.
    NonPositive { equation: usize, pivot: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConditionWarning {
    pub equation: usize,
    /// log10(original diagonal / pivot): digits of precision lost at this equation.
    pub digits_lost: f64,
}

/// Signs of the pivots D of K = L D Lᵀ. By Sylvester's law of inertia they are
/// the signs of K's eigenvalues whatever the elimination order, so `negative`
/// counts the buckling modes below a load level (or the eigenvalues below a
/// shift) independently of the solver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Inertia {
    pub positive: usize,
    pub negative: usize,
    pub zero: usize,
}

/// What a successful factorisation found besides the factor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FactorDiagnostics {
    /// Ill-conditioned pivots, by equation.
    pub warnings: Vec<ConditionWarning>,
    pub inertia: Inertia,
}

/// Classification of one pivot against the original diagonal entry.
pub(crate) enum Pivot {
    Fine,
    IllConditioned(f64),
    Mechanism,
}

#[inline]
pub(crate) fn classify_pivot(original_diagonal: f64, pivot: f64) -> Pivot {
    let orig = original_diagonal.abs().max(f64::MIN_POSITIVE);
    if !(pivot > 0.0) {
        return Pivot::Mechanism;
    }
    let digits = (orig / pivot).log10();
    if digits >= UNSTABLE_DIGITS {
        Pivot::Mechanism
    } else if digits >= WARN_DIGITS {
        Pivot::IllConditioned(digits)
    } else {
        Pivot::Fine
    }
}

/// A factorised symmetric matrix K = L D Lᵀ.
pub trait Factorization: Send + Sync {
    fn kind(&self) -> SolverKind;
    /// Number of equations.
    fn size(&self) -> usize;
    /// Numbers stored by the factor (skyline profile or entries of L).
    fn stored_entries(&self) -> usize;
    fn diagnostics(&self) -> &FactorDiagnostics;
    /// Solves K x = b in place.
    fn solve(&self, b: &mut [f64]);
    /// Solves K xᵢ = bᵢ in place for several right-hand sides (in parallel).
    fn solve_many(&self, bs: &mut [Vec<f64>]) {
        bs.par_iter_mut().for_each(|b| self.solve(b));
    }
}

/// A factorised skyline.
pub struct SkylineFactor {
    matrix: Skyline,
    diagnostics: FactorDiagnostics,
}

impl SkylineFactor {
    pub fn factor(mut matrix: Skyline) -> Result<Self, PivotProblem> {
        let warnings = matrix.factor()?;
        let inertia = Inertia { positive: matrix.size(), negative: 0, zero: 0 };
        Ok(Self { matrix, diagnostics: FactorDiagnostics { warnings, inertia } })
    }
}

impl Factorization for SkylineFactor {
    fn kind(&self) -> SolverKind {
        SolverKind::Skyline
    }
    fn size(&self) -> usize {
        self.matrix.size()
    }
    fn stored_entries(&self) -> usize {
        self.matrix.profile()
    }
    fn diagnostics(&self) -> &FactorDiagnostics {
        &self.diagnostics
    }
    fn solve(&self, b: &mut [f64]) {
        self.matrix.solve(b);
    }
}

/// An assembled, unfactorised symmetric matrix, stored the way the solver that
/// will factorise it needs.
#[derive(Debug, Clone)]
pub enum SymmetricMatrix {
    Skyline(Skyline),
    /// The sparse matrix and the symbolic factorisation of its pattern
    /// (ordering and supernodes), shared by every matrix with that pattern.
    Sparse(SparseSymmetric, Arc<SparseSymbolic>),
}

impl SymmetricMatrix {
    pub fn kind(&self) -> SolverKind {
        match self {
            Self::Skyline(_) => SolverKind::Skyline,
            Self::Sparse(..) => SolverKind::Sparse,
        }
    }

    pub fn size(&self) -> usize {
        match self {
            Self::Skyline(k) => k.size(),
            Self::Sparse(k, _) => k.size(),
        }
    }

    /// Adds `v` to entry (i, j) and (j, i). The entry must be in the pattern.
    #[inline]
    pub fn add(&mut self, i: usize, j: usize, v: f64) {
        match self {
            Self::Skyline(k) => k.add(i, j, v),
            Self::Sparse(k, _) => k.add(i, j, v),
        }
    }

    pub fn diag(&self, j: usize) -> f64 {
        match self {
            Self::Skyline(k) => k.diag(j),
            Self::Sparse(k, _) => k.diag(j),
        }
    }

    /// Multiplies every entry by `s`.
    pub fn scale(&mut self, s: f64) {
        match self {
            Self::Skyline(k) => k.scale(s),
            Self::Sparse(k, _) => k.scale(s),
        }
    }

    /// y = K x.
    pub fn multiply(&self, x: &[f64]) -> Vec<f64> {
        match self {
            Self::Skyline(k) => k.multiply(x),
            Self::Sparse(k, _) => k.multiply(x),
        }
    }

    /// Factorises the matrix with its solver.
    pub fn factor(self) -> Result<Box<dyn Factorization>, PivotProblem> {
        Ok(match self {
            Self::Skyline(k) => Box::new(SkylineFactor::factor(k)?),
            Self::Sparse(k, symbolic) => Box::new(SparseLdlt::factor(&k, symbolic)?),
        })
    }
}
