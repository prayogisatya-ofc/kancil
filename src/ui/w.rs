//! Komponen kecil yang dipakai di semua layar.
use super::hl::{self, Lang};
use super::icons as ic;
use super::theme::{self, p};
use crate::bru::Kv;
use crate::vars::Vars;
use eframe::egui::{self, text::*, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Primary,
    Soft,
    Ghost,
    Danger,
}

pub fn text(ui: &Ui, s: &str, f: FontId, c: Color32) -> std::sync::Arc<Galley> {
    ui.painter().layout_no_wrap(s.to_string(), f, c)
}

pub fn btn(ui: &mut Ui, icon: &str, label: &str, look: Look) -> Response {
    btn_h(ui, icon, label, look, 32.0)
}
pub fn btn_h(ui: &mut Ui, icon: &str, label: &str, look: Look, h: f32) -> Response {
    let pl = p();
    let fg = match look {
        Look::Primary => pl.ink,
        Look::Danger => pl.cabai,
        _ => pl.text,
    };
    let ig = (!icon.is_empty()).then(|| text(ui, icon, FontId::new(16.0, theme::icons()), if look == Look::Ghost || look == Look::Soft { pl.mute } else { fg }));
    let tg = (!label.is_empty()).then(|| text(ui, label, if look == Look::Primary { theme::strong(13.5) } else { theme::body(13.5) }, fg));
    let iw = ig.as_ref().map(|g| g.size().x).unwrap_or(0.0);
    let tw = tg.as_ref().map(|g| g.size().x).unwrap_or(0.0);
    let gap = if iw > 0.0 && tw > 0.0 { 7.0 } else { 0.0 };
    let pad = if tw > 0.0 { 13.0 } else { (h - iw) / 2.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(iw + tw + gap + pad * 2.0, h), Sense::click());
    let on = resp.hovered() || resp.has_focus() || resp.context_menu_opened();
    let fill = match look {
        Look::Primary => if on { pl.kunyit.gamma_multiply(if pl.dark { 1.1 } else { 0.92 }) } else { pl.kunyit },
        Look::Soft => if on { pl.sel } else { pl.raised },
        Look::Danger => if on { pl.cabai.gamma_multiply(0.28) } else { pl.cabai.gamma_multiply(0.14) },
        Look::Ghost => if on { pl.raised } else { Color32::TRANSPARENT },
    };
    let r2 = if resp.is_pointer_button_down_on() { r.shrink(1.0) } else { r };
    ui.painter().rect_filled(r2, 9.0, fill);
    if resp.has_focus() {
        ui.painter().rect_stroke(r2, 9.0, Stroke::new(1.5, pl.kunyit_text), StrokeKind::Inside);
    }
    let mut x = r.left() + pad;
    if let Some(g) = ig {
        ui.painter().galley(pos2(x, r.center().y - g.size().y / 2.0), g, fg);
        x += iw + gap;
    }
    if let Some(g) = tg {
        ui.painter().galley(pos2(x, r.center().y - g.size().y / 2.0), g, fg);
    }
    let l = if label.is_empty() { icon.to_string() } else { label.to_string() };
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, l.clone()));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn icon_btn(ui: &mut Ui, icon: &str, tip: &str) -> Response {
    icon_btn_c(ui, icon, tip, p().mute, 28.0)
}
pub fn icon_btn_c(ui: &mut Ui, icon: &str, tip: &str, col: Color32, size: f32) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let on = resp.hovered() || resp.has_focus();
    if on {
        ui.painter().rect_filled(r, 8.0, p().raised);
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon, FontId::new(16.0, theme::icons()), if on { p().text } else { col });
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, tip));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}

