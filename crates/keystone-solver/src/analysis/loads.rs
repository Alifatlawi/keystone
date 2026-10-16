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
                    let w = el.props.weight_per_length * pattern.self_weight * f;
                    push_dist(&mut out.elements[e], el, LoadDirection::Gravity, 0.0, el.length, w, w);
                }
                for (s, shell) in self.shells.iter().enumerate() {
                    out.shells[s].pressure[2] -= shell.weight_per_area * pattern.self_weight * f;
                }
            }
            for l in self.model.joint_loads.iter().filter(|l| l.pattern == pf.pattern) {
                let j = self.joint_index[&l.joint];
                for d in 0..6 {
                    out.joint[j][d] += l.values[d] * f;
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
                match l.kind {
                    FrameLoadKind::Distributed { direction, start, end, value_start, value_end } => {
                        let (mut a, mut b) = (start.clamp(0.0, 1.0), end.clamp(0.0, 1.0));
                        let (mut wa, mut wb) = (value_start * f, value_end * f);
                        if b < a {
                            std::mem::swap(&mut a, &mut b);
                            std::mem::swap(&mut wa, &mut wb);
                        }
                        for seg in frame_mesh::split_distributed(pieces, &lengths, a, b, wa, wb) {
                            let e = pieces[seg.piece].element;
                            push_dist(&mut out.elements[e], &self.elements[e], direction, seg.a, seg.b, seg.wa, seg.wb);
                        }
                    }
                    FrameLoadKind::Point { direction, at, value } => {
                        let (k, x) = frame_mesh::locate_point(pieces, &lengths, at.clamp(0.0, 1.0));
                        let e = pieces[k].element;
                        for (dir, c) in direction_components(direction, &self.elements[e].rot).into_iter().enumerate() {
                            if c != 0.0 {
                                out.elements[e].point.push(PointLoad { dir, x, p: c * value * f });
                            }
                        }
                    }
                    FrameLoadKind::Temperature { delta } => {
                        for p in pieces {
                            let el = &self.elements[p.element];
                            out.elements[p.element].thermal_force += el.props.thermal_per_degree * delta * f;
                        }
                    }
                }
            }
            for l in self.model.area_loads.iter().filter(|l| l.pattern == pf.pattern) {
                // The load of an area object applies to each of its elements.
                for s in self.area_shells[self.area_index[&l.area]].clone() {
                    match l.kind {
                        AreaLoadKind::Uniform { direction, value } => {
                            let rot = &self.shells[s].rot;
                            let g = match direction {
                                LoadDirection::Local1 => rot.row(0).transpose(),
                                LoadDirection::Local2 => rot.row(1).transpose(),
                                LoadDirection::Local3 => rot.row(2).transpose(),
                                LoadDirection::GlobalX => Vector3::x(),
                                LoadDirection::GlobalY => Vector3::y(),
                                LoadDirection::GlobalZ => Vector3::z(),
                                LoadDirection::Gravity => -Vector3::z(),
                            };
                            for k in 0..3 {
                                out.shells[s].pressure[k] += g[k] * value * f;
                            }
                        }
                        AreaLoadKind::Temperature { delta } => out.shells[s].delta_t += delta * f,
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
        out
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

pub(crate) fn push_dist(loads: &mut ElemLoads, el: &FrameElement, direction: LoadDirection, a: f64, b: f64, wa: f64, wb: f64) {
    if b <= a || (wa == 0.0 && wb == 0.0) {
        return;
    }
    for (dir, c) in direction_components(direction, &el.rot).into_iter().enumerate() {
        if c != 0.0 {
            loads.dist.push(DistLoad { dir, a, b, wa: c * wa, wb: c * wb });
        }
    }
}
