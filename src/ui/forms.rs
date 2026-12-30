//! Dialog. Semua form memakai bentuk yang sama, dan form Git menampilkan perintah yang akan dijalankan.
use super::app::App;
use super::icons as ic;
use super::theme::{self, p};
use super::w::{self, *};
use crate::git;
use crate::vars::Vars;
use eframe::egui::*;
use std::path::PathBuf;

pub enum F {
    Text { label: String, val: String, hint: String, secret: bool },
    Check { label: String, val: bool },
    Choice { label: String, val: String, opts: Vec<(String, String)> },
    Dir { label: String, val: String },
    Radio { label: String, val: String, opts: Vec<(String, String)> },
    /// method dan URL dalam satu kotak
    Url { method: String, val: String },
}
impl F {
    pub fn text(l: &str, v: &str, h: &str) -> F {
        F::Text { label: l.into(), val: v.into(), hint: h.into(), secret: false }
    }
    pub fn check(l: &str, v: bool) -> F {
        F::Check { label: l.into(), val: v }
    }
    pub fn choice(l: &str, v: &str, o: &[(&str, &str)]) -> F {
        F::Choice { label: l.into(), val: v.into(), opts: o.iter().map(|x| (x.0.into(), x.1.into())).collect() }
    }
    pub fn dir(l: &str, v: String) -> F {
        F::Dir { label: l.into(), val: v }
    }
    fn val(&self) -> String {
        match self {
            F::Text { val, .. } | F::Choice { val, .. } | F::Dir { val, .. } | F::Radio { val, .. } => val.clone(),
            F::Url { method, val } => format!("{method} {}", val.trim()),
            F::Check { val, .. } => if *val { "1".into() } else { String::new() },
        }
    }
}

pub type Cmds = Vec<Vec<String>>;
pub type Build = Box<dyn Fn(&[String]) -> Cmds>;

