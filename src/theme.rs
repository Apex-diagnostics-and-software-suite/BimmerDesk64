//! Avalonia UI (SukiUI / Semi.Avalonia Dark) Design System for egui.
#![allow(dead_code)]
//!
//! Recreates the modern, airy, high-clarity Avalonia v11 (SukiUI / Semi Dark) aesthetic:
//! - Deep Indigo-Charcoal Base Canvas: `#11131A`
//! - Floating Dock Sidebar Surface: `#161922`
//! - Elevated Avalonia Card Surface: `#1B202C` with subtle specular border `#2B3245`
//! - Sunken Input Well: `#0D1017`
//! - Primary Avalonia Accent: Electric Indigo-Azure `#4F8EF7` / Hover `#6EA3FF`
//! - Pill-style Segmented Tab Strips, soft tinted badges, and generous workshop spacing.

use egui::{Color32, CornerRadius, RichText, Stroke, Ui, Visuals};

pub const COLOR_BG_MICA: Color32 = Color32::from_rgb(17, 19, 26);       // #11131A Avalonia Base Canvas
pub const COLOR_SIDEBAR: Color32 = Color32::from_rgb(22, 25, 34);       // #161922 Avalonia Dock Surface
pub const COLOR_CARD_BG: Color32 = Color32::from_rgb(27, 32, 44);       // #1B202C Avalonia Elevated Card
pub const COLOR_CARD_BORDER: Color32 = Color32::from_rgb(43, 50, 69);   // #2B3245 Subtle Specular Border
pub const COLOR_CARD_HOVER: Color32 = Color32::from_rgb(36, 43, 59);    // #242B3B Interactive Hover
pub const COLOR_INPUT_WELL: Color32 = Color32::from_rgb(13, 16, 23);    // #0D1017 Sunken Input Well

pub const COLOR_ACCENT: Color32 = Color32::from_rgb(79, 142, 247);        // #4F8EF7 Avalonia Azure-Indigo
pub const COLOR_ACCENT_HOVER: Color32 = Color32::from_rgb(110, 163, 255); // #6EA3FF Soft Bright Azure
pub const COLOR_ACCENT_ACTIVE: Color32 = Color32::from_rgb(56, 116, 224); // #3874E0 Pressed Accent

pub const COLOR_M_LIGHT_BLUE: Color32 = Color32::from_rgb(56, 189, 248);
pub const COLOR_M_DARK_BLUE: Color32 = Color32::from_rgb(79, 142, 247);
pub const COLOR_M_RED: Color32 = Color32::from_rgb(244, 63, 94);

pub const COLOR_SUCCESS: Color32 = Color32::from_rgb(16, 185, 129);     // #10B981 Semi Emerald
pub const COLOR_DANGER: Color32 = Color32::from_rgb(244, 63, 94);       // #F43F5E Semi Rose-Crimson
pub const COLOR_WARNING: Color32 = Color32::from_rgb(245, 158, 11);     // #F59E0B Semi Amber

pub const COLOR_TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);   // #F1F5F9 Crisp White-Slate
pub const COLOR_TEXT_SECONDARY: Color32 = Color32::from_rgb(156, 168, 190); // #9CA8BE Soft Cool Grey
pub const COLOR_TEXT_MUTED: Color32 = Color32::from_rgb(104, 116, 140);     // #68748C Muted Caption

pub const CORNER_RADIUS: CornerRadius = CornerRadius::same(8);
pub const CARD_CORNER_RADIUS: CornerRadius = CornerRadius::same(10);

static FONTS_INITIALIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Applies the Avalonia UI (SukiUI / Semi Dark) theme to the egui context.
pub fn apply_fluent_theme(ctx: &egui::Context) {
    if !FONTS_INITIALIZED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        configure_fonts(ctx);
    }

    let mut style = (*ctx.style()).clone();
    style.spacing.button_padding = egui::vec2(13.0, 7.0);
    style.spacing.item_spacing = egui::vec2(9.0, 7.0);
    style.spacing.interact_size = egui::vec2(46.0, 30.0);
    style.spacing.window_margin = egui::Margin::same(16);

    let mut visuals = Visuals::dark();

    // Window and panels
    visuals.panel_fill = COLOR_BG_MICA;
    visuals.window_fill = COLOR_CARD_BG;
    visuals.window_stroke = Stroke::new(1.0_f32, COLOR_CARD_BORDER);
    visuals.window_corner_radius = CARD_CORNER_RADIUS;

    // Non-interactive surfaces (Cards, Separators, Labels)
    visuals.widgets.noninteractive.bg_fill = COLOR_CARD_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, COLOR_CARD_BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, COLOR_TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CORNER_RADIUS;

    // Inactive interactive controls (Avalonia subtle raised buttons & combo boxes)
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(34, 40, 54);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(54, 63, 84));
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, COLOR_TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CORNER_RADIUS;

    // Hovered controls (Avalonia soft glow border + elevated surface)
    visuals.widgets.hovered.bg_fill = COLOR_CARD_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.5_f32, COLOR_ACCENT_HOVER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CORNER_RADIUS;

    // Active / pressed controls
    visuals.widgets.active.bg_fill = COLOR_ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, COLOR_ACCENT_ACTIVE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CORNER_RADIUS;

    // Open combo-box / menu state
    visuals.widgets.open.bg_fill = Color32::from_rgb(38, 46, 64);
    visuals.widgets.open.bg_stroke = Stroke::new(1.5_f32, COLOR_ACCENT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.open.corner_radius = CORNER_RADIUS;

    // Selection highlight
    visuals.selection.bg_fill = COLOR_ACCENT.gamma_multiply(0.38);
    visuals.selection.stroke = Stroke::new(1.0_f32, COLOR_ACCENT_HOVER);

    // Sunken input wells & alternating table stripes
    visuals.extreme_bg_color = COLOR_INPUT_WELL;
    visuals.faint_bg_color = Color32::from_rgb(22, 26, 36);
    visuals.striped = true;

    style.visuals = visuals;
    ctx.set_style(style);
}

