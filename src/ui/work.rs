//! Area kerja: tab, editor request, response, environment, dan runner.
use super::app::{App, Pick, RSec, Sec, Tab, TabKind};
use super::forms::{Act, Form, F};
use super::hl::Lang;
use super::icons as ic;
use super::theme::{self, p};
use super::w::*;
use crate::bru::Kv;
use crate::collection::Doc;
use crate::http;
use crate::import;
use crate::model::{self, Request, Scope};
use crate::script;
use eframe::egui::*;

pub fn show(app: &mut App, ui: &mut Ui) {
    let full = ui.max_rect();
    let strip = Rect::from_min_size(full.min, vec2(full.width(), 38.0));
    let sheet = Rect::from_min_max(pos2(full.left(), strip.bottom()), full.max);
    let mut s = ui.new_child(UiBuilder::new().max_rect(strip).layout(Layout::left_to_right(Align::Center)));
    strip_ui(app, &mut s);
    let first = !app.git_page && app.cur == 0 && !app.tabs.is_empty();
    ui.painter().rect_filled(sheet, CornerRadius { nw: if first { 0 } else { 14 }, ne: 14, sw: 14, se: 14 }, p().sheet);
    let mut c = ui.new_child(UiBuilder::new().max_rect(sheet.shrink2(vec2(16.0, 12.0))));
    if app.git_page {
        super::gitui::show(app, &mut c);
        return;
    }
    let Some(i) = Some(app.cur).filter(|i| *i < app.tabs.len()) else {
        return blank(app, &mut c);
    };
    match &app.tabs[i].kind {
        TabKind::Env(_) => env_page(app, &mut c, i),
        TabKind::Runner(_) => runner_page(app, &mut c, i),
        TabKind::Doc(_) => doc_page(app, &mut c, i),
    }
}

fn blank(app: &mut App, ui: &mut Ui) {
    let r = ui.max_rect();
    for i in 0..5 {
        let x = r.center().x - 74.0 + i as f32 * 37.0;
        theme::hoof(ui.painter(), pos2(x, r.top() + r.height() * 0.27 + if i % 2 == 0 { -8.0 } else { 8.0 }), 24.0, 0.0, p().kunyit.gamma_multiply(0.18 + i as f32 * 0.2));
    }
    ui.add_space(r.height() * 0.27 + 44.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new("Pilih request di kiri").font(FontId::new(20.0, theme::display())));
        ui.add_space(8.0);
        for (k, l) in [("Ctrl K", "Cari request atau perintah"), ("Ctrl N", "Request baru"), ("Ctrl E", "Environment")] {
            let (r, _) = ui.allocate_exact_size(vec2(260.0, 28.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, l, theme::body(13.5), p().mute);
            keycap(ui, r.right_center(), k);
        }
    });
    let _ = app;
}

fn strip_ui(app: &mut App, ui: &mut Ui) {
    let pl = p();
    ui.spacing_mut().item_spacing.x = 2.0;
    let mut sel = None;
    let mut close = None;
    let mut others = None;
    let avail = ui.available_width() - 40.0;
    let n = app.tabs.len().max(1) as f32;
    let w = (avail / n - 2.0).clamp(92.0, 210.0);
    ScrollArea::horizontal().id_salt("strip").scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
        ui.horizontal(|ui| {
            for (i, t) in app.tabs.iter().enumerate() {
                let on = i == app.cur && !app.git_page;
                let (r, resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click());
                let hov = resp.hovered() || resp.contains_pointer();
                let body = Rect::from_min_max(r.min + vec2(0.0, 3.0), r.max);
                if on {
                    ui.painter().rect_filled(body, CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }, pl.sheet);
                } else if hov {
                    ui.painter().rect_filled(body.shrink2(vec2(1.0, 3.0)), 9.0, pl.sheet.gamma_multiply(0.6));
                }
                let mut x = body.left() + 13.0;
                let y = body.center().y;
                match &t.kind {
                    TabKind::Doc(d) if d.scope == Scope::Request => {
                        let g = ui.painter().text(pos2(x, y), Align2::LEFT_CENTER, &d.req.method, FontId::new(10.5, FontFamily::Name("mono-bold".into())), theme::method_color(&d.req.method));
                        x = g.right() + 8.0;
                    }
                    k => {
                        let i = match k { TabKind::Env(_) => ic::WORLD, TabKind::Runner(_) => ic::PLAYER_PLAY, _ => ic::ADJUSTMENTS_HORIZONTAL };
                        ui.painter().text(pos2(x + 7.0, y), Align2::CENTER_CENTER, i, FontId::new(14.0, theme::icons()), pl.mute);
                        x += 21.0;
                    }
                }
                let mut j = text::LayoutJob::simple_singleline(t.title(), theme::body(13.0), if on { pl.text } else { pl.mute });
                j.wrap = text::TextWrapping::truncate_at_width((body.right() - 28.0 - x).max(10.0));
                let g = ui.painter().layout_job(j);
                ui.painter().galley(pos2(x, y - g.size().y / 2.0), g, pl.text);
                let cr = Rect::from_center_size(pos2(body.right() - 15.0, y), Vec2::splat(20.0));
                let c = ui.interact(cr, resp.id.with("tutup"), Sense::click());
                if t.run.is_some() {
                    let tt = ui.input(|i| i.time) as f32 * 6.0;
                    ui.painter().add(Shape::line((0..12).map(|k| { let a = tt + k as f32 * 0.3; cr.center() + vec2(a.cos(), a.sin()) * 5.0 }).collect(), Stroke::new(1.8, pl.kunyit)));
                } else if hov || c.hovered() {
                    if c.hovered() {
                        ui.painter().rect_filled(cr, 6.0, pl.raised);
                    }
                    ui.painter().text(cr.center(), Align2::CENTER_CENTER, ic::X, FontId::new(14.0, theme::icons()), pl.mute);
                } else if t.dirty() {
                    ui.painter().circle_filled(cr.center(), 4.0, pl.kunyit);
                }
                resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, t.title()));
                if c.clicked() || resp.middle_clicked() {
                    close = Some(i);
                } else if resp.clicked() {
                    sel = Some(i);
                }
                ctx_menu(&resp, |ui| {
                    if item(ui, ic::X, "Tutup").clicked() {
                        close = Some(i);
                    }
                    if item(ui, ic::BRUSH, "Tutup tab lain").clicked() {
                        others = Some(t.id);
                    }
                });
            }
            if icon_btn(ui, ic::PLUS, "Request baru (Ctrl N)").clicked() {
                app.cmd(super::app::Cmd::NewRequest);
            }
        });
    });
    if let Some(i) = sel {
        app.cur = i;
        app.git_page = false;
    }
    if let Some(i) = close {
        app.ask_close(i);
    }
    if let Some(id) = others {
        app.tabs.retain(|t| t.id == id || t.dirty() || t.run.is_some());
        app.cur = app.tabs.iter().position(|t| t.id == id).unwrap_or(0);
    }
}

// ---------- dokumen ----------

