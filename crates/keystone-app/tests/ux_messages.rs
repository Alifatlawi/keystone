//! Usability (roadmap U2, U5, Phase 8): the analysis messages window with a
//! mechanism's cause and its Select button, design progress with Cancel in
//! the status bar, and storeys, section cuts, floor load areas and generated
//! loads in the navigator and the table editor.
//!
//! The screenshot tests need a GPU adapter, so they are ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test ux_messages -- --ignored --test-threads=1`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_app::design::DesignKind;
use keystone_app::tables::schema::TableId;
use keystone_core::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};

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

fn harness(m: Model) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_step_dt(0.05)
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(|_cc| KeystoneApp::new(None));
    h.state_mut().state_mut().replace_model(m, None);
    h.run_steps(3);
    h
}

fn wait_for_analysis(h: &mut Harness<'_, KeystoneApp>) {
    let t0 = Instant::now();
    loop {
        h.step();
        let s = h.state().state();
        if s.job.is_none() && !s.messages.is_empty() {
            return;
        }
        assert!(t0.elapsed() < Duration::from_secs(120), "analysis did not finish");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A portal frame on pins whose beam is pinned at both ends: it sways.
fn swaying_portal() -> Model {
    let mut m = templates::portal_frame_2d(1, 6.0, 1, 4.0);
    let supported: Vec<JointId> = m.joints.iter().filter(|(_, j)| j.is_supported()).map(|(id, _)| id).collect();
    for j in supported {
        m.joints[j].restraint = restraint::PINNED;
    }
    let beams: Vec<FrameId> = m
        .frames
        .ids()
        .filter(|&f| {
            let (a, b) = m.frame_endpoints(f);
            (a[2] - b[2]).abs() < 1e-9
        })
        .collect();
    for f in beams {
        m.frames[f].releases = Releases::PINNED;
    }
    m
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_messages_window_explains_a_mechanism() {
    let mut h = harness(swaying_portal());
    h.get_by_label("Run").click();
    wait_for_analysis(&mut h);
    {
        let s = h.state().state();
        assert!(s.results.is_none());
        assert!(s.show_messages, "the messages window opens on a failure");
        let m = &s.messages[0];
        assert!(m.is_error() && m.cause.is_some() && m.help.is_some(), "{m:?}");
        assert!(s.status.starts_with("Analysis failed: Joint"), "{}", s.status);
    }
    shot(&mut h, "ux_01_mechanism_message");
    // "Select" selects and frames the joint (and frames) the message names.
    let n = h.state().state().messages[0].objects.len();
    let label = if n == 1 { "Select".to_string() } else { format!("Select {n} objects") };
    h.get_by_label(&label).click();
    h.run_steps(3);
    assert!(!h.state().state().selection.joints.is_empty(), "the joint was not selected");
    shot(&mut h, "ux_02_mechanism_selected");
}

/// A frame building large enough for the design to take a moment, with many
/// combinations.
fn large_frame() -> Model {
    let mut m = templates::space_frame(10, 6.0, 10, 6.0, 8, 3.5);
    let find = |m: &Model, n: &str| m.cases.find(n).map(ResultSource::Case);
    let (d, l) = (find(&m, "DEAD").unwrap(), find(&m, "LIVE").unwrap());
    for k in 0..40 {
        let fd = 0.9 + 0.02 * k as f64;
        let fl = 1.6 - 0.03 * k as f64;
        m.add_combo(&format!("D{k}"), ComboType::LinearAdd, &[(d, fd), (l, fl)]);
    }
    m
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_design_progress_and_cancel() {
    let mut h = harness(large_frame());
    {
        let s = h.state_mut().state_mut();
        s.session.analyze().expect("analysis");
        let before = s.session.run_design(DesignKind::Steel).expect("first design").rows.len();
        assert!(before > 1000);
    }
    let previous = h.state().state().session.valid_run(DesignKind::Steel).map(|r| r.rows.clone()).unwrap();
    {
        let ctx = h.ctx.clone();
        keystone_app::design::start(h.state_mut().state_mut(), DesignKind::Steel, &ctx);
    }
    h.run_steps(2);
    assert!(h.state().state().session.design_progress().is_some(), "the design finished before the first frame");
    shot(&mut h, "ux_03_design_progress");
    h.get_by_label("Cancel").click();
    let t0 = Instant::now();
    while h.state().state().session.design_progress().is_some() {
        assert!(t0.elapsed() < Duration::from_secs(120), "the design did not stop");
        h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(3);
    let s = h.state().state();
    assert!(s.status.contains("cancelled") && s.status.contains("previous results are kept"), "{}", s.status);
    assert_eq!(s.session.valid_run(DesignKind::Steel).map(|r| r.rows.clone()), Some(previous));
    shot(&mut h, "ux_04_design_cancelled");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_navigator_and_tables_show_building_objects() {
    let mut m = templates::slab_building(2, 6.0, 2, 5.0, 3, 3.5, 1);
    let js: Vec<JointId> = m.joints.iter().filter(|(_, j)| (j.position[2] - 3.5).abs() < 1e-9).map(|(id, _)| id).take(3).collect();
    m.load_areas.insert(LoadArea::new("FLOOR1", js, Default::default(), Vec::new()));
    m.wind = Some(keystone_core::loads::wind::WindLoads::new(keystone_core::loads::wind::WindCode::En1991_1_4(Default::default())));
    let mut h = harness(m);
    {
        let s = h.state_mut().state_mut();
        s.session.generate_storeys(&StoreySource::GridZ, None).unwrap();
        s.session.add_section_cut(SectionCut::horizontal("BASE CUT", 0.0)).unwrap();
    }
    use keystone_app::panels::navigator::{Category, Class, Entry, Item, Node};
    for c in [Class::Storeys, Class::SectionCuts, Class::LoadAreas, Class::WindLoads] {
        h.state_mut().navigator_mut().set_expanded(Node::Class(c), true);
    }
    h.run_steps(3);
    let entries = h.state().navigator().entries();
    assert!(entries.contains(&Entry::Node(Node::Category(Category::Building))));
    assert!(entries.contains(&Entry::Item(Item::Wind)));
    shot(&mut h, "ux_05_navigator_building");
    {
        let (ed, _) = h.state_mut().table_editor_mut();
        ed.open = true;
        ed.set_table(TableId::Storeys);
    }
    h.run_steps(3);
    shot(&mut h, "ux_06_storeys_table");
    {
        let (ed, _) = h.state_mut().table_editor_mut();
        ed.set_table(TableId::GeneratedLoads);
    }
    h.run_steps(3);
    shot(&mut h, "ux_07_generated_loads_table");
}
