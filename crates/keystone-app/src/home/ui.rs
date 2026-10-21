//! Drawing Home: header, recovery banner, start tiles, recent models list
//! and the footer. Our own layout on the theme's tokens: one centred
//! column on the panel colour, tiles and the list on the window colour
//! with quiet outlines, the accent for hover, focus and icons.

use super::{HomeAction, HomePage};
use crate::settings::SettingsStore;
use crate::settings::recent::{self, RecentModel};
use crate::theme::{self, Colors};
use eframe::egui::{self, Align, Align2, Color32, FontId, Key, Layout, Modifiers, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use keystone_session::Recovery;

/// Width of the centred column.
const COLUMN: f32 = 980.0;
const TILE: Vec2 = vec2(232.0, 84.0);
const ROW_HEIGHT: f32 = 66.0;
const PREVIEW: Vec2 = vec2(100.0, 56.0);

#[derive(Clone, Copy)]
enum TileIcon {
    New,
    Open,
    Example,
    Copy,
}

/// Draws Home into `ui` and returns what was chosen.
pub(super) fn show(ui: &mut Ui, home: &mut HomePage, settings: &SettingsStore, offer: Option<&Recovery>, chip: &str, back: bool) -> Vec<HomeAction> {
    let mut actions = Vec::new();
    let c = theme::colors(ui);
    let t = theme::tokens();
    let rows = home.rows(settings);
    keys(ui, home, &rows, &mut actions);
    egui::ScrollArea::vertical().id_salt("home_scroll").auto_shrink([false, false]).show(ui, |ui| {
        let width = ui.available_width().min(COLUMN);
        let side = ((ui.available_width() - width) / 2.0).max(t.space_xl);
        ui.horizontal(|ui| {
            ui.add_space(side);
            ui.vertical(|ui| {
                ui.set_width(width - t.space_xl);
                ui.add_space(28.0);
                header(ui, back, &mut actions);
                ui.add_space(t.space_xl);
                if let Some(o) = offer {
                    recovery_banner(ui, c, o, &mut actions);
                    ui.add_space(t.space_xl);
                }
                ui.label(RichText::new("Start").size(theme::text::TITLE).strong());
                ui.add_space(t.space_md);
                tiles(ui, home, c, chip, &mut actions);
                ui.add_space(28.0);
                recent_list(ui, home, settings, &rows, c, &mut actions);
                ui.add_space(t.space_lg);
                footer(ui, settings, &mut actions);
                ui.add_space(28.0);
            });
        });
    });
    actions
}

/// Up/Down move through the recent models and Enter opens the highlighted
/// one, while no other field has the keyboard (the search box may).
fn keys(ui: &Ui, home: &mut HomePage, rows: &[&RecentModel], actions: &mut Vec<HomeAction>) {
    let focus = ui.ctx().memory(|m| m.focused());
    let free = focus.is_none() || focus == Some(search_id());
    if !free || egui::Popup::is_any_open(ui.ctx()) || rows.is_empty() {
        home.selected = home.selected.min(rows.len().saturating_sub(1));
        return;
    }
    let (down, up, enter) = ui.ctx().input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowDown), i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::Enter)));
    if down {
        home.selected = (home.selected + 1).min(rows.len() - 1);
    }
    if up {
        home.selected = home.selected.saturating_sub(1);
    }
    home.selected = home.selected.min(rows.len() - 1);
    if enter {
        let r = rows[home.selected];
        actions.push(if r.exists() { HomeAction::OpenPath(r.path.clone()) } else { HomeAction::Locate(r.path.clone()) });
    }
}

fn search_id() -> egui::Id {
    egui::Id::unique("home_search")
}

fn header(ui: &mut Ui, back: bool, actions: &mut Vec<HomeAction>) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Keystone").size(28.0).strong());
            ui.label(RichText::new("Structural analysis and design").weak());
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if back && ui.button("Back to the model").on_hover_text("Close Home (Esc)").clicked() {
                actions.push(HomeAction::Close);
            }
            ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).small().weak());
        });
    });
}