fn doc_page(app: &mut App, ui: &mut Ui, i: usize) {
    let mut send = false;
    let mut save = false;
    let mut kill: Option<Pick> = None;
    let mut pick = None;
    let mut toast = None;
    let mut open_scope = None;
    let stacked = app.cfg.stacked;
    let mut split = app.cfg.split;
    let mut flip = false;
    let mut goto = None;
    let root = app.root();
    let t = &mut app.tabs[i];
    let TabKind::Doc(d) = &mut t.kind else { return };
    let before = d.req.vars_pre.clone();

    if d.scope != Scope::Request {
        ui.horizontal(|ui| {
            ui.label(RichText::new(if d.scope == Scope::Collection { app.col.as_ref().map(|c| c.name.clone()).unwrap_or_default() } else { d.req.name().to_string() }).font(FontId::new(20.0, theme::display())));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if d.dirty() {
                    save = btn(ui, ic::DEVICE_FLOPPY, "Simpan", Look::Primary).clicked();
                }
            });
        });
        ui.label(RichText::new(if d.scope == Scope::Collection { "Berlaku untuk semua request di collection ini" } else { "Berlaku untuk semua request di folder ini" }).color(p().mute));
        ui.add_space(4.0);
        editor(ui, t.id, &mut t.sec, &mut t.sub, d, &t.chain, &t.vars, &mut pick, &mut open_scope, &root);
    } else if !d.req.supported() {
        empty(ui, &format!("{} belum didukung", d.req.kind()), "Kancil saat ini mengirim HTTP dan GraphQL. File ini tidak diubah dan tetap bisa dibuka di Bruno.");
    } else {
        url_bar(ui, t.id, d, t.run.is_some(), &t.vars, &mut send, &mut save, &t.chain, &mut toast, &root);
        ui.add_space(8.0);
        let r = ui.available_rect_before_wrap();
        let gap = 22.0;
        split = split.clamp(0.22, 0.78);
        let (a, b, bar) = if stacked {
            let y = r.top() + r.height() * split;
            (Rect::from_min_max(r.min, pos2(r.right(), y - gap / 2.0)), Rect::from_min_max(pos2(r.left(), y + gap / 2.0), r.max), Rect::from_center_size(pos2(r.center().x, y), vec2(r.width(), 9.0)))
        } else {
            let x = r.left() + r.width() * split;
            (Rect::from_min_max(r.min, pos2(x - gap / 2.0, r.bottom())), Rect::from_min_max(pos2(x + gap / 2.0, r.top()), r.max), Rect::from_center_size(pos2(x, r.center().y), vec2(9.0, r.height())))
        };
        let g = ui.interact(bar, ui.scope_id().with("belah"), Sense::click_and_drag()).on_hover_cursor(if stacked { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal });
        let st = Stroke::new(if g.hovered() || g.dragged() { 2.0 } else { 1.0 }, if g.hovered() || g.dragged() { p().kunyit } else { p().line });
        if stacked {
            ui.painter().hline(r.x_range(), bar.center().y, st);
        } else {
            ui.painter().vline(bar.center().x, r.y_range(), st);
        }
        if g.dragged() {
            split += if stacked { g.drag_delta().y / r.height() } else { g.drag_delta().x / r.width() };
        }
        if g.double_clicked() {
            split = 0.5;
        }
        let mut u = ui.new_child(UiBuilder::new().id_salt("kiri").max_rect(a));
        u.set_clip_rect(a.expand(3.0));
        editor(&mut u, t.id, &mut t.sec, &mut t.sub, d, &t.chain, &t.vars, &mut pick, &mut open_scope, &root);
        let mut u = ui.new_child(UiBuilder::new().id_salt("kanan").max_rect(b));
        u.set_clip_rect(b.expand(3.0));
        response(&mut u, t, stacked, &mut flip, &mut kill, &mut goto);
    }
    let changed = t.doc().is_some_and(|d| d.req.vars_pre != before);
    if changed {
        let m = crate::vars::to_map(&t.doc().unwrap().req.vars_pre);
        if t.doc().unwrap().scope == Scope::Request {
            t.vars.request = m;
        }
    }
    app.cfg.split = split;
    if flip {
        app.cfg.stacked = !stacked;
    }
    if pick.is_some() {
        app.file_pick = pick;
    }
    if let Some(k) = kill {
        app.pick(k);
    }
    if let Some(m) = toast {
        app.toast(m, false);
    }
    if let Some(x) = open_scope {
        app.open_scope(&x);
    }
    if goto.is_some() {
        app.open_env(None);
    }
    if save {
        app.save();
    }
    if send {
        app.send();
    }
}

fn url_bar(ui: &mut Ui, tid: u64, d: &mut Doc, running: bool, vars: &crate::vars::Vars, send: &mut bool, save: &mut bool, chain: &[(String, Request)], toast: &mut Option<&'static str>, root: &std::path::Path) {
    let pl = p();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let dirty = d.dirty();
        let w = ui.available_width() - if dirty { 80.0 } else { 40.0 };
        let (r, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
        let uid = Id::unique(("url", tid));
        let focus = ui.memory(|m| m.has_focus(uid));
        ui.painter().rect(r, 14.0, pl.well, Stroke::new(if focus { 1.5 } else { 1.0 }, if focus { pl.kunyit_text } else { pl.line }), StrokeKind::Inside);
        let mut c = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(6.0, 6.0))).layout(Layout::left_to_right(Align::Center)));
        c.spacing_mut().item_spacing.x = 4.0;
        method_btn(&mut c, &mut d.req.method, 36.0);
        let bw = if running { 100.0 } else { 92.0 };
        let fw = c.available_width() - bw - 4.0;
        let r = field(&mut c, uid, &mut d.req.url, fw, Field { hint: "Tempel URL atau perintah cURL", mono: true, bare: true, size: 14.0, vars: Some(vars), ..Default::default() });
        if r.changed() {
            if import::is_curl(&d.req.url) {
                if let Some(mut x) = import::from_curl(&d.req.url) {
                    x.meta = d.req.meta.clone();
                    x.settings = d.req.settings.clone();
                    d.req = x;
                    *toast = Some("cURL diubah jadi request");
                }
            } else {
                d.req.url_to_params();
            }
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            *send = true;
        }
        let mut cr = c.new_child(UiBuilder::new().max_rect(Rect::from_min_max(pos2(r.rect.right().max(c.max_rect().right() - bw), c.max_rect().top()), c.max_rect().max)).layout(Layout::right_to_left(Align::Center)));
        if running {
            *send |= btn_h(&mut cr, ic::PLAYER_STOP, "Batal", Look::Danger, 36.0).clicked();
        } else {
            *send |= btn_h(&mut cr, ic::SEND, "Kirim", Look::Primary, 36.0).on_hover_text("Ctrl Enter").clicked();
        }
        if dirty {
            *save = icon_btn_c(ui, ic::DEVICE_FLOPPY, "Simpan (Ctrl S)", pl.kunyit_text, 34.0).clicked();
        }
        let more = icon_btn_c(ui, ic::DOTS_VERTICAL, "Lainnya", pl.mute, 34.0);
        menu(&more, |ui| {
            if item(ui, ic::TERMINAL_2, "Salin sebagai cURL").clicked() {
                ui.ctx().copy_text(as_curl(&d.req, chain, vars, root));
                *toast = Some("cURL disalin");
            }
            if item(ui, ic::LINK, "Salin URL akhir").clicked() {
                ui.ctx().copy_text(http::final_url(&d.req.url, &d.req.path, vars));
                *toast = Some("URL disalin");
            }
            if item(ui, ic::ROTATE, "Kembalikan ke versi tersimpan").clicked() {
                d.req = d.saved.clone();
            }
        });
    });
}

