// Keystone hardware view: instanced frame members, shell slabs, their edges
// and the grid. Positions are relative to the scene origin (f32); depth is
// reversed (near = 1, far = 0).

struct Globals {
    view_proj: mat4x4<f32>,
    // xyz: eye relative to the origin; w: 1 for perspective, 0 for orthographic.
    eye: vec4<f32>,
    // xyz: unit direction towards the eye (orthographic headlight); w: pixels per metre.
    toward_eye: vec4<f32>,
    // xyz: unit key-light direction; w: ambient term.
    key_light: vec4<f32>,
    // xyz: unit fill-light direction; w: headlight weight.
    fill_light: vec4<f32>,
    // x: axis of the view plane (negative = 3D view), y: its coordinate, z: tolerance.
    plane: vec4<f32>,
    // Edge depth nudge: z' = z * x + w * y.
    depth_bias: vec4<f32>,
    // x: hovered kind (0 none, 1 frame, 2 area), y: hovered id, z: 1 when the
    // target encodes sRGB itself, w: number of frame instances.
    info: vec4<u32>,
    // x: deflection scale (0 = undeformed), y/z: contour range, w: 1 = contours on areas.
    results: vec4<f32>,
    // x: fade of frames towards grey, y: fade of areas.
    fade: vec4<f32>,
    selected: vec4<f32>,
    edge: vec4<f32>,
    grid: vec4<f32>,
    // Clip planes: a point p is kept when dot(xyz, p) <= w (unused planes: 0, 1).
    clip: array<vec4<f32>, 3>,
    // Section box: xyz minimum, w = 1 when the box is on.
    box_lo: vec4<f32>,
    // xyz maximum, w = 1 when anything clips.
    box_hi: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;

// Bit 0: selected; bit 1: hidden in this window.
@group(1) @binding(0) var<storage, read> flags: array<u32>;
// FRAME_SAMPLES deflections per frame instance (global axes).
@group(1) @binding(1) var<storage, read> deflections: array<vec4<f32>>;
// Translations per joint (scene joint order).
@group(1) @binding(2) var<storage, read> joint_disp: array<vec4<f32>>;
// Contour value at the four corners of each area instance.
@group(1) @binding(3) var<storage, read> area_values: array<vec4<f32>>;
@group(1) @binding(4) var ramp: texture_2d<f32>;
@group(1) @binding(5) var ramp_sampler: sampler;

const FRAME_SAMPLES: u32 = 9u;

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    // Bilinear coordinates on an area (for contours).
    @location(3) uv: vec2<f32>,
    @location(4) @interpolate(flat) values: vec4<f32>,
    @location(5) @interpolate(flat) contour: u32,
};

fn linear_from_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn srgb_from_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn unpack_rgb(c: u32) -> vec3<f32> {
    let v = vec3<f32>(f32(c & 255u), f32((c >> 8u) & 255u), f32((c >> 16u) & 255u)) / 255.0;
    return linear_from_srgb(v);
}

fn output(c: vec3<f32>) -> vec4<f32> {
    let k = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    if g.info.z == 1u {
        return vec4<f32>(k, 1.0);
    }
    return vec4<f32>(srgb_from_linear(k), 1.0);
}

fn in_plane(p: vec3<f32>) -> bool {
    if g.plane.x < 0.0 {
        return true;
    }
    let axis = u32(g.plane.x + 0.5);
    return abs(p[axis] - g.plane.y) <= g.plane.z;
}

// True when p (origin-relative) lies outside the window's clip region.
fn clipped(p: vec3<f32>) -> bool {
    if g.box_hi.w < 0.5 {
        return false;
    }
    if dot(g.clip[0].xyz, p) > g.clip[0].w || dot(g.clip[1].xyz, p) > g.clip[1].w || dot(g.clip[2].xyz, p) > g.clip[2].w {
        return true;
    }
    return g.box_lo.w > 0.5 && (any(p < g.box_lo.xyz) || any(p > g.box_hi.xyz));
}

// Final colour of an object: faded when results are shown, tinted when selected or hovered.
fn object_color(base: vec3<f32>, fade: f32, selected: bool, hovered: bool) -> vec3<f32> {
    var c = mix(base, vec3<f32>(0.32, 0.34, 0.38), fade);
    if selected {
        c = mix(c, g.selected.rgb, 0.7);
    }
    if hovered {
        c = mix(c, vec3<f32>(1.0), 0.4);
    }
    return c;
}

fn safe_normalize(v: vec3<f32>) -> vec3<f32> {
    let l = length(v);
    if l > 1e-20 {
        return v / l;
    }
    return vec3<f32>(0.0);
}

const HIDDEN: vec4<f32> = vec4<f32>(0.0, 0.0, -2.0, 1.0);