fn recovery_banner(ui: &mut Ui, c: &Colors, offer: &Recovery, actions: &mut Vec<HomeAction>) {
    let what = match &offer.original {
        Some(p) => format!("Changes to {} were not saved: Keystone may have stopped unexpectedly.", p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())),
        None => "A model that was never saved was found: Keystone may have stopped unexpectedly.".into(),
    };
    egui::Frame::new().fill(c.warn.gamma_multiply(0.10)).stroke(Stroke::new(1.0, c.warn.gamma_multiply(0.7))).corner_radius(6).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            let p = ui.painter();
            p.circle_filled(r.center(), 12.0, c.warn);
            p.text(r.center(), Align2::CENTER_CENTER, "!", FontId::proportional(17.0), Color32::WHITE);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(format!("Unsaved work from {} can be restored", keystone_session::recovery::format_time(offer.modified))).strong());
                theme::hint(ui, what);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let w = theme::tokens().footer_button_width;
                if ui.add(egui::Button::new("Discard").min_size(vec2(w, 0.0))).on_hover_text("Delete the recovery file").clicked() {
                    actions.push(HomeAction::Discard);
                }
                if ui.add(egui::Button::new(RichText::new("Restore").strong()).min_size(vec2(w, 0.0))).on_hover_text("Open the unsaved model").clicked() {
                    actions.push(HomeAction::Restore);
                }
            });
        });
    });
}

fn tiles(ui: &mut Ui, home: &mut HomePage, c: &Colors, chip: &str, actions: &mut Vec<HomeAction>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
        if tile(ui, c, TileIcon::New, "New model…", chip, "Standards, units and a structure template (Ctrl+N)").clicked() {
            actions.push(HomeAction::NewModel);
        }
        if tile(ui, c, TileIcon::Open, "Open…", "A model file (.ksm)", "Open a model file (Ctrl+O); files can also be dropped on the window").clicked() {
            actions.push(HomeAction::Open);
        }
        let ex = tile(ui, c, TileIcon::Example, "Open an example", "Models shipped with Keystone", "Verification models with their results checked on every build");
        egui::Popup::menu(&ex).width(TILE.x * 1.6).show(|ui| {
            let examples = home.examples().to_vec();
            if examples.is_empty() {
                theme::hint(ui, "No examples found (they are installed in Documents › Keystone › Examples).");
            }
            for e in examples {
                let r = ui.add(egui::Button::new(RichText::new(&e.title).strong()).frame(false)).on_hover_text(e.path.display().to_string());
                if !e.note.is_empty() {
                    theme::hint(ui, e.note);
                }
                ui.add_space(4.0);
                if r.clicked() {
                    actions.push(HomeAction::OpenPath(e.path.clone()));
                    ui.close();
                }
            }
        });
        if tile(ui, c, TileIcon::Copy, "New from an existing model…", "Its definitions, no geometry", "Materials, sections, load patterns, cases and combinations of a model you choose").clicked() {
            actions.push(HomeAction::NewFromExisting(None));
        }
    });
}

/// A large start action: an icon, a title and a line under it.
fn tile(ui: &mut Ui, c: &Colors, icon: TileIcon, title: &str, sub: &str, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(TILE, Sense::click());
    let hovered = resp.hovered() || resp.has_focus();
    let p = ui.painter();
    p.rect(rect, 6.0, if hovered { c.control_hover } else { c.window }, Stroke::new(1.0, if hovered { c.accent } else { c.line }), StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 34.0, rect.center().y), vec2(32.0, 32.0));
    draw_icon(p, icon_rect, icon, c.accent);
    let x = rect.left() + 62.0;
    p.text(pos2(x, rect.center().y - 3.0), Align2::LEFT_BOTTOM, title, FontId::proportional(theme::text::BODY + 1.0), c.text);
    let room = rect.right() - x - 8.0;
    let sub = ui.ctx().fonts_mut(|f| f.layout(sub.to_string(), FontId::proportional(theme::text::SMALL), c.text.gamma_multiply(0.68), room));
    p.galley(pos2(x, rect.center().y + 3.0), sub, c.text);
    let label = title.to_string();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    resp.on_hover_text(tip)
}