/// Baris di dalam menu popup.
pub fn item(ui: &mut Ui, icon: &str, label: &str) -> Response {
    item_c(ui, icon, label, "", p().text)
}
pub fn item_c(ui: &mut Ui, icon: &str, label: &str, right: &str, col: Color32) -> Response {
    let w = ui.available_width();
    let g = text(ui, label, theme::body(13.5), col);
    let rg = text(ui, right, theme::body(12.0), p().faint);
    let need = g.size().x + rg.size().x + 56.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w.max(need), 32.0), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, 7.0, p().raised);
    }
    ui.painter().text(pos2(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, icon, FontId::new(16.0, theme::icons()), if col == p().text { p().mute } else { col });
    ui.painter().galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, col);
    ui.painter().galley(pos2(r.right() - 10.0 - rg.size().x, r.center().y - rg.size().y / 2.0), rg, col);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        ui.close();
    }
    resp
}
pub fn sep(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(400.0), 9.0), Sense::hover());
    ui.painter().hline(r.x_range().shrink(6.0), r.center().y, Stroke::new(1.0, p().line));
}
pub fn menu(r: &Response, add: impl FnOnce(&mut Ui)) {
    Popup::menu(r).gap(6.0).show(|ui| {
        ui.set_min_width(200.0);
        ui.set_max_width(236.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        add(ui)
    });
}

/// Pilihan dropdown. Mengembalikan true bila berubah.
pub fn select(ui: &mut Ui, cur: &mut String, opts: &[(&str, &str)], w: f32) -> bool {
    let lab = opts.iter().find(|o| o.0 == cur).map(|o| o.1).unwrap_or(cur.as_str()).to_string();
    let r = drop_btn(ui, &lab, p().text, theme::body(13.5), w);
    let mut ch = false;
    Popup::menu(&r).gap(4.0).show(|ui| {
        ui.set_width((r.rect.width() - 14.0).max(140.0));
        ui.spacing_mut().item_spacing.y = 2.0;
        ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
            for (k, l) in opts {
                if item_c(ui, if k == cur { ic::CHECK } else { "" }, l, "", p().text).clicked() {
                    ch = k != cur;
                    *cur = k.to_string();
                }
            }
        });
    });
    ch
}
pub fn drop_btn(ui: &mut Ui, label: &str, col: Color32, f: FontId, w: f32) -> Response {
    let pl = p();
    let mut j = LayoutJob::simple_singleline(label.into(), f, col);
    if w > 0.0 {
        j.wrap = TextWrapping::truncate_at_width(w - 36.0);
    }
    let g = ui.painter().layout_job(j);
    let (r, resp) = ui.allocate_exact_size(vec2(if w > 0.0 { w } else { g.size().x + 36.0 }, 32.0), Sense::click());
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&resp));
    ui.painter().rect_filled(r, 9.0, if resp.hovered() || open { pl.sel } else { pl.raised });
    if resp.has_focus() {
        ui.painter().rect_stroke(r, 9.0, Stroke::new(1.5, pl.kunyit_text), StrokeKind::Inside);
    }
    ui.painter().galley(pos2(r.left() + 11.0, r.center().y - g.size().y / 2.0), g, col);
    ui.painter().text(pos2(r.right() - 14.0, r.center().y), Align2::CENTER_CENTER, ic::CHEVRON_DOWN, FontId::new(14.0, theme::icons()), pl.mute);
    resp.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, label));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn check(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let pl = p();
    let g = text(ui, label, theme::body(13.5), pl.text);
    let w = 18.0 + if label.is_empty() { 0.0 } else { g.size().x + 9.0 };
    let (r, mut resp) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let b = Rect::from_center_size(pos2(r.left() + 9.0, r.center().y), Vec2::splat(17.0));
    if *on {
        ui.painter().rect_filled(b, 5.0, pl.sel);
        ui.painter().line(vec![b.min + vec2(4.4, 8.8), b.min + vec2(7.4, 11.8), b.min + vec2(12.8, 5.4)], Stroke::new(2.0, pl.kunyit_text));
    } else {
        ui.painter().rect(b, 5.0, pl.well, Stroke::new(1.3, if resp.hovered() { pl.mute } else { pl.faint }), StrokeKind::Inside);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(b.expand(2.5), 7.0, Stroke::new(1.5, pl.kunyit_text), StrokeKind::Inside);
    }
    ui.painter().galley(pos2(b.right() + 9.0, r.center().y - g.size().y / 2.0), g, pl.text);
    let v = *on;
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, v, label));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Tab teks dengan garis kunyit di bawah yang aktif. `n` ditampilkan kecil bila tidak nol.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, cur: &mut T, items: &[(T, &str, usize)]) {
    ui.spacing_mut().item_spacing.x = 1.0;
    for (k, l, n) in items {
        let on = *cur == *k;
        let pl = p();
        let g = text(ui, l, if on { theme::strong(13.5) } else { theme::body(13.5) }, if on { pl.text } else { pl.mute });
        let ng = text(ui, &if *n == usize::MAX { "•".into() } else { n.to_string() }, theme::body(12.0), pl.mute);
        let nw = if *n > 0 { ng.size().x + 5.0 } else { 0.0 };
        // lebar mengikuti huruf tebal, supaya tab lain tidak bergeser saat dipilih
        let gw = text(ui, l, theme::strong(13.5), pl.text).size().x;
        let (r, resp) = ui.allocate_exact_size(vec2(gw + nw + 13.0, 36.0), Sense::click());
        if resp.hovered() && !on {
            ui.painter().rect_filled(r.shrink2(vec2(1.0, 4.0)), 8.0, pl.raised);
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(r.shrink2(vec2(1.0, 4.0)), 8.0, Stroke::new(1.5, pl.kunyit_text), StrokeKind::Inside);
        }
        let gx = g.size();
        ui.painter().galley(pos2(r.left() + 6.5, r.center().y - gx.y / 2.0), g, pl.text);
        if *n > 0 {
            ui.painter().galley(pos2(r.left() + 11.5 + gx.x, r.center().y - ng.size().y / 2.0), ng, pl.mute);
        }
        if on {
            ui.painter().rect_filled(Rect::from_min_max(pos2(r.left() + 6.5, r.bottom() - 3.0), pos2(r.right() - 6.5, r.bottom())), 2.0, pl.kunyit);
        }
        resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, *l));
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *cur = *k;
        }
    }
}