fn as_curl(r: &Request, chain: &[(String, Request)], v: &crate::vars::Vars, root: &std::path::Path) -> String {
    let mut h: Vec<(String, String)> = http::merged_headers(chain, r).into_iter().map(|(k, x)| (v.fill(&k), v.fill(&x))).collect();
    let (mode, f, _) = http::effective_auth(chain, r);
    let g = |k: &str| v.fill(model::get(&f, k));
    match mode.as_str() {
        "bearer" => h.push(("Authorization".into(), format!("Bearer {}", g("token")))),
        "basic" => {
            use base64::Engine;
            h.push(("Authorization".into(), format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", g("username"), g("password"))))))
        }
        "apikey" if g("placement") != "queryparams" => h.push((g("key"), g("value"))),
        _ => {}
    }
    let (b, ct) = http::body_of(r, v, root);
    let url = http::final_url(&r.url, &r.path, v);
    let has = h.iter().any(|x| x.0.eq_ignore_ascii_case("content-type"));
    let body = match b {
        http::Body::Text(t) => t,
        http::Body::Form(l) => l.iter().map(|(k, v)| format!("{}={}", http::enc(k), http::enc(v))).collect::<Vec<_>>().join("&"),
        http::Body::Multipart(l) => {
            let mut o = import::to_curl(&r.method, &url, &h, "");
            for k in l {
                o += &format!(" \\\n  -F '{}={}{}'", k.name, if k.file { "@" } else { "" }, k.value);
            }
            return o;
        }
        http::Body::File(p) => return import::to_curl(&r.method, &url, &h, "") + &format!(" \\\n  --data-binary '@{}'", p.display()),
        http::Body::None => String::new(),
    };
    if !body.is_empty() && !has && !ct.is_empty() {
        h.push(("Content-Type".into(), ct.into()));
    }
    import::to_curl(&r.method, &url, &h, &body)
}

fn count(v: &[Kv]) -> usize {
    v.iter().filter(|k| k.enabled && !k.name.is_empty()).count()
}
fn dot(b: bool) -> usize {
    if b { usize::MAX } else { 0 }
}

#[allow(clippy::too_many_arguments)]
fn editor(ui: &mut Ui, tid: u64, sec: &mut Sec, sub: &mut u8, d: &mut Doc, chain: &[(String, Request)], vars: &crate::vars::Vars, pick: &mut Option<(Id, usize)>, open_scope: &mut Option<std::path::PathBuf>, root: &std::path::Path) {
    let scope = d.scope;
    let path = d.path.clone();
    let r = &mut d.req;
    let mut items: Vec<(Sec, &str, usize)> = vec![];
    if scope == Scope::Request {
        items.push((Sec::Params, "Params", count(&r.query) + r.path.len()));
        items.push((Sec::Body, "Body", dot(r.body_mode != "none")));
    }
    items.push((Sec::Headers, "Headers", count(&r.headers)));
    items.push((Sec::Auth, "Auth", dot(!matches!(r.auth_mode.as_str(), "none" | "inherit"))));
    items.push((Sec::Vars, "Vars", count(&r.vars_pre) + count(&r.vars_post)));
    items.push((Sec::Script, "Script", dot(!r.script_pre.is_empty() || !r.script_post.is_empty())));
    items.push((Sec::Test, "Test", if r.asserts.is_empty() { dot(!r.tests.is_empty()) } else { count(&r.asserts) }));
    items.push((Sec::Docs, "Docs", dot(!r.docs.is_empty())));
    if scope == Scope::Request {
        items.push((Sec::Settings, "Opsi", 0));
    }
    let tr = ui.available_rect_before_wrap();
    ScrollArea::horizontal().id_salt("sec").scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| ui.horizontal(|ui| tabs(ui, sec, &items)));
    ui.painter().hline(tr.x_range(), ui.cursor().top() - 5.0, Stroke::new(1.0, p().line));
    ui.add_space(6.0);
    let id = Id::unique(("ed", tid));
    let vs = Some(vars);
    let scroll = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| {
        ScrollArea::vertical().id_salt(("gulir", tid)).auto_shrink(false).show(ui, |ui| add(ui));
    };
    match sec {
        Sec::Params => scroll(ui, &mut |ui| {
            if !r.path.is_empty() {
                note(ui, "Bagian :nama di URL");
                table(ui, id.with("path"), &mut r.path, Table { vars: vs, fixed: true, ..Default::default() }, &mut None);
                ui.add_space(14.0);
                note(ui, "Query");
            }
            if table(ui, id.with("query"), &mut r.query, Table { vars: vs, ..Default::default() }, &mut None) {
                r.params_to_url();
            }
        }),
        Sec::Headers => scroll(ui, &mut |ui| {
            let inh = http::merged_headers(chain, &Request::default());
            table(ui, id.with("hdr"), &mut r.headers, Table { name: "Header", headers: true, vars: vs, ..Default::default() }, &mut None);
            if !inh.is_empty() {
                ui.add_space(14.0);
                note(ui, "Ikut dikirim dari collection dan folder");
                for (k, v) in inh {
                    let over = r.headers.iter().any(|h| h.enabled && h.name.eq_ignore_ascii_case(&k));
                    ui.horizontal(|ui| {
                        ui.add_space(38.0);
                        let c = if over { p().faint } else { p().mute };
                        let mut a = RichText::new(format!("{k}: {v}")).font(theme::mono(12.5)).color(c);
                        if over {
                            a = a.strikethrough();
                        }
                        ui.label(a);
                    });
                }
            }
        }),
        Sec::Body => body(ui, id, r, vars, pick),
        Sec::Auth => scroll(ui, &mut |ui| auth(ui, id, r, scope, chain, vars, &path, open_scope, root)),
        Sec::Vars => scroll(ui, &mut |ui| {
            note(ui, "Diisi sebelum request dikirim");
            table(ui, id.with("vpre"), &mut r.vars_pre, Table { vars: vs, ..Default::default() }, &mut None);
            ui.add_space(16.0);
            note(ui, "Diambil dari response, misalnya token = res.body.token");
            table(ui, id.with("vpost"), &mut r.vars_post, Table { value: "res.body.token", local: true, ..Default::default() }, &mut None);
        }),
        Sec::Script => {
            ui.horizontal(|ui| {
                let mut s = *sub.min(&mut 1);
                pills(ui, &mut s, &[(0, "Sebelum request", !r.script_pre.is_empty()), (1, "Setelah response", !r.script_post.is_empty())]);
                *sub = s;
            });
            ui.add_space(4.0);
            if *sub == 0 {
                code(ui, id.with("spre"), &mut r.script_pre, Lang::Js, "// contoh\nreq.setHeader('X-Waktu', Date.now());\nbru.setVar('id', 42);", None);
            } else {
                code(ui, id.with("spost"), &mut r.script_post, Lang::Js, "// contoh\nbru.setEnvVar('token', res.body.token);", None);
            }
        }
        Sec::Test => {
            if scope != Scope::Request {
                *sub = 1;
            } else {
                ui.horizontal(|ui| {
                    let mut s = *sub.min(&mut 1);
                    pills(ui, &mut s, &[(0, "Assert", !r.asserts.is_empty()), (1, "Kode test", !r.tests.is_empty())]);
                    *sub = s;
                });
                ui.add_space(4.0);
            }
            if *sub == 0 {
                scroll(ui, &mut |ui| asserts(ui, id, &mut r.asserts));
            } else {
                code(ui, id.with("test"), &mut r.tests, Lang::Js, "test('status 200', () => {\n  expect(res.getStatus()).to.equal(200);\n});", None);
            }
        }
        Sec::Docs => {
            code(ui, id.with("docs"), &mut r.docs, Lang::Plain, "Catatan dalam Markdown untuk rekan tim", None);
        }
        Sec::Settings => scroll(ui, &mut |ui| {
            let mut enc = r.setting("followRedirects") != "false";
            if check(ui, &mut enc, "Ikuti redirect").changed() {
                model::set(&mut r.settings, "followRedirects", enc.to_string());
            }
            ui.add_space(8.0);
            for (k, l, h) in [("maxRedirects", "Redirect maksimum", "5"), ("timeout", "Batas waktu (ms), 0 mengikuti pengaturan", "0")] {
                ui.label(RichText::new(l).font(theme::strong(12.5)).color(p().mute));
                let mut v = r.setting(k).to_string();
                if field(ui, id.with(k), &mut v, 180.0, Field { hint: h, mono: true, ..Default::default() }).changed() {
                    model::set(&mut r.settings, k, v.chars().filter(|c| c.is_ascii_digit()).collect::<String>());
                }
                ui.add_space(8.0);
            }
            ui.label(RichText::new("Tag").font(theme::strong(12.5)).color(p().mute));
            let tags = r.meta.iter().find(|k| k.name == "tags").and_then(|k| k.list.clone()).unwrap_or_default();
            let mut s: String = ui.data(|x| x.get_temp(id.with("tag-t"))).unwrap_or_else(|| tags.join(", "));
            if field(ui, id.with("tag"), &mut s, 320.0, Field { hint: "smoke, regresi", ..Default::default() }).changed() {
                let l: Vec<String> = s.split(',').map(|x| x.trim().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect::<String>()).filter(|x| !x.is_empty()).collect();
                r.meta.retain(|k| k.name != "tags");
                if !l.is_empty() {
                    r.meta.push(Kv { list: Some(l), ..Kv::new("tags", "") });
                }
            }
            ui.data_mut(|x| x.insert_temp(id.with("tag-t"), s));
        }),
    }
}

fn note(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(short(t)).color(p().mute).size(12.5));
}
fn pills(ui: &mut Ui, cur: &mut u8, items: &[(u8, &str, bool)]) {
    ui.spacing_mut().item_spacing.x = 4.0;
    for (k, l, has) in items {
        let on = cur == k;
        let g = text(ui, l, if on { theme::strong(12.5) } else { theme::body(12.5) }, if on { p().text } else { p().mute });
        let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 24.0 + if *has { 8.0 } else { 0.0 }, 28.0), Sense::click());
        ui.painter().rect_filled(r, 14.0, if on { p().sel } else if resp.hovered() { p().raised } else { Color32::TRANSPARENT });
        ui.painter().galley(r.left_center() + vec2(12.0, -g.size().y / 2.0), g, p().text);
        if *has {
            ui.painter().circle_filled(r.right_center() - vec2(11.0, 0.0), 2.5, p().kunyit_text);
        }
        resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, *l));
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *cur = *k;
        }
    }
}

