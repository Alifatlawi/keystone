pub fn same_point(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    keystone_core::distance(a, b) <= tol
}
