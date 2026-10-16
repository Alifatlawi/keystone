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
/// and toolbars (and is placed automatically just below them).
pub fn dialog<'a>(ctx: &Context, title: impl Into<WidgetText>) -> egui::Window<'a> {
    let window = egui::Window::new(title);
    match workspace(ctx) {
        Some(r) => window.constrain_to(r),
        None => window,
    }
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