const MODES: [(&str, &str); 9] = [
    ("none", "Tanpa body"), ("json", "JSON"), ("text", "Teks"), ("xml", "XML"), ("formUrlEncoded", "Form URL-encoded"), ("multipartForm", "Multipart form"),
    ("graphql", "GraphQL"), ("file", "File biner"), ("sparql", "SPARQL"),
];

fn body(ui: &mut Ui, id: Id, r: &mut Request, vars: &crate::vars::Vars, pick: &mut Option<(Id, usize)>) {
    let mut rapi = false;
    ui.horizontal(|ui| {
        select(ui, &mut r.body_mode, &MODES, 180.0);
        if r.body_mode == "json" {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| rapi = btn(ui, ic::BRACES, "Rapikan", Look::Ghost).clicked());
        }
    });
    if rapi {
        // variabel tanpa kutip dilindungi dulu supaya tetap dianggap JSON
        if let Some(t) = tidy(&r.json) {
            r.json = t;
        }
    }
    ui.add_space(4.0);
    let vs = Some(vars);
    match r.body_mode.as_str() {
        "json" => {
            code(ui, id.with("json"), &mut r.json, Lang::Json, "{\n  \"nama\": \"{{nama}}\"\n}", vs);
        }
        "text" => {
            code(ui, id.with("text"), &mut r.text, Lang::Plain, "Isi teks", vs);
        }
        "xml" => {
            code(ui, id.with("xml"), &mut r.xml, Lang::Xml, "<data></data>", vs);
        }
        "sparql" => {
            code(ui, id.with("sparql"), &mut r.sparql, Lang::Plain, "SELECT * WHERE { ... }", vs);
        }
        "graphql" => {
            let h = ui.available_height();
            ui.allocate_ui(vec2(ui.available_width(), h * 0.64), |ui| {
                ui.set_height(h * 0.64);
                code(ui, id.with("gql"), &mut r.gql, Lang::Graphql, "query {\n  users { id nama }\n}", vs);
            });
            note(ui, "Variables (JSON)");
            code(ui, id.with("gqlv"), &mut r.gql_vars, Lang::Json, "{ \"id\": 1 }", vs);
        }
        "formUrlEncoded" => {
            ScrollArea::vertical().id_salt("form").auto_shrink(false).show(ui, |ui| table(ui, id.with("form"), &mut r.form, Table { vars: vs, ..Default::default() }, &mut None));
        }
        "multipartForm" => {
            ScrollArea::vertical().id_salt("mp").auto_shrink(false).show(ui, |ui| table(ui, id.with("mp"), &mut r.multipart, Table { vars: vs, files: true, ..Default::default() }, pick));
        }
        "file" => {
            let mut del = None;
            for (i, f) in r.files.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(ic::FILE).font(FontId::new(16.0, theme::icons())).color(if f.enabled { p().mute } else { p().faint }));
                    ui.label(RichText::new(if f.value.is_empty() { "(kosong)" } else { &f.value }).font(theme::mono(13.0)));
                    if icon_btn(ui, ic::TRASH, "Hapus").clicked() {
                        del = Some(i);
                    }
                });
            }
            if let Some(i) = del {
                r.files.remove(i);
                if let Some(l) = r.files.last_mut() {
                    l.enabled = true;
                }
            }
            if btn(ui, ic::FILE_PLUS, "Pilih file", Look::Soft).clicked() {
                *pick = Some((Id::unique("files"), r.files.len()));
            }
        }
        _ => empty(ui, "Request ini tidak membawa body", "Pilih jenis body di atas bila diperlukan."),
    }
}

fn tidy(s: &str) -> Option<String> {
    let mut o = String::new();
    let mut keep = vec![];
    let mut q = false;
    let mut i = 0;
    let b = s.as_bytes();
    while i < b.len() {
        if !q && s[i..].starts_with("{{") {
            if let Some(e) = s[i..].find("}}").filter(|e| !s[i + 2..i + e].contains(['"', '\n', ':'])) {
                o += &format!("\"\u{1}{}\u{1}\"", keep.len());
                keep.push(&s[i..i + e + 2]);
                i += e + 2;
                continue;
            }
        }
        let c = s[i..].chars().next()?;
        if c == '"' && (i == 0 || b[i - 1] != b'\\') {
            q = !q;
        }
        o.push(c);
        i += c.len_utf8();
    }
    // karakter kontrol tidak sah di JSON, jadi pakai penanda biasa
    let o = o.replace('\u{1}', "~~v~~");
    let l = super::resp::json_lines(&o)?;
    let mut t = l.iter().map(|l| &*l.text).collect::<Vec<_>>().join("\n");
    for (i, k) in keep.iter().enumerate() {
        t = t.replace(&format!("\"~~v~~{i}~~v~~\""), k);
    }
    Some(t)
}

const AUTHS: [(&str, &str); 9] = [
    ("none", "Tanpa auth"), ("inherit", "Ikuti induknya"), ("bearer", "Bearer token"), ("basic", "Basic"), ("apikey", "API key"), ("oauth2", "OAuth 2.0"),
    ("digest", "Digest"), ("awsv4", "AWS Signature v4"), ("wsse", "WSSE"),
];