const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// Tombol method berwarna dengan pilihan dan isian bebas.
pub fn method_btn(ui: &mut Ui, m: &mut String, h: f32) {
    let pl = p();
    let bold = |s: f32| FontId::new(s, FontFamily::Name("mono-bold".into()));
    let g = text(ui, m, bold(14.0), theme::method_color(m));
    let (r, b) = ui.allocate_exact_size(vec2(g.size().x + 38.0, h), Sense::click());
    if b.hovered() || b.has_focus() {
        ui.painter().rect_filled(r, 8.0, pl.raised);
    }
    ui.painter().galley(r.left_center() + vec2(11.0, -g.size().y / 2.0), g, pl.text);
    ui.painter().text(r.right_center() - vec2(14.0, 0.0), Align2::CENTER_CENTER, ic::CHEVRON_DOWN, FontId::new(14.0, theme::icons()), pl.mute);
    b.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, "Method"));
    menu(&b.on_hover_cursor(CursorIcon::PointingHand), |ui| {
        for x in METHODS {
            let (r, resp) = ui.allocate_exact_size(vec2(200.0, 32.0), Sense::click());
            if resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(r, 7.0, pl.raised);
            }
            ui.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, x, bold(12.5), theme::method_color(x));
            if resp.clicked() {
                *m = x.into();
                ui.close();
            }
        }
        sep(ui);
        let mut cu = if METHODS.contains(&m.as_str()) { String::new() } else { m.clone() };
        if field(ui, Id::unique("method-lain"), &mut cu, 200.0, Field { hint: "Method lain", mono: true, ..Default::default() }).changed() && !cu.trim().is_empty() {
            *m = cu.trim().to_uppercase();
        }
    });
}

/// Pilihan bulat. Mengembalikan true bila diklik.
pub fn radio(ui: &mut Ui, on: bool, label: &str) -> bool {
    let pl = p();
    let g = text(ui, label, theme::body(13.5), pl.text);
    let (r, resp) = ui.allocate_exact_size(vec2(18.0 + 10.0 + g.size().x, 32.0), Sense::click());
    let c = pos2(r.left() + 9.0, r.center().y);
    ui.painter().circle(c, 8.0, if on { pl.kunyit } else { pl.well }, Stroke::new(1.5, if on { pl.kunyit } else if resp.hovered() { pl.mute } else { pl.faint }));
    if on {
        ui.painter().circle_filled(c, 3.0, pl.ink);
    }
    if resp.has_focus() {
        ui.painter().circle_stroke(c, 11.0, Stroke::new(1.5, pl.kunyit_text));
    }
    ui.painter().galley(pos2(r.left() + 28.0, r.center().y - g.size().y / 2.0), g, pl.text);
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, label));
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

// ---------- isian teks ----------

#[derive(Default)]
pub struct Field<'a> {
    pub hint: &'a str,
    pub mono: bool,
    pub password: bool,
    pub vars: Option<&'a Vars>,
    /// tanpa bingkai, untuk sel tabel
    pub bare: bool,
    pub size: f32,
    /// saran tetap, dan apakah langsung tampil saat isian masih kosong
    pub list: Option<(List<'a>, bool)>,
}

/// Popup saran: variabel setelah `{` atau `{{`, dan daftar tetap seperti nama header.
#[derive(Clone, Default)]
struct Comp {
    sel: Option<usize>,
    /// jumlah saran yang tampil, 0 berarti tertutup
    n: usize,
    q: String,
    /// pilihan dipindah dengan panah atau mouse
    moved: bool,
    /// ditutup dengan Esc atau baru dipilih; terbuka lagi setelah teks berubah
    shut: Option<String>,
    typed: bool,
    list: bool,
    area: Option<Rect>,
    at: usize,
}
pub type List<'a> = &'a [(&'a str, &'a str)];

