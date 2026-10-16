//! Hardware 3D view.
//!
//! Each model window is rendered offscreen (MSAA colour + reverse-Z depth),
//! resolved into a texture registered with egui and drawn with
//! `Painter::image`; labels, joints, loads and diagrams stay painter overlays
//! that use the same camera. All windows are encoded into one command encoder
//! during `ui()` and submitted once by [`Gfx::end_frame`]. Without a usable
//! wgpu device the app keeps the wireframe painter.

pub mod colormap;
pub mod mesh_builder;
pub mod picking;
mod pipeline;
mod scene;
mod targets;

pub use scene::{SceneResults, scene_origin};
pub use targets::pixel_aligned;

use crate::viewport::camera::{Camera, CameraFrame};
use crate::state::Selection;
use crate::views::{ClipState, Visibility};
use eframe::egui::{self, Color32};
use eframe::egui_wgpu::{self, wgpu};
use glam::DVec3;
use keystone_core::Model;
use picking::ObjectRef;
use pipeline::{Globals, GridVertex, Pipelines};
use scene::GpuScene;
use std::collections::HashMap;
use std::sync::Arc;
use targets::Targets;

/// What the device can do, probed once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GfxCaps {
    /// `Rgba8Unorm` textures can be viewed as `Rgba8UnormSrgb`.
    pub srgb_view: bool,
    /// Sample count of the colour and depth attachments (4 or 1).
    pub msaa: u32,
}

impl GfxCaps {
    fn probe(adapter: &wgpu::Adapter) -> Option<Self> {
        let down = adapter.get_downlevel_capabilities();
        let limits = adapter.limits();
        if !down.flags.contains(wgpu::DownlevelFlags::VERTEX_STORAGE) || limits.max_storage_buffers_per_shader_stage < 4 {
            return None;
        }
        let srgb_view = down.flags.contains(wgpu::DownlevelFlags::VIEW_FORMATS);
        let color = if srgb_view { wgpu::TextureFormat::Rgba8UnormSrgb } else { targets::RESOLVE_FORMAT };
        let cf = adapter.get_texture_format_features(color).flags;
        let df = adapter.get_texture_format_features(targets::DEPTH_FORMAT).flags;
        let msaa_ok = cf.sample_count_supported(4)
            && cf.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
            && df.sample_count_supported(4);
        Some(Self { srgb_view, msaa: if msaa_ok { 4 } else { 1 } })
    }
}

/// A straight grid line in world coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridLine {
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub dashed: bool,
}

/// Colours of one view (egui sRGB colours).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewColors {
    pub background: Color32,
    pub grid: Color32,
    pub selected: Color32,
}

/// Everything one model window needs for a frame.
pub struct ViewParams<'a> {
    pub model: &'a Model,
    pub model_rev: u64,
    pub selection: &'a Selection,
    pub camera: &'a Camera,
    /// Camera frame built with `scene_origin(model)` as origin.
    pub frame: &'a CameraFrame,
    pub ppp: f32,
    /// View plane: (axis, coordinate, tolerance); `None` in the 3D view.
    pub plane: Option<(usize, f64, f64)>,
    pub hover: Option<ObjectRef>,
    pub colors: ViewColors,
    pub grid: &'a [GridLine],
    pub results: Option<SceneResults<'a>>,
    /// Multiplier on the result deflections (0 = undeformed).
    pub deform_scale: f64,
    /// Contour range when areas show contours.
    pub contour_range: Option<(f64, f64)>,
    /// Fade of frames / areas towards grey (0..1) while results are shown.
    pub fade: [f32; 2],
    /// Shown classes and colouring.
    pub style: mesh_builder::SceneStyle,
    /// Objects hidden in this window.
    pub visibility: &'a Visibility,
    /// Clip planes and section box of this window.
    pub clip: ClipState,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GfxStats {
    pub scene_builds: u64,
    pub last_build_ms: f64,
    pub last_upload_ms: f64,
    pub frames_rendered: u64,
    pub frames_skipped: u64,
}

