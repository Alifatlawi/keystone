//! Direct analysis method (AISC 360-16 Chapter C) stiffness reductions and checks.

use super::prepared::Prepared;
use keystone_core::*;

/// Smallest τb used in the analysis: a member whose αPr reaches Pns would
/// otherwise lose all flexural stiffness.
pub(crate) const TAU_B_MIN: f64 = 0.05;

impl<'a> Prepared<'a> {
    /// Reports steel members whose αPr reaches Pns (τb would vanish) and steel
    /// without a yield stress (τb cannot be evaluated).
    pub(crate) fn direct_analysis_warnings(&self, d: DirectAnalysis, axial: &[f64], alpha: f64, warnings: &mut Vec<Message>) {
        if d.tau_b != TauB::Iterate {
            return;
        }
        let mut over = Vec::new();
        let mut no_fy = Vec::new();
        for (e, steel) in self.element_steel.iter().enumerate() {
            let Some(pns) = *steel else { continue };
            let id = self.frame_ids[self.element_frame[e]];
            if !(pns > 0.0) {
                no_fy.push(id);
            } else if d.tau_b_factor(-axial[e] / alpha, pns) < TAU_B_MIN {
                over.push(id);
            }
        }
        over.dedup();
        no_fy.dedup();
        let names = |ids: &[FrameId]| ids.iter().map(|&f| format!("'{}'", self.model.frames[f].name)).collect::<Vec<_>>().join(", ");
        let objects = |ids: &[FrameId]| ids.iter().map(|&f| keystone_core::message::ObjectRef::Frame(f)).collect::<Vec<_>>();
        if !over.is_empty() {
            warnings.push(
                Message::warning(format!(
                    "Direct analysis: in frame(s) {} the axial force αPr reaches the axial yield strength Pns, so τb is limited to {TAU_B_MIN}",
                    names(&over)
                ))
                .objects(objects(&over))
                .cause("the members are overloaded in compression or too small for their axial force")
                .help("Check the axial forces and sections of these frames; their design will fail."),
            );
        }
        if !no_fy.is_empty() {
            warnings.push(
                Message::warning(format!("Direct analysis: steel frame(s) {} have no yield stress Fy, so τb = 1 is used", names(&no_fy)))
                    .objects(objects(&no_fy))
                    .cause("the steel material of their sections has Fy = 0")
                    .help("Give the material a yield stress.")
                    .open(Topic::Materials),
            );
        }
    }
}
