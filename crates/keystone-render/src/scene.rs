//! GPU copies of the model meshes and per-object data, with change tracking.
//!
//! The instance and prototype buffers are rebuilt only when the model
//! revision (or the scene origin) changes; selection flags and result data are
//! re-uploaded when their own keys change. Everything per frame (camera,
//! hover, animation) lives in the per-window uniform buffer.

use crate::mesh_builder::{self, FRAME_SEGMENTS, Prototype, SceneMeshes, SceneStyle};
use crate::picking::ObjectRef;
use crate::{RenderSelection, VisibilityMask};
use wgpu::util::DeviceExt;
use glam::DVec3;
use keystone_core::{AreaId, FrameId, JointId, Model};
use keystone_solver::{AnalysisMesh, StaticResult};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::time::Instant;

/// Deflection samples per frame (one per prototype station).
pub const FRAME_SAMPLES: usize = FRAME_SEGMENTS as usize + 1;

pub struct GpuMesh {
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub edges: wgpu::Buffer,
    pub n_indices: u32,
    pub n_edges: u32,
    pub instances: Range<u32>,
}

impl GpuMesh {
    fn new(device: &wgpu::Device, proto: &Prototype, instances: Range<u32>) -> Self {
        let buf = |label: &str, contents: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        // Index buffers must not be empty.
        let pad = |v: &[u32]| if v.is_empty() { vec![0u32] } else { v.to_vec() };
        Self {
            vertices: buf("keystone proto vertices", bytemuck::cast_slice(&proto.vertices), wgpu::BufferUsages::VERTEX),
            indices: buf("keystone proto indices", bytemuck::cast_slice(&pad(&proto.indices)), wgpu::BufferUsages::INDEX),
            edges: buf("keystone proto edges", bytemuck::cast_slice(&pad(&proto.edge_indices)), wgpu::BufferUsages::INDEX),
            n_indices: proto.indices.len() as u32,
            n_edges: proto.edge_indices.len() as u32,
            instances,
        }
    }
}

/// Result data to show on the solids.
pub struct SceneResults<'a> {
    /// Changes whenever the data below changes (not for scale/animation).
    pub key: u64,
    /// Static result whose deflections and joint translations bend the solids.
    pub deform: Option<&'a StaticResult>,
    /// Contour value at each corner of an area.
    pub contour: Option<&'a HashMap<AreaId, [f32; 4]>>,
    /// Contour values at the corners of each analysis mesh element of a
    /// meshed area (when the scene draws the mesh).
    pub mesh_contour: Option<&'a HashMap<AreaId, Vec<[f32; 4]>>>,
}

pub struct GpuScene {
    pub model_rev: u64,
    /// Key of the analysis mesh drawn (0: areas drawn as objects).
    pub mesh_key: u64,
    pub origin: DVec3,
    /// [`SceneStyle::key`] the scene was built with.
    pub style_key: u64,
    pub batches: Vec<GpuMesh>,
    pub frame_instances: wgpu::Buffer,
    pub n_frames: u32,
    pub slab: GpuMesh,
    pub area_instances: wgpu::Buffer,
    pub n_areas: u32,
    frame_ids: Vec<FrameId>,
    frame_lengths: Vec<f64>,
    /// Where each frame instance starts along its object (segments of curved frames).
    frame_starts: Vec<f64>,
    area_ids: Vec<AreaId>,
    area_elements: Vec<u32>,
    joints: Vec<JointId>,
    generated: Vec<(AreaId, u32)>,
    flags: wgpu::Buffer,
    /// Key of the uploaded flags (selection and the visibility of the window last drawn).
    flags_key: std::cell::Cell<Option<u64>>,
    deflections: wgpu::Buffer,
    joint_disp: wgpu::Buffer,
    area_values: wgpu::Buffer,
    results_key: Option<u64>,
    pub bind_group: wgpu::BindGroup,
    /// Milliseconds spent building the meshes (CPU) and uploading them.
    pub build_ms: f64,
    pub upload_ms: f64,
}

