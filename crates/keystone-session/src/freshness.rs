//! Out-of-date state: whether the analysis results and the design runs
//! still describe the model, for the badges of the front ends and the
//! notes of the report ("results out of date: the model was changed after
//! the last analysis").
//!
//! An edit that changes what the analysis reads discards the results; the
//! session keeps the model revision the last results described, so it can
//! tell "never analysed" from "analysed, then changed". Results of a
//! background analysis that finished after the model was changed are kept
//! and reported as out of date too. Edits the analysis does not read
//! (storeys, groups, project information, report settings, …) keep the
//! results current.

use crate::{DesignKind, Session};

/// The state of the analysis results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultsState {
    /// The model has not been analysed in this session.
    NotAnalysed,
    /// The results describe the current model.
    Current,
    /// The model was changed after the last analysis; `kept` when results
    /// are still shown (a background analysis of an earlier revision).
    OutOfDate { kept: bool },
}

impl ResultsState {
    pub fn is_current(self) -> bool {
        self == Self::Current
    }

    /// A short badge text ("Results out of date").
    pub fn badge(self) -> &'static str {
        match self {
            Self::NotAnalysed => "Not analysed",
            Self::Current => "Results current",
            Self::OutOfDate { .. } => "Results out of date",
        }
    }

    /// What the state means and what to do, for status lines and reports.
    pub fn explanation(self) -> &'static str {
        match self {
            Self::NotAnalysed => "The model has not been analysed: run the analysis.",
            Self::Current => "The analysis results describe the current model.",
            Self::OutOfDate { kept: false } => "The model was changed after the last analysis, so its results were discarded: run the analysis again.",
            Self::OutOfDate { kept: true } => "The model was changed while the analysis ran: the results shown describe an earlier state; run the analysis again.",
        }
    }
}

/// The state of a design run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignState {
    /// Not designed (or nothing to design).
    NotRun,
    /// Designed on the current analysis results.
    Current,
    /// Designed on earlier analysis results.
    OutOfDate,
}

impl Session {
    /// Whether the analysis results describe the current model.
    pub fn results_state(&self) -> ResultsState {
        match (self.results.is_some(), self.analysed_rev) {
            (_, None) => ResultsState::NotAnalysed,
            (true, Some(rev)) if rev == self.model_rev => ResultsState::Current,
            (kept, Some(_)) => ResultsState::OutOfDate { kept },
        }
    }

    /// Whether the design run of `kind` was made on the current results
    /// (and those describe the current model).
    pub fn design_state(&self, kind: DesignKind) -> DesignState {
        match self.design.run_of(kind) {
            None => DesignState::NotRun,
            Some(_) if self.valid_run(kind).is_some() && self.results_state().is_current() => DesignState::Current,
            Some(_) => DesignState::OutOfDate,
        }
    }

    /// One line per thing that is out of date (empty when all is current
    /// or nothing was run yet).
    pub fn out_of_date_notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let ResultsState::OutOfDate { .. } = self.results_state() {
            out.push(self.results_state().explanation().to_string());
        }
        for kind in DesignKind::ALL {
            if self.design_state(kind) == DesignState::OutOfDate {
                out.push(format!("The {} design was made on earlier analysis results: run it again.", kind.noun()));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn results_go_out_of_date_on_an_edit_and_stay_current_on_organisation() {
        let mut s = Session::new(templates::portal_frame_2d(1, 6.0, 1, 3.5));
        assert_eq!(s.results_state(), ResultsState::NotAnalysed);
        assert!(s.out_of_date_notes().is_empty());
        s.analyze().unwrap();
        assert_eq!(s.results_state(), ResultsState::Current);
        // Project information is not read by the analysis: still current.
        s.set_project_info(keystone_core::ProjectInfo { name: "P".into(), ..Default::default() });
        assert_eq!(s.results_state(), ResultsState::Current);
        // Moving a joint discards the results: out of date.
        let j = s.model.joints.ids().next().unwrap();
        s.edit("move", |m| m.joints[j].position[0] += 0.1).unwrap();
        assert_eq!(s.results_state(), ResultsState::OutOfDate { kept: false });
        assert_eq!(s.out_of_date_notes().len(), 1);
        s.analyze().unwrap();
        assert!(s.results_state().is_current());
    }

    #[test]
    fn a_design_on_earlier_results_is_out_of_date() {
        let mut s = Session::new(templates::portal_frame_2d(1, 6.0, 1, 3.5));
        assert_eq!(s.design_state(DesignKind::Steel), DesignState::NotRun);
        s.analyze().unwrap();
        s.run_design(DesignKind::Steel).unwrap();
        assert_eq!(s.design_state(DesignKind::Steel), DesignState::Current);
        s.analyze().unwrap();
        assert_eq!(s.design_state(DesignKind::Steel), DesignState::OutOfDate);
        assert!(s.out_of_date_notes()[0].contains("steel design"), "{:?}", s.out_of_date_notes());
    }

    #[test]
    fn a_background_analysis_of_an_earlier_model_is_out_of_date() {
        let mut s = Session::new(templates::portal_frame_2d(1, 6.0, 1, 3.5));
        assert!(s.start_analysis(|| {}));
        let j = s.model.joints.ids().next().unwrap();
        s.edit("move", |m| m.joints[j].position[0] += 0.1).unwrap();
        let t = std::time::Instant::now();
        while s.poll_analysis().is_none() {
            assert!(t.elapsed().as_secs() < 60, "analysis did not finish");
            std::thread::yield_now();
        }
        assert!(s.results.is_some());
        assert_eq!(s.results_state(), ResultsState::OutOfDate { kept: true });
    }
}
