use super::*;

/// An empty model with default materials, sections, patterns and cases.
pub fn blank(nx: usize, dx: f64, ny: usize, dy: f64, nz: usize, dz: f64) -> Model {
    let mut m = Model::new("Untitled");
    let d = add_defaults(&mut m);
    add_gravity_combos(&mut m, &d);
    m.grid = GridSystem::uniform(nx, dx, ny, dy, nz, dz);
    m
}
