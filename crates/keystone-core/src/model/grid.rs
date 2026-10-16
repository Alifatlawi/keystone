//! Grid lines.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GridSystem {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub z: Vec<f64>,
}

impl GridSystem {
    pub fn uniform(nx: usize, dx: f64, ny: usize, dy: f64, nz: usize, dz: f64) -> Self {
        let line = |n: usize, d: f64| (0..=n).map(|k| k as f64 * d).collect();
        Self { x: line(nx, dx), y: line(ny, dy), z: line(nz, dz) }
    }

    /// Label of the x grid line `k` (A, B, ..., Z, AA, ...).
    pub fn x_label(k: usize) -> String {
        let mut n = k + 1;
        let mut s = Vec::new();
        while n > 0 {
            let r = (n - 1) % 26;
            s.push(b'A' + r as u8);
            n = (n - 1) / 26;
        }
        s.reverse();
        String::from_utf8(s).unwrap()
    }
}
