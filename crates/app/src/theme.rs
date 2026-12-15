//! Giao diện: bảng màu sáng (mặc định) và tối, cỡ chữ, khoảng cách, bo góc.
//! Chỉ là tham số vẽ, không tốn thêm RAM.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, Style, TextStyle,
    Theme, Ui, Visuals, vec2,
};

/// Màu dùng trong code vẽ, theo chế độ sáng/tối đang bật.
#[derive(Clone, Copy)]
pub struct Palette {
    pub accent: Color32,
    pub accent_text: Color32,
    pub sidebar_bg: Color32,
    pub bar_bg: Color32,
    pub row_hover: Color32,
    pub row_selected: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub border: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub error: Color32,
}

const ACCENT: Color32 = Color32::from_rgb(37, 99, 235);

pub const LIGHT: Palette = Palette {
    accent: ACCENT,
    accent_text: Color32::WHITE,
    sidebar_bg: Color32::from_rgb(246, 247, 249),
    bar_bg: Color32::from_rgb(250, 251, 252),
    row_hover: Color32::from_rgb(234, 237, 241),
    row_selected: Color32::from_rgb(221, 231, 253),
    text: Color32::from_rgb(31, 41, 51),
    weak: Color32::from_rgb(107, 114, 128),
    border: Color32::from_rgb(227, 230, 234),
    ok: Color32::from_rgb(22, 163, 74),
    warn: Color32::from_rgb(180, 83, 9),
    error: Color32::from_rgb(220, 38, 38),
};

pub const DARK: Palette = Palette {
    accent: Color32::from_rgb(59, 130, 246),
    accent_text: Color32::WHITE,
    sidebar_bg: Color32::from_rgb(24, 26, 31),
    bar_bg: Color32::from_rgb(30, 32, 38),
    row_hover: Color32::from_rgb(42, 45, 53),
    row_selected: Color32::from_rgb(35, 52, 88),
    text: Color32::from_rgb(229, 231, 235),
    weak: Color32::from_rgb(148, 155, 168),
    border: Color32::from_rgb(52, 56, 66),
    ok: Color32::from_rgb(74, 222, 128),
    warn: Color32::from_rgb(251, 191, 36),
    error: Color32::from_rgb(248, 113, 113),
};

impl Palette {
    pub fn of(ui: &Ui) -> Palette {
        if ui.visuals().dark_mode { DARK } else { LIGHT }
    }

    pub fn method(&self, method: &str) -> Color32 {
        let dark = self.text == DARK.text;
        let (light, dark_c) = match method.to_ascii_uppercase().as_str() {
            "GET" => ((22, 163, 74), (74, 222, 128)),
            "POST" => ((217, 119, 6), (251, 191, 36)),
            "PUT" => ((37, 99, 235), (96, 165, 250)),
            "PATCH" => ((124, 58, 237), (167, 139, 250)),
            "DELETE" => ((220, 38, 38), (248, 113, 113)),
            rest_tool_core::SOCKET_IO => ((13, 148, 136), (45, 212, 191)),
            _ => ((107, 114, 128), (148, 155, 168)),
        };
        let (r, g, b) = if dark { dark_c } else { light };
        Color32::from_rgb(r, g, b)
    }

    /// Màu tô cú pháp JSON theo loại token.
    pub fn json(&self, kind: crate::json::Kind) -> Color32 {
        use crate::json::Kind;
        let dark = self.text == DARK.text;
        let rgb = |l: (u8, u8, u8), d: (u8, u8, u8)| {
            let (r, g, b) = if dark { d } else { l };
            Color32::from_rgb(r, g, b)
        };
        match kind {
            Kind::Key => rgb((29, 78, 216), (122, 162, 247)),
            Kind::Str => rgb((21, 128, 61), (158, 206, 106)),
            Kind::Num => rgb((180, 83, 9), (255, 158, 100)),
            Kind::Lit => rgb((124, 58, 237), (187, 154, 247)),
            Kind::Punct | Kind::Comment => self.weak,
            Kind::Other => self.text,
        }
    }

    /// Màu chữ và màu nền nhạt cho mã trạng thái HTTP.
    pub fn status(&self, code: u16) -> (Color32, Color32) {
        let fg = match code {
            200..=299 => self.ok,
            300..=399 => self.accent,
            400..=499 => self.warn,
            _ => self.error,
        };
        (fg, fg.gamma_multiply(0.14))
    }
}

/// Áp dụng giao diện cho cả hai chế độ và bật chế độ được chọn.
pub fn apply(ctx: &egui::Context, dark: bool) {
    ctx.style_mut_of(Theme::Light, |s| configure(s, &LIGHT, Visuals::light()));
    ctx.style_mut_of(Theme::Dark, |s| configure(s, &DARK, Visuals::dark()));
    ctx.set_theme(if dark { Theme::Dark } else { Theme::Light });
}