pub enum Act {
    NewCollection,
    NewRequest(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
    Clone,
    Import(PathBuf),
    CloseTab(u64),
    Quit,
    EnvNew(Option<String>),
    EnvRename(String),
    EnvDelete(String),
    Git(Build),
    Login { host: String, retry: Option<(String, Cmds)> },
    Publish,
}

pub struct Form {
    pub title: String,
    pub note: String,
    pub fields: Vec<F>,
    pub ok: String,
    pub danger: bool,
    pub act: Act,
    pub err: String,
    pub fresh: bool,
    /// isian mulai nomor ini tersembunyi di balik tombol Opsi
    pub more: Option<(usize, bool)>,
    pub vars: Vars,
}
impl Form {
    pub fn new(title: &str, note: &str, ok: &str, fields: Vec<F>, act: Act) -> Form {
        Form { title: title.into(), note: note.into(), fields, ok: ok.into(), danger: false, act, err: String::new(), fresh: true, more: None, vars: Vars::default() }
    }
    pub fn danger(mut self) -> Form {
        self.danger = true;
        self
    }
    pub fn git(title: &str, note: &str, ok: &str, fields: Vec<F>, b: impl Fn(&[String]) -> Cmds + 'static) -> Form {
        Form::new(title, note, ok, fields, Act::Git(Box::new(b)))
    }
}

pub fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

pub fn modal<R>(ctx: &Context, id: &str, width: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let m = Modal::new(Id::unique(id))
        .backdrop_color(Color32::from_black_alpha(if p().dark { 140 } else { 70 }))
        .frame(Frame::new().fill(p().sheet).corner_radius(18).stroke(Stroke::new(1.0, p().line)).shadow(ctx.global_style().visuals.window_shadow).inner_margin(Margin::same(24)))
        .show(ctx, |ui| {
            ui.set_width(width.min(ctx.content_rect().width() - 80.0));
            add(ui)
        });
    // klik di luar tidak menutup form, supaya isian yang sudah diketik tidak hilang
    let close = m.should_close() && !(id.starts_with("form") && m.backdrop_response.clicked());
    (m.inner, close)
}

pub fn show(app: &mut App, ctx: &Context) {
    let Some(mut f) = app.form.take() else { return };
    let mut browse = None;
    let ((ok, cancel), esc) = modal(ctx, &format!("form {}", f.title), 460.0, |ui| {
        ui.label(RichText::new(&f.title).font(FontId::new(19.0, theme::display())));
        if !f.note.is_empty() {
            ui.label(RichText::new(short(&f.note)).color(p().mute));
        }
        ui.add_space(8.0);
        let mut enter = false;
        let n = f.more.filter(|m| !m.1).map(|m| m.0).unwrap_or(f.fields.len());
        let focus_at = f.fields.iter().position(|x| !matches!(x, F::Radio { .. })).unwrap_or(0);
        let mut kind = None;
        for (i, x) in f.fields.iter_mut().enumerate().take(n) {
            let id = Id::unique(("form", i));
            let w = ui.available_width();
            let lab = |ui: &mut Ui, l: &str| {
                if !l.is_empty() {
                    ui.label(RichText::new(l).font(theme::strong(12.5)).color(p().mute));
                }
            };
            match x {
                F::Text { label, val, hint, secret } => {
                    lab(ui, label);
                    let r = field(ui, id, val, w, Field { hint, password: *secret, ..Default::default() });
                    if f.fresh && i == focus_at {
                        r.request_focus();
                        let mut st = text_edit::TextEditState::default();
                        st.cursor.set_char_range(Some(text::CCursorRange::two(text::CCursor::new(0), text::CCursor::new(val.chars().count()))));
                        st.store(ui.ctx(), id);
                    }
                    enter |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                }
                F::Check { label, val } => {
                    check(ui, val, label);
                }
                F::Choice { label, val, opts } => {
                    lab(ui, label);
                    let o: Vec<(&str, &str)> = opts.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect();
                    select(ui, val, &o, w);
                }
                F::Radio { label, val, opts } => {
                    lab(ui, label);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 28.0;
                        for (k, l) in opts.iter() {
                            if radio(ui, k == val, l) && k != val {
                                *val = k.clone();
                                kind = Some(k.clone());
                            }
                        }
                    });
                }
                F::Url { method, val } => {
                    lab(ui, "URL");
                    let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                    let on = ui.memory(|m| m.has_focus(id));
                    ui.painter().rect(r, 10.0, p().well, Stroke::new(if on { 1.5 } else { 1.0 }, if on { p().kunyit_text } else { p().line }), StrokeKind::Inside);
                    let mut c = ui.new_child(UiBuilder::new().max_rect(r.shrink(4.0)).layout(Layout::left_to_right(Align::Center)));
                    c.spacing_mut().item_spacing.x = 4.0;
                    // GraphQL hampir selalu POST, selebihnya mulai dari GET
                    match kind.as_deref() {
                        Some("graphql") if method == "GET" => *method = "POST".into(),
                        Some("http") if method == "POST" && val.is_empty() => *method = "GET".into(),
                        _ => {}
                    }
                    method_btn(&mut c, method, 32.0);
                    let fw = c.available_width();
                    let r = field(&mut c, id, val, fw, Field { hint: "https://...", mono: true, bare: true, size: 13.0, vars: Some(&f.vars), ..Default::default() });
                    enter |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                }
                F::Dir { label, val } => {
                    lab(ui, label);
                    ui.horizontal(|ui| {
                        let r = field(ui, id, val, w - 106.0, Field { hint: "Lokasi folder", mono: true, size: 12.5, ..Default::default() });
                        enter |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if btn(ui, "", "Pilih folder", Look::Soft).clicked() {
                            browse = Some(i);
                        }
                    });
                }
            }
            if i + 1 < n {
                ui.add_space(4.0);
            }
        }
        if let Act::Git(b) = &f.act {
            let vals: Vec<String> = f.fields.iter().map(|x| x.val()).collect();
            let c = b(&vals);
            if !c.is_empty() {
                ui.add_space(6.0);
                Frame::new().fill(p().well).corner_radius(9).inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for a in c {
                        ui.add(Label::new(RichText::new(git::show_cmd(&a)).font(theme::mono(12.0)).color(p().mute)).wrap().selectable(true));
                    }
                });
            }
        }
        if !f.err.is_empty() {
            ui.label(RichText::new(&f.err).color(p().cabai));
        }
        let fresh = std::mem::take(&mut f.fresh);
        ui.add_space(10.0);
        let mut r = (enter, false);
        ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let b = btn(ui, "", &f.ok, if f.danger { Look::Danger } else { Look::Primary });
            // tanpa isian teks yang aktif, Enter berarti setuju
            if ui.memory(|m| m.focused().is_none()) && !Popup::is_any_open(ui.ctx()) {
                r.0 |= ui.input(|i| i.key_pressed(Key::Enter)) && !fresh;
            }
            r.0 |= b.clicked();
            r.1 = btn(ui, "", "Batal", Look::Ghost).clicked();
            if let Some((_, open)) = &mut f.more {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if btn(ui, if *open { ic::CHEVRON_UP } else { ic::CHEVRON_DOWN }, "Opsi", Look::Ghost).clicked() {
                        *open = !*open;
                    }
                });
            }
        }));
        r
    });
    if let Some(i) = browse {
        app.pick_dir(super::app::Pick::FormDir(i));
    }
    if ok {
        let vals: Vec<String> = f.fields.iter().map(|x| x.val()).collect();
        match app.submit(&f.act, &vals) {
            Ok(()) => return,
            Err(e) => f.err = e,
        }
    } else if cancel || esc {
        return;
    }
    if app.form.is_none() {
        app.form = Some(f);
    }
}

