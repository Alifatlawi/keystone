//! Linear algebra: the factorisation interface, the skyline and sparse
//! solvers, equation ordering and the eigen solver.

pub(crate) mod eigen;
pub mod factorization;
pub(crate) mod ordering;
pub mod skyline;
pub mod sparse;

pub use factorization::{
    ConditionWarning, FactorDiagnostics, Factorization, Inertia, PivotProblem, SolverKind, SymmetricMatrix,
};
