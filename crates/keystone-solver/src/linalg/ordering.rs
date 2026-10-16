//! Reverse Cuthill–McKee node ordering to reduce the skyline profile.

use std::collections::VecDeque;

/// Returns node indices in their new order. `adjacency[i]` lists the neighbours of node `i`.
pub fn reverse_cuthill_mckee(adjacency: &[Vec<usize>]) -> Vec<usize> {
    let n = adjacency.len();
    let degree: Vec<usize> = adjacency.iter().map(Vec::len).collect();
    let mut visited = vec![false; n];
    let mut order = Vec::with_capacity(n);

    let mut by_degree: Vec<usize> = (0..n).collect();
    by_degree.sort_by_key(|&i| degree[i]);

    for &seed in &by_degree {
        if visited[seed] {
            continue;
        }
        let start = pseudo_peripheral(adjacency, &degree, seed);
        visited[start] = true;
        let mut queue = VecDeque::from([start]);
        while let Some(v) = queue.pop_front() {
            order.push(v);
            let mut next: Vec<usize> = adjacency[v].iter().copied().filter(|&w| !visited[w]).collect();
            next.sort_by_key(|&w| degree[w]);
            next.dedup();
            for w in next {
                if !visited[w] {
                    visited[w] = true;
                    queue.push_back(w);
                }
            }
        }
    }
    order.reverse();
    order
}

/// Finds a node far from `seed` (George–Liu heuristic) within its component.
fn pseudo_peripheral(adjacency: &[Vec<usize>], degree: &[usize], seed: usize) -> usize {
    let mut node = seed;
    let mut eccentricity = 0;
    for _ in 0..8 {
        let levels = bfs_levels(adjacency, node);
        let depth = *levels.iter().filter_map(|l| l.as_ref()).max().unwrap_or(&0);
        if depth <= eccentricity && node != seed {
            break;
        }
        eccentricity = depth;
        let candidate = (0..adjacency.len())
            .filter(|&i| levels[i] == Some(depth))
            .min_by_key(|&i| degree[i])
            .unwrap_or(node);
        if candidate == node {
            break;
        }
        node = candidate;
    }
    node
}

fn bfs_levels(adjacency: &[Vec<usize>], start: usize) -> Vec<Option<usize>> {
    let mut level = vec![None; adjacency.len()];
    level[start] = Some(0);
    let mut queue = VecDeque::from([start]);
    while let Some(v) = queue.pop_front() {
        let lv = level[v].unwrap();
        for &w in &adjacency[v] {
            if level[w].is_none() {
                level[w] = Some(lv + 1);
                queue.push_back(w);
            }
        }
    }
    level
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permutation_covers_all_nodes() {
        // Two components: a path 0-1-2 and isolated node 3.
        let adj = vec![vec![1], vec![0, 2], vec![1], vec![]];
        let mut order = reverse_cuthill_mckee(&adj);
        order.sort();
        assert_eq!(order, vec![0, 1, 2, 3]);
    }
}
