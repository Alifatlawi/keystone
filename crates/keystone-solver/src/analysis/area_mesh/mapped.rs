//! Mapped (structured) meshing of a four-sided region.
//!
//! Opposite sides have the same number of segments: n along sides 0 and 2,
//! m along sides 1 and 3. Node (i, j) joins the i-th nodes of sides 0 and 2
//! and the j-th nodes of sides 3 and 1 by straight lines; it lies where they
//! cross, found in the parameters (u, v) of the bilinear map of the four
//! corners: u = ub + v·(ut − ub), v = vl + u·(vr − vl), with ub, ut, vl, vr
//! the relative positions of those boundary nodes along their sides. With
//! evenly divided sides this is exactly the bilinear subdivision of
//! `keystone_core::edit::divide_area`.

use super::Node;
use super::geometry::*;

/// `sides[k]`: fixed node ids from corner k to corner k + 1 (both included).
/// Returns new node positions (3D) and elements (counter-clockwise like the
/// region), or why it failed (an element with a non-positive Jacobian).
pub(crate) fn mesh(sides: &[Vec<u32>; 4], pos3: &dyn Fn(u32) -> P3, plane: &Plane) -> Result<(Vec<P3>, Vec<[Node; 4]>), String> {
    let n = sides[0].len() - 1;
    let m = sides[1].len() - 1;
    if sides[2].len() - 1 != n || sides[3].len() - 1 != m || n == 0 || m == 0 {
        return Err("opposite sides have different numbers of segments".into());
    }
    let c: [P3; 4] = std::array::from_fn(|k| pos3(sides[k][0]));
    let frac = |side: usize, idx: usize, from_end: bool| -> f64 {
        let s = &sides[side];
        let (a, b) = (pos3(s[0]), pos3(s[s.len() - 1]));
        let t = dist3(pos3(s[idx]), a) / dist3(a, b);
        if from_end { 1.0 - t } else { t }
    };
    let mut grid = vec![vec![Node::Fixed(0); m + 1]; n + 1];
    for i in 0..=n {
        grid[i][0] = Node::Fixed(sides[0][i]);
        grid[i][m] = Node::Fixed(sides[2][n - i]);
    }
    for j in 0..=m {
        grid[n][j] = Node::Fixed(sides[1][j]);
        grid[0][j] = Node::Fixed(sides[3][m - j]);
    }
    let mut nodes = Vec::new();
    for i in 1..n {
        let ub = frac(0, i, false);
        let ut = frac(2, n - i, true);
        for j in 1..m {
            let vr = frac(1, j, false);
            let vl = frac(3, m - j, true);
            let (u, v) = if ub == ut && vl == vr {
                (ub, vl)
            } else {
                let u = (ub + vl * (ut - ub)) / (1.0 - (ut - ub) * (vr - vl));
                (u, vl + u * (vr - vl))
            };
            nodes.push(bilinear3(&c, u, v));
            grid[i][j] = Node::New(nodes.len() as u32 - 1);
        }
    }
    let p2 = |x: Node| match x {
        Node::Fixed(k) => plane.to2(pos3(k)),
        Node::New(k) => plane.to2(nodes[k as usize]),
    };
    let mut elements = Vec::with_capacity(n * m);
    for i in 0..n {
        for j in 0..m {
            let e = [grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]];
            let p: Vec<P2> = e.iter().map(|&x| p2(x)).collect();
            if (0..4).any(|k| orient(p[(k + 3) % 4], p[k], p[(k + 1) % 4]) <= 0.0) {
                return Err("an element would be inverted or not convex".into());
            }
            elements.push(e);
        }
    }
    Ok((nodes, elements))
}