// ---- frames -------------------------------------------------------------------

struct FrameIn {
    @location(0) yz: vec2<f32>,
    @location(1) t: f32,
    @location(2) n_local: vec3<f32>,
    @location(3) origin: vec3<f32>,
    @location(4) length: f32,
    @location(5) e1: vec3<f32>,
    @location(6) object: u32,
    @location(7) e2: vec3<f32>,
    @location(8) color: u32,
    @location(9) e3: vec3<f32>,
};

fn frame_vertex(v: FrameIn, inst: u32) -> VOut {
    var out: VOut;
    out.uv = vec2<f32>(0.0);
    out.values = vec4<f32>(0.0);
    out.contour = 0u;
    let end = v.origin + v.e1 * v.length;
    if !(in_plane(v.origin) && in_plane(end)) || (flags[inst] & 2u) != 0u {
        out.clip = HIDDEN;
        out.world = vec3<f32>(0.0);
        out.normal = vec3<f32>(0.0, 0.0, 1.0);
        out.color = vec3<f32>(0.0);
        return out;
    }
    var p = v.origin + v.e1 * (v.t * v.length) + v.e2 * v.yz.x + v.e3 * v.yz.y;
    if g.results.x != 0.0 {
        let k = min(u32(round(v.t * f32(FRAME_SAMPLES - 1u))), FRAME_SAMPLES - 1u);
        p = p + deflections[inst * FRAME_SAMPLES + k].xyz * g.results.x;
    }
    out.world = p;
    out.clip = g.view_proj * vec4<f32>(p, 1.0);
    out.normal = v.e1 * v.n_local.x + v.e2 * v.n_local.y + v.e3 * v.n_local.z;
    let selected = (flags[inst] & 1u) != 0u;
    let hovered = g.info.x == 1u && g.info.y == v.object;
    out.color = object_color(unpack_rgb(v.color), g.fade.x, selected, hovered);
    return out;
}

@vertex
fn vs_frame(v: FrameIn, @builtin(instance_index) inst: u32) -> VOut {
    return frame_vertex(v, inst);
}

fn edge_color(base: vec3<f32>, selected: bool) -> vec3<f32> {
    if selected {
        return g.selected.rgb;
    }
    return base * g.edge.w + g.edge.rgb;
}

fn nudge(clip: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(clip.xy, clip.z * g.depth_bias.x + clip.w * g.depth_bias.y, clip.w);
}

@vertex
fn vs_frame_edge(v: FrameIn, @builtin(instance_index) inst: u32) -> VOut {
    var out = frame_vertex(v, inst);
    out.clip = nudge(out.clip);
    let selected = (flags[inst] & 1u) != 0u;
    let base = mix(unpack_rgb(v.color), vec3<f32>(0.32, 0.34, 0.38), g.fade.x);
    out.color = edge_color(base, selected);
    return out;
}

// ---- areas --------------------------------------------------------------------

struct AreaIn {
    @location(0) uvw: vec2<f32>,
    @location(1) w: f32,
    @location(2) n_local: vec3<f32>,
    @location(3) p0: vec3<f32>,
    @location(4) p1: vec3<f32>,
    @location(5) p2: vec3<f32>,
    @location(6) p3: vec3<f32>,
    @location(7) thickness: f32,
    @location(8) color: u32,
    @location(9) object: u32,
    @location(10) joints: vec4<u32>,
};

fn area_vertex(v: AreaIn, inst: u32) -> VOut {
    var out: VOut;
    out.uv = v.uvw;
    out.values = vec4<f32>(0.0);
    out.contour = 0u;
    if !(in_plane(v.p0) && in_plane(v.p1) && in_plane(v.p2) && in_plane(v.p3)) || (flags[g.info.w + inst] & 2u) != 0u {
        out.clip = HIDDEN;
        out.world = vec3<f32>(0.0);
        out.normal = vec3<f32>(0.0, 0.0, 1.0);
        out.color = vec3<f32>(0.0);
        return out;
    }
    var c0 = v.p0;
    var c1 = v.p1;
    var c2 = v.p2;
    var c3 = v.p3;
    if g.results.x != 0.0 {
        let s = g.results.x;
        c0 = c0 + joint_disp[v.joints.x].xyz * s;
        c1 = c1 + joint_disp[v.joints.y].xyz * s;
        c2 = c2 + joint_disp[v.joints.z].xyz * s;
        c3 = c3 + joint_disp[v.joints.w].xyz * s;
    }
    // Shell local axis 3 from the corner diagonals (triangles repeat corner 2).
    var n: vec3<f32>;
    if all(v.p3 == v.p2) {
        n = cross(c1 - c0, c2 - c0);
    } else {
        n = cross(c2 - c0, c3 - c1);
    }
    n = safe_normalize(n);
    let u = v.uvw.x;
    let w = v.uvw.y;
    let mid = c0 * ((1.0 - u) * (1.0 - w)) + c1 * (u * (1.0 - w)) + c2 * (u * w) + c3 * ((1.0 - u) * w);
    let p = mid + n * (v.w * v.thickness);
    out.world = p;
    out.clip = g.view_proj * vec4<f32>(p, 1.0);
    // In-plane side normals: n_local.xy along the (u, v) edges of the patch.
    let du = (c1 - c0) * (1.0 - w) + (c2 - c3) * w;
    let dv = (c3 - c0) * (1.0 - u) + (c2 - c1) * u;
    let side = safe_normalize(cross(dv, n)) * v.n_local.x + safe_normalize(cross(n, du)) * v.n_local.y;
    out.normal = side + n * v.n_local.z;
    let selected = (flags[g.info.w + inst] & 1u) != 0u;
    let hovered = g.info.x == 2u && g.info.y == v.object;
    if g.results.w > 0.5 {
        out.values = area_values[inst];
        out.contour = 1u;
    }
    out.color = object_color(unpack_rgb(v.color), g.fade.y, selected, hovered);
    if selected && out.contour == 1u {
        out.contour = 2u;
    }
    return out;
}

