//! Plain inputs of the renderer: what a front end (desktop or iPad) hands over
//! for one view, without any UI-toolkit types.

use crate::mesh_builder::SceneStyle;
use crate::picking::ObjectRef;
use crate::scene::SceneResults;
use glam::{DVec3, Mat4};
use keystone_core::{AreaId, FrameId, Model};
use std::collections::BTreeSet;

/// How frames and areas are coloured in the model windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorMode {
    /// One colour per frame section and per shell section.
    #[default]
    Section,
    /// One colour per material.
    Material,
    /// Columns, beams, braces, slabs and walls.
    ObjectType,
    /// The colour of the (first) group holding the object; grey outside groups.
    Group,
}

/// World-space ray; `dir` is unit length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: DVec3,
    pub dir: DVec3,
}

impl Ray {
    pub fn at(&self, t: f64) -> DVec3 {
        self.origin + self.dir * t
    }
}

/// A straight grid line in world coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridLine {
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub dashed: bool,
}

/// The selected frames and areas (joints are drawn by the front end).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderSelection<'a> {
    pub frames: &'a BTreeSet<FrameId>,
    pub areas: &'a BTreeSet<AreaId>,
}

/// Frames and areas hidden in one view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisibilityMask<'a> {
    pub hidden_frames: &'a BTreeSet<FrameId>,
    pub hidden_areas: &'a BTreeSet<AreaId>,
    /// Identifies the contents (equal revisions mean equal masks).
    pub rev: u64,
}

impl VisibilityMask<'_> {
    pub fn frame_visible(&self, id: FrameId) -> bool {
        !self.hidden_frames.contains(&id)
    }

    pub fn area_visible(&self, id: AreaId) -> bool {
        !self.hidden_areas.contains(&id)
    }
}

/// Clip planes and section box as GPU half-spaces relative to the camera
/// origin: `(normal, offset)` per plane (`[0, 0, 0, 1]` keeps everything), the
/// box corners with `box_lo.w = 1` when the box is on and `box_hi.w = 1` when
/// any clipping is on.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ClipPlanes {
    pub planes: [[f32; 4]; 3],
    pub box_lo: [f32; 4],
    pub box_hi: [f32; 4],
}

/// Camera of one view, as the GPU needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraMatrices {
    /// (World − `origin`) → clip (reverse-Z), single precision.
    pub view_proj_rel: Mat4,
    /// Camera origin (`scene_origin(model)`), world coordinates.
    pub origin: DVec3,
    pub eye: DVec3,
    /// Unit vector from the target towards the eye.
    pub toward_eye: DVec3,
    /// Unit vector to the right on screen.
    pub right: DVec3,
    pub perspective: bool,
    /// Pixels per metre at the target.
    pub scale: f64,
    /// Half the depth range of an orthographic view.
    pub extent: f64,
    /// Size of the view in logical pixels.
    pub size: [f32; 2],
}

/// Colours of one view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewColors {
    /// Background in linear RGB (used when textures can be viewed as sRGB).
    pub background_linear: [f32; 4],
    /// Background as gamma-encoded RGB in 0..1 (used otherwise).
    pub background_gamma: [f32; 4],
    /// Grid lines, linear RGB.
    pub grid: [f32; 4],
    /// Selected objects, linear RGB.
    pub selected: [f32; 4],
}

/// Everything one view needs for a frame.
pub struct SceneInput<'a> {
    pub model: &'a Model,
    pub model_rev: u64,
    pub selection: RenderSelection<'a>,
    pub camera: CameraMatrices,
    /// Physical pixels per logical pixel.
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
    pub style: &'a SceneStyle,
    /// Objects hidden in this view.
    pub visibility: VisibilityMask<'a>,
    /// Clip planes and section box of this view.
    pub clip: ClipPlanes,
    /// Draw the meshed areas as this analysis mesh, with a key that changes
    /// whenever the mesh does (`None`: areas drawn as objects).
    pub mesh: Option<(&'a keystone_solver::AnalysisMesh, u64)>,
}
