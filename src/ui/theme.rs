//! Warna, huruf, dan bentuk. Palet diambil dari hutan tempat kancil hidup: pinus gelap,
//! kunyit sebagai satu-satunya aksen, dan pandan untuk hal yang berhasil.
use eframe::egui::{self, *};
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Pal {
    pub dark: bool,
    pub base: Color32,
    pub sheet: Color32,
    pub raised: Color32,
    pub well: Color32,
    pub line: Color32,
    pub text: Color32,
    pub mute: Color32,
    pub faint: Color32,
    /// kunyit: bidang aksen dan teks di atasnya
    pub kunyit: Color32,
    pub ink: Color32,
    pub kunyit_text: Color32,
    pub pandan: Color32,
    pub cabai: Color32,
    pub langit: Color32,
    pub manggis: Color32,
    pub sel: Color32,
}
const fn c(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}
static NIGHT: Pal = Pal {
    dark: true,
    base: c(0x121E1B),
    sheet: c(0x1B2926),
    raised: c(0x273733),
    well: c(0x131F1C),
    line: c(0x32433E),
    text: c(0xEAF2EB),
    mute: c(0xA6B5AF),
    faint: c(0x82958D),
    kunyit: c(0xF5B942),
    ink: c(0x2B1C00),
    kunyit_text: c(0xF5B942),
    pandan: c(0x86DDA0),
    cabai: c(0xFF8D78),
    langit: c(0x84C9F7),
    manggis: c(0xD0A9F5),
    sel: c(0x3A4E48),
};
static DAY: Pal = Pal {
    dark: false,
    base: c(0xE4EAE6),
    sheet: c(0xFDFEFD),
    raised: c(0xEDF1EE),
    well: c(0xF5F8F6),
    line: c(0xD5DDD8),
    text: c(0x12302A),
    mute: c(0x48655B),
    faint: c(0x6B877C),
    kunyit: c(0xF3B231),
    ink: c(0x2B1C00),
    kunyit_text: c(0x8F5C00),
    pandan: c(0x1B7A43),
    cabai: c(0xC2371F),
    langit: c(0x1566A8),
    manggis: c(0x7A3FB0),
    sel: c(0xF9DFA3),
};
static IS_DAY: AtomicBool = AtomicBool::new(false);
pub fn p() -> &'static Pal {
    if IS_DAY.load(Ordering::Relaxed) { &DAY } else { &NIGHT }
}

pub fn method_color(m: &str) -> Color32 {
    let p = p();
    match m.to_uppercase().as_str() {
        "GET" | "QUERY" => p.pandan,
        "POST" => p.kunyit_text,
        "PUT" => p.langit,
        "PATCH" => p.manggis,
        "DELETE" => p.cabai,
        _ => p.mute,
    }
}
pub fn status_color(s: u16) -> Color32 {
    let p = p();
    match s / 100 {
        2 => p.pandan,
        3 => p.langit,
        4 => p.kunyit_text,
        5 => p.cabai,
        _ => p.mute,
    }
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}
pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}
pub fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}
pub fn mono(s: f32) -> FontId {
    FontId::monospace(s)
}
pub fn body(s: f32) -> FontId {
    FontId::proportional(s)
}
pub fn strong(s: f32) -> FontId {
    FontId::new(s, bold())
}

pub fn fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    for (n, d) in [
        ("ui", &include_bytes!("../../assets/ui.ttf")[..]),
        ("ui-bold", include_bytes!("../../assets/ui-bold.ttf")),
        ("ui-display", include_bytes!("../../assets/ui-display.ttf")),
        ("mono", include_bytes!("../../assets/mono.ttf")),
        ("mono-bold", include_bytes!("../../assets/mono-bold.ttf")),
        ("icons", include_bytes!("../../assets/icons.ttf")),
    ] {
        let mut d = FontData::from_static(d);
        if n == "icons" {
            // ikon Tabler duduk sedikit di atas garis tengah huruf
            d.tweak.y_offset_factor = 0.06;
        }
        f.font_data.insert(n.into(), std::sync::Arc::new(d));
    }
    let mut fam = |k: FontFamily, v: &[&str]| {
        f.families.insert(k, v.iter().map(|s| s.to_string()).collect());
    };
    fam(FontFamily::Proportional, &["ui", "mono", "icons"]);
    fam(FontFamily::Monospace, &["mono", "ui", "icons"]);
    fam(bold(), &["ui-bold", "mono", "icons"]);
    fam(display(), &["ui-display", "ui", "icons"]);
    fam(FontFamily::Name("mono-bold".into()), &["mono-bold", "ui", "icons"]);
    fam(icons(), &["icons", "ui"]);
    ctx.set_fonts(f);
}