fn configure(style: &mut Style, p: &Palette, base: Visuals) {
    use FontFamily::{Monospace, Proportional};
    style.text_styles = [
        (TextStyle::Heading, FontId::new(19.0, Proportional)),
        (TextStyle::Body, FontId::new(14.0, Proportional)),
        (TextStyle::Button, FontId::new(14.0, Proportional)),
        (TextStyle::Small, FontId::new(11.5, Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, Monospace)),
    ]
    .into();

    let sp = &mut style.spacing;
    sp.item_spacing = vec2(8.0, 7.0);
    sp.button_padding = vec2(12.0, 5.0);
    sp.interact_size.y = 28.0;
    sp.window_margin = Margin::same(14);
    sp.menu_margin = Margin::same(6);
    sp.indent = 16.0;

    let r6 = CornerRadius::same(6);
    let mut v = base;
    let dark = v.dark_mode;
    let (bg, hover_bg, active_bg, stroke, stroke_hover) = if dark {
        (
            Color32::from_rgb(36, 39, 46),
            Color32::from_rgb(46, 50, 59),
            Color32::from_rgb(56, 61, 72),
            Color32::from_rgb(58, 63, 74),
            Color32::from_rgb(82, 89, 104),
        )
    } else {
        (
            Color32::WHITE,
            Color32::from_rgb(242, 244, 247),
            Color32::from_rgb(229, 233, 240),
            Color32::from_rgb(213, 217, 223),
            Color32::from_rgb(184, 192, 204),
        )
    };

    v.panel_fill = if dark {
        Color32::from_rgb(28, 30, 36)
    } else {
        Color32::WHITE
    };
    v.window_fill = v.panel_fill;
    v.extreme_bg_color = if dark {
        Color32::from_rgb(20, 22, 26)
    } else {
        Color32::WHITE
    };
    v.text_edit_bg_color = Some(v.extreme_bg_color);
    v.faint_bg_color = if dark {
        Color32::from_rgb(33, 36, 42)
    } else {
        Color32::from_rgb(248, 249, 251)
    };
    v.code_bg_color = if dark {
        Color32::from_rgb(36, 39, 46)
    } else {
        Color32::from_rgb(243, 244, 246)
    };
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.error;
    v.override_text_color = None;

    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_shadow = Shadow {
        offset: [0, 6],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 90 } else { 28 }),
    };
    v.popup_shadow = Shadow {
        offset: [0, 3],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 80 } else { 22 }),
    };
    v.selection.bg_fill = p.row_selected;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.striped = true;
    v.collapsing_header_frame = false;

    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r6;

    for (wv, fill, st, fg) in [
        (&mut w.inactive, bg, stroke, p.text),
        (&mut w.hovered, hover_bg, stroke_hover, p.text),
        (&mut w.active, active_bg, p.accent, p.text),
        (&mut w.open, hover_bg, stroke_hover, p.text),
    ] {
        wv.bg_fill = fill;
        wv.weak_bg_fill = fill;
        wv.bg_stroke = Stroke::new(1.0, st);
        wv.fg_stroke = Stroke::new(1.0, fg);
        wv.corner_radius = r6;
        wv.expansion = 0.0;
    }
    style.visuals = v;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_is_default_and_dark_can_be_switched() {
        let ctx = egui::Context::default();
        apply(&ctx, false);
        ctx.run_ui(Default::default(), |_| {})
            .drop_without_applying_deltas();
        assert!(!ctx.global_style().visuals.dark_mode);
        assert_eq!(ctx.global_style().visuals.panel_fill, Color32::WHITE);

        apply(&ctx, true);
        ctx.run_ui(Default::default(), |_| {})
            .drop_without_applying_deltas();
        assert!(ctx.global_style().visuals.dark_mode);
    }

    /// Ở chế độ sáng, mọi đường kẻ (vạch ngăn panel) phải là màu viền nhạt, không có vạch tối.
    #[test]
    fn light_theme_separators_are_light() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        apply(&ctx, false);
        let mut c = rest_tool_core::Collection::new("X");
        let id = c
            .add_request(None, "Tạo", rest_tool_core::RequestSpec::get("http://h/x"))
            .unwrap();
        let mut s = crate::state::AppState::new("x.json".into(), c);
        s.select(id);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1200.0, 800.0),
            )),
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| crate::ui::draw(ui, &mut s));

        fn lines(sh: &egui::epaint::Shape, out: &mut Vec<Color32>) {
            use egui::epaint::Shape;
            match sh {
                Shape::Vec(v) => v.iter().for_each(|s| lines(s, out)),
                Shape::LineSegment { stroke, .. } => out.push(stroke.color),
                _ => {}
            }
        }
        let mut colors = Vec::new();
        out.shapes
            .iter()
            .for_each(|cs| lines(&cs.shape, &mut colors));
        out.drop_without_applying_deltas();

        assert!(colors.len() >= 4, "thiếu vạch ngăn panel: {colors:?}");
        assert!(colors.iter().all(|c| *c == LIGHT.border), "{colors:?}");
    }

    #[test]
    fn status_colors_by_class() {
        assert_eq!(LIGHT.status(204).0, LIGHT.ok);
        assert_eq!(LIGHT.status(404).0, LIGHT.warn);
        assert_eq!(LIGHT.status(503).0, LIGHT.error);
    }
}
