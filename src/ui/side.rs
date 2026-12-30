//! Bilah samping: pohon request dan ringkasan Git. Juga layar pembuka.
use super::app::{shorten, App, Cmd, Go};
use super::forms::{v, Act, Form, F};
use super::icons as ic;
use super::theme::{self, p};
use super::w::*;
use crate::collection::{Kind, Node};
use eframe::egui::{self, *};
use std::path::{Path, PathBuf};

struct Row {
    depth: usize,
    name: String,
    path: PathBuf,
    parent: PathBuf,
    folder: Option<bool>,
    method: String,
    broken: Option<String>,
}

fn flat(n: &[Node], parent: &Path, d: usize, app: &App, q: &str, out: &mut Vec<Row>) {
    for x in n {
        let mut row = Row { depth: d, name: x.name.clone(), path: x.path.clone(), parent: parent.into(), folder: None, method: String::new(), broken: None };
        match &x.kind {
            Kind::Folder(c) => {
                let open = !q.is_empty() || app.open.contains(&x.path);
                row.folder = Some(open);
                let at = out.len();
                out.push(row);
                if open {
                    flat(c, &x.path, d + 1, app, q, out);
                }
                if !q.is_empty() && out.len() == at + 1 && !x.name.to_lowercase().contains(q) {
                    out.pop();
                }
            }
            Kind::Request { method, ty, url } => {
                if !q.is_empty() && !format!("{} {url} {method}", x.name).to_lowercase().contains(q) {
                    continue;
                }
                row.method = match ty.as_str() {
                    "graphql" => "GQL".into(),
                    "http" => match method.as_str() { "DELETE" => "DEL".into(), "OPTIONS" => "OPT".into(), "PATCH" => "PTCH".into(), m => m.chars().take(4).collect() },
                    "grpc" => "GRPC".into(),
                    t if t.starts_with("ws") || t == "websocket" => "WS".into(),
                    t => t.chars().take(4).collect::<String>().to_uppercase(),
                };
                out.push(row);
            }
            Kind::Broken(e) => {
                if q.is_empty() || x.name.to_lowercase().contains(q) {
                    row.broken = Some(e.clone());
                    out.push(row);
                }
            }
        }
    }
}

