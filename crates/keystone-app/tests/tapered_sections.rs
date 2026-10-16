//! Define › Frame sections › Along the member: Tapered. Turning a section
//! into a tapered one, a preset (haunches at both ends), the station
//! readout, Apply, assigning it and analysing. Runs without a GPU; the
//! screenshots are a separate, ignored test:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test tapered_sections -- --ignored`
//!
//! Expected screenshots: `tapered_01_linear` (the window after choosing
//! Tapered: start shape, one segment to half the depth, the section drawn at
//! mid-length, the elevation with the station line, properties at x),
//! `tapered_02_haunches` (preset "Haunches at both ends": three segments,
//! the elevation deep at both ends with the segment ends marked),
//! `tapered_03_station` (after Apply: the same section as stored).

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_core::SectionShape;
use std::path::PathBuf;

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

fn open_frame_sections(h: &mut Harness<'_, KeystoneApp>) {
    h.get_all_by_label("Define").next().expect("Define menu").click();
    h.run_steps(2);
    h.get_by_label("Frame sections…").click();
    h.run_steps(3);
}

/// Adds a section, makes it tapered and lays out haunches at both ends.
fn make_haunched(h: &mut Harness<'_, KeystoneApp>, shot: &mut dyn FnMut(&mut Harness<'_, KeystoneApp>, &str)) {
    h.get_by_label("Add section").click();
    h.run_steps(3);
    h.get_by_value("Uniform").click();
    h.run_steps(2);
    h.get_by_label("Tapered").click();
    h.run_steps(3);
    assert!(h.query_by_label("Segments along the member").is_some());
    assert!(h.query_by_label("Segment 1").is_some());
    assert!(h.query_by_label("Station x/L").is_some());
    assert!(h.query_by_label("Start shape (joint i)").is_some());
    shot(h, "tapered_01_linear");
    h.get_by_value("Choose…").click();
    h.run_steps(2);
    h.get_by_label("Haunches at both ends (10 %)").click();
    h.run_steps(3);
    assert!(h.query_by_label("Segment 3").is_some());
    shot(h, "tapered_02_haunches");
    h.get_by_label("Apply").click();
    h.run_steps(3);
}

#[test]
fn define_assign_and_analyse_a_haunched_section() {
    let b = Harness::builder().with_size([1440.0, 1000.0]).with_step_dt(0.05).with_accessibility_check(false);
    let mut h = b.build_eframe(|_cc| KeystoneApp::new(None));
    h.run_steps(3);
    open_frame_sections(&mut h);
    make_haunched(&mut h, &mut |_, _| {});
    let (id, sec) = {
        let m = &h.state().state().model;
        let (id, s) = m.sections.iter().find(|(_, s)| s.taper.is_some()).expect("a tapered section after Apply");
        (id, s.clone())
    };
    let taper = sec.taper.as_ref().unwrap();
    assert_eq!(taper.segments.len(), 3);
    let depth = |s: &SectionShape| s.outline().0;
    assert!((depth(&taper.segments[0].end) - 0.5 * depth(&sec.shape)).abs() < 1e-12, "the haunch falls to half the depth");
    assert_eq!(&taper.segments[2].end, &sec.shape, "and rises back at the end");
    assert!(sec.validate().is_ok());

    // Assigned to every frame of the start-up model, it analyses: a model
    // with tapered members runs through the same solver.
    let mut m = h.state().state().model.clone();
    let frames: Vec<_> = m.frames.ids().collect();
    for f in frames {
        m.frames[f].section = id;
    }
    let r = keystone_solver::analyze(&m).expect("analysis with tapered members");
    assert!(!r.cases.is_empty());
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_tapered_sections() {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut shot = |h: &mut Harness<'_, KeystoneApp>, name: &str| {
        h.run_steps(4);
        let img = h.render().expect("render failed");
        img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
    };
    let mut h =
        Harness::builder().with_size([1440.0, 1000.0]).with_accessibility_check(false).wgpu().build_eframe(|_cc| KeystoneApp::new(None));
    open_frame_sections(&mut h);
    make_haunched(&mut h, &mut shot);
    shot(&mut h, "tapered_03_station");
}
