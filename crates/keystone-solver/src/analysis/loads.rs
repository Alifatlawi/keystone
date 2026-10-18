//! Conversion of load patterns into per-element and per-joint case loads.

use crate::elements::frame::{DistLoad, ElemLoads, FrameElement, PointLoad};
use crate::elements::shell::ShellLoads;
use super::frame_mesh::{self};
use super::prepared::Prepared;
use keystone_core::*;
use nalgebra::Vector3;

pub(crate) struct CaseLoads {
    pub(crate) elements: Vec<ElemLoads>,
    pub(crate) shells: Vec<ShellLoads>,
    pub(crate) joint: Vec<[f64; 6]>,
    pub(crate) prescribed: Vec<[f64; 6]>,
}

impl<'a> Prepared<'a> {
    pub(crate) fn empty_loads(&self) -> CaseLoads {
        let nj = self.node_count();
        CaseLoads {
            elements: vec![ElemLoads::default(); self.elements.len()],
            shells: vec![ShellLoads::default(); self.shells.len()],
            joint: vec![[0.0; 6]; nj],
            prescribed: vec![[0.0; 6]; nj],
        }
    }

    /// Converts pattern loads into per-element local loads and joint load vectors.
    pub(crate) fn case_loads(&self, factors: &[PatternFactor], warnings: &mut Vec<Message>, case: &str) -> CaseLoads {
        self.case_loads_with(factors, warnings, case, true, true)
    }

    /// Gravity load per joint (positive downward, −Z) of one pattern: its
    /// joint loads plus the equivalent joint loads of its frame and area loads
    /// and self weight (the fixed-end forces of each element, so the loads of
    /// a member are shared between its joints by statics). Imposed
    /// displacements are not loads and are left out.
    pub(crate) fn gravity_joint_loads(&self, pattern: PatternId, warnings: &mut Vec<Message>, case: &str) -> Vec<f64> {
        let loads = self.case_loads_with(&[PatternFactor { pattern, factor: 1.0 }], warnings, case, false, true);
        let mut fz: Vec<f64> = loads.joint.iter().map(|l| l[2]).collect();
        for (e, el) in self.elements.iter().enumerate() {
            if loads.elements[e].is_empty() {
                continue;
            }
            let (_, f0) = el.local_matrices(0.0, &loads.elements[e]);
            let fg = -(el.transformation().transpose() * f0);
            for (n, &j) in self.element_joints[e].iter().enumerate() {
                fz[j] += fg[6 * n + 2];
            }
        }
        for (s, sh) in self.shells.iter().enumerate() {
            if loads.shells[s].is_empty() {
                continue;
            }
            let (_, f0) = sh.local_matrices(&loads.shells[s]);
            let fg = -(sh.transformation().transpose() * f0);
            for (n, &j) in self.shell_joints[s].iter().enumerate() {
                fz[j] += fg[6 * n + 2];
            }
        }
        fz.iter().map(|v| -v).collect()
    }