enum Do {
    Toggle(PathBuf),
    Open(PathBuf),
    Scope(PathBuf),
    NewReq(PathBuf),
    NewDir(PathBuf),
    Rename(PathBuf, String),
    Dup(PathBuf),
    Del(PathBuf, String, bool),
    Run(PathBuf),
    Move(PathBuf, PathBuf, Option<PathBuf>),
    Reveal(PathBuf),
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let dock_h = if app.snap.repo { 92.0 } else { 74.0 };
    let full = ui.max_rect();
    ui.expand_to_include_rect(full);
    let dock = Rect::from_min_max(pos2(full.left(), full.bottom() - dock_h), full.max);
    let mut d = ui.new_child(UiBuilder::new().max_rect(dock));
    git_dock(app, &mut d);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(full.min, pos2(full.right(), dock.top() - 8.0))));
    let ui = &mut ui;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let w = ui.available_width() - 64.0;
        let mut q = std::mem::take(&mut app.filter);
        field(ui, Id::unique("saring"), &mut q, w, Field { hint: "Saring request", ..Default::default() });
        app.filter = q;
        ui.add_space(2.0);
        if icon_btn_c(ui, ic::FILE_PLUS, "Request baru (Ctrl N)", p().mute, 30.0).clicked() {
            app.cmd(Cmd::NewRequest);
        }
        if icon_btn_c(ui, ic::FOLDER_PLUS, "Folder baru", p().mute, 30.0).clicked() {
            app.cmd(Cmd::NewFolder);
        }
    });
    ui.add_space(4.0);
    let mut rows = vec![];
    let q = app.filter.trim().to_lowercase();
    let root = app.root();
    if let Some(c) = &app.col {
        flat(&c.tree, &root, 0, app, &q, &mut rows);
    }
    let mut act: Option<Do> = None;
    if rows.is_empty() {
        if q.is_empty() {
            empty(ui, "Belum ada request", "Buat yang pertama untuk mulai.");
            ui.add_space(10.0);
            ui.vertical_centered(|ui| {
                if btn(ui, ic::PLUS, "Request baru", Look::Primary).clicked() {
                    act = Some(Do::NewReq(root.clone()));
                }
            });
        } else {
            empty(ui, "Tidak ada yang cocok", "Coba nama, method, atau potongan URL.");
        }
    }
    let active = app.tabs.get(app.cur).filter(|_| !app.git_page).and_then(|t| t.path()).map(|x| x.to_path_buf());
    let dirty: Vec<PathBuf> = app.tabs.iter().filter(|t| t.dirty()).filter_map(|t| t.path().map(Into::into)).collect();
    ui.spacing_mut().item_spacing.y = 0.0;
    let h = 30.0;
    ScrollArea::vertical().auto_shrink(false).id_salt("pohon").show_rows(ui, h, rows.len(), |ui, range| {
        for r in &rows[range] {
            row(ui, r, h, active.as_deref() == Some(&r.path), dirty.contains(&r.path), app, &mut act);
        }
        // ruang kosong menerima drop ke akar dan klik kanan
        let rest = ui.available_size();
        if rest.y > 10.0 {
            let (rr, resp) = ui.allocate_exact_size(rest, Sense::click());
            if let Some(f) = resp.dnd_release_payload::<PathBuf>() {
                act = Some(Do::Move((*f).clone(), root.clone(), None));
            } else if resp.dnd_hover_payload::<PathBuf>().is_some() {
                ui.painter().hline(rr.x_range(), rr.top() + 1.0, Stroke::new(2.0, p().kunyit));
            }
            ctx_menu(&resp, |ui| {
                if item(ui, ic::FILE_PLUS, "Request baru").clicked() {
                    act = Some(Do::NewReq(root.clone()));
                }
                if item(ui, ic::FOLDER_PLUS, "Folder baru").clicked() {
                    act = Some(Do::NewDir(root.clone()));
                }
                if item(ui, ic::PLAYER_PLAY, "Jalankan semua").clicked() {
                    act = Some(Do::Run(root.clone()));
                }
            });
        }
    });
    if let Some(a) = act {
        perform(app, a);
    }
}

fn perform(app: &mut App, a: Do) {
    match a {
        Do::Toggle(x) => {
            if !app.open.remove(&x) {
                app.open.insert(x);
            }
        }
        Do::Open(x) => app.open_path(&x),
        Do::Scope(x) => app.open_scope(&x),
        Do::NewReq(x) => app.new_request_form(x),
        Do::NewDir(x) => app.form = Some(Form::new("Folder baru", "", "Buat folder", vec![F::text("Nama", "", "Misalnya: Auth")], Act::NewFolder(x))),
        Do::Rename(x, n) => app.form = Some(Form::new("Ganti nama", "", "Ganti nama", vec![F::text("Nama", &n, "")], Act::Rename(x))),
        Do::Dup(x) => {
            let r = app.col.as_ref().map(|c| c.duplicate(&x));
            match r {
                Some(Ok(n)) => {
                    app.touch();
                    if n.is_file() {
                        app.open_path(&n);
                    }
                }
                Some(Err(e)) => app.toast(&e, true),
                None => {}
            }
        }
        Do::Del(x, n, folder) => {
            let note = if folder { "Folder dan semua request di dalamnya dihapus dari disk. Yang sudah pernah di-commit masih bisa dikembalikan lewat Git." } else { "File-nya dihapus dari disk. Bila sudah pernah di-commit, masih bisa dikembalikan lewat Git." };
            app.form = Some(Form::new(&format!("Hapus \"{n}\"?"), note, "Hapus", vec![], Act::Delete(x)).danger());
        }
        Do::Run(x) => app.start_runner(&x),
        Do::Move(from, dir, before) => {
            if before.as_ref() == Some(&from) {
                return;
            }
            match app.col.as_ref().map(|c| c.move_to(&from, &dir, before.as_deref())) {
                Some(Ok(to)) => app.moved(&from, &to),
                Some(Err(e)) => app.toast(&e, true),
                None => {}
            }
        }
        Do::Reveal(x) => {
            let d = if x.is_dir() { x } else { x.parent().map(Into::into).unwrap_or(x) };
            #[cfg(windows)]
            let _ = std::process::Command::new("explorer").arg(&d).spawn();
            #[cfg(not(windows))]
            crate::http::open_browser(&d.to_string_lossy());
        }
    }
}

