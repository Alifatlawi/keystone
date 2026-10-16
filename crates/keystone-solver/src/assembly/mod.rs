//! Equation numbering (DOF maps, rigid diaphragms) and matrix assembly.

mod assemble;
mod dofmap;

pub(crate) use assemble::assemble_all;
pub(crate) use dofmap::{DofMap, Master, MasterSource, Owner};