#[allow(clippy::too_many_arguments)]
fn auth(ui: &mut Ui, id: Id, r: &mut Request, scope: Scope, chain: &[(String, Request)], vars: &crate::vars::Vars, path: &std::path::Path, open_scope: &mut Option<std::path::PathBuf>, root: &std::path::Path) {
    let opts: Vec<(&str, &str)> = AUTHS.iter().filter(|a| scope != Scope::Collection || a.0 != "inherit").copied().collect();
    if select(ui, &mut r.auth_mode, &opts, 220.0) && !matches!(r.auth_mode.as_str(), "none" | "inherit") {
        let m = r.auth_mode.clone();
        r.auth.entry(m.clone()).or_insert_with(|| model::auth_default(&m));
    }
    ui.add_space(8.0);
    let m = r.auth_mode.clone();
    match m.as_str() {
        "none" => {
            ui.label(RichText::new("Request dikirim tanpa header Authorization").color(p().mute));
        }
        "inherit" => {
            let (mode, _, from) = http::effective_auth(chain, r);
            let lab = AUTHS.iter().find(|a| a.0 == mode).map(|a| a.1).unwrap_or(&mode);
            ui.label(RichText::new(if mode == "none" { "Collection dan folder induknya belum memakai auth.".to_string() } else { format!("Memakai {lab} dari {from}.") }).color(p().mute));
            ui.add_space(4.0);
            if btn(ui, ic::ADJUSTMENTS_HORIZONTAL, "Atur auth di collection", Look::Soft).clicked() {
                *open_scope = Some(root.into());
            }
        }
        "ntlm" | "oauth1" | "akamai-edgegrid" => {
            ui.label(RichText::new(format!("Kancil belum bisa mengirim dengan {m}. Pengaturannya tetap tersimpan utuh di file ini.")).color(p().mute));
        }
        _ => {
            let f = r.auth.entry(m.clone()).or_insert_with(|| model::auth_default(&m));
            let w = ui.available_width().min(560.0);
            if m == "oauth2" {
                let mut g = model::get(f, "grant_type").to_string();
                lab(ui, "Cara mendapat token");
                if select(ui, &mut g, &[("client_credentials", "Client credentials"), ("password", "Password"), ("authorization_code", "Authorization code (login di browser)")], w) {
                    let old = std::mem::take(f);
                    *f = model::oauth2_default(&g);
                    for k in old {
                        if k.name != "grant_type" && f.iter().any(|x| x.name == k.name) && !k.value.is_empty() {
                            model::set(f, &k.name, k.value);
                        }
                    }
                }
                ui.add_space(4.0);
            }
            let place = model::get(f, "token_placement").to_string();
            let keys: Vec<&str> = if m == "oauth2" { model::oauth2_keys(model::get(f, "grant_type")) } else { model::auth_fields(&m).iter().map(|x| x.0).collect() };
            for (k, l, secret) in model::auth_fields(&m) {
                if !keys.contains(k) || matches!(*k, "grant_type" | "credentials_id" | "auto_fetch_token" | "auto_refresh_token" | "refresh_token_url" | "profileName") {
                    continue;
                }
                if (*k == "token_query_key" && place != "url") || (*k == "token_header_prefix" && place == "url") {
                    continue;
                }
                let mut v = model::get(f, k).to_string();
                let choice: Option<&[(&str, &str)]> = match *k {
                    "placement" => Some(&[("header", "Header"), ("queryparams", "Query")]),
                    "credentials_placement" => Some(&[("body", "Body"), ("basic_auth_header", "Header Basic")]),
                    "token_placement" => Some(&[("header", "Header Authorization"), ("url", "Query di URL")]),
                    "token_source" => Some(&[("access_token", "access_token"), ("id_token", "id_token")]),
                    "pkce" => Some(&[("true", "Aktif"), ("false", "Tidak")]),
                    _ => None,
                };
                lab(ui, l);
                let ch = match choice {
                    Some(o) => select(ui, &mut v, o, w),
                    None => {
                        let e = id.with(("auth", *k));
                        let show: bool = ui.data(|d| d.get_temp(e.with("lihat"))).unwrap_or(false);
                        ui.horizontal(|ui| {
                            let c = field(ui, e, &mut v, w - if *secret { 36.0 } else { 0.0 }, Field { mono: true, size: 13.0, password: *secret && !show && !v_is_var(&model::get(f, k)), vars: Some(vars), ..Default::default() }).changed();
                            if *secret && icon_btn(ui, if show { ic::EYE_OFF } else { ic::EYE }, if show { "Sembunyikan" } else { "Tampilkan" }).clicked() {
                                ui.data_mut(|d| d.insert_temp(e.with("lihat"), !show));
                            }
                            c
                        })
                        .inner
                    }
                };
                if ch {
                    model::set(f, k, v);
                }
                ui.add_space(4.0);
            }
            let plain = f.iter().any(|k| model::auth_fields(&m).iter().any(|x| x.0 == k.name && x.2) && !k.value.is_empty() && !v_is_var(&k.value));
            if plain {
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new(ic::ALERT_TRIANGLE).font(FontId::new(16.0, theme::icons())).color(p().kunyit_text));
                    ui.add(Label::new(RichText::new("Nilai ini tertulis di file dan ikut ter-push. Lebih aman simpan sebagai variabel rahasia di environment, lalu tulis {{nama}} di sini.").color(p().mute).size(12.5)).wrap());
                });
            }
        }
    }
    let _ = path;
}
fn v_is_var(s: &str) -> bool {
    s.trim().starts_with("{{") && s.trim().ends_with("}}")
}
fn lab(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).font(theme::strong(12.5)).color(p().mute));
}

fn op_label(o: &str) -> &'static str {
    match o {
        "eq" => "sama dengan", "neq" => "tidak sama", "gt" => "lebih dari", "gte" => "minimal", "lt" => "kurang dari", "lte" => "maksimal", "in" => "salah satu dari",
        "notIn" => "bukan salah satu", "contains" => "mengandung", "notContains" => "tidak mengandung", "length" => "panjangnya", "matches" => "cocok regex",
        "notMatches" => "tidak cocok regex", "startsWith" => "diawali", "endsWith" => "diakhiri", "between" => "di antara", "isEmpty" => "kosong", "isNotEmpty" => "tidak kosong",
        "isNull" => "null", "isUndefined" => "tidak ada", "isDefined" => "ada", "isTruthy" => "truthy", "isFalsy" => "falsy", "isJson" => "objek JSON", "isNumber" => "angka",
        "isString" => "teks", "isBoolean" => "boolean", "isArray" => "array", _ => "?",
    }
}
fn asserts(ui: &mut Ui, id: Id, l: &mut Vec<Kv>) {
    let mut del = None;
    let total = ui.available_width();
    let n = l.len();
    let mut ghost = Kv::default();
    ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
    for i in 0..=n {
        let new = i == n;
        let k = if new { &mut ghost } else { &mut l[i] };
        let row = ui.horizontal(|ui| {
            ui.set_height(39.0);
            ui.add_space(4.0);
            if new {
                ui.add_space(26.0);
            } else {
                check(ui, &mut k.enabled, "");
                ui.add_space(4.0);
            }
            let w = total - 30.0 - 160.0 - 28.0 - 24.0;
            field(ui, id.with(("ae", i)), &mut k.name, w * 0.55, Field { hint: if new { "res.status" } else { "" }, mono: true, bare: true, size: 13.0, ..Default::default() });
            if new {
                return;
            }
            let (mut op, v) = script::split_op(&k.value);
            let opts: Vec<(&str, &str)> = script::ops().iter().map(|o| (*o, op_label(o))).collect();
            let mut v = v.unwrap_or_default();
            let mut ch = select(ui, &mut op, &opts, 156.0);
            if !script::unary(&op) {
                ch |= field(ui, id.with(("av", i)), &mut v, w * 0.45, Field { hint: "200", mono: true, bare: true, size: 13.0, ..Default::default() }).changed();
            } else {
                ui.add_space(w * 0.45);
            }
            if ch {
                k.value = if script::unary(&op) { op } else { format!("{op} {v}") };
            }
            if icon_btn_c(ui, ic::TRASH, "Hapus baris", p().faint, 28.0).clicked() {
                del = Some(i);
            }
        });
        let r = row.response.rect;
        ui.painter().hline(r.left()..=r.left() + total, r.bottom(), Stroke::new(1.0, p().line.gamma_multiply(0.7)));
    }
    if !ghost.name.is_empty() {
        ghost.value = "eq 200".into();
        l.push(ghost);
    }
    if let Some(i) = del {
        l.remove(i);
    }
}