pub fn settings(app: &mut App, ctx: &Context) {
    if !app.show_settings {
        return;
    }
    let (close, esc) = modal(ctx, "setelan", 480.0, |ui| {
        ui.label(RichText::new("Pengaturan").font(FontId::new(19.0, theme::display())));
        ui.add_space(8.0);
        let row = |ui: &mut Ui, t: &str, n: &str, add: &mut dyn FnMut(&mut Ui)| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(290.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new(t).font(theme::strong(13.5)));
                    ui.label(RichText::new(n).color(p().mute).size(12.5));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| add(ui));
            });
            ui.add_space(12.0);
        };
        let mut day = app.cfg.day;
        row(ui, "Tema", "Malam atau siang", &mut |ui| {
            let mut s = if day { "s" } else { "m" }.to_string();
            if select(ui, &mut s, &[("m", "Hutan malam"), ("s", "Siang")], 150.0) {
                day = s == "s";
            }
        });
        if day != app.cfg.day {
            app.set_theme(day);
        }
        let mut z = format!("{:.0}", app.cfg.zoom * 100.0);
        row(ui, "Ukuran tampilan", "Bisa juga dengan Ctrl + dan Ctrl −", &mut |ui| {
            if select(ui, &mut z, &[("80", "80%"), ("90", "90%"), ("100", "100%"), ("110", "110%"), ("125", "125%"), ("150", "150%")], 150.0) {
                ui.ctx().set_zoom_factor(z.parse::<f32>().unwrap_or(100.0) / 100.0);
            }
        });
        let mut b = app.cfg.verify_tls;
        row(ui, "Verifikasi sertifikat TLS", "Matikan hanya untuk server lokal dengan sertifikat buatan sendiri", &mut |ui| {
            check(ui, &mut b, "");
        });
        app.cfg.verify_tls = b;
        let mut t = app.cfg.timeout.to_string();
        row(ui, "Batas waktu bawaan", "Dalam milidetik, 0 berarti tanpa batas", &mut |ui| {
            field(ui, Id::unique("batas"), &mut t, 150.0, Field { mono: true, ..Default::default() });
        });
        app.cfg.timeout = t.parse().unwrap_or(if t.is_empty() { 0 } else { app.cfg.timeout });
        let mut fe = app.cfg.fetch;
        row(ui, "Cek remote saat membuka collection", "Menjalankan git fetch agar terlihat bila ada commit baru", &mut |ui| {
            check(ui, &mut fe, "");
        });
        app.cfg.fetch = fe;
        row(ui, "Cookie dan token OAuth2", "Tersimpan di memori selama Kancil terbuka", &mut |ui| {
            if btn(ui, "", "Bersihkan", Look::Soft).clicked() {
                app.engine.clear_cookies();
                app.toast("Cookie dan token OAuth2 dibersihkan", false);
            }
        });
        if !app.cfg.tokens.is_empty() {
            let hosts = app.cfg.tokens.keys().cloned().collect::<Vec<_>>().join(", ");
            row(ui, "Login Git tersimpan", &hosts, &mut |ui| {
                if btn(ui, "", "Lupakan", Look::Danger).clicked() {
                    app.cfg.tokens.clear();
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(concat!("Kancil ", env!("CARGO_PKG_VERSION"))).color(p().faint).size(12.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| btn(ui, "", "Selesai", Look::Primary).clicked()).inner
        })
        .inner
    });
    if close || esc {
        app.show_settings = false;
        app.cfg.save();
    }
}

