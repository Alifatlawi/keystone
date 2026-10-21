use eframe::egui::{self, Context, Id, Rect, WidgetText};

pub fn same_point(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    keystone_core::distance(a, b) <= tol
}

fn workspace_id() -> Id {
    Id::unique("keystone_workspace_rect")
}

/// Records the area below the menu bar and toolbar and above the status bar.
pub fn set_workspace(ctx: &Context, rect: Rect) {
    ctx.data_mut(|d| d.insert_temp(workspace_id(), rect));
}

/// The area below the menu bar and toolbar and above the status bar.
pub fn workspace(ctx: &Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Rect>(workspace_id())).filter(|r| r.is_positive())
}

/// A dialog window kept inside the workspace, so it never hides the menus
/// and toolbars. The first time it opens it is centred over the workspace
/// (where the work is, not over the navigator at the top left): egui lays a
/// new window out unseen, then it is moved so its centre sits at
/// [`dialog_centre`]. After that its top left corner stays put (growing
/// content does not shift the controls under the pointer) and the user's
/// moves are kept. Windows placed by their caller use [`dialog_placed`].
pub fn dialog<'a>(ctx: &Context, title: impl Into<WidgetText>) -> egui::Window<'a> {
    let title: WidgetText = title.into();
    // The id egui gives a window of this title.
    let id = Id::unique(Some(title.text()));
    let window = egui::Window::new(title);
    let Some(r) = workspace(ctx) else { return window };
    let window = window.constrain_to(r);
    let key = id.with("keystone_dialog_placing");
    let placing: Option<Placing> = ctx.data(|d| d.get_temp(key));
    if placing == Some(Placing::Done) {
        return window;
    }
    let Some(mut area) = egui::AreaState::load(ctx, id).filter(|a| a.size.is_some()) else {
        // Not laid out yet (egui's unseen sizing pass): note whether another
        // window is open where this one would go (a window opened from
        // another one), and start about where a default-sized window centres.
        let guess = Rect::from_center_size(dialog_centre(r), egui::vec2(340.0, 420.0));
        let other = ctx.memory(|m| {
            m.layer_ids()
                .filter(|l| l.order == egui::Order::Middle && l.id != id && m.areas().visible_last_frame(l))
                .filter_map(|l| m.area_rect(l.id).map(|o| (l.id, o)))
                .find(|(_, o)| o.intersects(guess) && r.contains_rect(o.shrink(1.0)))
        });
        ctx.data_mut(|d| d.insert_temp(key, Placing::Placing { beside: other, last: egui::Vec2::ZERO, frames: 0 }));
        return window.default_pos(guess.min);
    };
    let (beside, last, frames) = match placing {
        Some(Placing::Placing { beside, last, frames }) => (beside, last, frames),
        _ => (None, egui::Vec2::ZERO, 0),
    };
    // Placed on the first two frames the size is known (egui may still
    // adjust an auto-sized window once), then left alone.
    let size = area.size.unwrap_or_default();
    let settled = (last - size).length() < 0.5 || frames >= 1;
    ctx.data_mut(|d| d.insert_temp(key, if settled { Placing::Done } else { Placing::Placing { beside, last: size, frames: frames + 1 } }));
    let at = match beside {
        Some((other, o)) => {
            let (at, moved) = beside_rect(r, o, size);
            // Not room beside it: the other window goes to the far edge so
            // the two overlap as little as possible.
            if let (Some(corner), Some(mut a)) = (moved, egui::AreaState::load(ctx, other)) {
                a.set_left_top_pos(corner);
                ctx.memory_mut(|m| m.areas_mut().set_state(egui::LayerId::new(egui::Order::Middle, other), a));
            }
            at
        }
        None => dialog_centre(r) - size / 2.0,
    };
    // Moved through the area's stored state: a window dragged by its title
    // bar takes its position from there, not from `current_pos`. A window
    // taller or wider than the workspace starts at its top / left.
    area.set_left_top_pos(at.min(r.max - size).max(r.min));    ctx.memory_mut(|m| m.areas_mut().set_state(egui::LayerId::new(egui::Order::Middle, id), area));
    window
}