/// Everything that decides the pixels of a window; unchanged → skip the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FrameKey {
    globals: Globals,
    size: [u32; 2],
    scene: (u64, [u64; 3]),
    style: u64,
    selection: u64,
    results: Option<u64>,
    grid: u64,
    clear: [u64; 4],
}

struct WindowGfx {
    targets: Option<Targets>,
    globals: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    grid: Option<(wgpu::Buffer, u32)>,
    grid_hash: Option<u64>,
    last: Option<FrameKey>,
}

pub struct Gfx {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Arc<egui::mutex::RwLock<egui_wgpu::Renderer>>,
    pub caps: GfxCaps,
    pipelines: Pipelines,
    ramp: wgpu::TextureView,
    sampler: wgpu::Sampler,
    scene: Option<GpuScene>,
    windows: HashMap<u32, WindowGfx>,
    encoder: Option<wgpu::CommandEncoder>,
    pub stats: GfxStats,
}

fn linear(c: Color32) -> [f32; 4] {
    let l = egui::Rgba::from(c);
    [l.r(), l.g(), l.b(), 1.0]
}

fn hash_of(v: &impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// Grid vertices relative to `origin`; dashed lines carry their length along the line.
fn grid_vertices(lines: &[GridLine], origin: DVec3) -> Vec<GridVertex> {
    let mut out = Vec::with_capacity(lines.len() * 2);
    for l in lines {
        let (a, b) = (DVec3::from_array(l.a), DVec3::from_array(l.b));
        let (da, db) = if l.dashed { (0.0, (b - a).length() as f32) } else { (-1.0, -1.0) };
        out.push(GridVertex { pos: (a - origin).as_vec3().to_array(), dist: da });
        out.push(GridVertex { pos: (b - origin).as_vec3().to_array(), dist: db });
    }
    out
}

/// Per-window uniforms for a camera and view.
fn globals(p: &ViewParams<'_>, caps: &GfxCaps, n_frames: u32) -> Globals {
    let cam = p.camera;
    let b = cam.basis();
    let origin = p.frame.origin;
    let eye = (p.frame.eye - origin).as_vec3();
    // Key light from above and over the viewer's left shoulder, fill from the right and below.
    let key = (0.7 * DVec3::Z + 0.3 * b.toward_eye - 0.55 * b.right).normalize().as_vec3();
    let fill = (-0.25 * DVec3::Z + 0.3 * b.toward_eye + 0.7 * b.right).normalize().as_vec3();
    let (mul, add) = if cam.perspective {
        (1.0 + 2e-3, 0.0)
    } else {
        // Orthographic depth is linear over 2 × extent; nudge edges ~1.5 px towards the eye.
        (1.0, (1.5 / cam.scale / (2.0 * cam.extent)) as f32)
    };
    let plane = match p.plane {
        Some((axis, value, tol)) => [axis as f32, (value - origin[axis]) as f32, tol.max(1e-6) as f32, 0.0],
        None => [-1.0, 0.0, 0.0, 0.0],
    };
    let (kind, id) = match p.hover {
        Some(ObjectRef::Frame(f)) => (1, f.0),
        Some(ObjectRef::Area(a)) => (2, a.0),
        None => (0, 0),
    };
    let contour = p.contour_range;
    let (lo, hi) = contour.unwrap_or((0.0, 0.0));
    let (clip, box_lo, box_hi) = p.clip.gpu_uniforms(origin);
    Globals {
        view_proj: p.frame.view_proj_rel.to_cols_array_2d(),
        eye: [eye.x, eye.y, eye.z, if cam.perspective { 1.0 } else { 0.0 }],
        toward_eye: [b.toward_eye.x as f32, b.toward_eye.y as f32, b.toward_eye.z as f32, cam.scale as f32],
        key_light: [key.x, key.y, key.z, 0.12],
        fill_light: [fill.x, fill.y, fill.z, 0.2],
        plane,
        depth_bias: [mul, add, 0.0, 0.0],
        info: [kind, id, caps.srgb_view as u32, n_frames],
        results: [p.deform_scale as f32, lo as f32, hi as f32, if contour.is_some() { 1.0 } else { 0.0 }],
        fade: [p.fade[0], p.fade[1], 0.0, 0.0],
        selected: linear(p.colors.selected),
        edge: [0.0, 0.0, 0.0, 0.32],
        grid: linear(p.colors.grid),
        clip,
        box_lo,
        box_hi,
    }
}

/// Polls a future that native wgpu resolves immediately; `None` if it is still pending.
fn resolve_now<T>(fut: impl std::future::Future<Output = T>) -> Option<T> {
    let mut fut = std::pin::pin!(fut);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    match fut.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(v) => Some(v),
        std::task::Poll::Pending => None,
    }
}

