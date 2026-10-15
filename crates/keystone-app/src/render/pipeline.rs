//! Render pipelines and bind-group layouts of the hardware view.

use super::GfxCaps;
use super::mesh_builder::{AreaInstance, FrameInstance, ProtoVertex};
use super::targets::{DEPTH_FORMAT, color_format};
use bytemuck::{Pod, Zeroable};
use eframe::egui_wgpu::wgpu;
use std::mem::size_of;

pub const SHADER: &str = include_str!("shaders/scene.wgsl");

/// Per-window uniforms; mirrors `Globals` in `scene.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Globals {
    pub view_proj: [[f32; 4]; 4],
    pub eye: [f32; 4],
    pub toward_eye: [f32; 4],
    pub key_light: [f32; 4],
    pub fill_light: [f32; 4],
    pub plane: [f32; 4],
    pub depth_bias: [f32; 4],
    pub info: [u32; 4],
    pub results: [f32; 4],
    pub fade: [f32; 4],
    pub selected: [f32; 4],
    pub edge: [f32; 4],
    pub grid: [f32; 4],
    /// Clip planes: `xyz` normal, `w` limit (`dot(n, p) <= w` is kept).
    pub clip: [[f32; 4]; 3],
    /// Section box minimum (`w` = 1 when on) and maximum (`w` = 1 when anything clips).
    pub box_lo: [f32; 4],
    pub box_hi: [f32; 4],
}

const _: () = assert!(size_of::<Globals>() == 64 + 17 * 16);

/// Grid line vertex: origin-relative position and dash distance (negative = solid).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct GridVertex {
    pub pos: [f32; 3],
    pub dist: f32,
}

pub struct Pipelines {
    pub globals_layout: wgpu::BindGroupLayout,
    pub scene_layout: wgpu::BindGroupLayout,
    pub frame_solid: wgpu::RenderPipeline,
    pub frame_edges: wgpu::RenderPipeline,
    pub area_solid: wgpu::RenderPipeline,
    pub area_edges: wgpu::RenderPipeline,
    pub grid: wgpu::RenderPipeline,
}

const PROTO_ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32, 2 => Float32x3];
const FRAME_ATTRS: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    3 => Float32x3, 4 => Float32, 5 => Float32x3, 6 => Uint32, 7 => Float32x3, 8 => Uint32, 9 => Float32x3
];
const AREA_ATTRS: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
    3 => Float32x3, 4 => Float32x3, 5 => Float32x3, 6 => Float32x3, 7 => Float32, 8 => Uint32, 9 => Uint32, 10 => Uint32x4
];
const GRID_ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32];

fn proto_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout { array_stride: size_of::<ProtoVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &PROTO_ATTRS }
}

fn storage_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

impl Pipelines {
    pub fn new(device: &wgpu::Device, caps: &GfxCaps) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("keystone scene"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("keystone globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("keystone scene data"),
            entries: &[
                storage_entry(0),
                storage_entry(1),
                storage_entry(2),
                storage_entry(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("keystone scene"),
            bind_group_layouts: &[Some(&globals_layout), Some(&scene_layout)],
            immediate_size: 0,
        });
        let format = color_format(caps);
        let make = |label: &str,
                    vs: &str,
                    fs: &str,
                    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                    topology: wgpu::PrimitiveTopology,
                    compare: wgpu::CompareFunction,
                    write: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState { topology, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(compare),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState { count: caps.msaa, mask: !0, alpha_to_coverage_enabled: false },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let frame_buffers = [
            Some(proto_layout()),
            Some(wgpu::VertexBufferLayout { array_stride: size_of::<FrameInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &FRAME_ATTRS }),
        ];
        let area_buffers = [
            Some(proto_layout()),
            Some(wgpu::VertexBufferLayout { array_stride: size_of::<AreaInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &AREA_ATTRS }),
        ];
        let grid_buffers = [Some(wgpu::VertexBufferLayout { array_stride: size_of::<GridVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &GRID_ATTRS })];
        use wgpu::CompareFunction::{Greater, GreaterEqual};
        use wgpu::PrimitiveTopology::{LineList, TriangleList};
        Self {
            frame_solid: make("keystone frames", "vs_frame", "fs_solid", &frame_buffers, TriangleList, Greater, true),
            frame_edges: make("keystone frame edges", "vs_frame_edge", "fs_flat", &frame_buffers, LineList, GreaterEqual, false),
            area_solid: make("keystone areas", "vs_area", "fs_solid", &area_buffers, TriangleList, Greater, true),
            area_edges: make("keystone area edges", "vs_area_edge", "fs_flat", &area_buffers, LineList, GreaterEqual, false),
            grid: make("keystone grid", "vs_grid", "fs_grid", &grid_buffers, LineList, GreaterEqual, false),
            globals_layout,
            scene_layout,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_parses_and_validates() {
        let module = eframe::wgpu::naga::front::wgsl::parse_str(SHADER).expect("WGSL parse error");
        let mut v = eframe::wgpu::naga::valid::Validator::new(
            eframe::wgpu::naga::valid::ValidationFlags::all(),
            eframe::wgpu::naga::valid::Capabilities::all(),
        );
        v.validate(&module).expect("WGSL validation error");
        for entry in ["vs_frame", "vs_frame_edge", "vs_area", "vs_area_edge", "vs_grid", "fs_solid", "fs_flat", "fs_grid"] {
            assert!(module.entry_points.iter().any(|e| e.name == entry), "missing entry point {entry}");
        }
    }

    #[test]
    fn vertex_layouts_match_the_instance_structs() {
        let end = |a: &[wgpu::VertexAttribute]| a.iter().map(|x| x.offset + x.format.size()).max().unwrap();
        assert_eq!(end(&FRAME_ATTRS), size_of::<FrameInstance>() as u64 - 4);
        assert_eq!(end(&AREA_ATTRS), size_of::<AreaInstance>() as u64 - 4);
        assert_eq!(end(&PROTO_ATTRS), size_of::<ProtoVertex>() as u64);
        assert_eq!(end(&GRID_ATTRS), size_of::<GridVertex>() as u64);
    }
}
