use super::*;

/// An empty model with default materials, sections, patterns and cases.
pub fn blank(nx: usize, dx: f64, ny: usize, dy: f64, nz: usize, dz: f64) -> Model {
    let mut m = Model::new("Untitled");
    let d = add_defaults(&mut m);
    add_gravity_combos(&mut m, &d);
    m.grid = GridSystem::uniform(nx, dx, ny, dy, nz, dz);
    m
}

/// [`blank`] with the given grid lines and levels.
pub fn blank_on(xs: &[f64], ys: &[f64], zs: &[f64]) -> Model {
    let mut m = blank(0, 1.0, 0, 1.0, 0, 1.0);
    m.grid = GridSystem { x: xs.to_vec(), y: ys.to_vec(), z: zs.to_vec() };
    m
}