fn row(ui: &mut Ui, r: &Row, h: f32, on: bool, dirty: bool, app: &App, act: &mut Option<Do>) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
    let pl = p();
    let inner = rect.shrink2(vec2(0.0, 1.0));
    let hov = resp.hovered() || resp.context_menu_opened();
    if on {
        ui.painter().rect_filled(inner, 8.0, pl.sheet);
        ui.painter().rect_filled(Rect::from_min_size(inner.left_top() + vec2(0.0, 7.0), vec2(3.0, inner.height() - 14.0)), 2.0, pl.kunyit);
    } else if hov {
        ui.painter().rect_filled(inner, 8.0, pl.sheet.gamma_multiply(0.7));
    }
    let y = rect.center().y;
    let mut x = rect.left() + 10.0 + r.depth as f32 * 15.0;
    for d in 0..r.depth {
        ui.painter().vline(rect.left() + 17.0 + d as f32 * 15.0, rect.y_range(), Stroke::new(1.0, pl.line.gamma_multiply(0.7)));
    }
    let ic_f = |s: f32| FontId::new(s, theme::icons());
    if let Some(open) = r.folder {
        ui.painter().text(pos2(x + 6.0, y), Align2::CENTER_CENTER, if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, ic_f(14.0), pl.faint);
        ui.painter().text(pos2(x + 23.0, y), Align2::CENTER_CENTER, if open { ic::FOLDER_OPEN } else { ic::FOLDER }, ic_f(16.0), pl.mute);
        x += 37.0;
    } else if r.broken.is_some() {
        ui.painter().text(pos2(x + 14.0, y), Align2::CENTER_CENTER, ic::ALERT_TRIANGLE, ic_f(16.0), pl.cabai);
        x += 37.0;
    } else {
        ui.painter().text(pos2(x + 31.0, y), Align2::RIGHT_CENTER, &r.method, FontId::new(10.5, FontFamily::Name("mono-bold".into())), if r.method == "GQL" { pl.manggis } else { theme::method_color(match r.method.as_str() { "DEL" => "DELETE", "PTCH" => "PATCH", m => m }) });
        x += 38.0;
    }
    // tanda perubahan Git
    let st = app.snap.files.iter().find(|f| {
        let q = app.snap.root.join(&f.path);
        if r.folder.is_some() { q.starts_with(&r.path) } else { q == r.path }
    });
    let right = rect.right() - 8.0;
    let mut end = right;
    if dirty {
        ui.painter().circle_filled(pos2(right - 5.0, y), 3.5, pl.kunyit);
        end -= 14.0;
    } else if let (Some(s), false) = (st, hov) {
        if r.folder.is_some() {
            ui.painter().circle_filled(pos2(right - 5.0, y), 2.5, pl.langit);
        } else {
            let (c, k) = if s.conflict { ("!", pl.cabai) } else if s.untracked() || s.x == 'A' { ("B", pl.pandan) } else { ("U", pl.langit) };
            ui.painter().text(pos2(right - 5.0, y), Align2::CENTER_CENTER, c, theme::strong(11.0), k);
        }
        end -= 16.0;
    }
    if hov {
        end = end.min(right - 26.0);
    }
    let mut j = text::LayoutJob::simple_singleline(r.name.clone(), theme::body(13.5), if on || r.folder.is_some() { pl.text } else { pl.text.gamma_multiply(0.88) });
    j.wrap = text::TextWrapping::truncate_at_width((end - x).max(20.0));
    let g = ui.painter().layout_job(j);
    ui.painter().galley(pos2(x, y - g.size().y / 2.0), g, pl.text);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, &r.name));

    let mut m = |ui: &mut Ui| {
        let f = r.folder.is_some();
        let dir = if f { r.path.clone() } else { r.parent.clone() };
        if f {
            for (i, l, a) in [
                (ic::FILE_PLUS, "Request baru di sini", Do::NewReq(dir.clone())),
                (ic::FOLDER_PLUS, "Folder baru di sini", Do::NewDir(dir.clone())),
                (ic::PLAYER_PLAY, "Jalankan semua di folder ini", Do::Run(r.path.clone())),
                (ic::ADJUSTMENTS_HORIZONTAL, "Setelan folder", Do::Scope(r.path.clone())),
            ] {
                if item(ui, i, l).clicked() {
                    *act = Some(a);
                }
            }
            sep(ui);
        }
        for (i, l, a) in [
            (ic::PENCIL, "Ganti nama", Do::Rename(r.path.clone(), r.name.clone())),
            (ic::COPY, "Duplikat", Do::Dup(r.path.clone())),
            (ic::EXTERNAL_LINK, "Buka lokasi file", Do::Reveal(r.path.clone())),
        ] {
            if item(ui, i, l).clicked() {
                *act = Some(a);
            }
        }
        sep(ui);
        if item_c(ui, ic::TRASH, "Hapus", "", p().cabai).clicked() {
            *act = Some(Do::Del(r.path.clone(), r.name.clone(), f));
        }
    };
    ctx_menu(&resp, &mut m);
    if hov {
        let br = Rect::from_center_size(pos2(right - 10.0, y), Vec2::splat(24.0));
        let more = ui.interact(br, resp.id.with("lagi"), Sense::click());
        if more.hovered() {
            ui.painter().rect_filled(br, 7.0, pl.raised);
        }
        ui.painter().text(br.center(), Align2::CENTER_CENTER, ic::DOTS, ic_f(16.0), pl.mute);
        menu(&more, &mut m);
        if more.clicked() {
            return;
        }
    }
    let resp = match &r.broken {
        Some(e) => resp.on_hover_text(format!("File ini tidak bisa dibaca\n{e}")),
        None => resp,
    };
    if resp.drag_started() {
        resp.dnd_set_drag_payload(r.path.clone());
    }
    if let Some(from) = resp.dnd_hover_payload::<PathBuf>().filter(|f| **f != r.path) {
        let into = r.folder.is_some() && !from.is_dir();
        if into {
            ui.painter().rect_stroke(inner, 8.0, Stroke::new(2.0, pl.kunyit), StrokeKind::Inside);
        } else {
            ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(2.0, pl.kunyit));
        }
        if ui.input(|i| i.pointer.any_released()) {
            *act = Some(if into || (from.is_dir() != r.folder.is_some()) {
                Do::Move((*from).clone(), if into { r.path.clone() } else { r.parent.clone() }, None)
            } else {
                Do::Move((*from).clone(), r.parent.clone(), Some(r.path.clone()))
            });
            egui::DragAndDrop::clear_payload(ui.ctx());
            return;
        }
    }
    if resp.clicked() {
        *act = Some(if r.folder.is_some() { Do::Toggle(r.path.clone()) } else { Do::Open(r.path.clone()) });
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(inner, 8.0, Stroke::new(1.5, pl.kunyit_text), StrokeKind::Inside);
    }
}

