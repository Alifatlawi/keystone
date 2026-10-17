//! Messages for problems the factorisation finds (roadmap U2): a mechanism
//! or buckling at an equation, and ill-conditioning, with the joint or
//! diaphragm involved, the likely cause found by looking at what is
//! connected there, and what to do.

use super::prepared::Prepared;
use crate::assembly::Owner;
use crate::error::AnalysisError;
use keystone_core::message::ObjectRef;
use keystone_core::{DOF_LABELS, Message, Topic};

impl<'a> Prepared<'a> {
    /// The object a node belongs to: its joint, or the area whose mesh
    /// generated it.
    pub(crate) fn node_object(&self, node: usize) -> Option<ObjectRef> {
        match self.generated_joint(node) {
            Some(g) => Some(match g.owner {
                super::area_mesh::NodeOwner::Area(a) => ObjectRef::Area(a),
                super::area_mesh::NodeOwner::Hinge(a, _) => ObjectRef::Area(a),
                super::area_mesh::NodeOwner::Frame(f, _) => ObjectRef::Frame(f),
            }),
            None => self.joint_ids.get(node).copied().map(ObjectRef::Joint),
        }
    }

    /// Frames meeting at a node, with whether each is released for every
    /// rotation (torsion, M2, M3) at that end.
    fn frames_at(&self, node: usize) -> (Vec<keystone_core::FrameId>, usize) {
        let mut frames = Vec::new();
        let mut pinned = 0;
        for (e, ends) in self.element_joints.iter().enumerate() {
            let Some(end) = ends.iter().position(|&n| n == node) else { continue };
            let id = self.frame_ids[self.element_frame[e]];
            if frames.contains(&id) {
                continue;
            }
            frames.push(id);
            let f = &self.model.frames[id];
            // An analysis element at the frame's own end carries the frame's
            // releases there; joints inside a frame are continuous.
            let at_frame_end = (end == 0 && self.joint_index.get(&f.joint_i) == Some(&node)) || (end == 1 && self.joint_index.get(&f.joint_j) == Some(&node));
            // A partial-fixity spring holds the rotation: not pinned.
            if at_frame_end && (3..6).all(|d| f.releases.is_free(end == 1, d)) {
                pinned += 1;
            }
        }
        (frames, pinned)
    }

    fn shells_at(&self, node: usize) -> usize {
        self.shell_joints.iter().filter(|j| j.contains(&node)).count()
    }

    /// The error for a zero, negative or vanishing pivot at `equation`: a
    /// mechanism, or buckling under the P-Delta loads.
    pub(crate) fn mechanism(&self, equation: usize, pdelta: bool) -> AnalysisError {
        let (joint, dof) = self.describe_equation(equation);
        let message = match self.owners[equation] {
            Owner::Joint(node, _) if pdelta => self.buckling_message(node, &joint, dof),
            Owner::Joint(node, _) => self.joint_mechanism_message(node, &joint, dof),
            Owner::Master(m, _) => {
                let name = &self.masters[m].name;
                let what = if pdelta { "buckles under the P-Delta loads" } else { "can move freely" };
                Message::error(format!("Diaphragm '{name}' {what} in {dof}: nothing below or beside the floor holds it in that direction"))
                    .cause(if pdelta {
                        "the P-Delta loads exceed the buckling load of the storey, or its columns are too slender"
                    } else {
                        "no columns, walls or braces connect the floor to the supports in that direction, or they are all released (pinned) at the floor"
                    })
                    .help(format!(
                        "Check the columns, walls and braces that carry diaphragm '{name}', their releases and the supports below; \
                         restrain the floor if it is meant to be held."
                    ))
                    .open(Topic::Diaphragms)
            }
        };
        if pdelta {
            AnalysisError::Buckled { joint, dof, message: Box::new(message) }
        } else {
            AnalysisError::Unstable { joint, dof, message: Box::new(message) }
        }
    }