/// Our own line icons for the tiles (drawn, sharp at any scale).
fn draw_icon(p: &egui::Painter, r: Rect, icon: TileIcon, color: Color32) {
    let s = Stroke::new(1.6, color);
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let page = |p: &egui::Painter, dx: f32, dy: f32| {
        let pts = [at(0.18 + dx, 0.08 + dy), at(0.62 + dx, 0.08 + dy), at(0.82 + dx, 0.28 + dy), at(0.82 + dx, 0.92 + dy), at(0.18 + dx, 0.92 + dy)];
        p.add(egui::Shape::closed_line(pts.to_vec(), s));
    };
    match icon {
        TileIcon::New => {
            page(p, 0.0, 0.0);
            p.line_segment([at(0.5, 0.38), at(0.5, 0.74)], s);
            p.line_segment([at(0.32, 0.56), at(0.68, 0.56)], s);
        }
        TileIcon::Open => {
            let pts = vec![at(0.06, 0.2), at(0.38, 0.2), at(0.46, 0.3), at(0.94, 0.3), at(0.94, 0.84), at(0.06, 0.84)];
            p.add(egui::Shape::closed_line(pts, s));
            p.line_segment([at(0.06, 0.42), at(0.94, 0.42)], s);
        }
        TileIcon::Example => {
            // A two-bay frame on supports.
            for x in [0.14, 0.5, 0.86] {
                p.line_segment([at(x, 0.82), at(x, 0.26)], s);
                p.add(egui::Shape::convex_polygon(vec![at(x, 0.82), at(x - 0.08, 0.95), at(x + 0.08, 0.95)], color, Stroke::NONE));
            }
            p.line_segment([at(0.14, 0.26), at(0.86, 0.26)], s);
            p.line_segment([at(0.14, 0.54), at(0.86, 0.54)], s);
        }
        TileIcon::Copy => {
            let back = [at(0.08, 0.06), at(0.56, 0.06), at(0.56, 0.62), at(0.08, 0.62)];
            p.add(egui::Shape::closed_line(back.to_vec(), Stroke::new(1.2, color.gamma_multiply(0.7))));
            let front = [at(0.36, 0.34), at(0.92, 0.34), at(0.92, 0.94), at(0.36, 0.94)];
            p.add(egui::Shape::convex_polygon(front.to_vec(), Color32::TRANSPARENT, s));
            p.line_segment([at(0.48, 0.52), at(0.8, 0.52)], s);
            p.line_segment([at(0.48, 0.66), at(0.8, 0.66)], s);
            p.line_segment([at(0.48, 0.8), at(0.68, 0.8)], s);
        }
    }
}

fn recent_list(ui: &mut Ui, home: &mut HomePage, settings: &SettingsStore, rows: &[&RecentModel], c: &Colors, actions: &mut Vec<HomeAction>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Recent models").size(theme::text::TITLE).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut home.search).id(search_id()).hint_text("Search recent models").desired_width(260.0));
            if r.changed() {
                home.selected = 0;
            }
        });
    });
    ui.add_space(theme::tokens().space_md);
    let total = settings.settings.recent.len();
    egui::Frame::new().fill(c.window).stroke(Stroke::new(1.0, c.line)).corner_radius(6).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if total == 0 {
            empty(ui, "No recent models yet. Models you open or save are listed here, newest first; pin the ones you come back to.");
        } else if rows.is_empty() {
            empty(ui, &format!("No recent model matches \u{201c}{}\u{201d}.", home.search.trim()));
        }
        let now = home.now();
        // The actions show on the row under the pointer, or on the
        // highlighted row when the pointer is not over the list.
        // Rows have a fixed height, so the row under the pointer is known
        // before they are drawn.
        let (start, width) = (ui.cursor().min, ui.available_width());
        let step = ROW_HEIGHT + ui.spacing().item_spacing.y;
        let row_rect = |k: usize| Rect::from_min_size(start + vec2(0.0, k as f32 * step), vec2(width, ROW_HEIGHT));
        let pointer_row = (0..rows.len()).find(|&k| ui.rect_contains_pointer(row_rect(k)));
        for (k, r) in rows.iter().enumerate() {
            if k > 0 {
                let y = ui.cursor().top();
                ui.painter().hline(ui.max_rect().x_range().shrink(8.0), y, Stroke::new(1.0, c.line.gamma_multiply(0.6)));
            }
            let preview = settings.preview(&r.path, crate::settings::preview::modified(&r.path));
            let show_actions = pointer_row.map_or(k == home.selected, |p| p == k);
            let state = RowState { selected: k == home.selected, show_actions, now };
            row(ui, r, state, preview, c, actions, &mut home.selected, k);
        }
    });
}

