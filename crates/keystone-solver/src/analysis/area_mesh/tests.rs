//! Robustness of the general (free) mesher on many random polygons.

use super::geometry::*;
use super::unstructured::{GeneralInput, mesh, shape_quality};
use super::Node;

/// A small deterministic random number generator (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Boundary chains for a polygon with edges divided into an even number of
/// segments of about `h`.
fn chains(poly: &[P2], h: f64) -> (Vec<P2>, Vec<Vec<u32>>) {
    let mut fixed = Vec::new();
    let mut boundary = Vec::new();
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        let mut n = (dist2(a, b) / h).ceil().max(1.0) as usize;
        n += n % 2;
        let mut chain = Vec::new();
        for i in 0..n {
            fixed.push(lerp2(a, b, i as f64 / n as f64));
            chain.push((fixed.len() - 1) as u32);
        }
        boundary.push(chain);
    }
    (fixed, boundary)
}

#[test]
fn random_star_polygons_are_meshed_validly() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut meshed = 0;
    for case in 0..60 {
        // A star-shaped polygon (possibly concave) with 3 to 12 corners.
        let n = 3 + (rng.next() * 10.0) as usize;
        let mut angles: Vec<f64> = (0..n).map(|_| rng.next() * std::f64::consts::TAU).collect();
        angles.sort_by(|a, b| a.total_cmp(b));
        angles.dedup_by(|a, b| (*a - *b).abs() < 0.15);
        if angles.len() < 3 || angles.last().unwrap() - angles[0] > std::f64::consts::TAU - 0.15 {
            continue;
        }
        let poly: Vec<P2> = angles.iter().map(|&t| {
            let r = 2.0 + 3.0 * rng.next();
            [r * t.cos(), r * t.sin()]
        }).collect();
        if !is_simple(&poly, 1e-6) || signed_area(&poly) <= 0.0 {
            continue;
        }
        let h = 0.2 + 0.5 * rng.next();
        let (fixed, boundary) = chains(&poly, h);
        let input = GeneralInput { fixed: &fixed, boundary: &boundary, holes: &[], constraints: &[], points: &[], size: h };
        let m = mesh(&input).unwrap_or_else(|e| panic!("case {case}: {e}"));
        let pos = |x: Node| match x {
            Node::Fixed(i) => fixed[i as usize],
            Node::New(i) => m.nodes[i as usize],
        };
        let mut total = 0.0;
        for e in &m.elements {
            assert_ne!(e[3], e[2], "case {case}: all quadrilaterals when edges are even");
            let p: Vec<P2> = e.iter().map(|&x| pos(x)).collect();
            assert!(shape_quality(&p) > 0.0, "case {case}: element not convex: {p:?}");
            total += signed_area(&p);
        }
        let expected = signed_area(&poly);
        assert!((total - expected).abs() < 1e-9 * expected, "case {case}: area {total} vs {expected}");
        meshed += 1;
    }
    assert!(meshed >= 20, "{meshed} polygons meshed");
}