    fn joint_mechanism_message(&self, node: usize, joint: &str, dof: &'static str) -> Message {
        let object = self.node_object(node);
        let (frames, pinned) = self.frames_at(node);
        let shells = self.shells_at(node);
        let rotation = DOF_LABELS.iter().position(|&l| l == dof).is_some_and(|k| k >= 3) || dof.starts_with('R');
        let spring = self.generated_joint(node).is_none() && self.model.joints[self.joint_ids[node]].spring.iter().any(|&k| k > 0.0);
        let restrained_anywhere = |k: usize| self.model.joints.values().any(|j| j.restraint[k] || j.spring[k] > 0.0);
        let dof_index = DOF_LABELS.iter().position(|&l| l == dof);
        let text = format!("Joint '{joint}' can move freely in {dof}: no support, frame, area or constraint holds it in that direction");
        let mut m = Message::error(text);
        if frames.is_empty() && shells == 0 {
            m = m
                .cause(format!(
                    "joint '{joint}' is not connected to any frame or area{} (a joint left over after deleting members, or one drawn by mistake)",
                    if spring { " and its springs do not act in this direction" } else { "" }
                ))
                .help(format!(
                    "Select joint '{joint}' and delete it (Edit › Remove unused joints), connect it to the structure, or restrain it (Assign › Joint restraints)."
                ));
        } else if rotation && shells == 0 && pinned == frames.len() {
            m = m
                .cause(format!(
                    "all {} frame(s) meeting at joint '{joint}' are released for torsion and both moments there, so nothing holds the joint's rotation",
                    frames.len()
                ))
                .help(format!(
                    "Keep at least one frame continuous at joint '{joint}' (Assign › Frame releases), or restrain the rotation {dof} of the joint."
                ));
        } else if let Some(k) = dof_index.filter(|&k| k < 3 && !restrained_anywhere(k)) {
            m = m
                .cause(format!(
                    "a missing support: no joint of the model is supported in {}, so the whole structure can move that way",
                    DOF_LABELS[k]
                ))
                .help(format!(
                    "Add supports that restrain {} (Assign › Joint restraints), or make {} inactive if the model is planar (Analyze › Analysis options…).",
                    DOF_LABELS[k], DOF_LABELS[k]
                ))
                .open(Topic::AnalysisOptions);
        } else {
            m = m
                .cause(format!(
                    "a mechanism through joint '{joint}': a missing support, frames released at both ends without bracing (a hinge chain), \
                     or a part of the structure not connected to the rest"
                ))
                .help(format!(
                    "Select joint '{joint}' and check the supports, the frame releases around it and its connection to the rest of the structure; \
                     Analyze › Check model… finds unconnected parts."
                ))
                .open(Topic::ModelCheck);
        }
        let mut m = m.objects(object);
        m.objects.extend(frames.into_iter().map(ObjectRef::Frame).take(8));
        m
    }

    fn buckling_message(&self, node: usize, joint: &str, dof: &'static str) -> Message {
        let (frames, _) = self.frames_at(node);
        let mut m = Message::error(format!(
            "The structure buckles under the P-Delta loads: joint '{joint}' loses its stiffness in {dof}"
        ))
        .cause("the P-Delta loads exceed the elastic buckling load of the structure or of a member near this joint (slender columns, missing bracing)")
        .help(format!(
            "Check the P-Delta load patterns and factors (Analyze › Analysis options…), and the sizes and bracing of the members at joint '{joint}'."
        ))
        .open(Topic::AnalysisOptions)
        .objects(self.node_object(node));
        m.objects.extend(frames.into_iter().map(ObjectRef::Frame).take(8));
        m
    }

    /// Warning for a pivot that lost `digits` digits of precision.
    pub(crate) fn ill_conditioning(&self, equation: usize, digits: f64) -> Message {
        let (joint, dof) = self.describe_equation(equation);
        let object = match self.owners[equation] {
            Owner::Joint(node, _) => self.node_object(node),
            Owner::Master(..) => None,
        };
        let at = match self.owners[equation] {
            Owner::Joint(..) => format!("joint '{joint}'"),
            Owner::Master(..) => joint.clone(),
        };
        Message::warning(format!("Ill-conditioning at {at} {dof}: {digits:.1} digits of precision lost"))
            .cause("very stiff members next to very soft ones (stiffness contrast), a nearly unstable part, or a very short or very flexible member")
            .help("Results nearby may be inaccurate: check the members and releases around this joint, and avoid stiffness ratios above about a million.")
            .objects(object)
    }
}