fn git_dock(app: &mut App, ui: &mut Ui) {
    let pl = p();
    let r = ui.max_rect();
    ui.painter().rect_filled(r, 14.0, pl.sheet);
    let mut c = ui.new_child(UiBuilder::new().max_rect(r.shrink(8.0)));
    let ui = &mut c;
    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
    if !app.snap.installed {
        ui.label(RichText::new("Git belum terpasang").font(theme::strong(13.0)));
        ui.label(RichText::new("Pasang dari git-scm.com untuk memakai fitur ini").color(pl.mute).size(12.0));
        return;
    }
    if !app.snap.repo {
        ui.label(RichText::new("  Belum dilacak Git").color(pl.mute).size(12.5));
        ui.horizontal(|ui| {
            if btn(ui, ic::GIT_BRANCH, "Siapkan Git", Look::Soft).clicked() {
                app.run_git("Siapkan Git", vec![v(&["init", "-b", "main"])]);
            }
        });
        return;
    }
    let s = app.snap.clone_head();
    ui.horizontal(|ui| {
        let w = ui.available_width() - 40.0;
        let name = if s.1 { format!("lepas di {}", app.snap.log.first().map(|c| c.hash[..7].to_string()).unwrap_or_default()) } else { s.0.clone() };
        let b = btn_trunc(ui, ic::GIT_BRANCH, &name, w).on_hover_text("Ganti branch");
        let mut sw = None;
        let mut new = false;
        menu(&b, |ui| {
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for b in app.snap.branches.iter().filter(|b| !b.remote) {
                    if item_c(ui, if b.current { ic::CHECK } else { "" }, &b.name, &b.track, p().text).clicked() && !b.current {
                        sw = Some(b.name.clone());
                    }
                }
            });
            sep(ui);
            new = item(ui, ic::PLUS, "Branch baru").clicked();
        });
        if let Some(n) = sw {
            app.run_git("Ganti branch", vec![v(&["switch", &n])]);
        }
        if new {
            let f = super::gitui::branch_form("");
            app.git_form(f);
        }
        let busy = app.git.busy > 0;
        let tip = if app.snap.remotes.is_empty() { "Publikasikan ke GitHub" } else { "Sinkronkan: pull lalu push" };
        let col = if app.snap.ahead + app.snap.behind > 0 { pl.kunyit_text } else { pl.mute };
        let r = icon_btn_c(ui, if app.snap.remotes.is_empty() { ic::CLOUD_UPLOAD } else { ic::REFRESH }, tip, col, 32.0);
        if busy {
            let t = ui.input(|i| i.time) as f32;
            ui.painter().add(Shape::line((0..16).map(|i| { let a = t * 5.0 + i as f32 * 0.16; r.rect.center() + vec2(a.cos(), a.sin()) * 14.0 }).collect(), Stroke::new(2.0, pl.kunyit)));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
        if r.clicked() && !busy {
            if app.snap.remotes.is_empty() {
                app.publish_form();
            } else {
                let mut c = vec![];
                if !app.snap.upstream.is_empty() {
                    c.push(v(&["pull"]));
                }
                c.extend(app.push_cmds());
                app.run_git("Sinkronkan", c);
            }
        }
    });
    let n = app.snap.files.len();
    let conf = app.snap.files.iter().filter(|f| f.conflict).count();
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    ui.painter().rect_filled(r, 9.0, if resp.hovered() || app.git_page { pl.sel } else { pl.raised });
    let (t, col) = if conf > 0 { (format!("{conf} konflik perlu dipilih"), pl.cabai) } else if n > 0 { (format!("{n} perubahan"), pl.text) } else { ("Semua sudah di-commit".into(), pl.mute) };
    ui.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, t, theme::strong(13.0), col);
    let mut x = r.right() - 11.0;
    for (n, i) in [(app.snap.ahead, ic::ARROW_UP), (app.snap.behind, ic::ARROW_DOWN)] {
        if n > 0 {
            let q = ui.painter().text(pos2(x, r.center().y), Align2::RIGHT_CENTER, n, theme::strong(12.5), pl.kunyit_text);
            let q = ui.painter().text(pos2(q.left() - 2.0, r.center().y), Align2::RIGHT_CENTER, i, FontId::new(14.0, theme::icons()), pl.kunyit_text);
            x = q.left() - 8.0;
        }
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Buka Git"));
    if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Buka Git (Ctrl G)").clicked() {
        app.cmd(Cmd::GitPage);
    }
}

