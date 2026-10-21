//! Hardware 3D view of a Keystone model, shared by the desktop app and the
//! iPad app. Depends on wgpu, glam and the engine crates only: no UI toolkit.
//!
//! Each view (model window) is rendered offscreen (MSAA colour + reverse-Z
//! depth) into a texture the front end shows: the desktop registers it with
//! egui and draws it with `Painter::image`, keeping labels, joints, loads and
//! diagrams as painter overlays that use the same camera. All views are
//! encoded into one command encoder and submitted once by
//! [`ViewRenderer::end_frame`]. A front end describes each view with a plain
//! [`SceneInput`] (model, results, selection, visibility, clip planes, camera
//! matrices and colours).

pub mod colormap;
mod input;
pub mod mesh_builder;
pub mod picking;
mod pipeline;
mod scene;
pub mod screen;
mod targets;

pub use input::*;
pub use pipeline::Globals;
pub use scene::{SceneResults, flags_key, scene_origin, selection_flags, selection_key};
pub use targets::pixel_size;

use glam::DVec3;
use keystone_core::Model;
use picking::ObjectRef;
use pipeline::{GridVertex, Pipelines};
use scene::GpuScene;
use std::collections::HashMap;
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

/// The texture of a rendered view.
pub struct RenderedView<'a> {
    /// Plain `Rgba8Unorm` view of the image (gamma-encoded bytes).
    pub texture: &'a wgpu::TextureView,
    /// True when the texture was (re)created this frame, so the front end has
    /// to register it again (e.g. with egui).
    pub new_texture: bool,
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

/// The offscreen renderer of every view, on the front end's wgpu device.
pub struct ViewRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub caps: GfxCaps,
    pipelines: Pipelines,
    ramp_tex: wgpu::Texture,
    ramp: wgpu::TextureView,
    /// The colour scale in `ramp_tex`.
    palette: colormap::ContourPalette,
    sampler: wgpu::Sampler,
    scene: Option<GpuScene>,
    windows: HashMap<u32, WindowGfx>,
    encoder: Option<wgpu::CommandEncoder>,
    pub stats: GfxStats,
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

/// Per-view uniforms for a camera and view.
pub fn globals(p: &SceneInput<'_>, caps: &GfxCaps, n_frames: u32) -> Globals {
    let cam = &p.camera;
    let b = cam;
    let origin = cam.origin;
    let eye = (cam.eye - origin).as_vec3();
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
    let ClipPlanes { planes: clip, box_lo, box_hi } = p.clip;
    Globals {
        view_proj: cam.view_proj_rel.to_cols_array_2d(),
        eye: [eye.x, eye.y, eye.z, if cam.perspective { 1.0 } else { 0.0 }],
        toward_eye: [b.toward_eye.x as f32, b.toward_eye.y as f32, b.toward_eye.z as f32, cam.scale as f32],
        key_light: [key.x, key.y, key.z, 0.12],
        fill_light: [fill.x, fill.y, fill.z, 0.2],
        plane,
        depth_bias: [mul, add, 0.0, 0.0],
        info: [kind, id, caps.srgb_view as u32, n_frames],
        results: [p.deform_scale as f32, lo as f32, hi as f32, if contour.is_some() { 1.0 } else { 0.0 }],
        fade: [p.fade[0], p.fade[1], 0.0, 0.0],
        selected: p.colors.selected,
        edge: [0.0, 0.0, 0.0, 0.32],
        grid: p.colors.grid,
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

impl ViewRenderer {
    /// Sets up the pipelines on the front end's device; `None` when the device is unsuitable.
    pub fn try_new(adapter: &wgpu::Adapter, device: wgpu::Device, queue: wgpu::Queue) -> Option<Self> {
        let caps = GfxCaps::probe(adapter)?;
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
                // Rewritten when the contour palette changes.
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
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
            caps,
            pipelines,
            ramp_tex,
            ramp,
            palette: colormap::ContourPalette::Classic,
            sampler,
            scene: None,
            windows: HashMap::new(),
            encoder: None,
            stats: GfxStats::default(),
        })
    }

    fn ensure_scene(&mut self, model: &Model, model_rev: u64, origin: DVec3, style: &mesh_builder::SceneStyle, mesh: Option<(&keystone_solver::AnalysisMesh, u64)>) {
        let mesh_key = mesh.map_or(0, |m| m.1);
        if self.scene.as_ref().is_some_and(|s| s.model_rev == model_rev && s.origin == origin && s.style_key == style.key() && s.mesh_key == mesh_key) {
            return;
        }
        let scene = GpuScene::build(&self.device, &self.pipelines.scene_layout, &self.ramp, &self.sampler, model, model_rev, origin, style, mesh);
        self.stats.scene_builds += 1;
        self.stats.last_build_ms = scene.build_ms;
        self.stats.last_upload_ms = scene.upload_ms;
        self.scene = Some(scene);
    }

    /// Renders view `key` into its offscreen texture (or keeps the previous
    /// image when nothing changed) and returns that texture.
    pub fn render_window(&mut self, key: u32, p: &SceneInput<'_>) -> Option<RenderedView<'_>> {
        let [width, height] = p.camera.size;
        if !(width >= 1.0 && height >= 1.0) {
            return None;
        }
        self.ensure_scene(p.model, p.model_rev, p.camera.origin, p.style, p.mesh);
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
        let flags_key = scene::flags_key(&p.selection, &p.visibility);

        let size = targets::pixel_size(p.camera.size, p.ppp);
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
        let mut new_texture = false;
        if win.targets.as_ref().is_none_or(|t| t.size != size) {
            win.targets = Some(Targets::new(device, &self.caps, size));
            win.last = None;
            new_texture = true;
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
        let bg = if self.caps.srgb_view { p.colors.background_linear } else { p.colors.background_gamma };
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
            return Some(RenderedView { texture: targets.sample_view(), new_texture });
        }
        win.last = Some(frame_key);
        // The flags are shared by the windows but the visibility is not: views
        // encoded with other flags are submitted before these are written.
        if !scene.flags_current(flags_key) {
            if let Some(enc) = self.encoder.take() {
                self.queue.submit(std::iter::once(enc.finish()));
            }
            scene.update_flags(&self.queue, &p.selection, &p.visibility);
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
        Some(RenderedView { texture: targets.sample_view(), new_texture })
    }

    /// Releases the offscreen targets of a closed view. Returns true when it had any.
    pub fn free_window(&mut self, key: u32) -> bool {
        self.windows.remove(&key).is_some_and(|win| win.targets.is_some())
    }

    /// Number of model windows holding GPU resources.
    pub fn window_count(&self) -> usize {
        self.windows.len()
    }

    /// Colours contours with `palette` from the next rendered frame on (the
    /// ramp texture is rewritten in place and every window draws again).
    pub fn set_contour_palette(&mut self, palette: colormap::ContourPalette) {
        if palette == self.palette {
            return;
        }
        self.palette = palette;
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &self.ramp_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &palette.texels(256),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(256 * 4), rows_per_image: Some(1) },
            wgpu::Extent3d { width: 256, height: 1, depth_or_array_layers: 1 },
        );
        for win in self.windows.values_mut() {
            win.last = None;
        }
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
}