    /// `notional`: add the notional loads of notional patterns; `self_weight`:
    /// add the self weight of patterns with a self-weight multiplier.
    pub(crate) fn case_loads_with(
        &self,
        factors: &[PatternFactor],
        warnings: &mut Vec<Message>,
        case: &str,
        notional: bool,
        self_weight: bool,
    ) -> CaseLoads {
        let mut out = self.empty_loads();
        for pf in factors {
            let f = pf.factor;
            let Some(pattern) = self.model.patterns.get(pf.pattern) else { continue };
            if let Some(n) = pattern.notional.filter(|_| notional) {
                // AISC 360-16 C2.2b: Ni = ratio·Yi at every joint carrying gravity.
                let yi = self.gravity_joint_loads(n.gravity, warnings, case);
                for (j, y) in yi.iter().enumerate() {
                    out.joint[j][n.direction.index()] += n.ratio * y * f;
                }
            }
            if self_weight && pattern.self_weight != 0.0 {
                for (e, el) in self.elements.iter().enumerate() {
                    let factor = pattern.self_weight * f;
                    match &el.varying {
                        None => {
                            let w = el.props.weight_per_length * factor;
                            push_dist(&mut out.elements[e], el, LoadDirection::Gravity, 0.0, el.length, w, w);
                        }
                        // A tapered element: piecewise linear along it.
                        Some(v) => {
                            let scale = if v.nominal.weight_per_length > 0.0 { el.props.weight_per_length / v.nominal.weight_per_length } else { 1.0 };
                            for (a, b, wa, wb) in v.weight_pieces() {
                                push_dist(&mut out.elements[e], el, LoadDirection::Gravity, a, b, wa * scale * factor, wb * scale * factor);
                            }
                        }
                    }
                }
                for (s, shell) in self.shells.iter().enumerate() {
                    out.shells[s].pressure[2] -= shell.weight_per_area * pattern.self_weight * f;
                }
            }
            for l in self.model.joint_loads.iter().filter(|l| l.pattern == pf.pattern) {
                let j = self.joint_index[&l.joint];
                // Loads in joint local axes or a user system turn to global here.
                let values = self.model.joint_load_values(l);
                for d in 0..6 {
                    out.joint[j][d] += values[d] * f;
                }
            }
            for l in self.model.joint_displacements.iter().filter(|l| l.pattern == pf.pattern) {
                let j = self.joint_index[&l.joint];
                let joint = &self.model.joints[l.joint];
                for d in 0..6 {
                    if l.values[d] == 0.0 {
                        continue;
                    }
                    // At a joint with local axes, restraints and imposed
                    // displacements are local (rotated to global below).
                    if joint.restraint[d] {
                        out.prescribed[j][d] += l.values[d] * f;
                    } else {
                        warnings.push(
                            Message::warning(format!(
                                "Case '{case}': the imposed displacement at joint '{}' in {} is ignored because the joint is not restrained in {}",
                                joint.name, DOF_LABELS[d], DOF_LABELS[d]
                            ))
                            .object(keystone_core::message::ObjectRef::Joint(l.joint))
                            .help(format!("Restrain joint '{}' in {} (Assign › Joint restraints) or remove the displacement.", joint.name, DOF_LABELS[d])),
                        );
                    }
                }
            }
            for l in self.model.frame_loads.iter().filter(|l| l.pattern == pf.pattern) {
                // Loads are given on the object; map them onto its pieces exactly.
                let pieces = &self.frame_pieces[self.frame_index[&l.frame]];
                let lengths: Vec<f64> = pieces.iter().map(|p| self.elements[p.element].length).collect();
                // Absolute distances are lengths along the frame object.
                let kind = if l.absolute { l.relative_kind(self.model.frame_length(l.frame)) } else { l.kind.clone() };
                // By joint pattern: the pattern's value at the middle of each
                // piece (linear between the end joints, or the formula).
                let (pi, pj) = self.model.frame_endpoints(l.frame);
                // X, Y, Z of a user system (None: global).
                let axes = self.model.load_axes(l.system.as_deref()).map(|s| s.axes);
                let axes = axes.as_ref();
                let scale = |p: &frame_mesh::Piece| -> f64 {
                    match l.joint_pattern.filter(|_| l.kind.takes_joint_pattern()) {
                        None => 1.0,
                        Some(id) => {
                            let t = 0.5 * (p.t0 + p.t1);
                            let x = std::array::from_fn(|k| pi[k] + (pj[k] - pi[k]) * t);
                            self.model.joint_pattern_on_frame(id, l.frame, x)
                        }
                    }
                };
                match kind {
                    FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                        let (mut a, mut b) = (start.clamp(0.0, 1.0), end.clamp(0.0, 1.0));
                        // Per projected length: value × |e₁ × d| per true length
                        // (the pieces of a straight frame are collinear; each
                        // segment of a curved frame has its own factor).
                        let factor_of = |e: usize| {
                            let rot = &self.elements[e].rot;
                            l.intensity_factor_in([rot[(0, 0)], rot[(0, 1)], rot[(0, 2)]], axes)
                        };
                        let curved = l.projected && self.model.frame_is_curved(l.frame);
                        let factor = if curved { 1.0 } else { factor_of(pieces[0].element) };
                        let (mut wa, mut wb) = (value_start * f * factor, value_end * f * factor);
                        if b < a {
                            std::mem::swap(&mut a, &mut b);
                            std::mem::swap(&mut wa, &mut wb);
                        }
                        for seg in frame_mesh::split_distributed(pieces, &lengths, a, b, wa, wb) {
                            let e = pieces[seg.piece].element;
                            let r = if curved { factor_of(e) } else { 1.0 };
                            push_dist_in(&mut out.elements[e], &self.elements[e], direction, axes, seg.a, seg.b, seg.wa * r, seg.wb * r);
                        }
                    }
                    FrameLoadKind::Point { direction, at, value } => {
                        let (k, x) = frame_mesh::locate_point(pieces, &lengths, at.clamp(0.0, 1.0));
                        let e = pieces[k].element;
                        for (dir, c) in direction_components_in(direction, axes, &self.elements[e].rot).into_iter().enumerate() {
                            if c != 0.0 {
                                out.elements[e].point.push(PointLoad { dir, x, p: c * value * f });
                            }
                        }
                    }
                    FrameLoadKind::Temperature { delta } => {
                        for p in pieces {
                            let el = &self.elements[p.element];
                            out.elements[p.element].thermal_force += el.props.thermal_per_degree * delta * f * scale(p);
                        }
                    }
                    FrameLoadKind::PointMoment { direction, at, value } => {
                        let (k, x) = frame_mesh::locate_point(pieces, &lengths, at.clamp(0.0, 1.0));
                        let e = pieces[k].element;
                        // A moment about an axis turns like a force along it.
                        // (About gravity: about global −Z, whatever the system.)
                        let axis = if direction == LoadDirection::Gravity { LoadDirection::GlobalZ } else { direction };
                        let sign = if direction == LoadDirection::Gravity { -1.0 } else { 1.0 };
                        let axes = if direction == LoadDirection::Gravity { None } else { axes };
                        for (dir, c) in direction_components_in(axis, axes, &self.elements[e].rot).into_iter().enumerate() {
                            if c != 0.0 {
                                out.elements[e].moment.push(PointLoad { dir, x, p: sign * c * value * f });
                            }
                        }
                    }
                    FrameLoadKind::Strain { strain, value } => {
                        // Imposed strain ε (or Δ over the flexible length):
                        // the restrained force E·A·ε, like a temperature.
                        // Curvatures in the sign of the moment causing
                        // them: about 3 is d²u2/ds², about 2 is −d²u3/ds².
                        let flexible: f64 = pieces.iter().map(|p| self.elements[p.element].flex_length()).sum();
                        for p in pieces {
                            let el = &self.elements[p.element];
                            let v = value * f * scale(p);
                            let loads = &mut out.elements[p.element];
                            match strain {
                                FrameStrain::Axial => loads.thermal_force += el.props.ea_restrained * v,
                                FrameStrain::Elongation if flexible > 0.0 => loads.thermal_force += el.props.ea_restrained * v / flexible,
                                FrameStrain::Elongation => {}
                                FrameStrain::Curvature3 => loads.curvature_strain[0] += v,
                                FrameStrain::Curvature2 => loads.curvature_strain[1] -= v,
                            }
                        }
                    }
                    FrameLoadKind::TemperatureGradient { direction, delta } => {
                        // Free curvature −α·ΔT/h: the hotter + face lengthens,
                        // so the member bends away from it.
                        let frame = &self.model.frames[l.frame];
                        let Some(section) = self.model.sections.get(frame.section) else { continue };
                        let alpha = self.model.materials.get(section.material).map_or(0.0, |m| m.alpha);
                        let (depth, width) = section.shape.outline();
                        let (slot, h) = match direction {
                            LoadDirection::Local3 => (1, width),
                            _ => (0, depth),
                        };
                        if h > 0.0 {
                            for p in pieces {
                                out.elements[p.element].curvature[slot] -= alpha * delta * f * scale(p) / h;
                            }
                        }
                    }
                }
            }
            for (k, l) in self.model.free_loads.iter().enumerate().filter(|(_, l)| l.pattern == pf.pattern) {
                self.add_free_load(k, l, f, &mut out, warnings, case);
            }
            for l in self.model.opening_loads.iter().filter(|l| l.pattern == pf.pattern) {
                self.add_opening_load(l, f, &mut out, warnings, case);
            }
            for l in self.model.area_loads.iter().filter(|l| l.pattern == pf.pattern) {
                // The load of an area object applies to each of its elements.
                if let AreaLoadKind::Linear { points, values, .. } = &l.kind {
                    if linear_gradient(points, values).is_none() {
                        let name = self.model.areas.get(l.area).map_or("?", |a| a.name.as_str());
                        warnings.push(
                            Message::warning(format!("Case '{case}': the linear load on area '{name}' is ignored because its three points are in a line"))
                                .object(keystone_core::message::ObjectRef::Area(l.area))
                                .help("Give three points that span a plane (Assign › Area loads…)."),
                        );
                        continue;
                    }
                }
                let by_pattern = l.joint_pattern.filter(|_| l.kind.takes_joint_pattern());
                if let Some(id) = by_pattern {
                    if !self.model.joint_patterns.contains(id) {
                        let name = self.model.areas.get(l.area).map_or("?", |a| a.name.as_str());
                        warnings.push(
                            Message::warning(format!("Case '{case}': a load on area '{name}' uses a joint pattern that no longer exists and is ignored"))
                                .object(keystone_core::message::ObjectRef::Area(l.area)),
                        );
                        continue;
                    }
                }
                // X, Y, Z of a user system (None: global).
                let axes = self.model.load_axes(l.system.as_deref()).map(|s| s.axes);
                for s in self.area_shells[self.area_index[&l.area]].clone() {
                    let rot = &self.shells[s].rot;
                    let g = l.kind.direction().map(|direction| match (direction, &axes) {
                        (LoadDirection::GlobalX, Some(a)) => Vector3::from(a[0]),
                        (LoadDirection::GlobalY, Some(a)) => Vector3::from(a[1]),
                        (LoadDirection::GlobalZ, Some(a)) => Vector3::from(a[2]),
                        _ => match direction {
                        LoadDirection::Local1 => rot.row(0).transpose(),
                        LoadDirection::Local2 => rot.row(1).transpose(),
                        LoadDirection::Local3 => rot.row(2).transpose(),
                        LoadDirection::GlobalX => Vector3::x(),
                        LoadDirection::GlobalY => Vector3::y(),
                        LoadDirection::GlobalZ => Vector3::z(),
                        LoadDirection::Gravity => -Vector3::z(),
                        },
                    });
                    // Per projected area: value × |n·d| per true area.
                    let factor = l.intensity_factor_in([rot[(2, 0)], rot[(2, 1)], rot[(2, 2)]], axes.as_ref());
                    let nodes = &self.shell_joints[s];
                    let corner_node = |corner: usize| nodes[corner.min(nodes.len() - 1)];
                    // The joint pattern's value at each corner (1 without a pattern).
                    let pv: [f64; 4] = match by_pattern {
                        None => [1.0; 4],
                        Some(id) => std::array::from_fn(|c| self.joint_pattern_at_node(id, l.area, corner_node(c))),
                    };
                    let (alpha, thickness) = (self.shells[s].alpha, self.shells[s].thickness);
                    let loads = &mut out.shells[s];
                    let mut add_strain = |component: usize, value: f64| {
                        for (c, v) in pv.iter().enumerate() {
                            loads.strain[c][component] += value * v;
                        }
                    };
                    match l.kind {
                        AreaLoadKind::Uniform { value, .. } if by_pattern.is_none() => {
                            let g = g.expect("force load");
                            for k in 0..3 {
                                out.shells[s].pressure[k] += g[k] * value * f * factor;
                            }
                        }
                        AreaLoadKind::Temperature { delta } if by_pattern.is_none() => out.shells[s].delta_t += delta * f,
                        AreaLoadKind::Temperature { delta } => {
                            // A temperature field: the membrane strain α·T at each corner.
                            let e = alpha * delta * f;
                            add_strain(0, e);
                            add_strain(1, e);
                        }
                        AreaLoadKind::TemperatureGradient { delta } => {
                            // Free curvature α·ΔT/t (the hotter +3 face lengthens).
                            if thickness > 0.0 {
                                let k = alpha * delta * f / thickness;
                                add_strain(3, k);
                                add_strain(4, k);
                            }
                        }
                        AreaLoadKind::Strain { strain, value } => add_strain(strain.index(), value * f),
                        AreaLoadKind::Uniform { .. } | AreaLoadKind::Linear { .. } | AreaLoadKind::Hydrostatic { .. } | AreaLoadKind::ZProfile { .. } => {
                            // Varying loads: the value at each corner, interpolated
                            // over the element by its shape functions.
                            let g = g.expect("force load");
                            // A profile in Z is taken from the element's side of a step.
                            let zc = (0..4).map(|c| self.positions[corner_node(c)][2]).sum::<f64>() / 4.0;
                            for corner in 0..4 {
                                let p = self.positions[corner_node(corner)];
                                let at = match &l.kind {
                                    AreaLoadKind::ZProfile { points, .. } if zc > p[2] => Some(keystone_core::z_profile_value_above(points, p[2])),
                                    k => k.value_at(p),
                                };
                                let v = at.unwrap_or(0.0) * f * factor * pv[corner];
                                for k in 0..3 {
                                    out.shells[s].nodal[corner][k] += g[k] * v;
                                }
                            }
                        }
                    }
                }
            }
        }
        for (j, r) in self.joint_rot.iter().enumerate() {
            if let Some(r) = r {
                if out.prescribed[j].iter().any(|&v| v != 0.0) {
                    out.prescribed[j] = super::prepared::rotate_6(r, &out.prescribed[j], false);
                }
            }
        }
        // A hinged edge's node moves with its line node (settlements included).
        for h in &self.edges.hinges {
            out.prescribed[h.node] = out.prescribed[h.original];
        }
        out
    }
}