@vertex
fn vs_area(v: AreaIn, @builtin(instance_index) inst: u32) -> VOut {
    return area_vertex(v, inst);
}

@vertex
fn vs_area_edge(v: AreaIn, @builtin(instance_index) inst: u32) -> VOut {
    var out = area_vertex(v, inst);
    out.clip = nudge(out.clip);
    let selected = (flags[g.info.w + inst] & 1u) != 0u;
    let base = mix(unpack_rgb(v.color), vec3<f32>(0.32, 0.34, 0.38), g.fade.y);
    out.color = edge_color(base, selected);
    out.contour = 0u;
    return out;
}

// ---- shading ------------------------------------------------------------------

@fragment
fn fs_solid(in: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if clipped(in.world) {
        discard;
    }
    var n = safe_normalize(in.normal);
    if !front {
        n = -n;
    }
    var to_eye = g.toward_eye.xyz;
    if g.eye.w > 0.5 {
        to_eye = normalize(g.eye.xyz - in.world);
    }
    var base = in.color;
    if in.contour > 0u {
        let u = in.uv.x;
        let w = in.uv.y;
        let val = in.values.x * (1.0 - u) * (1.0 - w) + in.values.y * u * (1.0 - w) + in.values.z * u * w + in.values.w * (1.0 - u) * w;
        let span = g.results.z - g.results.y;
        var t = 0.5;
        if span > 0.0 {
            t = clamp((val - g.results.y) / span, 0.0, 1.0);
        }
        base = textureSampleLevel(ramp, ramp_sampler, vec2<f32>(t * (255.0 / 256.0) + 0.5 / 256.0, 0.5), 0.0).rgb;
        if in.contour == 2u {
            base = mix(base, g.selected.rgb, 0.5);
        }
    }
    let head = abs(dot(n, to_eye));
    let key = max(dot(n, g.key_light.xyz), 0.0);
    let fill = max(dot(n, g.fill_light.xyz), 0.0);
    let half_vec = normalize(to_eye + g.key_light.xyz);
    let spec = pow(max(dot(n, half_vec), 0.0), 48.0) * 0.10;
    let light = g.key_light.w + 0.72 * key + 0.25 * fill + g.fill_light.w * head;
    if !front && g.box_hi.w > 0.5 {
        // Inside of a solid seen through a cut: drawn flat, like a section cap.
        return output(base * 0.62);
    }
    return output(base * light + vec3<f32>(spec));
}

@fragment
fn fs_flat(in: VOut) -> @location(0) vec4<f32> {
    if clipped(in.world) {
        discard;
    }
    return output(in.color);
}

// ---- grid ---------------------------------------------------------------------

struct GridIn {
    @location(0) pos: vec3<f32>,
    // Distance along a dashed line in metres; negative for solid lines.
    @location(1) dist: f32,
};

struct GridOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) dist: f32,
};

@vertex
fn vs_grid(v: GridIn) -> GridOut {
    var out: GridOut;
    out.clip = g.view_proj * vec4<f32>(v.pos, 1.0);
    out.dist = v.dist;
    return out;
}

@fragment
fn fs_grid(in: GridOut) -> @location(0) vec4<f32> {
    if in.dist >= 0.0 {
        // 4 px dashes with 6 px gaps at the target depth.
        let phase = fract(in.dist * g.toward_eye.w / 10.0);
        if phase > 0.4 {
            discard;
        }
    }
    return output(g.grid.rgb);
}
