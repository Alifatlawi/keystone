//! ASCE 7-22 Chapter 7 (placeholder while the clauses are verified).

use super::roof::RoofGeometry;
use super::{SnowPattern, TraceSection};
use keystone_core::snow::{Asce7Snow, SnowRoof};

pub fn compute(_p: &Asce7Snow, _roofs: &[(&SnowRoof, &RoofGeometry)]) -> Result<(TraceSection, Vec<TraceSection>, Vec<SnowPattern>), String> {
    Err("ASCE 7-22 snow loads are not available yet.".into())
}