fn comp_key(id: Id) -> Id {
    id.with("lengkapi")
}
pub fn completing(ctx: &Context, id: Id) -> bool {
    ctx.data(|d| d.get_temp::<Comp>(comp_key(id))).is_some_and(|c| c.n > 0)
}
/// Panggil sebelum TextEdit untuk mencegat tombol. Mengembalikan saran yang dipilih.
fn pre(ui: &mut Ui, id: Id) -> Option<usize> {
    let k = comp_key(id);
    let mut c: Comp = ui.data(|d| d.get_temp(k))?;
    if c.n == 0 || !ui.memory(|m| m.has_focus(id)) {
        return None;
    }
    let mut pick = None;
    ui.input_mut(|i| {
        let n = c.n;
        if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            c.sel = Some(c.sel.map_or(0, |s| (s + 1) % n));
            c.moved = true;
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            c.sel = Some(c.sel.map_or(n - 1, |s| (s + n - 1) % n));
            c.moved = true;
        }
        if c.sel.is_some() && i.consume_key(Modifiers::NONE, Key::Enter) {
            pick = c.sel;
        }
        // di daftar tetap, Tab pindah kolom dengan teks yang sudah diketik
        if c.sel.is_some() && (!c.list || c.moved) && i.consume_key(Modifiers::NONE, Key::Tab) {
            pick = c.sel;
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            c.shut = Some(c.q.clone());
            c.n = 0;
        }
    });
    ui.data_mut(|d| d.insert_temp(k, c));
    pick
}
/// Variabel yang sedang diketik: (awal token, kata kunci).
fn token(pre: &str, single: bool) -> Option<(usize, &str)> {
    if let Some(s) = pre.rfind("{{") {
        let q = &pre[s + 2..];
        if !q.contains("}}") && !q.contains('\n') && q.len() < 60 {
            return Some((s, q.trim()));
        }
    }
    let s = pre.rfind('{').filter(|_| single)?;
    let q = &pre[s + 1..];
    q.chars().all(|c| c.is_alphanumeric() || "_-.$".contains(c)).then_some((s, q))
}
pub fn src_icon(src: &str) -> &'static str {
    match src {
        "environment" => ic::WORLD,
        "collection" => ic::BOX,
        "folder" => ic::FOLDER,
        "request" => ic::SEND,
        "acak" => ic::ARROWS_SHUFFLE,
        ".env" => ic::FILE_TEXT,
        _ => ic::VARIABLE,
    }
}