/// Renders a sleek 3-segment BMW M accent bar across the top of a header or sidebar.
pub fn render_m_stripe(ui: &mut Ui) {
    let width = ui.available_width().max(60.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 3.0), egui::Sense::hover());
    let third = rect.width() / 3.0;
    let p = ui.painter();
    p.rect_filled(
        egui::Rect::from_min_max(rect.min, egui::pos2(rect.min.x + third, rect.max.y)),
        0.0,
        COLOR_M_LIGHT_BLUE,
    );
    p.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(rect.min.x + third, rect.min.y),
            egui::pos2(rect.min.x + third * 2.0, rect.max.y),
        ),
        0.0,
        COLOR_M_DARK_BLUE,
    );
    p.rect_filled(
        egui::Rect::from_min_max(egui::pos2(rect.min.x + third * 2.0, rect.min.y), rect.max),
        0.0,
        COLOR_M_RED,
    );
}

/// Renders an Avalonia SukiUI-style elevated surface card with a soft 1px specular border and 10px radius.
pub fn fluent_card(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(COLOR_CARD_BG)
        .stroke(Stroke::new(1.0_f32, COLOR_CARD_BORDER))
        .corner_radius(CARD_CORNER_RADIUS)
        .inner_margin(egui::Margin::same(15))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            add_contents(ui);
        });
}

/// Beginner-friendly Avalonia InfoBar / Stepper Banner that explains in plain English
/// what the current screen does and shows numbered step pills.
pub fn workshop_guide_banner(
    ui: &mut Ui,
    icon: &str,
    title: &str,
    plain_summary: &str,
    steps: &[&str],
) {
    egui::Frame::NONE
        .fill(Color32::from_rgb(23, 30, 46))
        .stroke(Stroke::new(1.0_f32, COLOR_ACCENT.gamma_multiply(0.45)))
        .corner_radius(CARD_CORNER_RADIUS)
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                egui::Frame::NONE
                    .fill(COLOR_ACCENT.gamma_multiply(0.18))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(9, 7))
                    .show(ui, |ui| {
                        ui.label(RichText::new(icon).size(19.0).color(COLOR_ACCENT_HOVER));
                    });
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    ui.add(egui::Label::new(RichText::new(title).size(14.0).strong().color(Color32::WHITE)).wrap());
                    ui.add(egui::Label::new(RichText::new(plain_summary).size(12.0).color(COLOR_TEXT_SECONDARY)).wrap());
                    if !steps.is_empty() {
                        ui.add_space(5.0);
                        ui.horizontal_wrapped(|ui| {
                            for (idx, step) in steps.iter().enumerate() {
                                if idx > 0 {
                                    ui.label(RichText::new("›").color(COLOR_ACCENT_HOVER).strong().size(13.0));
                                }
                                egui::Frame::NONE
                                    .fill(Color32::from_rgb(31, 40, 58))
                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(52, 66, 94)))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(9, 3))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("{}. {}", idx + 1, step))
                                                .size(11.0)
                                                .strong()
                                                .color(COLOR_TEXT_PRIMARY),
                                        );
                                    });
                            }
                        });
                    }
                });
            });
        });
}

/// Avalonia Semi-style soft pastel status pill badge.
pub fn status_badge(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::NONE
        .fill(color.gamma_multiply(0.15))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(color).size(11.5).strong());
        });
}

/// Renders an Avalonia SegmentedControl / TabStrip pill button.
pub fn defined_tab_button(ui: &mut Ui, is_active: bool, text: &str) -> egui::Response {
    let (bg_color, border_stroke, text_color) = if is_active {
        (
            COLOR_ACCENT,
            Stroke::new(1.5_f32, COLOR_ACCENT_HOVER),
            Color32::WHITE,
        )
    } else {
        (
            Color32::from_rgb(31, 37, 51),
            Stroke::new(1.0_f32, Color32::from_rgb(52, 61, 82)),
            COLOR_TEXT_SECONDARY,
        )
    };

    let btn = egui::Button::new(RichText::new(text).color(text_color).strong().size(12.5))
        .fill(bg_color)
        .stroke(border_stroke)
        .corner_radius(CornerRadius::same(8));

    let resp = ui.add(btn);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Configures high-quality Windows native typography (`segoeui.ttf`, `seguisym.ttf`, `seguiemj.ttf`).
pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
        fonts.font_data.insert(
            "segoe_ui".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            prop.insert(0, "segoe_ui".to_owned());
        }
    }

    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\seguisym.ttf") {
        fonts.font_data.insert(
            "segoe_ui_symbol".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            prop.push("segoe_ui_symbol".to_owned());
        }
        if let Some(mono) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            mono.push("segoe_ui_symbol".to_owned());
        }
    }

    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\seguiemj.ttf") {
        fonts.font_data.insert(
            "segoe_ui_emoji".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            prop.push("segoe_ui_emoji".to_owned());
        }
        if let Some(mono) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            mono.push("segoe_ui_emoji".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_configure_fonts() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        let _ = ctx.run(Default::default(), |_| {});
        let fid = egui::FontId::proportional(14.0);
        for s in ['\u{26A0}', '💡', '⚙', '🛡', '⚡', '🚗', '🔧'] {
            let has = ctx.fonts(|f| f.lock().fonts.has_glyph(&fid, s));
            assert!(has, "Glyph '{s}' missing in font definitions!");
        }
    }
}
