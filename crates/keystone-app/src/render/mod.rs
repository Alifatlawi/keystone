//! Hardware 3D view: CPU-side scene data (meshes, picking). The GPU pipeline
//! is added in later milestones; nothing here touches wgpu yet.

pub mod mesh_builder;
pub mod picking;
