//! Line supports and line hinges on area edges (Assign › Area › Area
//! edges…). Each command is one undo step.

use crate::commands::{CommandError, CommandResult};
use crate::Session;
use keystone_core::{AreaId, EdgeChange, JointId};

impl Session {
    /// Sets the line support or the line hinge of the given area edges
    /// (`None` inside the change removes it).
    pub fn assign_area_edges(&mut self, edges: &[(AreaId, [JointId; 2])], change: EdgeChange) -> CommandResult {
        if edges.is_empty() {
            return Err(CommandError("Area edges: select areas (and the joints at both ends of the edges) first".into()));
        }
        let problem = match &change {
            EdgeChange::Support(Some(s)) => s.validate().err(),
            EdgeChange::Hinge(Some(h)) => h.validate().err(),
            _ => None,
        };
        if let Some(p) = problem {
            return Err(CommandError(format!("Area edges: {p}")));
        }
        let unchanged = edges.iter().all(|&(a, [j0, j1])| {
            let e = self.model.area_edge(a, j0, j1);
            match change {
                EdgeChange::Support(s) => e.and_then(|e| e.support) == s,
                EdgeChange::Hinge(h) => e.and_then(|e| e.hinge) == h,
            }
        });
        if unchanged {
            return Ok(None);
        }
        let what = match change {
            EdgeChange::Support(Some(_)) => "Assigned line supports to",
            EdgeChange::Support(None) => "Removed line supports from",
            EdgeChange::Hinge(Some(_)) => "Assigned line hinges to",
            EdgeChange::Hinge(None) => "Removed line hinges from",
        };
        Ok(self.edit(&format!("{what} {} area edge(s)", edges.len()), |m| {
            for &(a, j) in edges {
                m.set_area_edge(a, j, change);
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::*;
    use std::collections::BTreeSet;

    #[test]
    fn assign_and_remove_is_one_undo_step_each() {
        let mut s = Session::new(templates::slab_building(1, 6.0, 1, 6.0, 1, 3.0, 1));
        let areas: BTreeSet<AreaId> = s.model.areas.ids().collect();
        let edges = s.model.edge_targets(&areas, &BTreeSet::new());
        assert_eq!(edges.len(), 4);
        let r = s.assign_area_edges(&edges, EdgeChange::Support(Some(LineSupportPreset::Hinged.support()))).unwrap();
        assert!(r.is_some());
        assert!(s.model.areas.values().all(|a| a.edges.len() == 4));
        // The same again changes nothing.
        assert!(s.assign_area_edges(&edges, EdgeChange::Support(Some(LineSupportPreset::Hinged.support()))).unwrap().is_none());
        s.assign_area_edges(&edges[..1], EdgeChange::Hinge(Some(LineHingePreset::Moment.hinge()))).unwrap();
        s.undo();
        assert!(s.model.areas.values().all(|a| a.edges.iter().all(|e| e.hinge.is_none())));
        s.assign_area_edges(&edges, EdgeChange::Support(None)).unwrap();
        assert!(s.model.areas.values().all(|a| a.edges.is_empty()));
        // Only the edges whose two joints are selected.
        let a = *areas.iter().next().unwrap();
        let [j0, j1] = s.model.area_edge_joints(a)[0];
        assert_eq!(s.model.edge_targets(&areas, &BTreeSet::from([j0, j1])), vec![(a, [j0, j1])]);
        assert!(s.assign_area_edges(&[], EdgeChange::Support(None)).is_err());
    }
}
