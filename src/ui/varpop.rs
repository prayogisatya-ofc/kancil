//! Kotak kecil di bawah `{{variabel}}` yang disorot, untuk melihat dan mengganti isinya di tempat.
use super::app::App;
use super::icons as ic;
use super::theme::{self, p};
use super::w::*;
use crate::vars::{self, Vars};
use eframe::egui::*;
use std::path::PathBuf;

/// Tempat sebuah variabel disimpan.
#[derive(Clone, Debug, PartialEq)]
pub enum Home {
    Env(String),
    Collection,
    Folder(PathBuf),
    Request,
    Script,
    Dotenv,
    Random,
}
impl Home {
    fn label(&self) -> String {
        match self {
            Home::Env(n) => n.clone(),
            Home::Collection => "Collection".into(),
            Home::Folder(d) => d.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            Home::Request => "Request ini".into(),
            Home::Script => "Diisi script".into(),
            Home::Dotenv => "File .env".into(),
            Home::Random => "Acak".into(),
        }
    }
    fn icon(&self) -> &'static str {
        src_icon(match self {
            Home::Env(_) => "environment",
            Home::Collection => "collection",
            Home::Folder(_) => "folder",
            Home::Request => "request",
            Home::Dotenv => ".env",
            Home::Random => "acak",
            Home::Script => "",
        })
    }
    /// Alasan isinya tidak bisa diganti di sini.
    fn locked(&self) -> Option<&'static str> {
        match self {
            Home::Dotenv => Some("Diatur di file .env dalam folder collection"),
            Home::Random => Some("Nilainya dibuat baru setiap kali dikirim"),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct Pop {
    field: Id,
    at: usize,
    name: String,
    rect: Rect,
    vars: Vars,
    /// diisi pada frame pertama
    init: bool,
    home: Option<Home>,
    missing: bool,
    secret: bool,
    show: bool,
    others: Vec<String>,
    val: String,
    orig: String,
    left: f64,
}
#[derive(Clone)]
struct Cand {
    field: Id,
    at: usize,
    since: f64,
}
fn kp() -> Id {
    Id::unique("variabel-buka")
}
fn kc() -> Id {
    Id::unique("variabel-calon")
}
fn edit_id() -> Id {
    Id::unique("variabel-isi")
}

/// Dipanggil setiap isian teks setelah digambar.
pub fn hover(ui: &mut Ui, id: Id, t: &str, out: &text_edit::TextEditOutput, vars: &Vars, changed: bool) {
    let ctx = ui.ctx().clone();
    let forget = |also_open: bool| {
        ctx.data_mut(|d| {
            if d.get_temp::<Cand>(kc()).is_some_and(|c| c.field == id) {
                d.remove::<Cand>(kc());
            }
            if also_open && d.get_temp::<Pop>(kp()).is_some_and(|c| c.field == id && c.val == c.orig) {
                d.remove::<Pop>(kp());
            }
        })
    };
    if changed || completing(&ctx, id) {
        return forget(true);
    }
    if !out.response.response.hovered() || !t.contains("{{") || t.len() > 400_000 {
        return forget(false);
    }
    let Some(ptr) = ctx.pointer_hover_pos().filter(|_| !ctx.input(|i| i.pointer.any_down())) else { return forget(false) };
    let g = &out.galley;
    let c: usize = g.cursor_from_pos(ptr - out.galley_pos).index.0;
    let b = t.char_indices().nth(c).map(|x| x.0).unwrap_or(t.len());
    // kursor teks bisa jatuh di tengah kurung, jadi cari dari sedikit setelahnya
    let mut e = (b + 2).min(t.len());
    while !t.is_char_boundary(e) {
        e -= 1;
    }
    let span = t[..e].rfind("{{").and_then(|s| t[s..].find("}}").map(|n| (s, s + n + 2))).filter(|s| s.1 >= b && !t[s.0..s.1].contains('\n'));
    let Some((s, e)) = span else { return forget(false) };
    let chars = |b: usize| text::CCursor::new(t[..b].chars().count());
    let (a, z) = (g.pos_from_cursor(chars(s)), g.pos_from_cursor(chars(e)));
    let rect = if (a.top() - z.top()).abs() < 1.0 { Rect::from_min_max(a.left_top(), z.right_bottom()) } else { a.expand2(vec2(40.0, 0.0)) }.translate(out.galley_pos.to_vec2()).intersect(out.text_clip_rect.expand(6.0));
    if !rect.expand2(vec2(1.0, 3.0)).contains(ptr) {
        return forget(false);
    }
    ctx.set_cursor_icon(CursorIcon::PointingHand);
    if let Some(o) = ctx.data(|d| d.get_temp::<Pop>(kp())) {
        if (o.field == id && o.at == s) || o.val != o.orig || ctx.memory(|m| m.has_focus(edit_id())) {
            return;
        }
    }
    let now = ctx.input(|i| i.time);
    let cand = ctx.data(|d| d.get_temp::<Cand>(kc())).filter(|c| c.field == id && c.at == s);
    match cand {
        // setelah mengetik, tunggu sampai mouse digerakkan lagi
        None if ctx.input(|i| i.pointer.time_since_last_movement()) > 0.1 => {}
        None => {
            ctx.data_mut(|d| d.insert_temp(kc(), Cand { field: id, at: s, since: now }));
            ctx.request_repaint_after_secs(0.2);
        }
        Some(c) if now - c.since < 0.18 => ctx.request_repaint_after_secs(0.05),
        Some(_) => {
            let name = t[s + 2..e - 2].trim().to_string();
            if !name.is_empty() {
                let o = Pop { field: id, at: s, name, rect, vars: vars.clone(), init: false, home: None, missing: false, secret: false, show: false, others: vec![], val: String::new(), orig: String::new(), left: now };
                ctx.data_mut(|d| d.insert_temp(kp(), o));
            }
        }
    }
}

pub fn show(app: &mut App, ctx: &Context) {
    let Some(mut o) = ctx.data(|d| d.get_temp::<Pop>(kp())) else { return };
    let close = || ctx.data_mut(|d| {
        d.remove::<Pop>(kp());
        d.remove::<Cand>(kc());
    });
    if !o.init {
        o.init = true;
        let found = o.vars.lookup(&o.name);
        let (h, missing) = app.var_home(&o.name, found.as_ref().map(|f| f.1));
        o.secret = matches!(h, Home::Env(_)) && o.vars.secret.contains(&o.name);
        o.missing = missing && !o.secret;
        if o.missing && app.env_name().is_empty() {
            o.others = app.col.iter().flat_map(|c| &c.envs).filter(|e| e.env.vars.iter().any(|k| k.name == o.name && k.enabled)).map(|e| e.env.name.clone()).collect();
        }
        o.home = Some(h);
        o.val = found.map(|f| vars::show(&f.0)).unwrap_or_default();
        o.orig = o.val.clone();
    }
    let Some(home) = o.home.clone() else { return close() };
    let eid = edit_id();
    let focus = ctx.memory(|m| m.has_focus(eid));
    let esc = focus && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let mut commit = false;
    let mut use_env = None;
    let area = Area::new(Id::unique("variabel")).order(Order::Foreground).fixed_pos(o.rect.left_bottom() + vec2(-8.0, 8.0)).constrain(true).show(ctx, |ui| {
        Frame::popup(ui.style()).inner_margin(Margin::same(12)).show(ui, |ui| {
            let w = 336.0;
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.horizontal(|ui| {
                ui.set_height(20.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let mut l = home.label();
                    if l.chars().count() > 22 {
                        l = l.chars().take(20).collect::<String>() + "...";
                    }
                    if o.others.is_empty() {
                        ui.label(RichText::new(l).size(12.5).color(p().mute));
                        ui.label(RichText::new(home.icon()).font(FontId::new(16.0, theme::icons())).color(p().mute));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(RichText::new(&o.name).font(theme::mono(13.0)).color(if o.missing { p().cabai } else { p().text })).truncate());
                    });
                });
            });
            // variabelnya ada, hanya environment-nya belum dipilih
            if o.missing && !o.others.is_empty() {
                ui.label(RichText::new("Ada di environment lain. Pakai yang mana?").size(12.5).color(p().mute));
                ui.horizontal_wrapped(|ui| {
                    for n in &o.others {
                        if btn_h(ui, ic::WORLD, n, Look::Soft, 28.0).clicked() {
                            use_env = Some(n.clone());
                        }
                    }
                });
                return;
            }
            if let Some(why) = home.locked() {
                if !o.val.is_empty() {
                    ui.add(Label::new(RichText::new(&o.val).font(theme::mono(12.5))).truncate());
                }
                ui.label(RichText::new(why).size(12.5).color(p().mute));
                return;
            }
            let btns = 32.0 * (o.secret as u8 + !o.missing as u8) as f32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let hint = if o.missing { "Belum ada, isi untuk membuatnya" } else { "Kosong" };
                let r = field(ui, eid, &mut o.val, w - btns, Field { hint, mono: true, size: 13.0, password: o.secret && !o.show, ..Default::default() });
                commit |= r.lost_focus() && o.val != o.orig && !esc;
                if o.secret && icon_btn_c(ui, if o.show { ic::EYE_OFF } else { ic::EYE }, if o.show { "Sembunyikan" } else { "Tampilkan" }, p().mute, 28.0).clicked() {
                    o.show = !o.show;
                }
                if !o.missing && icon_btn_c(ui, ic::COPY, "Salin isinya", p().mute, 28.0).clicked() {
                    ui.ctx().copy_text(o.vars.fill(&o.val));
                    app.toast("Isi variabel disalin", false);
                }
            });
            if o.val != o.orig || o.missing {
                ui.horizontal(|ui| {
                    ui.set_height(28.0);
                    let to = match &home {
                        Home::Env(n) => format!("Disimpan di environment {n}"),
                        Home::Collection => "Disimpan di collection".into(),
                        Home::Folder(_) => format!("Disimpan di folder {}", home.label()),
                        Home::Request => "Ikut tersimpan bersama request".into(),
                        _ => "Berlaku sampai Kancil ditutup".into(),
                    };
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if o.val != o.orig {
                            commit |= btn_h(ui, "", "Simpan", Look::Primary, 28.0).clicked();
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(RichText::new(to).size(12.5).color(p().mute)).truncate()));
                    });
                });
            } else if o.val.contains("{{") {
                ui.add(Label::new(RichText::new(format!("Jadi {}", o.vars.fill(&o.val))).font(theme::mono(12.0)).color(p().mute)).truncate());
            }
        });
    });
    if esc {
        return close();
    }
    if let Some(n) = use_env {
        close();
        app.set_env(&n);
        return app.toast(&format!("Memakai environment {n}"), false);
    }
    if commit {
        close();
        ctx.memory_mut(|m| m.surrender_focus(eid));
        app.set_var(&home, &o.name, &o.val, o.secret);
        return;
    }
    // tetap terbuka selama mouse ada di variabel, di kotaknya, atau di celah di antaranya
    let r = area.response.rect;
    let bridge = Rect::from_min_max(pos2(r.left(), o.rect.top()), pos2(r.right().min(o.rect.right() + 40.0), r.top()));
    let near = ctx.pointer_hover_pos().is_some_and(|m| r.expand(8.0).contains(m) || o.rect.expand(3.0).contains(m) || (bridge.contains(m) && m.y > o.rect.bottom() - 2.0));
    let now = ctx.input(|i| i.time);
    if near || ctx.memory(|m| m.has_focus(eid)) || o.val != o.orig {
        o.left = now;
    } else if now - o.left > 0.22 {
        return close();
    } else {
        ctx.request_repaint_after_secs(0.08);
    }
    ctx.data_mut(|d| d.insert_temp(kp(), o));
}