// ---------- response ----------

/// Jejak kancil: panjang jejak mengikuti lama request, langkah berwarna hijau adalah waktu mengunduh isi.
fn trail(ui: &mut Ui, w: f32, live: Option<f32>, wait: f32, total: f32) {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
    let pl = p();
    let step = 15.0;
    let max = ((w - 8.0) / step).floor().max(3.0) as usize;
    let at = |i: usize| pos2(r.left() + 10.0 + i as f32 * step, r.center().y + if i % 2 == 0 { -4.5 } else { 4.5 });
    if let Some(t) = live {
        let head = (t * 9.0) as usize % (max + 5);
        for i in 0..max {
            let d = head as isize - i as isize;
            if (0..5).contains(&d) {
                theme::hoof(ui.painter(), at(i), 13.0, 0.0, pl.kunyit.gamma_multiply(1.0 - d as f32 * 0.2));
            } else {
                ui.painter().circle_filled(at(i), 1.0, pl.line);
            }
        }
        return;
    }
    // skala log: 10 ms kira-kira 2 langkah, 10 detik memenuhi lintasan
    let n = ((total.max(1.0).log10() / 4.0) * max as f32).round().clamp(2.0, max as f32) as usize;
    let nw = ((wait / total.max(0.001)) * n as f32).round().clamp(1.0, n as f32) as usize;
    for i in 0..max {
        if i < n {
            theme::hoof(ui.painter(), at(i), 13.0, 0.0, if i < nw { pl.kunyit } else { pl.pandan });
        } else {
            ui.painter().circle_filled(at(i), 1.0, pl.line);
        }
    }
    resp.on_hover_text(format!("Menunggu server {:.0} ms, mengunduh isi {:.0} ms", wait, total - wait));
}

fn response(ui: &mut Ui, t: &mut Tab, stacked: bool, flip: &mut bool, save: &mut Option<Pick>, goto_env: &mut Option<()>) {
    let pl = p();
    let running = t.run.is_some();
    let el = (ui.input(|i| i.time) - t.started) as f32;
    ui.horizontal(|ui| {
        ui.set_height(36.0);
        let full = ui.available_width();
        if running {
            ui.label(RichText::new("Menunggu jawaban").font(theme::strong(14.0)));
            ui.label(RichText::new(format!("{el:.1} dtk")).font(theme::mono(12.5)).color(pl.mute));
            let w = ui.available_width() - 34.0;
            trail(ui, w, Some(el), 0.0, 0.0);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        } else if let Some(r) = &t.resp {
            let c = theme::status_color(r.r.status);
            ui.label(RichText::new(format!("{}", r.r.status)).font(FontId::new(20.0, theme::display())).color(c));
            if full > 380.0 {
                ui.label(RichText::new(&r.r.reason).font(theme::strong(13.0)).color(c));
            }
            ui.label(RichText::new(dur(r.r.total)).font(theme::strong(13.0)));
            ui.label(RichText::new(size(r.r.body.len())).color(pl.mute).size(13.0)).on_hover_text(format!("{}\n{}", r.r.version, r.r.remote));
            let w = (ui.available_width() - 34.0).min(240.0);
            if w > 60.0 {
                trail(ui, w, None, r.r.ttfb.as_secs_f32() * 1000.0, r.r.total.as_secs_f32() * 1000.0);
            }
        } else {
            ui.label(RichText::new("Response").font(theme::strong(14.0)).color(pl.mute));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            *flip = icon_btn(ui, if stacked { ic::LAYOUT_COLUMNS } else { ic::LAYOUT_ROWS }, if stacked { "Tata berdampingan" } else { "Tata atas-bawah" }).clicked();
        });
    });
    if running && t.resp.is_none() {
        return;
    }
    if let Some(e) = &t.err {
        ui.add_space(10.0);
        let (a, b) = e.split_once('\n').unwrap_or((e, ""));
        Frame::new().fill(pl.cabai.gamma_multiply(if pl.dark { 0.12 } else { 0.08 })).corner_radius(12).inner_margin(Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(Label::new(RichText::new(a).font(theme::strong(14.0))).wrap().selectable(true));
            if !b.is_empty() {
                ui.add(Label::new(RichText::new(b).font(theme::mono(12.5)).color(pl.mute)).wrap().selectable(true));
            }
            if a.starts_with("Variabel") {
                ui.add_space(4.0);
                if btn(ui, ic::WORLD, "Buka environment", Look::Soft).clicked() {
                    *goto_env = Some(());
                }
            }
        });
        if !t.logs.is_empty() {
            ui.add_space(10.0);
            console(ui, &t.logs);
        }
        return;
    }
    let Some(r) = &mut t.resp else {
        empty(ui, "Belum ada response", "Tekan Kirim atau Ctrl Enter.");
        return;
    };
    let bad = t.tests.iter().filter(|x| !x.ok).count();
    let tl = if bad > 0 { format!("Test {}/{}", t.tests.len() - bad, t.tests.len()) } else if t.tests.is_empty() { "Test".into() } else { format!("Test {} lulus", t.tests.len()) };
    let line = ui.available_rect_before_wrap();
    ScrollArea::horizontal().id_salt("rsec").scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
        ui.horizontal(|ui| tabs(ui, &mut t.rsec, &[(RSec::Body, "Body", 0), (RSec::Headers, "Headers", r.r.headers.len()), (RSec::Tests, &tl, 0), (RSec::Console, "Console", t.logs.len()), (RSec::Sent, "Terkirim", 0)]))
    });
    ui.painter().hline(line.x_range(), ui.cursor().top() - 5.0, Stroke::new(1.0, pl.line));
    ui.add_space(4.0);
    match t.rsec {
        RSec::Body => {
            let (find, close) = ui.input_mut(|i| (i.consume_key(Modifiers::COMMAND, Key::F), r.find && i.consume_key(Modifiers::NONE, Key::Escape)));
            let fid = Id::unique(("cari", t.id));
            if find {
                r.find = true;
                ui.memory_mut(|m| m.request_focus(fid));
            }
            if close {
                r.find = false;
                r.query.clear();
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if r.find {
                    let w = (ui.available_width() - 130.0).clamp(80.0, 260.0);
                    let f = field(ui, fid, &mut r.query, w, Field { hint: "Cari di response", ..Default::default() });
                    if f.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        r.step(if ui.input(|i| i.modifiers.shift) { -1 } else { 1 });
                        f.request_focus();
                    }
                    r.search();
                    ui.add_space(6.0);
                    ui.label(RichText::new(if r.query.is_empty() { String::new() } else if r.hits.is_empty() { "tidak ada".into() } else { format!("{}/{}", r.at + 1, r.hits.len()) }).color(pl.mute).size(12.5));
                } else {
                    if !r.binary {
                        if icon_btn(ui, ic::SEARCH, "Cari (Ctrl F)").clicked() {
                            r.find = true;
                            ui.memory_mut(|m| m.request_focus(fid));
                        }
                        if r.r.is_json() {
                            if icon_btn(ui, if r.raw { ic::BRACES } else { ic::ALIGN_LEFT }, if r.raw { "Tampilkan rapi" } else { "Tampilkan apa adanya" }).clicked() {
                                r.raw = !r.raw;
                                r.build();
                            }
                            if !r.raw && icon_btn(ui, if r.folded.is_empty() { ic::ARROWS_DIAGONAL_MINIMIZE_2 } else { ic::ARROWS_DIAGONAL }, if r.folded.is_empty() { "Lipat semua" } else { "Buka semua" }).clicked() {
                                let on = r.folded.is_empty();
                                r.fold_all(on);
                            }
                        }
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_btn(ui, ic::DOWNLOAD, "Simpan ke file").clicked() {
                        let ct = r.r.header("content-type").split(';').next().unwrap_or("").to_string();
                        let ext = match ct.as_str() { c if c.contains("json") => "json", c if c.contains("html") => "html", c if c.contains("xml") => "xml", "image/png" => "png", "image/jpeg" => "jpg", "application/pdf" => "pdf", "text/csv" => "csv", c if c.starts_with("text") => "txt", _ => "bin" };
                        *save = Some(Pick::SaveBody(r.r.body.clone(), format!("response.{ext}")));
                    }
                    if !r.binary && icon_btn(ui, ic::COPY, "Salin semua").clicked() {
                        ui.ctx().copy_text(if r.raw { r.text() } else { r.pretty() });
                    }
                    if r.find && icon_btn(ui, ic::X, "Tutup pencarian").clicked() {
                        r.find = false;
                        r.query.clear();
                        r.search();
                    }
                });
            });
            r.body_ui(ui);
        }
        RSec::Headers => pairs(ui, &r.r.headers),
        RSec::Tests => {
            if t.tests.is_empty() {
                empty(ui, "Belum ada test", "Tambahkan assert atau kode test di sebelah kiri.");
            }
            ScrollArea::vertical().id_salt("hasil").auto_shrink(false).show(ui, |ui| t.tests.iter().for_each(|x| test_row(ui, x)));
        }
        RSec::Console => {
            if t.logs.is_empty() {
                empty(ui, "Console kosong", "console.log() dari script muncul di sini.");
            } else {
                console(ui, &t.logs);
            }
        }
        RSec::Sent => {
            if let Some(s) = &t.sent {
                ScrollArea::vertical().id_salt("kirim").auto_shrink(false).show(ui, |ui| {
                    ui.add(Label::new(RichText::new(format!("{} {}", s.method, s.url)).font(theme::mono(13.0))).wrap().selectable(true));
                    ui.add_space(8.0);
                    grid(ui, &s.headers);
                    if !s.body.is_empty() {
                        ui.add_space(10.0);
                        ui.add(Label::new(RichText::new(s.body.chars().take(20_000).collect::<String>()).font(theme::mono(12.5)).color(pl.mute)).wrap().selectable(true));
                    }
                });
            }
        }
    }
}
fn test_row(ui: &mut Ui, x: &script::Test) {
    ui.horizontal_top(|ui| {
        ui.label(RichText::new(if x.ok { ic::CIRCLE_CHECK } else { ic::CIRCLE_X }).font(FontId::new(16.0, theme::icons())).color(if x.ok { p().pandan } else { p().cabai }));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let f = if x.assert { theme::mono(13.0) } else { theme::body(13.5) };
            ui.add(Label::new(RichText::new(&x.name).font(f)).wrap());
            if !x.error.is_empty() {
                ui.add(Label::new(RichText::new(&x.error).font(theme::mono(12.0)).color(p().cabai)).wrap().selectable(true));
            }
        });
    });
}
fn pairs(ui: &mut Ui, h: &[(String, String)]) {
    ScrollArea::vertical().id_salt("pasangan").auto_shrink(false).show(ui, |ui| grid(ui, h));
}
fn grid(ui: &mut Ui, h: &[(String, String)]) {
    let w = ui.available_width();
    for (k, v) in h {
        let r = ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(w * 0.36, 20.0), |ui| {
                ui.set_width(w * 0.36);
                ui.add(Label::new(RichText::new(k).font(theme::mono(12.5)).color(p().langit)).wrap().selectable(true));
            });
            ui.add(Label::new(RichText::new(v).font(theme::mono(12.5))).wrap().selectable(true));
        });
        ui.painter().hline(r.response.rect.left()..=r.response.rect.left() + w, r.response.rect.bottom() + 3.0, Stroke::new(1.0, p().line.gamma_multiply(0.6)));
    }
}
fn console(ui: &mut Ui, l: &[(String, String)]) {
    ScrollArea::vertical().id_salt("console").auto_shrink(false).show(ui, |ui| {
        for (k, m) in l {
            let c = match k.as_str() { "error" => p().cabai, "warn" => p().kunyit_text, _ => p().text };
            ui.add(Label::new(RichText::new(m).font(theme::mono(12.5)).color(c)).wrap().selectable(true));
        }
    });
}