impl Prepared<'_> {
    /// The value of joint pattern `id` at analysis node `node` of area
    /// `area`: the joint's value at a model joint, otherwise the value on
    /// the area at the node (the formula, or interpolated from the corners).
    pub(crate) fn joint_pattern_at_node(&self, id: JointPatternId, area: AreaId, node: usize) -> f64 {
        match self.joint_ids.get(node) {
            Some(&j) => self.model.joint_pattern_value(id, j),
            None => self.model.joint_pattern_on_area(id, area, self.positions[node]),
        }
    }
}

/// Unit-load components in local axes for a load direction.
pub(crate) fn direction_components(direction: LoadDirection, rot: &nalgebra::Matrix3<f64>) -> [f64; 3] {
    let global = |v: Vector3<f64>| {
        let l = rot * v;
        [l.x, l.y, l.z].map(|c| if c.abs() < 1e-12 { 0.0 } else { c })
    };
    match direction {
        LoadDirection::Local1 => [1.0, 0.0, 0.0],
        LoadDirection::Local2 => [0.0, 1.0, 0.0],
        LoadDirection::Local3 => [0.0, 0.0, 1.0],
        LoadDirection::GlobalX => global(Vector3::x()),
        LoadDirection::GlobalY => global(Vector3::y()),
        LoadDirection::GlobalZ => global(Vector3::z()),
        LoadDirection::Gravity => global(-Vector3::z()),
    }
}