/// Where [`dialog`] is in placing a window.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Placing {
    /// Being placed: centred, or beside the window `beside` it would cover;
    /// the size seen last frame and the frames placed so far.
    Placing { beside: Option<(Id, Rect)>, last: egui::Vec2, frames: u8 },
    Done,
}

/// The top left corner of a window of `size` beside the window `o` in the
/// workspace `r`: to its right or left where it fits; otherwise the two are
/// tiled from the top left corner of the workspace, `o` first (its new top
/// left corner is the second value), so they cover as little of each other
/// as possible.
pub(crate) fn beside_rect(r: Rect, o: Rect, size: egui::Vec2) -> (egui::Pos2, Option<egui::Pos2>) {
    let gap = 8.0;
    let top = o.top().max(r.top());
    if o.right() + gap + size.x <= r.right() {
        (egui::pos2(o.right() + gap, top), None)
    } else if o.left() - gap - size.x >= r.left() {
        (egui::pos2(o.left() - gap - size.x, top), None)
    } else {
        let corner = r.min + egui::vec2(16.0, 16.0);
        (egui::pos2((corner.x + o.width() + 16.0).min(r.right() - size.x), corner.y), Some(corner))
    }
}

/// A dialog kept inside the workspace whose caller places it (next to the
/// object it is about, for example).
pub fn dialog_placed<'a>(ctx: &Context, title: impl Into<WidgetText>) -> egui::Window<'a> {
    let window = egui::Window::new(title);
    match workspace(ctx) {
        Some(r) => window.constrain_to(r),
        None => window,
    }
}

/// Where a dialog's centre goes in the workspace `r`: the middle, a little
/// above it (45 % of the height from the top, as desktop guidelines place
/// dialogs; tall windows still fit).
pub fn dialog_centre(r: Rect) -> egui::Pos2 {
    egui::pos2(r.center().x, r.top() + r.height() * 0.45)
}

/// A number on screen when its quantity is not known: six significant
/// digits, never in exponent notation (0.0000015, 12345678). Values of a
/// known quantity use [`keystone_core::UnitSystem::format`] (fixed decimals
/// per quantity); CSV export keeps `crate::util::fmt_num`.
pub fn fmt_num(v: f64) -> String {
    keystone_core::units::fmt_sig(v, 6)
}

/// A result value of `q` in display units on screen: round-off against
/// `peak` (the largest value of the quantity in view) shown as 0, then the
/// quantity's decimals ([`keystone_io::tables::results::fmt_display`]).
pub fn fmt_result(units: &keystone_core::UnitSystem, display_value: f64, peak: f64, q: keystone_core::Quantity) -> String {
    keystone_io::tables::results::fmt_display(units, display_value, peak, q)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_open_beside_the_window_they_would_cover() {
        let r = Rect::from_min_max(egui::pos2(0.0, 50.0), egui::pos2(1440.0, 900.0));
        let o = Rect::from_min_size(egui::pos2(500.0, 200.0), egui::vec2(400.0, 300.0));
        // Room on the right.
        assert_eq!(beside_rect(r, o, egui::vec2(300.0, 200.0)), (egui::pos2(908.0, 200.0), None));
        // Too wide for either side: both tiled from the top left corner.
        let (at, moved) = beside_rect(r, o, egui::vec2(900.0, 200.0));
        assert_eq!(moved, Some(egui::pos2(16.0, 66.0)));
        assert_eq!(at, egui::pos2(432.0, 66.0));
        // The dialog centre is in the middle, a little above it.
        let c = dialog_centre(r);
        assert_eq!(c.x, 720.0);
        assert!(c.y < r.center().y && c.y > r.top());
    }
}