#[allow(clippy::too_many_arguments)]
fn post(ui: &mut Ui, id: Id, out: &text_edit::TextEditOutput, t: &mut String, vars: Option<&Vars>, list: Option<(List, bool)>, single: bool, picked: Option<usize>) -> bool {
    let k = comp_key(id);
    let mut st: Comp = ui.data(|d| d.get_temp(k)).unwrap_or_default();
    let cur = out.cursor_range.filter(|_| ui.memory(|m| m.has_focus(id))).map(|c| c.primary);
    // klik di daftar jangan sampai melepas fokus dari isian
    let on_list = st.n > 0 && st.area.is_some_and(|a| ui.ctx().pointer_latest_pos().is_some_and(|p| a.contains(p))) && ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
    let Some(cur) = cur.or_else(|| on_list.then(|| CCursor::new(st.at))) else {
        if st.n > 0 || st.typed || st.shut.is_some() {
            ui.data_mut(|d| d.insert_temp(k, Comp::default()));
        }
        return false;
    };
    if on_list {
        ui.memory_mut(|m| m.request_focus(id));
    }
    st.typed |= out.response.response.changed();
    let at: usize = cur.index.0;
    st.at = at;
    let byte = t.char_indices().nth(at).map(|x| x.0).unwrap_or(t.len());
    // (teks, keterangan, ikon)
    let mut l: Vec<(String, String, &str)> = vec![];
    let mut start = 0;
    let tok = vars.and_then(|v| token(&t[..byte], single).map(|x| (v, x)));
    let is_list = tok.is_none();
    let q;
    if let Some((v, (s, key))) = tok {
        start = s;
        q = key.to_lowercase();
        l = v.names().into_iter().filter(|n| n.0.to_lowercase().contains(&q)).map(|n| (n.0, if n.1.is_empty() { n.2.to_string() } else { n.1 }, src_icon(n.2))).collect();
        l.sort_by_key(|n| !n.0.to_lowercase().starts_with(&q));
        if l.len() == 1 && l[0].0.to_lowercase() == q && t[byte..].starts_with("}}") {
            l.clear();
        }
    } else {
        q = if list.is_some() { t.trim_start().to_lowercase() } else { String::new() };
        if let Some((x, _)) = list.filter(|x| if q.is_empty() { x.1 } else { st.typed }) {
            l = x.iter().filter(|n| n.0.to_lowercase().contains(&q)).map(|n| (n.0.to_string(), n.1.to_string(), "")).collect();
            l.sort_by_key(|n| (n.0.to_lowercase() != q, !n.0.to_lowercase().starts_with(&q)));
            if l.len() == 1 && l[0].0.to_lowercase() == q {
                l.clear();
            }
        }
    }
    if st.shut.as_ref().is_some_and(|s| *s != q) {
        st.shut = None;
    }
    if l.is_empty() || st.shut.is_some() {
        st.n = 0;
        st.q = q;
        ui.data_mut(|d| d.insert_temp(k, st));
        return false;
    }
    let fresh = st.n == 0 || st.q != q || st.list != is_list;
    if fresh {
        st.sel = (!is_list || !q.is_empty()).then_some(0);
        st.moved = false;
    }
    st.sel = st.sel.map(|s| s.min(l.len() - 1));
    st.n = l.len();
    st.q = q;
    st.list = is_list;
    let pos = if is_list { out.response.response.rect.left_bottom() + vec2(-8.0, 10.0) } else { out.galley_pos + out.galley.pos_from_cursor(cur).left_bottom().to_vec2() + vec2(-8.0, 6.0) };
    let mut pick = picked.filter(|p| *p < l.len());
    let (w, rh) = (360.0, 28.0);
    let area = Area::new(k).order(Order::Foreground).fixed_pos(pos).constrain(true).show(ui.ctx(), |ui| {
        Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 0.0;
            let h = rh * (l.len() as f32).min(8.5);
            ScrollArea::vertical().min_scrolled_height(h).max_height(h).auto_shrink(false).show(ui, |ui| {
                for (i, (n, v, icon)) in l.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(w, rh), Sense::click());
                    if st.sel == Some(i) && (st.moved || fresh) && !ui.rect_contains_pointer(ui.clip_rect()) {
                        ui.scroll_to_rect(r, None);
                    }
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    if resp.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                        st.sel = Some(i);
                    }
                    if st.sel == Some(i) {
                        ui.painter().rect_filled(r, 6.0, p().raised);
                    }
                    let mut x = r.left() + 8.0;
                    if !icon.is_empty() {
                        ui.painter().text(pos2(x + 8.0, r.center().y), Align2::CENTER_CENTER, icon, FontId::new(16.0, theme::icons()), p().mute);
                        x += 24.0;
                    }
                    let mut j = LayoutJob::simple_singleline(n.clone(), theme::mono(12.5), p().text);
                    j.wrap = TextWrapping::truncate_at_width(w - 90.0);
                    let g = ui.painter().layout_job(j);
                    x += g.size().x;
                    ui.painter().galley(pos2(x - g.size().x, r.center().y - g.size().y / 2.0), g, p().text);
                    let mut j = LayoutJob::simple_singleline(v.chars().take(60).collect(), theme::body(12.0), p().mute);
                    j.wrap = TextWrapping::truncate_at_width((r.right() - 8.0 - x - 16.0).max(20.0));
                    let g = ui.painter().layout_job(j);
                    ui.painter().galley(pos2(r.right() - 8.0 - g.size().x, r.center().y - g.size().y / 2.0), g, p().mute);
                    if resp.clicked() {
                        pick = Some(i);
                    }
                }
            });
        });
    });
    st.area = Some(area.response.rect);
    // tahan Esc supaya menutup daftar dulu, bukan melepas isian
    ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
    let Some(i) = pick else {
        ui.data_mut(|d| d.insert_temp(k, st));
        return false;
    };
    let chosen = &l[i].0;
    let caret = if is_list {
        *t = chosen.clone();
        ui.data_mut(|d| d.insert_temp(id.with("dipilih"), true));
        t.chars().count()
    } else {
        let end = byte + if t[byte..].starts_with("}}") { 2 } else { t[byte..].starts_with('}') as usize };
        t.replace_range(start..end, &format!("{{{{{chosen}}}}}"));
        t[..start].chars().count() + chosen.chars().count() + 4
    };
    st.shut = Some(if is_list { t.trim_start().to_lowercase() } else { String::new() });
    st.n = 0;
    st.typed = false;
    let mut s = out.state.clone();
    s.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
    s.store(ui.ctx(), id);
    ui.data_mut(|d| d.insert_temp(k, st));
    ui.memory_mut(|m| m.request_focus(id));
    true
}

