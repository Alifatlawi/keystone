//! Project information and report settings in the session: each change is
//! one undo step that keeps the analysis results (the analysis reads
//! neither).

use crate::{Changed, Session};
use keystone_core::{ProjectInfo, ReportSettings};

impl Session {
    /// Sets the project information (File › Project information…). Fields
    /// are trimmed; when every field is empty the model stores none, so its
    /// file is written as if it was never set. `None` when nothing changed.
    pub fn set_project_info(&mut self, info: ProjectInfo) -> Option<Changed> {
        let mut info = info;
        for (_, v) in info.fields_mut() {
            *v = v.trim().to_string();
        }
        let value = (!info.is_empty()).then_some(info);
        self.edit_keeping_results("Project information", |m| m.project = value)
    }

    /// Saves the report settings with the model (File › Report… › Apply).
    /// Settings equal to the model's default report are not stored, so
    /// the file stays as it was. `None` when nothing changed.
    pub fn set_report_settings(&mut self, settings: ReportSettings) -> Option<Changed> {
        let settings = settings.normalized();
        let value = (settings != ReportSettings::defaults(self.model.display_units.is_metric())).then_some(settings);
        self.edit_keeping_results("Report settings", |m| m.report = value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::{ChapterKind, PageSize, templates};

    #[test]
    fn project_info_is_one_undo_step_and_keeps_results() {
        let model = keystone_core::templates::with_legacy_test_combinations(templates::portal_frame_2d(1, 6.0, 1, 3.0));
        let mut s = Session::new(model);
        s.analyze().unwrap();
        let info = ProjectInfo { name: "  Warehouse ".into(), engineer: "A. Engineer".into(), ..Default::default() };
        let c = s.set_project_info(info).unwrap();
        assert!(!c.results_cleared);
        assert!(s.results.is_some(), "results are kept");
        assert_eq!(s.model.project.as_ref().unwrap().name, "Warehouse");
        assert!(s.set_project_info(s.model.project.clone().unwrap()).is_none(), "no change, no step");
        s.undo();
        assert!(s.model.project.is_none());
        assert!(s.results.is_some());
        s.redo();
        // Clearing every field removes the section.
        s.set_project_info(ProjectInfo::default()).unwrap();
        assert!(s.model.project.is_none());
    }

    #[test]
    fn default_report_settings_are_not_stored() {
        let mut s = Session::new(templates::portal_frame_2d(1, 6.0, 1, 3.0));
        assert!(s.set_report_settings(s.model.report_settings()).is_none());
        let mut r = s.model.report_settings();
        r.chapter_mut(ChapterKind::Modal).include = false;
        r.page = PageSize::Letter;
        s.set_report_settings(r.clone()).unwrap();
        assert_eq!(s.model.report.as_ref(), Some(&r));
        r.chapter_mut(ChapterKind::Modal).include = true;
        r.page = ReportSettings::defaults(s.model.display_units.is_metric()).page;
        s.set_report_settings(r).unwrap();
        assert!(s.model.report.is_none());
    }
}