// ---------- environment ----------

fn env_page(app: &mut App, ui: &mut Ui, i: usize) {
    let TabKind::Env(cur) = &app.tabs[i].kind else { return };
    let mut cur = cur.clone();
    let key = app.root().to_string_lossy().into_owned();
    let names: Vec<String> = app.col.iter().flat_map(|c| c.envs.iter().map(|e| e.env.name.clone())).collect();
    let act = app.env_name();
    let full = ui.available_rect_before_wrap();
    let left = Rect::from_min_size(full.min, vec2(200.0, full.height()));
    let right = Rect::from_min_max(pos2(left.right() + 26.0, full.top()), full.max);
    ui.painter().vline(left.right() + 13.0, full.y_range(), Stroke::new(1.0, p().line));
    let mut l = ui.new_child(UiBuilder::new().id_salt("env-kiri").max_rect(left));
    l.horizontal(|ui| {
        ui.label(RichText::new("Environment").font(FontId::new(17.0, theme::display())));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_btn(ui, ic::PLUS, "Environment baru").clicked() {
                app.form = Some(Form::new("Environment baru", "Satu set variabel untuk satu server, misalnya Lokal, Staging, atau Produksi.", "Buat", vec![F::text("Nama", "", "Lokal")], Act::EnvNew(None)));
            }
        });
    });
    l.add_space(6.0);
    l.spacing_mut().item_spacing.y = 2.0;
    for n in &names {
        let on = *n == cur;
        let (r, resp) = l.allocate_exact_size(vec2(200.0, 32.0), Sense::click());
        if on || resp.hovered() {
            l.painter().rect_filled(r, 9.0, if on { p().raised } else { p().raised.gamma_multiply(0.5) });
        }
        l.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, n, if on { theme::strong(13.5) } else { theme::body(13.5) }, p().text);
        if *n == act {
            theme::hoof(l.painter(), r.right_center() - vec2(16.0, 0.0), 13.0, -std::f32::consts::FRAC_PI_2, p().kunyit);
        }
        let resp = if *n == act { resp.on_hover_text("Sedang dipakai") } else { resp };
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            cur = n.clone();
        }
    }
    let mut u = ui.new_child(UiBuilder::new().id_salt("env-kanan").max_rect(right));
    let ui = &mut u;
    let Some(ei) = app.col.as_ref().and_then(|c| c.envs.iter().position(|e| e.env.name == cur)) else {
        empty(ui, "Belum ada environment", "Buat satu untuk menyimpan alamat server dan token, lalu pakai dengan {{nama}}.");
        app.tabs[i].kind = TabKind::Env(cur);
        return;
    };
    let mut e = app.col.as_ref().unwrap().envs[ei].clone();
    let before = e.env.clone();
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(&cur).font(FontId::new(20.0, theme::display())));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let m = icon_btn(ui, ic::DOTS_VERTICAL, "Lainnya");
            menu(&m, |ui| {
                if item(ui, ic::PENCIL, "Ganti nama").clicked() {
                    app.form = Some(Form::new("Ganti nama environment", "", "Ganti nama", vec![F::text("Nama", &cur, "")], Act::EnvRename(cur.clone())));
                }
                if item(ui, ic::COPY, "Duplikat").clicked() {
                    app.form = Some(Form::new("Duplikat environment", "", "Buat", vec![F::text("Nama", &format!("{cur} salinan"), "")], Act::EnvNew(Some(cur.clone()))));
                }
                if item_c(ui, ic::TRASH, "Hapus", "", p().cabai).clicked() {
                    app.form = Some(Form::new(&format!("Hapus environment \"{cur}\"?"), "File-nya dihapus dari disk.", "Hapus", vec![], Act::EnvDelete(cur.clone())).danger());
                }
            });
            if cur != act {
                if btn(ui, ic::CHECK, "Pakai ini", Look::Soft).clicked() {
                    app.set_env(&cur);
                }
            } else {
                ui.label(RichText::new("Sedang dipakai").color(p().mute).size(13.0));
            }
        });
    });
    ui.add_space(6.0);
    for k in e.env.vars.iter_mut().filter(|k| k.secret) {
        k.value = app.cfg.secret(&key, &cur, &k.name);
    }
    let shown = e.env.vars.clone();
    ScrollArea::vertical().id_salt("env-isi").auto_shrink(false).show(ui, |ui| {
        ch = table(ui, Id::unique(("env", &cur)), &mut e.env.vars, Table { name: "Variabel", secrets: true, ..Default::default() }, &mut None);
        ui.add_space(12.0);
        note(ui, "Baris dengan gembok kuning adalah rahasia: namanya ikut ter-push, isinya hanya tersimpan di komputer ini.");
        let s = app.session.get(&app.root()).cloned().unwrap_or_default();
        let live: Vec<(String, String)> = s.runtime.iter().map(|(k, v)| (k.clone(), crate::vars::show(v))).chain(s.env.get(&cur).into_iter().flatten().map(|(k, v)| (format!("{k} (environment)"), crate::vars::show(v)))).collect();
        if !live.is_empty() {
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Diisi oleh script pada sesi ini").font(theme::strong(13.5)));
                if btn_h(ui, "", "Bersihkan", Look::Ghost, 26.0).clicked() {
                    let r = app.root();
                    app.session.remove(&r);
                    app.refresh_ctx();
                }
            });
            grid(ui, &live);
        }
    });
    if ch {
        for (n, k) in e.env.vars.iter().enumerate() {
            let old = shown.get(n);
            if k.secret {
                if let Some(o) = old.filter(|o| o.secret && o.name != k.name) {
                    app.cfg.set_secret(&key, &cur, &o.name.clone(), None);
                }
                if !k.name.is_empty() {
                    app.cfg.set_secret(&key, &cur, &k.name, Some(&k.value));
                }
            } else if old.is_some_and(|o| o.secret) {
                app.cfg.set_secret(&key, &cur, &k.name, None);
            }
        }
        for k in e.env.vars.iter_mut().filter(|k| k.secret) {
            k.value.clear();
        }
        // perubahan manual mengalahkan nilai yang diisi script
        let r = app.root();
        if let Some(s) = app.session.get_mut(&r).and_then(|s| s.env.get_mut(&cur)) {
            for k in &e.env.vars {
                if shown.iter().find(|o| o.name == k.name).is_none_or(|o| o.value != k.value) {
                    s.shift_remove(&k.name);
                }
            }
        }
        if e.env != before {
            if let Some(c) = &mut app.col {
                if let Err(x) = c.save_env(&e) {
                    app.toast(&x, true);
                } else {
                    c.envs[ei] = e;
                    c.stamp = crate::collection::stamp(&c.root);
                }
            }
        }
        app.gs.stale = true;
        app.refresh_ctx();
    }
    app.tabs[i].kind = TabKind::Env(cur);
}