fn btn_trunc(ui: &mut Ui, icon: &str, label: &str, w: f32) -> Response {
    let pl = p();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 9.0, pl.raised);
    }
    ui.painter().text(r.left_center() + vec2(18.0, 0.0), Align2::CENTER_CENTER, icon, FontId::new(16.0, theme::icons()), pl.mute);
    let mut j = text::LayoutJob::simple_singleline(label.into(), theme::strong(13.5), pl.text);
    j.wrap = text::TextWrapping::truncate_at_width(w - 58.0);
    let g = ui.painter().layout_job(j);
    let gw = g.size().x;
    ui.painter().galley(r.left_center() + vec2(33.0, -g.size().y / 2.0), g, pl.text);
    ui.painter().text(pos2(r.left() + 43.0 + gw, r.center().y), Align2::CENTER_CENTER, ic::CHEVRON_DOWN, FontId::new(14.0, theme::icons()), pl.mute);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn welcome(app: &mut App, ui: &mut Ui) {
    let pl = p();
    let full = ui.max_rect();
    // jejak melintas di latar, dari kiri bawah ke arah judul
    let n = 15;
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let x = full.left() + full.width() * (0.03 + 0.94 * t);
        let f = |t: f32| full.bottom() - 70.0 - (t * 2.6).sin().abs() * full.height() * 0.16;
        let d = ((f(t + 0.01) - f(t)) / (full.width() * 0.0094)).atan();
        let side = if i % 2 == 0 { -13.0 } else { 13.0 };
        theme::hoof(ui.painter(), pos2(x, f(t)) + vec2(-d.sin(), d.cos()) * side, 26.0, d, pl.kunyit.gamma_multiply(0.10 + 0.5 * t));
    }
    let mut go = None;
    let w = 760.0f32.min(full.width() - 80.0);
    let rect = Rect::from_min_size(pos2(full.center().x - w / 2.0, full.top() + (full.height() * 0.13).max(20.0)), vec2(w, full.height() * 0.7));
    let mut c = ui.new_child(UiBuilder::new().max_rect(rect));
    let ui = &mut c;
    ui.label(RichText::new("API client ringan untuk collection Bruno").font(FontId::new(38.0, theme::display())));
    ui.add_space(2.0);
    ui.label(RichText::new("Buka folder yang sudah ada, atau mulai dari yang kosong").color(pl.mute).size(15.0));
    ui.add_space(24.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (i, l, k, look) in [
            (ic::FOLDER_OPEN, "Buka collection", Cmd::OpenCol, Look::Primary),
            (ic::PLUS, "Buat baru", Cmd::NewCol, Look::Soft),
            (ic::GIT_FORK, "Clone dari GitHub", Cmd::Clone, Look::Soft),
            (ic::DOWNLOAD, "Impor JSON", Cmd::Import, Look::Soft),
        ] {
            if btn_h(ui, i, l, look, 40.0).clicked() {
                go = Some(Go::Cmd(k));
            }
        }
    });
    ui.add_space(40.0);
    if !app.cfg.recent.is_empty() {
        ui.label(RichText::new("Terakhir dibuka").font(theme::strong(13.0)).color(pl.mute));
        ui.add_space(2.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        for r in app.cfg.recent.iter().take(6) {
            let x = Path::new(r);
            let (rr, resp) = ui.allocate_exact_size(vec2(w.min(520.0), 38.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(rr.translate(vec2(-10.0, 0.0)), 10.0, pl.sheet);
            }
            let g = ui.painter().text(rr.left_center(), Align2::LEFT_CENTER, x.file_name().unwrap_or_default().to_string_lossy(), theme::strong(14.5), pl.text);
            ui.painter().text(pos2(g.right() + 12.0, rr.center().y), Align2::LEFT_CENTER, shorten(x.parent().unwrap_or(x)), theme::body(13.0), pl.faint);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                go = Some(Go::Col(x.into()));
            }
        }
    } else {
        ui.label(RichText::new("Bisa juga dengan menyeret folder collection ke jendela ini").color(pl.faint));
    }
    if let Some(g) = go {
        let c = ui.ctx().clone();
        app.go(g, &c);
    }
}
