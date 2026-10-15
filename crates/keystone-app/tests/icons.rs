//! Toolbar icon set: name checks and a rendered icon sheet.
//!
//! The sheet needs a GPU adapter, so it is ignored by default:
//! `KEYSTONE_UI_SHOTS=/some/dir cargo test -p keystone-app --test icons -- --ignored`

use eframe::egui::{self, Color32, Rect, RichText, Sense, Ui, Vec2, Visuals};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use keystone_app::layout::icons::{Icon, IconStyle, icon_button, paint_icon};
use std::collections::HashSet;
use std::path::PathBuf;

fn out_dir() -> PathBuf {
    std::env::var("KEYSTONE_UI_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-shots"))
}

#[test]
fn icon_names_are_unique_and_non_empty() {
    let mut seen = HashSet::new();
    for icon in Icon::ALL {
        let name = icon.name();
        assert!(!name.trim().is_empty(), "{icon:?} has an empty name");
        assert!(seen.insert(name), "duplicate icon name {name:?}");
    }
    let variants: HashSet<Icon> = Icon::ALL.into_iter().collect();
    assert_eq!(variants.len(), Icon::ALL.len(), "Icon::ALL lists a variant twice");
}

const COLUMNS: usize = 10;
const CELL_W: f32 = 100.0;

fn icon_grid(ui: &mut Ui, size: f32, style: &IconStyle) {
    let cell = Vec2::new(CELL_W, size + 22.0);
    for row in Icon::ALL.chunks(COLUMNS) {
        ui.horizontal(|ui| {
            for &icon in row {
                let (rect, _) = ui.allocate_exact_size(cell, Sense::hover());
                let icon_rect = Rect::from_center_size(rect.center_top() + Vec2::new(0.0, size / 2.0 + 2.0), Vec2::splat(size));
                paint_icon(ui.painter(), icon_rect, icon, style);
                ui.painter().text(
                    rect.center_bottom() - Vec2::new(0.0, 2.0),
                    egui::Align2::CENTER_BOTTOM,
                    icon.name(),
                    egui::FontId::proportional(9.0),
                    ui.visuals().weak_text_color(),
                );
            }
        });
    }
}

fn sheet(ui: &mut Ui, background: Color32) {
    egui::Frame::new().fill(background).inner_margin(10.0).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        let style = IconStyle::from_visuals(ui.visuals());
        ui.label(RichText::new("20 px").strong());
        icon_grid(ui, 20.0, &style);
        ui.add_space(8.0);
        ui.label(RichText::new("40 px").strong());
        icon_grid(ui, 40.0, &style);
        ui.add_space(8.0);
        ui.label(RichText::new("Buttons: normal / selected / disabled").strong());
        ui.horizontal(|ui| {
            let row = [Icon::New, Icon::Open, Icon::Save, Icon::Run, Icon::Select, Icon::View3D, Icon::Tables];
            for icon in row {
                icon_button(ui, icon, icon.name(), icon.name(), false, true);
            }
            ui.separator();
            for icon in row {
                icon_button(ui, icon, &format!("{} (selected)", icon.name()), icon.name(), true, true);
            }
            ui.separator();
            for icon in row {
                icon_button(ui, icon, &format!("{} (disabled)", icon.name()), icon.name(), false, false);
            }
        });
    });
}

fn render_sheet(name: &str, dark: bool) {
    let size = [COLUMNS as f32 * CELL_W + 80.0, 900.0];
    let mut h = Harness::builder().with_size(size).with_accessibility_check(false).wgpu().build_ui(move |ui| {
        let (visuals, bg) = if dark {
            let mut v = Visuals::dark();
            v.panel_fill = Color32::BLACK;
            (v, Color32::BLACK)
        } else {
            (Visuals::light(), Color32::from_gray(246))
        };
        ui.ctx().set_visuals(visuals);
        sheet(ui, bg);
    });
    h.run_steps(3);
    // The Run icon button is reachable by its accessible label, as a button.
    h.get_by_label("Run");
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Run");
    let img = h.render().expect("render failed");
    img.save(out_dir().join(format!("{name}.png"))).expect("save failed");
}

#[test]
#[ignore = "renders with wgpu; run explicitly with --ignored"]
fn ui_icon_sheet() {
    std::fs::create_dir_all(out_dir()).unwrap();
    render_sheet("icons_dark", true);
    render_sheet("icons_light", false);
}