pub fn field(ui: &mut Ui, id: Id, t: &mut String, w: f32, o: Field) -> Response {
    let pl = p();
    let h = 32.0;
    let size = if o.size > 0.0 { o.size } else { 13.5 };
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let focus = ui.memory(|m| m.has_focus(id));
    if !o.bare {
        ui.painter().rect(r, 9.0, pl.well, Stroke::new(if focus { 1.5 } else { 1.0 }, if focus { pl.kunyit_text } else { pl.line }), StrokeKind::Inside);
    } else if focus {
        ui.painter().rect_filled(r, 6.0, pl.well);
    }
    let picked = pre(ui, id);
    let mut ch = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(if o.bare { 8.0 } else { 11.0 }, 0.0))).layout(Layout::left_to_right(Align::Center)));
    let vars = o.vars;
    let mut lay = |ui: &Ui, s: &dyn TextBuffer, _: f32| hl::galley(ui, s.as_str(), Lang::Plain, size, f32::INFINITY, vars);
    let mut e = TextEdit::singleline(t)
        .id(id)
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .desired_width(f32::INFINITY)
        .password(o.password)
        .align(Align2::LEFT_CENTER)
        .hint_text(RichText::new(o.hint).color(pl.faint).font(if o.mono { theme::mono(size) } else { theme::body(size) }))
        .font(if o.mono { theme::mono(size) } else { theme::body(size) });
    if o.mono && !o.password {
        e = e.layouter(&mut lay);
    }
    let out = e.show(&mut ch);
    let mut resp = out.response.response.clone();
    if o.vars.is_some() || o.list.is_some() {
        if post(ui, id, &out, t, o.vars, o.list, true, picked) {
            resp.mark_changed();
        }
        if let Some(v) = o.vars {
            super::varpop::hover(ui, id, t, &out, v, resp.changed());
        }
    }
    resp
}

/// Editor kode dengan nomor baris. Mengisi seluruh ruang yang tersedia.
pub fn code(ui: &mut Ui, id: Id, t: &mut String, lang: Lang, hint: &str, vars: Option<&Vars>) -> bool {
    let pl = p();
    let r = ui.available_rect_before_wrap();
    ui.painter().rect_filled(r, 10.0, pl.well);
    let mut changed = false;
    let picked = pre(ui, id);
    let inner = r.shrink2(vec2(0.0, 6.0));
    let mut ch = ui.new_child(UiBuilder::new().max_rect(inner));
    ScrollArea::vertical().id_salt(id).auto_shrink(false).show(&mut ch, |ui| {
        let gutter = 44.0;
        let top = ui.cursor().top();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(gutter);
            let mut lay = |ui: &Ui, s: &dyn TextBuffer, w: f32| hl::galley(ui, s.as_str(), lang, 13.0, w, vars);
            let rows = ((inner.height() / 20.0) as usize).saturating_sub(1).max(1);
            let out = TextEdit::multiline(t)
                .id(id)
                .code_editor()
                .frame(Frame::NONE)
                .margin(Margin::ZERO)
                .desired_width(ui.available_width() - 12.0)
                .desired_rows(rows)
                .hint_text(RichText::new(hint).color(pl.faint).font(theme::mono(13.0)).line_height(Some(20.0)))
                .layouter(&mut lay)
                .show(ui);
            changed |= out.response.response.changed();
            // nomor baris mengikuti baris logis, bukan baris hasil bungkus
            let mut n = 1;
            let mut fresh = true;
            let clip = ui.clip_rect();
            for row in &out.galley.rows {
                let y = out.galley_pos.y + row.pos.y;
                if fresh && y > clip.top() - 20.0 && y < clip.bottom() {
                    ui.painter().text(pos2(r.left() + gutter - 12.0, y + 3.0), Align2::RIGHT_TOP, n, theme::mono(12.0), pl.faint.gamma_multiply(0.8));
                }
                fresh = row.ends_with_newline;
                if fresh {
                    n += 1;
                }
            }
            if let Some(v) = vars {
                changed |= post(ui, id, &out, t, vars, None, false, picked);
                super::varpop::hover(ui, id, t, &out, v, changed);
            }
        });
        let _ = top;
    });
    ui.allocate_rect(r, Sense::hover());
    changed
}

pub struct Table<'a> {
    pub name: &'a str,
    pub value: &'a str,
    pub vars: Option<&'a Vars>,
    pub files: bool,
    pub secrets: bool,
    pub local: bool,
    pub fixed: bool,
    pub headers: bool,
}
impl Default for Table<'_> {
    fn default() -> Self {
        Table { name: "Nama", value: "Isi", vars: None, files: false, secrets: false, local: false, fixed: false, headers: false }
    }
}

