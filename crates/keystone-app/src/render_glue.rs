//! The desktop side of the hardware 3D view: [`keystone_render`] on eframe's
//! wgpu device, with each view's texture registered with egui.
//!
//! [`ViewParams`] describes a model window with the app's types (camera,
//! selection, partial view, clipping, egui colours); it is turned into the
//! renderer's plain [`SceneInput`] here.

use crate::state::Selection;
use crate::viewport::camera::{Camera, CameraFrame};
use crate::views::{ClipState, Visibility};
use eframe::egui::{self, Color32};
use eframe::egui_wgpu::{self, wgpu};
use keystone_core::Model;
use keystone_render::mesh_builder::SceneStyle;
use keystone_render::picking::ObjectRef;
use keystone_render::{CameraMatrices, ClipPlanes, GfxStats, GridLine, RenderSelection, SceneInput, SceneResults, ViewRenderer};
use std::collections::HashMap;
use std::sync::Arc;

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
    pub style: SceneStyle,
    /// Objects hidden in this window.
    pub visibility: &'a Visibility,
    /// Clip planes and section box of this window.
    pub clip: ClipState,
    /// Draw meshed areas as this analysis mesh (with a key that changes with it).
    pub mesh: Option<(&'a keystone_solver::AnalysisMesh, u64)>,
}

fn linear(c: Color32) -> [f32; 4] {
    let l = egui::Rgba::from(c);
    [l.r(), l.g(), l.b(), 1.0]
}

/// The selected frames and areas, for the renderer.
pub fn render_selection(sel: &Selection) -> RenderSelection<'_> {
    RenderSelection { frames: &sel.frames, areas: &sel.areas }
}

/// The renderer's input for a model window.
pub fn scene_input<'a>(p: &'a ViewParams<'a>) -> SceneInput<'a> {
    let b = p.camera.basis();
    let rect = p.frame.rect;
    let (planes, box_lo, box_hi) = p.clip.gpu_uniforms(p.frame.origin);
    let bg = p.colors.background;
    SceneInput {
        model: p.model,
        model_rev: p.model_rev,
        selection: render_selection(p.selection),
        camera: CameraMatrices {
            view_proj_rel: p.frame.view_proj_rel,
            origin: p.frame.origin,
            eye: p.frame.eye,
            toward_eye: b.toward_eye,
            right: b.right,
            perspective: p.camera.perspective,
            scale: p.camera.scale,
            extent: p.camera.extent,
            size: [rect.width(), rect.height()],
        },
        ppp: p.ppp,
        plane: p.plane,
        hover: p.hover,
        colors: keystone_render::ViewColors {
            background_linear: linear(bg),
            background_gamma: [bg.r() as f32 / 255.0, bg.g() as f32 / 255.0, bg.b() as f32 / 255.0, 1.0],
            grid: linear(p.colors.grid),
            selected: linear(p.colors.selected),
        },
        grid: p.grid,
        results: p.results.as_ref().map(|r| SceneResults { key: r.key, deform: r.deform, contour: r.contour, mesh_contour: r.mesh_contour }),
        deform_scale: p.deform_scale,
        contour_range: p.contour_range,
        fade: p.fade,
        style: &p.style,
        visibility: p.visibility.mask(),
        clip: ClipPlanes { planes, box_lo, box_hi },
        mesh: p.mesh,
    }
}

/// The largest rectangle inside `rect` whose corners sit on physical pixels.
pub fn pixel_aligned(rect: egui::Rect, ppp: f32) -> egui::Rect {
    // Snap with a small tolerance so float noise does not lose a whole pixel.
    let snap_up = |v: f32| (v * ppp - 1e-3).ceil() / ppp;
    let snap_down = |v: f32| (v * ppp + 1e-3).floor() / ppp;
    let min = egui::pos2(snap_up(rect.min.x), snap_up(rect.min.y));
    let max = egui::pos2(snap_down(rect.max.x), snap_down(rect.max.y));
    egui::Rect::from_min_max(min, max.max(min))
}

/// The renderer on egui's device, with each window's texture registered with egui.
pub struct Gfx {
    views: ViewRenderer,
    device: wgpu::Device,
    renderer: Arc<egui::mutex::RwLock<egui_wgpu::Renderer>>,
    textures: HashMap<u32, egui::TextureId>,
}

impl Gfx {
    /// Sets up the pipelines on egui's device; `None` when the device is unsuitable.
    pub fn try_new(rs: &egui_wgpu::RenderState) -> Option<Self> {
        let views = ViewRenderer::try_new(&rs.adapter, rs.device.clone(), rs.queue.clone())?;
        Some(Self { views, device: rs.device.clone(), renderer: rs.renderer.clone(), textures: HashMap::new() })
    }

    pub fn stats(&self) -> GfxStats {
        self.views.stats
    }

    /// Renders model window `key` into its offscreen texture (or keeps the
    /// previous image when nothing changed) and returns the egui texture.
    pub fn render_window(&mut self, key: u32, p: &ViewParams<'_>) -> Option<egui::TextureId> {
        let input = scene_input(p);
        let view = self.views.render_window(key, &input)?;
        if view.new_texture {
            let mut renderer = self.renderer.write();
            let id = match self.textures.get(&key) {
                Some(&id) => {
                    renderer.update_egui_texture_from_wgpu_texture(&self.device, view.texture, wgpu::FilterMode::Nearest, id);
                    id
                }
                None => renderer.register_native_texture(&self.device, view.texture, wgpu::FilterMode::Nearest),
            };
            self.textures.insert(key, id);
        }
        self.textures.get(&key).copied()
    }