// ---------- runner ----------

fn runner_page(app: &mut App, ui: &mut Ui, i: usize) {
    let mut stop = false;
    let mut again = false;
    let mut open = None;
    let TabKind::Runner(r) = &app.tabs[i].kind else { return };
    let done = r.results.iter().filter(|x| x.status > 0 || !x.err.is_empty()).count();
    let total = r.results.len() + r.queue.len();
    let bad = r.results.iter().filter(|x| !x.err.is_empty() || x.tests.iter().any(|t| !t.ok) || (x.tests.is_empty() && x.status >= 400)).count();
    ui.horizontal(|ui| {
        ui.label(RichText::new(&r.title).font(FontId::new(20.0, theme::display())));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if r.running {
                stop = btn(ui, ic::PLAYER_STOP, "Hentikan", Look::Danger).clicked();
            } else {
                again = btn(ui, ic::PLAYER_PLAY, "Jalankan lagi", Look::Primary).clicked();
            }
        });
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{done} dari {total} request")).color(p().mute));
        if done > 0 {
            ui.label(RichText::new(if bad == 0 { "semua lulus".into() } else { format!("{bad} gagal") }).font(theme::strong(13.5)).color(if bad == 0 { p().pandan } else { p().cabai }));
        }
    });
    let (b, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
    ui.painter().rect_filled(b, 3.0, p().raised);
    ui.painter().rect_filled(Rect::from_min_size(b.min, vec2(b.width() * done as f32 / total.max(1) as f32, 5.0)), 3.0, if bad == 0 { p().pandan } else { p().cabai });
    ui.add_space(8.0);
    ScrollArea::vertical().id_salt("runner").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for x in &r.results {
            let (rr, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(rr, 9.0, p().raised.gamma_multiply(0.6));
            }
            let y = rr.center().y;
            let fail = !x.err.is_empty() || x.tests.iter().any(|t| !t.ok) || (x.tests.is_empty() && x.status >= 400);
            let wait = x.status == 0 && x.err.is_empty();
            if wait {
                let t = ui.input(|i| i.time) as f32 * 6.0;
                ui.painter().add(Shape::line((0..12).map(|k| { let a = t + k as f32 * 0.3; pos2(rr.left() + 18.0, y) + vec2(a.cos(), a.sin()) * 6.0 }).collect(), Stroke::new(2.0, p().kunyit)));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
            } else {
                ui.painter().text(pos2(rr.left() + 18.0, y), Align2::CENTER_CENTER, if fail { ic::CIRCLE_X } else { ic::CIRCLE_CHECK }, FontId::new(16.0, theme::icons()), if fail { p().cabai } else { p().pandan });
            }
            ui.painter().text(pos2(rr.left() + 40.0, y), Align2::LEFT_CENTER, &x.method, FontId::new(11.0, FontFamily::Name("mono-bold".into())), theme::method_color(&x.method));
            ui.painter().text(pos2(rr.left() + 96.0, y), Align2::LEFT_CENTER, &x.name, theme::body(14.0), p().text);
            let ok = x.tests.iter().filter(|t| t.ok).count();
            let mut s = if x.err.is_empty() { format!("{}   {} ms", x.status, x.ms) } else { x.err.lines().next().unwrap_or("").to_string() };
            if !x.tests.is_empty() {
                s = format!("test {ok}/{}   {s}", x.tests.len());
            }
            if !wait {
                ui.painter().text(pos2(rr.right() - 12.0, y), Align2::RIGHT_CENTER, s, theme::mono(12.5), if fail { p().cabai } else { p().mute });
            }
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                open = Some(x.path.clone());
            }
            for t in x.tests.iter().filter(|t| !t.ok) {
                ui.horizontal(|ui| {
                    ui.add_space(96.0);
                    test_row(ui, t);
                });
            }
        }
    });
    if stop {
        if let Some(id) = app.tabs[i].run {
            app.engine.cancel(id);
        }
        if let TabKind::Runner(r) = &mut app.tabs[i].kind {
            r.running = false;
        }
    }
    if again {
        if let TabKind::Runner(r) = &mut app.tabs[i].kind {
            r.queue = r.results.drain(..).map(|x| x.path).chain(r.queue.drain(..)).collect();
            r.running = true;
        }
        app.runner_next(i);
    }
    if let Some(x) = open {
        app.open_path(&x);
    }
}