pub fn apply(ctx: &egui::Context, day: bool) {
    IS_DAY.store(day, Ordering::Relaxed);
    let p = p();
    ctx.set_theme(if day { Theme::Light } else { Theme::Dark });
    let mut v = if day { Visuals::light() } else { Visuals::dark() };
    v.override_text_color = Some(p.text);
    v.weak_text_color = Some(p.mute);
    v.panel_fill = p.base;
    v.window_fill = p.sheet;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(16);
    v.menu_corner_radius = CornerRadius::same(12);
    let sh = Shadow { offset: [0, 10], blur: 34, spread: 0, color: Color32::from_black_alpha(if day { 38 } else { 110 }) };
    v.window_shadow = sh;
    v.popup_shadow = sh;
    v.extreme_bg_color = p.well;
    v.text_edit_bg_color = Some(p.well);
    v.faint_bg_color = p.raised;
    v.selection.bg_fill = p.sel;
    v.selection.stroke = Stroke::new(1.0, p.text);
    v.hyperlink_color = p.langit;
    v.text_cursor.stroke = Stroke::new(2.0, p.kunyit_text);
    v.disabled_alpha = 0.45;
    for (w, fill, fg) in [
        (&mut v.widgets.noninteractive, p.sheet, p.text),
        (&mut v.widgets.inactive, p.raised, p.mute),
        (&mut v.widgets.hovered, p.raised, p.text),
        (&mut v.widgets.active, p.sel, p.text),
        (&mut v.widgets.open, p.raised, p.text),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke = Stroke::new(1.0, fg);
        w.corner_radius = CornerRadius::same(8);
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    ctx.all_styles_mut(|s| {
        s.visuals = v.clone();
        s.text_styles = [
            (TextStyle::Small, body(12.0)),
            (TextStyle::Body, body(13.5)),
            (TextStyle::Button, body(13.5)),
            (TextStyle::Heading, FontId::new(20.0, display())),
            (TextStyle::Monospace, mono(13.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.interact_size = vec2(28.0, 28.0);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.scroll = style::ScrollStyle::thin();
        s.spacing.scroll.floating = true;
        s.interaction.tooltip_delay = 0.35;
        s.interaction.selectable_labels = false;
        s.animation_time = 0.12;
    });
}

/// Satu jejak kancil: dua kuku ramping yang meruncing ke arah jalan.
/// `dir` adalah arah langkah dalam radian, 0 berarti ke kanan.
pub fn hoof(pt: &Painter, at: Pos2, size: f32, dir: f32, col: Color32) {
    let rot = emath::Rot2::from_angle(dir);
    for side in [-1.0f32, 1.0] {
        let mut pts = Vec::with_capacity(18);
        for i in 0..18 {
            let t = i as f32 / 18.0 * std::f32::consts::TAU;
            // elips yang ujung depannya diruncingkan
            let x = t.cos() * 0.5;
            let taper = 1.0 - 0.62 * ((x + 0.5).clamp(0.0, 1.0)).powi(2);
            let y = t.sin() * 0.21 * taper;
            let splay = side * (0.235 - 0.07 * (x + 0.5));
            pts.push(at + rot * (vec2(x, y + splay) * size));
        }
        pt.add(Shape::convex_polygon(pts, col, Stroke::NONE));
    }
}