    /// The colour scale of contours (Options › Colours…).
    pub fn set_contour_palette(&mut self, palette: keystone_render::colormap::ContourPalette) {
        self.views.set_contour_palette(palette);
    }

    /// Releases the offscreen targets of a closed model window.
    pub fn free_window(&mut self, key: u32) {
        self.views.free_window(key);
        if let Some(id) = self.textures.remove(&key) {
            self.renderer.write().free_texture(&id);
        }
    }

    /// Number of model windows holding GPU resources.
    pub fn window_count(&self) -> usize {
        self.views.window_count()
    }

    /// Submits the views encoded this frame (one `queue.submit`).
    pub fn end_frame(&mut self) {
        self.views.end_frame();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};
    use glam::DVec3;
    use keystone_core::{AreaId, FrameId, JointId};
    use keystone_render::GfxCaps;
    use std::collections::BTreeSet;

    // The renderer takes plain inputs; these wrappers feed it the app's types.
    fn globals(p: &ViewParams<'_>, caps: &GfxCaps, n_frames: u32) -> keystone_render::Globals {
        keystone_render::globals(&scene_input(p), caps, n_frames)
    }
    fn selection_key(sel: &Selection) -> u64 {
        keystone_render::selection_key(&render_selection(sel))
    }
    fn flags_key(sel: &Selection, vis: &Visibility) -> u64 {
        keystone_render::flags_key(&render_selection(sel), &vis.mask())
    }
    fn selection_flags(frames: &[FrameId], areas: &[AreaId], sel: &Selection, vis: &Visibility) -> Vec<u32> {
        keystone_render::selection_flags(frames, areas, &render_selection(sel), &vis.mask())
    }
    fn pixel_size(rect: egui::Rect, ppp: f32) -> [u32; 2] {
        keystone_render::pixel_size([rect.width(), rect.height()], ppp)
    }

    #[test]
    fn flags_follow_instance_order_and_selection() {
        let frames = [FrameId(3), FrameId(1), FrameId(2)];
        let areas = [AreaId(5), AreaId(4)];
        let sel = Selection {
            joints: BTreeSet::new(),
            frames: [FrameId(1)].into_iter().collect(),
            areas: [AreaId(4)].into_iter().collect(),
            ..Default::default()
        };
        let vis = Visibility::default();
        assert_eq!(selection_flags(&frames, &areas, &sel, &vis), vec![0, 1, 0, 0, 1]);
        let mut other = sel.clone();
        assert_eq!(selection_key(&sel), selection_key(&other));
        other.frames.insert(FrameId(2));
        assert_ne!(selection_key(&sel), selection_key(&other));
        // Joints do not affect the GPU flags.
        let mut joints = sel.clone();
        joints.joints.insert(JointId(9));
        assert_eq!(selection_key(&sel), selection_key(&joints));
        assert_eq!(flags_key(&sel, &vis), flags_key(&joints, &vis));
    }

    #[test]
    fn hidden_objects_get_bit_one() {
        let mut m = Model::new("v");
        let mat = m.materials.insert(keystone_core::Material::steel("S", 355e6, 510e6));
        let sec = m.sections.insert(keystone_core::FrameSection::new("R", mat, keystone_core::SectionShape::Rectangle { depth: 0.4, width: 0.2 }));
        let f1 = m.add_frame_between([0.0; 3], [5.0, 0.0, 0.0], sec);
        let f2 = m.add_frame_between([0.0; 3], [0.0, 5.0, 0.0], sec);
        let sel = Selection { frames: [f1].into_iter().collect(), ..Default::default() };
        let mut vis = Visibility::default();
        let key = flags_key(&sel, &vis);
        vis.hide_selection(&m, &sel);
        assert_ne!(flags_key(&sel, &vis), key);
        assert_eq!(selection_flags(&[f1, f2], &[], &sel, &vis), vec![3, 0]);
        vis.show_only_selection(&m, &Selection { frames: [f2].into_iter().collect(), ..Default::default() });
        assert_eq!(selection_flags(&[f1, f2], &[], &Selection::default(), &vis), vec![2, 0]);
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
            mesh: None,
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

    #[test]
    fn aligned_rect_sits_on_pixels_inside_the_original() {
        for ppp in [1.0f32, 1.5, 2.0, 1.25] {
            let r = egui::Rect::from_min_size(pos2(240.3, 61.7), vec2(801.6, 590.2));
            let a = pixel_aligned(r, ppp);
            assert!(r.expand(1e-3).contains_rect(a), "{ppp}: {a:?} not inside {r:?}");
            for v in [a.min.x, a.min.y, a.max.x, a.max.y] {
                assert!(((v * ppp) - (v * ppp).round()).abs() < 1e-3, "{ppp}: {v} not on a pixel");
            }
            assert!(r.width() - a.width() < 2.0 / ppp + 1e-3);
            let px = pixel_size(a, ppp);
            assert!((px[0] as f32 - a.width() * ppp).abs() < 1e-3);
        }
        let exact = egui::Rect::from_min_size(pos2(240.0, 60.0), vec2(800.0, 600.0));
        assert_eq!(pixel_aligned(exact, 1.0), exact);
        assert_eq!(pixel_size(exact, 2.0), [1600, 1200]);
    }
}