/// Palet perintah: cari request, ganti environment, atau jalankan aksi.
pub fn palette(app: &mut App, ctx: &Context) {
    let Some((mut q, mut sel)) = app.palette.take() else { return };
    let items = app.palette_items(&q);
    let mut run = None;
    let (_, esc) = modal(ctx, "palet", 600.0, |ui| {
        let id = Id::unique("palet-q");
        ui.input_mut(|i| {
            let n = items.len().max(1);
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                sel = (sel + 1) % n;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                sel = (sel + n - 1) % n;
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                run = items.get(sel).map(|x| x.3.clone());
            }
        });
        let before = q.clone();
        let w0 = ui.available_width();
        let r = field(ui, id, &mut q, w0, Field { hint: "Cari request, environment, atau perintah", size: 15.0, ..Default::default() });
        r.request_focus();
        if q != before {
            sel = 0;
        }
        ui.add_space(4.0);
        ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.set_width(ui.available_width());
            for (i, (icon, label, right, go)) in items.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                if i == sel {
                    ui.painter().rect_filled(r, 9.0, p().sel);
                    if !ui.clip_rect().contains_rect(r) && !resp.hovered() {
                        resp.scroll_to_me(None);
                    }
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, 9.0, p().raised);
                }
                let method = icon.is_ascii();
                if method {
                    ui.painter().text(pos2(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, icon, FontId::new(11.5, FontFamily::Name("mono-bold".into())), theme::method_color(icon));
                } else {
                    ui.painter().text(pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, icon, FontId::new(16.0, theme::icons()), p().mute);
                }
                ui.painter().text(pos2(r.left() + if method { 66.0 } else { 42.0 }, r.center().y), Align2::LEFT_CENTER, label, theme::body(14.0), p().text);
                ui.painter().text(pos2(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, right, theme::body(12.0), p().faint);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    run = Some(go.clone());
                }
            }
            if items.is_empty() {
                ui.label(RichText::new("Tidak ada yang cocok").color(p().mute));
            }
        });
    });
    if let Some(g) = run {
        app.go(g, ctx);
    } else if !esc {
        app.palette = Some((q, sel));
    }
}

pub fn toasts(app: &mut App, ctx: &Context) {
    let now = ctx.input(|i| i.time);
    app.toasts.retain(|t| t.until > now);
    if app.toasts.is_empty() {
        return;
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(300));
    let mut kill = None;
    Area::new(Id::unique("kabar")).order(Order::Tooltip).anchor(Align2::RIGHT_BOTTOM, vec2(-22.0, -22.0)).show(ctx, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        for (i, t) in app.toasts.iter().enumerate() {
            Frame::new().fill(p().raised).stroke(Stroke::new(1.0, if t.bad { p().cabai } else { p().line })).corner_radius(12).inner_margin(Margin::symmetric(14, 11)).shadow(ctx.global_style().visuals.popup_shadow).show(ui, |ui| {
                ui.set_width(330.0);
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new(if t.bad { ic::ALERT_CIRCLE } else { ic::CIRCLE_CHECK }).font(FontId::new(16.0, theme::icons())).color(if t.bad { p().cabai } else { p().pandan }));
                    ui.vertical(|ui| {
                        ui.set_width(270.0);
                        ui.add(Label::new(RichText::new(&t.text).font(theme::strong(13.0))).wrap());
                        if !t.note.is_empty() {
                            ui.add(Label::new(RichText::new(short(&t.note)).color(p().mute).size(12.5)).wrap());
                        }
                    });
                    if w::icon_btn_c(ui, ic::X, "", p().faint, 20.0).clicked() {
                        kill = Some(i);
                    }
                });
            });
        }
    });
    if let Some(i) = kill {
        app.toasts.remove(i);
    }
}