/// Tabel nama/isi. Baris kosong terakhir selalu ada untuk mengetik entri baru.
pub fn table(ui: &mut Ui, id: Id, rows: &mut Vec<Kv>, o: Table, pick: &mut Option<(Id, usize)>) -> bool {
    let pl = p();
    let mut changed = false;
    let mut del = None;
    let total = ui.available_width();
    ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
    let tools = 28.0 + 32.0 + if o.files || o.secrets || o.local { 32.0 } else { 0.0 };
    let w = total - 30.0 - tools - 20.0;
    let (nw, vw) = (w * 0.38, w * 0.62);
    let n = rows.len();
    let mut ghost = Kv::default();
    for i in 0..n + if o.fixed { 0 } else { 1 } {
        let new = i == n;
        let k = if new { &mut ghost } else { &mut rows[i] };
        let rid = id.with(i);
        let mut row_changed = false;
        let line = ui
            .horizontal(|ui| {
                ui.set_height(37.0);
                ui.add_space(4.0);
                if new || o.fixed {
                    ui.add_space(26.0);
                } else {
                    row_changed |= check(ui, &mut k.enabled, "").on_hover_text("Aktif saat dikirim").changed();
                    ui.add_space(4.0);
                }
                if !k.enabled {
                    ui.set_opacity(0.55);
                }
                let nid = rid.with("n");
                if o.fixed {
                    let (r, _) = ui.allocate_exact_size(vec2(nw, 32.0), Sense::hover());
                    ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, &k.name, theme::mono(13.0), pl.text);
                } else {
                    row_changed |= field(ui, nid, &mut k.name, nw, Field { hint: if new { o.name } else { "" }, mono: true, bare: true, size: 13.0, vars: o.vars, list: o.headers.then_some((super::headers::NAMES, false)), ..Default::default() }).changed();
                }
                let vid = rid.with("v");
                // setelah memilih nama header, lanjut ke isinya
                let pk = nid.with("dipilih");
                if ui.data(|d| d.get_temp::<bool>(pk)).is_some() {
                    // tunggu kliknya selesai, kalau tidak fokusnya langsung lepas lagi
                    if ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
                        ui.ctx().request_repaint();
                    } else {
                        ui.data_mut(|d| d.remove::<bool>(pk));
                        ui.memory_mut(|m| m.request_focus(vid));
                    }
                }
                if k.file {
                    let mut lab = if k.value.is_empty() { "Pilih file".to_string() } else { k.value.split('|').map(|x| x.rsplit(['/', '\\']).next().unwrap_or(x)).collect::<Vec<_>>().join(", ") };
                    if lab.chars().count() > 60 {
                        lab = lab.chars().take(57).collect::<String>() + "...";
                    }
                    let r = ui.allocate_ui(vec2(vw, 32.0), |ui| {
                        ui.set_width(vw);
                        ui.horizontal(|ui| btn_h(ui, ic::FILE, &lab, Look::Soft, 28.0)).inner
                    });
                    if r.inner.on_hover_text(if k.value.is_empty() { "Pilih file dari komputer" } else { k.value.as_str() }).clicked() {
                        *pick = Some((id, i));
                    }
                } else {
                    let show: bool = ui.data(|d| d.get_temp(vid.with("lihat")).unwrap_or(false));
                    let hint = if k.secret && k.value.is_empty() { "Hanya disimpan di komputer ini" } else if new { o.value } else { "" };
                    row_changed |= field(ui, vid, &mut k.value, vw, Field { hint, mono: true, bare: true, size: 13.0, vars: o.vars.filter(|_| !k.secret), password: k.secret && !show, list: o.headers.then(|| (super::headers::values(&k.name), true)), ..Default::default() }).changed();
                }
                if new {
                    return;
                }
                if o.files {
                    if icon_btn(ui, if k.file { ic::ALIGN_LEFT } else { ic::FILE }, if k.file { "Ubah jadi teks" } else { "Ubah jadi file" }).clicked() {
                        k.file = !k.file;
                        k.value.clear();
                        row_changed = true;
                    }
                } else if o.secrets {
                    let lk = icon_btn_c(ui, if k.secret { ic::LOCK } else { ic::LOCK_OPEN }, if k.secret { "Rahasia: isinya tidak ditulis ke file collection. Klik untuk menjadikannya biasa." } else { "Jadikan rahasia supaya tidak ikut ter-push" }, if k.secret { pl.kunyit_text } else { pl.faint }, 28.0);
                    if lk.clicked() {
                        k.secret = !k.secret;
                        row_changed = true;
                    }
                } else if o.local && icon_btn_c(ui, ic::USER, if k.local { "Hanya berlaku di request ini" } else { "Berlaku untuk request berikutnya" }, if k.local { pl.kunyit_text } else { pl.faint }, 28.0).clicked() {
                    k.local = !k.local;
                    row_changed = true;
                }
                let dk = rid.with("d");
                let mut open: bool = ui.data(|d| d.get_temp(dk)).unwrap_or(false);
                if icon_btn_c(ui, ic::NOTE, if k.desc.is_empty() { "Tambah catatan" } else { k.desc.as_str() }, if k.desc.is_empty() { pl.faint } else { pl.langit }, 28.0).clicked() {
                    open = !open;
                    ui.data_mut(|d| d.insert_temp(dk, open));
                }
                if !o.fixed && icon_btn_c(ui, ic::TRASH, "Hapus baris", pl.faint, 28.0).clicked() {
                    del = Some(i);
                }
            })
            .response;
        ui.painter().hline(line.rect.left()..=line.rect.left() + total, line.rect.bottom(), Stroke::new(1.0, pl.line.gamma_multiply(0.7)));
        if !new && ui.data(|d| d.get_temp::<bool>(rid.with("d"))).unwrap_or(false) {
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                ui.add_space(34.0);
                row_changed |= field(ui, rid.with("dt"), &mut rows[i].desc, total - 60.0, Field { hint: "Catatan untuk baris ini", bare: true, ..Default::default() }).changed();
            });
        }
        changed |= row_changed;
    }
    if !ghost.is_blank() {
        rows.push(ghost);
        changed = true;
    }
    if let Some(i) = del {
        rows.remove(i);
        changed = true;
    }
    changed
}