fn empty(ui: &mut Ui, text: &str) {
    ui.add_space(18.0);
    ui.vertical_centered(|ui| theme::hint(ui, text));
    ui.add_space(18.0);
}

/// How a row of the recent models is drawn.
#[derive(Clone, Copy)]
struct RowState {
    /// Highlighted (keyboard, or the last row the pointer moved over).
    selected: bool,
    /// Pin, Folder and Remove buttons at the right.
    show_actions: bool,
    now: u64,
}

/// One recent model.
#[allow(clippy::too_many_arguments)]
fn row(ui: &mut Ui, r: &RecentModel, state: RowState, preview: Option<&crate::settings::preview::Preview>, c: &Colors, actions: &mut Vec<HomeAction>, selection: &mut usize, index: usize) {
    let RowState { selected, show_actions, now } = state;
    let exists = r.exists();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter_at(rect);
    if selected {
        p.rect_filled(rect, 4.0, c.accent_fill.gamma_multiply(0.7));
    } else if hovered {
        p.rect_filled(rect, 4.0, c.control_hover.gamma_multiply(0.7));
    }
    let text = if exists { c.text } else { c.text.gamma_multiply(0.45) };
    // Preview box.
    let pv = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - PREVIEW.y / 2.0), PREVIEW);
    p.rect(pv, 3.0, c.field, Stroke::new(1.0, c.line), StrokeKind::Inside);
    match preview.filter(|x| !x.is_empty()) {
        Some(x) if exists => x.paint(&p, pv, 6.0, c.text.gamma_multiply(0.7)),
        _ => {
            let initials: String = r.name.chars().filter(|ch| ch.is_alphanumeric()).take(2).collect::<String>().to_uppercase();
            p.text(pv.center(), Align2::CENTER_CENTER, initials, FontId::proportional(18.0), c.text.gamma_multiply(0.3));
        }
    }
    let x = pv.right() + 14.0;
    let mut name_end = x;
    if r.pinned {
        draw_pin(&p, Rect::from_min_size(pos2(x, rect.top() + 13.0), vec2(12.0, 14.0)), c.accent);
        name_end += 18.0;
    }
    let name = p.text(pos2(name_end, rect.top() + 12.0), Align2::LEFT_TOP, &r.name, FontId::proportional(theme::text::BODY + 1.0), text);
    if !exists {
        p.text(pos2(name.right() + 10.0, name.center().y), Align2::LEFT_CENTER, "File not found", FontId::proportional(theme::text::SMALL), c.warn);
    }
    // Actions at the right on hover / highlight; the date otherwise.
    let right = rect.right() - 10.0;
    let date_x = right - 230.0;
    let folder_room = date_x - x - 12.0;
    let folder = middle_ellipsis(ui, &r.folder(), folder_room, FontId::proportional(theme::text::SMALL));
    p.text(pos2(x, rect.bottom() - 14.0), Align2::LEFT_BOTTOM, folder, FontId::proportional(theme::text::SMALL), c.text.gamma_multiply(0.62));
    p.text(pos2(date_x, rect.center().y), Align2::LEFT_CENTER, recent::when(r.last_opened, now), FontId::proportional(theme::text::SMALL), text.gamma_multiply(0.8));
    let mut clicked_action = false;
    if show_actions {
        let w = 70.0;
        let buttons: Vec<(&str, HomeAction, &str)> = if exists {
            vec![
                (if r.pinned { "Unpin" } else { "Pin" }, HomeAction::Pin(r.path.clone(), !r.pinned), "Keep it at the top of the list"),
                ("Folder", HomeAction::ShowFolder(r.path.clone()), "Show the file in its folder"),
                ("Remove", HomeAction::Remove(r.path.clone()), "Remove it from the list (the file stays)"),
            ]
        } else {
            vec![("Locate…", HomeAction::Locate(r.path.clone()), "Find the moved file"), ("Remove", HomeAction::Remove(r.path.clone()), "Remove it from the list")]
        };
        let mut bx = right - w * buttons.len() as f32 - 6.0 * (buttons.len() as f32 - 1.0);
        for (label, action, tip) in buttons {
            let br = Rect::from_min_size(pos2(bx, rect.center().y - 11.0), vec2(w, 22.0));
            // In a child of the row so the list's layout does not move (`put` would advance it).
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(br).layout(Layout::left_to_right(Align::Center)));
            if child.add_sized(br.size(), egui::Button::new(RichText::new(label).small())).on_hover_text(tip).clicked() {
                actions.push(action);
                clicked_action = true;
            }
            bx += w + 6.0;
        }
    }
    if resp.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
        *selection = index;
    }
    let tip = if exists { format!("{}\nOpened {}", r.path.display(), recent::date(r.last_opened)) } else { format!("{}\nThe file is missing: Locate… finds it", r.path.display()) };
    let resp = resp.on_hover_text(tip);
    if resp.clicked() && !clicked_action {
        actions.push(if exists { HomeAction::OpenPath(r.path.clone()) } else { HomeAction::Locate(r.path.clone()) });
    }
    resp.context_menu(|ui| {
        if exists {
            if ui.button("Open").clicked() {
                actions.push(HomeAction::OpenPath(r.path.clone()));
            }
            if ui.button(if r.pinned { "Unpin" } else { "Pin to the top" }).clicked() {
                actions.push(HomeAction::Pin(r.path.clone(), !r.pinned));
            }
            if ui.button("Show in folder").clicked() {
                actions.push(HomeAction::ShowFolder(r.path.clone()));
            }
            if ui.button("New from this model…").clicked() {
                actions.push(HomeAction::NewFromExisting(Some(r.path.clone())));
            }
        } else if ui.button("Locate…").clicked() {
            actions.push(HomeAction::Locate(r.path.clone()));
        }
        if ui.button("Remove from the list").clicked() {
            actions.push(HomeAction::Remove(r.path.clone()));
        }
    });
    let label = r.name.clone();
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Button, exists, &label));
}