impl Gfx {
    /// Sets up the pipelines on egui's device; `None` when the device is unsuitable.
    pub fn try_new(rs: &egui_wgpu::RenderState) -> Option<Self> {
        let caps = GfxCaps::probe(&rs.adapter)?;
        let device = rs.device.clone();
        let queue = rs.queue.clone();
        // Catch validation errors instead of letting the default handler panic.
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipelines = Pipelines::new(&device, &caps);
        use wgpu::util::DeviceExt;
        let ramp_tex = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("keystone contour ramp"),
                size: wgpu::Extent3d { width: 256, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &colormap::ramp_texels(256),
        );
        let ramp = ramp_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("keystone ramp sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        if let Some(err) = resolve_now(scope.pop()).flatten() {
            eprintln!("Keystone: hardware 3D view disabled: {err}");
            return None;
        }
        Some(Self {
            device,
            queue,
            renderer: rs.renderer.clone(),
            caps,
            pipelines,
            ramp,
            sampler,
            scene: None,
            windows: HashMap::new(),
            encoder: None,
            stats: GfxStats::default(),
        })
    }

    fn ensure_scene(&mut self, model: &Model, model_rev: u64, origin: DVec3, style: &mesh_builder::SceneStyle) {
        if self.scene.as_ref().is_some_and(|s| s.model_rev == model_rev && s.origin == origin && s.style_key == style.key()) {
            return;
        }
        let scene = GpuScene::build(&self.device, &self.pipelines.scene_layout, &self.ramp, &self.sampler, model, model_rev, origin, style);
        self.stats.scene_builds += 1;
        self.stats.last_build_ms = scene.build_ms;
        self.stats.last_upload_ms = scene.upload_ms;
        self.scene = Some(scene);
    }