/// Kalimat tunggal di keterangan pendek tidak memakai titik penutup.
pub fn short(s: &str) -> &str {
    match s.strip_suffix('.') {
        Some(x) if !x.contains(". ") && !x.ends_with('.') => x,
        _ => s,
    }
}
/// Pintasan keyboard sebagai tombol kecil, rata kanan di `at`.
pub fn keycap(ui: &Ui, at: Pos2, keys: &str) {
    let mut x = at.x;
    for k in keys.split(' ').rev() {
        let g = text(ui, k, theme::body(11.5), p().mute);
        let w = (g.size().x + 10.0).max(20.0);
        let r = Rect::from_min_size(pos2(x - w, at.y - 10.0), vec2(w, 20.0));
        ui.painter().rect(r, 5.0, p().raised, Stroke::new(1.0, p().line), StrokeKind::Inside);
        ui.painter().galley(r.center() - g.size() / 2.0, g, p().mute);
        x -= w + 4.0;
    }
}

pub fn empty(ui: &mut Ui, title: &str, note: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.28).min(140.0));
        ui.label(RichText::new(title).font(theme::strong(15.0)));
        ui.label(RichText::new(short(note)).color(p().mute));
    });
}

pub fn ago(t: i64) -> String {
    if t == 0 {
        return String::new();
    }
    let d = (crate::vars::now_ms() / 1000) as i64 - t;
    match d {
        d if d < 60 => "baru saja".into(),
        d if d < 3600 => format!("{} menit lalu", d / 60),
        d if d < 86400 => format!("{} jam lalu", d / 3600),
        d if d < 86400 * 30 => format!("{} hari lalu", d / 86400),
        _ => {
            let (y, m, d, ..) = crate::vars::civil(t);
            const B: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
            format!("{d} {} {y}", B[m as usize - 1])
        }
    }
}
pub fn size(b: usize) -> String {
    match b {
        b if b < 1024 => format!("{b} B"),
        b if b < 1 << 20 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{:.1} MB", b as f64 / 1048576.0),
    }
}
pub fn dur(d: std::time::Duration) -> String {
    let ms = d.as_millis();
    if ms < 1000 { format!("{ms} ms") } else { format!("{:.2} dtk", ms as f64 / 1000.0) }
}
pub fn ctx_menu(r: &Response, add: impl FnOnce(&mut Ui)) {
    Popup::context_menu(r).show(|ui| {
        ui.set_min_width(210.0);
        ui.set_max_width(236.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        add(ui)
    });
}
pub use egui::Id;

#[cfg(test)]
mod tests {
    use super::{short, token};
    use crate::ui::headers;

    #[test]
    fn saran_variabel() {
        assert_eq!(token("{", true), Some((0, "")));
        assert_eq!(token("https://x/{ba", true), Some((10, "ba")));
        assert_eq!(token("{{ba", true), Some((0, "ba")));
        assert_eq!(token("{{base}}/{", true), Some((9, "")));
        assert_eq!(token("{{base}}/a", true), None);
        assert_eq!(token("{id}/", true), None);
        // JSON di editor: satu kurung tidak memunculkan saran
        assert_eq!(token("{", false), None);
        assert_eq!(token("{\"a\": \"{{to", false), Some((7, "to")));
    }
    #[test]
    fn saran_header() {
        assert!(headers::values("content-type").iter().any(|v| v.0 == "application/json"));
        assert!(headers::values(" Accept ").len() > 3 && headers::values("X-Punyaku").is_empty());
        let mut n: Vec<String> = headers::NAMES.iter().map(|h| h.0.to_lowercase()).collect();
        n.dedup();
        assert_eq!(n.len(), headers::NAMES.len());
    }
    #[test]
    fn titik_penutup() {
        assert_eq!(short("Tekan Kirim."), "Tekan Kirim");
        assert_eq!(short("Satu. Dua."), "Satu. Dua.");
    }
}
