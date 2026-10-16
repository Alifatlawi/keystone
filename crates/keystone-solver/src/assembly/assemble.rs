//! Assembly of element matrices into the global matrix (skyline or sparse).

use crate::assembly::dofmap::DofMap;
use crate::linalg::SymmetricMatrix;
use crate::linalg::sparse::{ColumnBlock, SparseSymmetric};
use rayon::prelude::*;

/// Adds T_aᵀ k T_b over all DOF combinations into the upper triangle of `k`.
fn assemble(target: &mut SymmetricMatrix, maps: &[DofMap], value: impl Fn(usize, usize) -> f64) {
    scatter(maps, value, |p, q, v| target.add(p, q, v));
}

/// The additions of one element, in the order [`assemble`] makes them:
/// `add(p, q, v)` with p ≤ q.
#[inline]
fn scatter(maps: &[DofMap], value: impl Fn(usize, usize) -> f64, mut add: impl FnMut(usize, usize, f64)) {
    for (a, ma) in maps.iter().enumerate() {
        if ma.n == 0 {
            continue;
        }
        for (b, mb) in maps.iter().enumerate() {
            if mb.n == 0 {
                continue;
            }
            let v = value(a, b);
            if v == 0.0 {
                continue;
            }
            for (p, ca) in ma.terms() {
                for (q, cb) in mb.terms() {
                    if p <= q {
                        add(p, q, ca * cb * v);
                    }
                }
            }
        }
    }
}

/// Elements below which the sparse scatter stays on one thread.
const PARALLEL_FROM: usize = 2_000;

/// Assembles `count` elements in order: element `e` has the DOF maps
/// `maps(e)` and the matrix entries `value(e, a, b)`. Same result as calling
/// [`assemble`] for each element in turn, to the last bit.
///
/// The sparse storage is filled in parallel by blocks of columns: each block
/// takes the elements that reach it, in element order, and makes only the
/// additions into its own columns. Every entry therefore receives the same
/// additions in the same order as on one thread.
pub(crate) fn assemble_all(
    target: &mut SymmetricMatrix,
    parallel: bool,
    count: usize,
    maps: impl Fn(usize) -> Vec<DofMap> + Sync,
    value: impl Fn(usize, usize, usize) -> f64 + Sync,
) {
    match target {
        SymmetricMatrix::Sparse(k, _) if parallel && count >= PARALLEL_FROM => assemble_by_columns(k, count, &maps, &value),
        _ => {
            for e in 0..count {
                assemble(target, &maps(e), |a, b| value(e, a, b));
            }
        }
    }
}

fn assemble_by_columns(
    k: &mut SparseSymmetric,
    count: usize,
    maps: &(impl Fn(usize) -> Vec<DofMap> + Sync),
    value: &(impl Fn(usize, usize, usize) -> f64 + Sync),
) {
    let n = k.size();
    let mut blocks: Vec<ColumnBlock> = k.column_blocks(4 * rayon::current_num_threads());
    let mut block_of = vec![0u32; n];
    for (b, block) in blocks.iter().enumerate() {
        block_of[block.first..block.end].fill(b as u32);
    }
    // The blocks each element reaches (the columns of its equations).
    let reached: Vec<Vec<u32>> = (0..count)
        .into_par_iter()
        .map(|e| {
            let mut r: Vec<u32> = maps(e).iter().flat_map(|m| m.terms().map(|(q, _)| block_of[q])).collect();
            r.sort_unstable();
            r.dedup();
            r
        })
        .collect();
    let mut elements: Vec<Vec<u32>> = vec![Vec::new(); blocks.len()];
    for (e, r) in reached.iter().enumerate() {
        for &b in r {
            elements[b as usize].push(e as u32);
        }
    }
    drop(reached);
    blocks.par_iter_mut().zip(elements.par_iter()).for_each(|(block, list)| {
        let range = block.first..block.end;
        for &e in list {
            let e = e as usize;
            scatter(&maps(e), |a, b| value(e, a, b), |p, q, v| {
                if range.contains(&q) {
                    block.add(p, q, v);
                }
            });
        }
    });
}