/// [`direction_components`] with X, Y, Z the axes of a user system
/// (`None`: global; gravity is always global −Z).
pub(crate) fn direction_components_in(direction: LoadDirection, axes: Option<&keystone_core::Axes3>, rot: &nalgebra::Matrix3<f64>) -> [f64; 3] {
    let k = match direction {
        LoadDirection::GlobalX => 0,
        LoadDirection::GlobalY => 1,
        LoadDirection::GlobalZ => 2,
        _ => return direction_components(direction, rot),
    };
    match axes {
        Some(a) => {
            let l = rot * Vector3::from(a[k]);
            [l.x, l.y, l.z].map(|c| if c.abs() < 1e-12 { 0.0 } else { c })
        }
        None => direction_components(direction, rot),
    }
}

pub(crate) fn push_dist(loads: &mut ElemLoads, el: &FrameElement, direction: LoadDirection, a: f64, b: f64, wa: f64, wb: f64) {
    push_dist_in(loads, el, direction, None, a, b, wa, wb);
}

/// [`push_dist`] with X, Y, Z the axes of a user system.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_dist_in(loads: &mut ElemLoads, el: &FrameElement, direction: LoadDirection, axes: Option<&keystone_core::Axes3>, a: f64, b: f64, wa: f64, wb: f64) {
    if b <= a || (wa == 0.0 && wb == 0.0) {
        return;
    }
    for (dir, c) in direction_components_in(direction, axes, &el.rot).into_iter().enumerate() {
        if c != 0.0 {
            loads.dist.push(DistLoad { dir, a, b, wa: c * wa, wb: c * wb });
        }
    }
}
