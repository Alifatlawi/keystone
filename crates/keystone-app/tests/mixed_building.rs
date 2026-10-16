//! The mixed steel–concrete demo building (`verification/mixed.ksm`) in the
//! app: the solid view coloured by material (concrete podium, braced steel
//! frame, slabs), the design ratio colours of the steel and concrete design,
//! and the check sheets of the most utilised brace and podium column.
//!
//! The screenshot test needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test mixed_building -- --ignored --test-threads=1`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::design::{self as design_ui, DesignKind};
use keystone_app::state::{ColorMode, DisplayMode, ResultView, State};
use keystone_core::FrameId;
use keystone_core::templates::mixed_groups;
use std::path::PathBuf;

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn shot(h: &mut Harness<'_, KeystoneApp>, name: &str) {
    h.run_steps(4);
    let img = h.render().expect("render failed");
    img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
}

/// The member of a template group with the largest design ratio.
fn governing(s: &State, kind: DesignKind, group: &str) -> FrameId {
    let run = design_ui::valid_run(s, kind).expect("design run");
    let g = s.model.groups.find(group).expect("group");
    let frames = &s.model.groups[g].objects.frames;
    run.rows
        .iter()
        .filter(|r| frames.contains(&r.frame) && r.is_checked())
        .max_by(|a, b| a.ratio.unwrap_or(0.0).total_cmp(&b.ratio.unwrap_or(0.0)))
        .map(|r| r.frame)
        .expect("a checked member")
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn mixed_building_views_and_check_sheets() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_step_dt(0.05)
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None));
    {
        let s = h.state_mut().state_mut();
        let doc = keystone_io::load_document(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/mixed.ksm")).unwrap();
        s.replace_model(doc.model, None);
        s.design.settings = doc.design;
        s.display_mode = DisplayMode::Extruded;
        s.display.color_mode = ColorMode::Material;
        s.display.show_joints = false;
        s.camera.set_view(-55.0, 22.0);
        s.fit_requested = true;
    }
    h.run_steps(3);
    // The 3D window alone.
    h.get_by_label("Show only this window (1)").click();
    h.run_steps(3);
    assert!(h.state().windows().maximised);
    h.state_mut().state_mut().fit_requested = true;
    h.run_steps(3);
    assert!(h.state().gpu_available(), "the solid view needs a GPU");
    shot(&mut h, "mixed_01_solid_by_material");

    // Analysis, steel and concrete design: the members coloured by ratio.
    {
        let s = h.state_mut().state_mut();
        s.session.analyze().expect("analysis");
        s.session.run_design(DesignKind::Steel).expect("steel design");
        s.session.run_design(DesignKind::Concrete).expect("concrete design");
        s.result_view = ResultView::None;
        s.design_ui.set_shown(DesignKind::Steel, true);
        s.design_ui.set_shown(DesignKind::Concrete, true);
        s.design_ui.display.labels = false;
    }
    h.run_steps(3);
    assert!(design_ui::display_active(h.state().state()));
    shot(&mut h, "mixed_02_design_ratios");

    // Check sheets: the most utilised brace and podium column.
    let brace = governing(h.state().state(), DesignKind::Steel, mixed_groups::BRACES);
    let column = governing(h.state().state(), DesignKind::Concrete, mixed_groups::CONCRETE_COLUMNS);
    {
        let s = h.state_mut().state_mut();
        s.selection.frames = [brace].into();
        design_ui::sheet::open(s, brace);
    }
    h.run_steps(4);
    shot(&mut h, "mixed_03_sheet_brace");
    {
        let s = h.state_mut().state_mut();
        s.selection.frames = [column].into();
        design_ui::sheet::open(s, column);
    }
    h.run_steps(4);
    shot(&mut h, "mixed_04_sheet_podium_column");
}