/// A pin drawn as a head, a band and a point.
fn draw_pin(p: &egui::Painter, r: Rect, color: Color32) {
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    p.circle_filled(at(0.5, 0.28), r.width() * 0.32, color);
    p.line_segment([at(0.2, 0.55), at(0.8, 0.55)], Stroke::new(1.6, color));
    p.line_segment([at(0.5, 0.55), at(0.5, 1.0)], Stroke::new(1.4, color));
}

/// `text` shortened in the middle with "…" to fit `width` points.
fn middle_ellipsis(ui: &Ui, text: &str, width: f32, font: FontId) -> String {
    let fits = |s: &str| ui.ctx().fonts_mut(|f| f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x) <= width;
    if fits(text) || width <= 0.0 {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    // The most characters kept (half from each end) that still fit.
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s = shorten(&chars, mid);
        if fits(&s) { lo = mid } else { hi = mid - 1 }
    }
    shorten(&chars, lo)
}

fn shorten(chars: &[char], keep: usize) -> String {
    let head = keep.div_ceil(2);
    let tail = keep / 2;
    let a: String = chars[..head.min(chars.len())].iter().collect();
    let b: String = chars[chars.len().saturating_sub(tail)..].iter().collect();
    format!("{a}…{b}")
}

fn footer(ui: &mut Ui, settings: &SettingsStore, actions: &mut Vec<HomeAction>) {
    ui.horizontal(|ui| {
        let mut on = settings.settings.show_home_at_startup;
        if ui.checkbox(&mut on, "Show Home when Keystone starts").on_hover_text("Off: Keystone starts with the New model window").changed() {
            actions.push(HomeAction::ShowAtStartup(on));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            theme::hint(ui, "Ctrl+K searches every command  ·  File › Home comes back here");
        });
    });
}