    /// Renders model window `key` into its offscreen texture (or keeps the
    /// previous image when nothing changed) and returns the egui texture.
    pub fn render_window(&mut self, key: u32, p: &ViewParams<'_>) -> Option<egui::TextureId> {
        let rect = p.frame.rect;
        if !(rect.width() >= 1.0 && rect.height() >= 1.0) {
            return None;
        }
        self.ensure_scene(p.model, p.model_rev, p.frame.origin, &p.style);
        // Buffer writes land before the next submit: windows already encoded this
        // frame must be submitted before another window's results overwrite theirs.
        let new_results = matches!((&p.results, &self.scene), (Some(r), Some(s)) if s.results_key() != Some(r.key));
        if new_results {
            self.end_frame();
        }
        let scene = self.scene.as_mut()?;
        let results_changed = p.results.as_ref().is_some_and(|r| scene.update_results(&self.queue, r));
        let _ = results_changed;
        let scene = self.scene.as_ref()?;
        let flags_key = scene::flags_key(p.selection, p.visibility);

        let size = targets::pixel_size(rect, p.ppp);
        let device = &self.device;
        let win = self.windows.entry(key).or_insert_with(|| {
            let globals = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("keystone globals"),
                size: std::mem::size_of::<Globals>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("keystone globals"),
                layout: &self.pipelines.globals_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
            });
            WindowGfx { targets: None, globals, globals_bind, grid: None, grid_hash: None, last: None }
        });
        if win.targets.as_ref().is_none_or(|t| t.size != size) {
            let reuse = win.targets.as_ref().map(|t| t.texture_id);
            let mut renderer = self.renderer.write();
            win.targets = Some(Targets::new(device, &mut renderer, &self.caps, size, reuse));
            win.last = None;
        }
        let targets = win.targets.as_ref()?;

        let grid_data = grid_vertices(p.grid, scene.origin);
        let grid_hash = hash_of(&bytemuck::cast_slice::<GridVertex, u32>(&grid_data));
        if win.grid_hash != Some(grid_hash) {
            win.grid_hash = Some(grid_hash);
            win.grid = (!grid_data.is_empty()).then(|| {
                use wgpu::util::DeviceExt;
                let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("keystone grid"),
                    contents: bytemuck::cast_slice(&grid_data),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                (buf, grid_data.len() as u32)
            });
        }

        let g = globals(p, &self.caps, scene.n_frames);
        let bg = if self.caps.srgb_view {
            linear(p.colors.background)
        } else {
            let c = p.colors.background;
            [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, 1.0]
        };
        let frame_key = FrameKey {
            globals: g,
            size,
            scene: (scene.model_rev, scene.origin.to_array().map(f64::to_bits)),
            style: scene.style_key,
            selection: flags_key,
            results: p.results.as_ref().map(|r| r.key),
            grid: grid_hash,
            clear: bg.map(|v| (v as f64).to_bits()),
        };
        if win.last == Some(frame_key) {
            self.stats.frames_skipped += 1;
            return Some(targets.texture_id);
        }
        win.last = Some(frame_key);
        // The flags are shared by the windows but the visibility is not: views
        // encoded with other flags are submitted before these are written.
        if !scene.flags_current(flags_key) {
            if let Some(enc) = self.encoder.take() {
                self.queue.submit(std::iter::once(enc.finish()));
            }
            scene.update_flags(&self.queue, p.selection, p.visibility);
        }
        self.queue.write_buffer(&win.globals, 0, bytemuck::bytes_of(&g));

        let encoder = self
            .encoder
            .get_or_insert_with(|| device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("keystone views") }));
        {
            let clear = wgpu::Color { r: bg[0] as f64, g: bg[1] as f64, b: bg[2] as f64, a: 1.0 };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("keystone view"),
                color_attachments: &[Some(targets.color_attachment(clear))],
                depth_stencil_attachment: Some(targets.depth_attachment()),
                ..Default::default()
            });
            pass.set_bind_group(0, &win.globals_bind, &[]);
            pass.set_bind_group(1, &scene.bind_group, &[]);
            let pl = &self.pipelines;
            if scene.n_areas > 0 {
                pass.set_vertex_buffer(1, scene.area_instances.slice(..));
                pass.set_vertex_buffer(0, scene.slab.vertices.slice(..));
                pass.set_pipeline(&pl.area_solid);
                pass.set_index_buffer(scene.slab.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..scene.slab.n_indices, 0, scene.slab.instances.clone());
            }
            if scene.n_frames > 0 {
                pass.set_pipeline(&pl.frame_solid);
                pass.set_vertex_buffer(1, scene.frame_instances.slice(..));
                for b in &scene.batches {
                    pass.set_vertex_buffer(0, b.vertices.slice(..));
                    pass.set_index_buffer(b.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..b.n_indices, 0, b.instances.clone());
                }
                pass.set_pipeline(&pl.frame_edges);
                for b in &scene.batches {
                    pass.set_vertex_buffer(0, b.vertices.slice(..));
                    pass.set_index_buffer(b.edges.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..b.n_edges, 0, b.instances.clone());
                }
            }
            if scene.n_areas > 0 {
                pass.set_pipeline(&pl.area_edges);
                pass.set_vertex_buffer(1, scene.area_instances.slice(..));
                pass.set_vertex_buffer(0, scene.slab.vertices.slice(..));
                pass.set_index_buffer(scene.slab.edges.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..scene.slab.n_edges, 0, scene.slab.instances.clone());
            }
            if let Some((buf, n)) = &win.grid {
                pass.set_pipeline(&pl.grid);
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.draw(0..*n, 0..1);
            }
        }
        self.stats.frames_rendered += 1;
        Some(targets.texture_id)
    }

    /// Releases the offscreen targets of a closed model window.
    pub fn free_window(&mut self, key: u32) {
        if let Some(win) = self.windows.remove(&key) {
            if let Some(t) = win.targets {
                self.renderer.write().free_texture(&t.texture_id);
            }
        }
    }

    /// Number of model windows holding GPU resources.
    pub fn window_count(&self) -> usize {
        self.windows.len()
    }

    /// Submits the views encoded this frame (one `queue.submit`).
    pub fn end_frame(&mut self) {
        if let Some(enc) = self.encoder.take() {
            self.queue.submit(std::iter::once(enc.finish()));
        }
    }

    /// Time spent on the last scene rebuild (mesh building, upload) in ms.
    pub fn last_build_times(&self) -> (f64, f64) {
        (self.stats.last_build_ms, self.stats.last_upload_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    #[test]
    fn dashed_grid_lines_carry_their_length() {
        let lines = [
            GridLine { a: [10.0, 0.0, 0.0], b: [10.0, 4.0, 0.0], dashed: true },
            GridLine { a: [0.0, 0.0, 0.0], b: [3.0, 0.0, 0.0], dashed: false },
        ];
        let v = grid_vertices(&lines, DVec3::new(10.0, 0.0, 0.0));
        assert_eq!(v.len(), 4);
        assert_eq!(v[0].pos, [0.0, 0.0, 0.0]);
        assert_eq!((v[0].dist, v[1].dist), (0.0, 4.0));
        assert_eq!((v[2].dist, v[3].dist), (-1.0, -1.0));
        assert_eq!(v[2].pos, [-10.0, 0.0, 0.0]);
    }

    #[test]
    fn globals_encode_view_plane_hover_and_bias() {
        let model = Model::new("g");
        let cam = Camera::default();
        let rect = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let origin = DVec3::new(2.0, 3.0, 4.0);
        let frame = cam.frame(rect, origin);
        let sel = Selection::default();
        let vis = Visibility::default();
        let colors = ViewColors { background: Color32::BLACK, grid: Color32::GRAY, selected: Color32::from_rgb(255, 160, 40) };
        let p = ViewParams {
            model: &model,
            model_rev: 1,
            selection: &sel,
            camera: &cam,
            frame: &frame,
            ppp: 1.0,
            plane: Some((2, 7.0, 1e-3)),
            hover: Some(ObjectRef::Area(keystone_core::AreaId(9))),
            colors,
            grid: &[],
            results: None,
            deform_scale: 0.0,
            contour_range: None,
            fade: [0.0; 2],
            style: Default::default(),
            visibility: &vis,
            clip: ClipState::default(),
        };
        let caps = GfxCaps { srgb_view: true, msaa: 4 };
        let g = globals(&p, &caps, 12);
        assert_eq!(g.plane[..3], [2.0, 3.0, 1e-3]);
        assert_eq!(g.info, [2, 9, 1, 12]);
        assert_eq!(g.eye[3], 0.0);
        assert!(g.depth_bias[1] > 0.0 && g.depth_bias[0] == 1.0);
        let persp = Camera { perspective: true, ..cam };
        let frame = persp.frame(rect, origin);
        let g = globals(&ViewParams { camera: &persp, frame: &frame, plane: None, style: p.style.clone(), ..p }, &caps, 0);
        assert_eq!(g.plane[0], -1.0);
        assert!(g.depth_bias[0] > 1.0 && g.depth_bias[1] == 0.0);
        assert_eq!(g.eye[3], 1.0);
        assert_eq!((g.box_lo[3], g.box_hi[3]), (0.0, 0.0));
        // A clip plane at Z = 10 keeps what is below, relative to the origin (z = 4).
        let mut clip = ClipState::default();
        clip.planes[2] = crate::views::ClipPlane { enabled: true, axis: 2, value: 10.0, keep_above: false };
        let g = globals(&ViewParams { clip, results: None, ..p }, &caps, 0);
        assert_eq!(g.clip[2][..3], [0.0, 0.0, 1.0]);
        assert!((g.clip[2][3] - 6.0).abs() < 1e-4);
        assert_eq!(g.box_hi[3], 1.0);
        // The headlight direction is a unit vector.
        let t = glam::Vec3::new(g.toward_eye[0], g.toward_eye[1], g.toward_eye[2]);
        assert!((t.length() - 1.0).abs() < 1e-5);
    }
}