fn storage(device: &wgpu::Device, label: &str, elements: usize, element_size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (elements.max(1) * element_size) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Hash of the frames and areas in a selection (joints are drawn by the painter).
pub fn selection_key(sel: &RenderSelection<'_>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    sel.frames.hash(&mut h);
    sel.areas.hash(&mut h);
    h.finish()
}

/// Key of the instance flags: the selection and the window's visibility mask.
pub fn flags_key(sel: &RenderSelection<'_>, vis: &VisibilityMask<'_>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (selection_key(sel), vis.rev).hash(&mut h);
    h.finish()
}

/// Per-instance flags (bit 0 = selected, bit 1 = hidden): frames first, then areas.
pub fn selection_flags(frames: &[FrameId], areas: &[AreaId], sel: &RenderSelection<'_>, vis: &VisibilityMask<'_>) -> Vec<u32> {
    let mut out: Vec<u32> = frames.iter().map(|f| sel.frames.contains(f) as u32 | (!vis.frame_visible(*f) as u32) << 1).collect();
    out.extend(areas.iter().map(|a| sel.areas.contains(a) as u32 | (!vis.area_visible(*a) as u32) << 1));
    out
}

impl GpuScene {
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        ramp: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        model: &Model,
        model_rev: u64,
        origin: DVec3,
        style: &SceneStyle,
        mesh: Option<(&AnalysisMesh, u64)>,
    ) -> Self {
        let t0 = Instant::now();
        let meshes: SceneMeshes = mesh_builder::build_scene_meshed(model, origin, style, mesh.map(|m| m.0));
        let build_ms = t0.elapsed().as_secs_f64() * 1e3;
        let t1 = Instant::now();
        let instance_buffer = |label: &str, bytes: &[u8]| {
            let contents = if bytes.is_empty() { &[0u8; 80][..] } else { bytes };
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage: wgpu::BufferUsages::VERTEX })
        };
        let batches = meshes.batches.iter().map(|b| GpuMesh::new(device, &b.prototype, b.instances.clone())).collect();
        let n_frames = meshes.frame_instances.len() as u32;
        let n_areas = meshes.area_instances.len() as u32;
        let frame_instances = instance_buffer("keystone frame instances", bytemuck::cast_slice(&meshes.frame_instances));
        let area_instances = instance_buffer("keystone area instances", bytemuck::cast_slice(&meshes.area_instances));
        let slab = GpuMesh::new(device, &meshes.slab, 0..n_areas);
        let flags = storage(device, "keystone flags", (n_frames + n_areas) as usize, 4);
        let deflections = storage(device, "keystone deflections", n_frames as usize * FRAME_SAMPLES, 16);
        let joint_disp = storage(device, "keystone joint translations", meshes.joints.len() + meshes.generated.len(), 16);
        let area_values = storage(device, "keystone area values", n_areas as usize, 16);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("keystone scene data"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: flags.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: deflections.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: joint_disp.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: area_values.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(ramp) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        });
        let upload_ms = t1.elapsed().as_secs_f64() * 1e3;
        Self {
            model_rev,
            mesh_key: mesh.map_or(0, |m| m.1),
            origin,
            style_key: style.key(),
            batches,
            frame_instances,
            n_frames,
            slab,
            area_instances,
            n_areas,
            frame_ids: mesh_builder::instance_frames(&meshes).collect(),
            frame_lengths: meshes.frame_instances.iter().map(|i| i.length as f64).collect(),
            frame_starts: meshes.frame_starts.clone(),
            area_ids: mesh_builder::instance_areas(&meshes).collect(),
            area_elements: meshes.area_elements,
            joints: meshes.joints,
            generated: meshes.generated,
            flags,
            flags_key: std::cell::Cell::new(None),
            deflections,
            joint_disp,
            area_values,
            results_key: None,
            bind_group,
            build_ms,
            upload_ms,
        }
    }

    /// True when the flags for `key` (see [`flags_key`]) are uploaded.
    pub fn flags_current(&self, key: u64) -> bool {
        self.flags_key.get() == Some(key)
    }

    /// Uploads the selection and visibility flags if their key changed. Returns true when it did.
    pub fn update_flags(&self, queue: &wgpu::Queue, sel: &RenderSelection<'_>, vis: &VisibilityMask<'_>) -> bool {
        let key = flags_key(sel, vis);
        if self.flags_current(key) {
            return false;
        }
        self.flags_key.set(Some(key));
        let flags = selection_flags(&self.frame_ids, &self.area_ids, sel, vis);
        if !flags.is_empty() {
            queue.write_buffer(&self.flags, 0, bytemuck::cast_slice(&flags));
        }
        true
    }

    /// Key of the result data currently uploaded.
    pub fn results_key(&self) -> Option<u64> {
        self.results_key
    }

    /// Uploads deflections / contour values if the result key changed. Returns true when it did.
    pub fn update_results(&mut self, queue: &wgpu::Queue, results: &SceneResults<'_>) -> bool {
        if self.results_key == Some(results.key) {
            return false;
        }
        self.results_key = Some(results.key);
        if let Some(r) = results.deform {
            let mut data: Vec<[f32; 4]> = Vec::with_capacity(self.frame_ids.len() * FRAME_SAMPLES);
            for ((id, &len), &start) in self.frame_ids.iter().zip(&self.frame_lengths).zip(&self.frame_starts) {
                match r.frames.get(id) {
                    Some(fr) => data.extend(mesh_builder::resample_deflections_from(fr, start, len, FRAME_SAMPLES)),
                    None => data.extend(std::iter::repeat_n([0.0; 4], FRAME_SAMPLES)),
                }
            }
            if !data.is_empty() {
                queue.write_buffer(&self.deflections, 0, bytemuck::cast_slice(&data));
            }
            let to4 = |d: &[f64; 6]| [d[0] as f32, d[1] as f32, d[2] as f32, 0.0];
            let mut joints: Vec<[f32; 4]> = self.joints.iter().map(|j| r.displacements.get(j).map_or([0.0; 4], to4)).collect();
            joints.extend(self.generated.iter().map(|(area, local)| {
                r.areas
                    .get(area)
                    .and_then(|a| a.mesh.as_ref())
                    .and_then(|m| m.displacements.get(*local as usize))
                    .map_or([0.0; 4], to4)
            }));
            if !joints.is_empty() {
                queue.write_buffer(&self.joint_disp, 0, bytemuck::cast_slice(&joints));
            }
        }
        if let Some(values) = results.contour {
            let data: Vec<[f32; 4]> = self
                .area_ids
                .iter()
                .zip(&self.area_elements)
                .map(|(a, &e)| {
                    if e == mesh_builder::NO_ELEMENT {
                        values.get(a).copied().unwrap_or([0.0; 4])
                    } else {
                        results.mesh_contour.and_then(|m| m.get(a)).and_then(|v| v.get(e as usize)).copied().unwrap_or([0.0; 4])
                    }
                })
                .collect();
            if !data.is_empty() {
                queue.write_buffer(&self.area_values, 0, bytemuck::cast_slice(&data));
            }
        }
        true
    }

    /// Object drawn by a frame or area instance (for tests and diagnostics).
    #[allow(dead_code)]
    pub fn object(&self, frame_instance: Option<u32>, area_instance: Option<u32>) -> Option<ObjectRef> {
        frame_instance
            .and_then(|k| self.frame_ids.get(k as usize).map(|&f| ObjectRef::Frame(f)))
            .or_else(|| area_instance.and_then(|k| self.area_ids.get(k as usize).map(|&a| ObjectRef::Area(a))))
    }
}

/// Origin for the scene: the centre of the model bounds rounded to whole
/// metres, so small edits do not move it.
pub fn scene_origin(model: &Model) -> DVec3 {
    let (lo, hi) = model.bounds();
    let c = (DVec3::from_array(lo) + DVec3::from_array(hi)) / 2.0;
    if c.is_finite() { c.round() } else { DVec3::ZERO }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_is_rounded_bounds_centre() {
        let mut m = Model::new("o");
        m.add_joint([0.2, 0.0, 0.0]);
        m.add_joint([10.4, 6.0, 3.6]);
        assert_eq!(scene_origin(&m), DVec3::new(5.0, 3.0, 2.0));
        assert_eq!(scene_origin(&Model::new("empty")), scene_origin(&Model::new("empty")));
    }
}
