//! Crash recovery prompt (roadmap item U1) and the performance report window
//! (U6). Needs a GPU adapter, so it is ignored:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test recovery -- --ignored`

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::KeystoneApp;
use keystone_session::Session;
use keystone_session::design::DesignKind;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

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

fn verification_model(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification").join(name)
}

fn set_time(path: &Path, t: SystemTime) {
    File::options().write(true).open(path).unwrap().set_modified(t).unwrap();
}

fn harness(app: impl FnOnce() -> KeystoneApp + 'static) -> Harness<'static, KeystoneApp> {
    std::fs::create_dir_all(out_dir()).unwrap();
    let mut app = Some(app);
    Harness::builder()
        .with_size([1440.0, 900.0])
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(move |_cc| app.take().expect("built once")())
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_recovery_restore_prompt() {
    // A model saved at 09:00 and a recovery file of later, unsaved changes:
    // what a crash leaves behind.
    let dir = std::env::temp_dir().join(format!("keystone-ui-recovery-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let model_file = dir.join("portal.ksm");
    std::fs::copy(verification_model("portal.ksm"), &model_file).unwrap();
    let mut s = Session::open(&model_file).unwrap();
    s.autosave.enabled = true;
    let j = s.model.joints.first_id().unwrap();
    s.edit("Moved joint", |m| m.joints[j].position[2] += 0.5).expect("a change");
    let edited = s.model.clone();
    let recovery_file = s.write_recovery_now().unwrap();
    drop(s);
    let saved = SystemTime::UNIX_EPOCH + Duration::from_secs(1_792_141_200); // 2026-10-16 09:00 UTC
    set_time(&model_file, saved);
    set_time(&recovery_file, saved + Duration::from_secs(17 * 60));

    let path = model_file.clone();
    let mut h = harness(move || KeystoneApp::with_recovery(Some(path)));
    h.run_steps(3);
    assert!(h.state().recovery_offer().is_some(), "the recovery file is offered");
    assert_ne!(h.state().state().model, edited);
    shot(&mut h, "recovery_01_restore_prompt");

    h.get_by_label("Restore").click();
    h.run_steps(3);
    let s = h.state().state();
    assert!(h.state().recovery_offer().is_none());
    assert_eq!(s.model, edited);
    assert!(s.dirty, "restored changes are unsaved");
    assert_eq!(s.path.as_deref(), Some(model_file.as_path()));
    assert!(s.status.starts_with("Restored the unsaved changes from"), "{}", s.status);
    assert!(recovery_file.exists(), "kept until the model is saved");
    shot(&mut h, "recovery_02_restored");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_performance_report() {
    let mut h = harness(|| KeystoneApp::new(None));
    {
        let s = h.state_mut().state_mut();
        let doc = keystone_io::load_document(verification_model("building.ksm")).unwrap();
        s.replace_model(doc.model, None);
        s.design.settings = doc.design;
        s.session.analyze().expect("analysis");
        s.session.run_design(DesignKind::Steel).expect("steel design");
    }
    h.run_steps(3);
    h.get_by_label("Tools").click();
    h.run_steps(2);
    shot(&mut h, "perf_01_tools_menu");
    h.get_by_label("Performance report…").click();
    h.run_steps(3);
    shot(&mut h, "perf_02_report");
    h.get_by_label("JSON").click();
    h.run_steps(3);
    shot(&mut h, "perf_03_report_json");
}
