//! Layar Git. Setiap tombol menampilkan perintah aslinya saat disorot, jadi sekaligus bisa dipelajari.
use super::app::App;
use super::forms::{v, Form, F};
use super::hl::Lang;
use super::icons as ic;
use super::theme::{self, p};
use super::w::*;
use crate::git::{self, parse_conflict, parse_diff, resolve, Commit, DLine, Diff, FileSt, Part, Ran, Snapshot, Task};
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum GTab {
    #[default]
    Changes,
    Log,
    Branch,
    Stash,
    Tag,
    Remote,
    Tools,
}
#[derive(Default)]
pub struct GitState {
    pub tab: GTab,
    sel: Option<(String, bool)>,
    diff: Option<Diff>,
    pub msg: String,
    pub amend: bool,
    log_sel: Option<String>,
    show: Option<Diff>,
    stash_sel: Option<String>,
    stash: Option<Diff>,
    pub history: Vec<Ran>,
    conflict: Option<(String, Vec<Part>)>,
    pub auto_fetch: bool,
    pub silent_fetch: bool,
    pub stale: bool,
    cmd: String,
    q: String,
}
impl GitState {
    pub fn on_snapshot(&mut self, s: &Snapshot) {
        self.stale = false;
        if let Some((f, staged)) = &self.sel {
            let k = s.files.iter().find(|x| &x.path == f);
            if k.is_none_or(|x| if *staged { !x.staged() } else { !x.unstaged() }) {
                self.sel = None;
                self.conflict = None;
            }
        }
        self.diff = None; // diminta ulang saat digambar
    }
    pub fn on_text(&mut self, k: String, t: String) {
        let d = Some(parse_diff(&t));
        match k.split_once(':') {
            Some(("diff", f)) if self.sel.as_ref().is_some_and(|s| format!("{}{}", s.1 as u8, s.0) == f) => self.diff = d,
            Some(("show", h)) if self.log_sel.as_deref() == Some(h) => self.show = d,
            Some(("stash", h)) if self.stash_sel.as_deref() == Some(h) => self.stash = d,
            _ => {}
        }
    }
}

/// Isian wajib yang masih kosong ditandai supaya form menolak dikirim.
fn must(s: &str) -> &str {
    if s.trim().is_empty() { "\u{0}" } else { s.trim() }
}
fn act(app: &mut App, r: Response, title: &str, c: Vec<Vec<String>>) {
    let tip = c.iter().map(|a| git::show_cmd(a)).collect::<Vec<_>>().join("\n");
    if r.on_hover_text(RichText::new(tip).font(theme::mono(12.0))).clicked() {
        app.run_git(title, c);
    }
}

pub fn branch_form(from: &str) -> Form {
    Form::git("Branch baru", "", "Buat branch", vec![F::text("Nama", "", "fitur/login"), F::text("Mulai dari", from, "Branch, tag, atau commit. Kosong berarti posisi sekarang"), F::check("Langsung pindah ke branch ini", true)], |x| {
        let mut c = if x[2].is_empty() { v(&["branch", must(&x[0])]) } else { v(&["switch", "-c", must(&x[0])]) };
        if !x[1].trim().is_empty() {
            c.push(x[1].trim().into());
        }
        vec![c]
    })
}

pub fn diverged_form(s: &Snapshot) -> Form {
    Form::git(
        "Riwayat bercabang",
        &format!("Kamu punya {} commit baru, dan di remote ada {} commit baru. Pilih cara menyatukannya.", s.ahead, s.behind),
        "Pull",
        vec![F::choice("Cara", "--no-rebase", &[("--no-rebase", "Merge: gabungkan, riwayat keduanya tetap terlihat"), ("--rebase", "Rebase: commit-mu disusun ulang di atas versi remote")]), F::check("Ingat pilihan ini untuk repository ini", false)],
        |x| {
            let mut c = vec![];
            if !x[1].is_empty() {
                c.push(v(&["config", "--local", "pull.rebase", if x[0] == "--rebase" { "true" } else { "false" }]));
            }
            c.push(v(&["pull", &x[0]]));
            c
        },
    )
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if !app.snap.installed {
        return empty(ui, "Git belum terpasang", "Pasang Git dari git-scm.com, lalu buka ulang Kancil.");
    }
    if !app.snap.repo {
        empty(ui, "Collection ini belum dilacak Git", if app.snap.error.is_empty() { "Siapkan Git untuk menyimpan riwayat dan mengirimnya ke GitHub." } else { &app.snap.error });
        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            let b = btn(ui, ic::GIT_BRANCH, "Siapkan Git", Look::Primary);
            act(app, b, "Siapkan Git", vec![v(&["init", "-b", "main"])]);
        });
        return;
    }
    // kepala: tab dan sinkronisasi
    let line = ui.available_rect_before_wrap();
    ui.horizontal(|ui| {
        let n = app.snap.files.len();
        let loc = app.snap.branches.iter().filter(|b| !b.remote).count();
        let mut t = app.gs.tab;
        tabs(ui, &mut t, &[(GTab::Changes, "Perubahan", n), (GTab::Log, "Riwayat", 0), (GTab::Branch, "Branch", loc), (GTab::Stash, "Stash", app.snap.stashes.len()), (GTab::Tag, "Tag", app.snap.tags.len()), (GTab::Remote, "Remote", app.snap.remotes.len()), (GTab::Tools, "Perintah", 0)]);
        app.gs.tab = t;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if app.snap.remotes.is_empty() {
                if btn(ui, ic::BRAND_GITHUB, "Publikasikan", Look::Primary).clicked() {
                    app.publish_form();
                }
                return;
            }
            let m = icon_btn_c(ui, ic::DOTS_VERTICAL, "Pilihan pull dan push", p().mute, 32.0);
            let up = app.snap.upstream.clone();
            menu(&m, |ui| {
                for (i, l, c) in [
                    (ic::ARROW_DOWN, "Pull dengan merge", v(&["pull", "--no-rebase"])),
                    (ic::ARROW_DOWN, "Pull dengan rebase", v(&["pull", "--rebase"])),
                    (ic::ARROW_DOWN, "Pull hanya bila fast-forward", v(&["pull", "--ff-only"])),
                    (ic::TAG, "Push semua tag", v(&["push", "--tags"])),
                ] {
                    let r = item(ui, i, l);
                    act(app, r, l, vec![c]);
                }
                sep(ui);
                if item_c(ui, ic::ALERT_TRIANGLE, "Push paksa", "", p().cabai).clicked() {
                    app.git_form(Form::git("Push paksa", &format!("Riwayat di {} akan diganti dengan versi lokalmu. Kancil memakai --force-with-lease, jadi push ditolak bila ada commit orang lain yang belum kamu ambil.", if up.is_empty() { "remote" } else { &up }), "Push paksa", vec![], |_| vec![v(&["push", "--force-with-lease"])]).danger());
                }
            });
            let (a, b) = (app.snap.ahead, app.snap.behind);
            let need = a > 0 || app.snap.upstream.is_empty();
            let r = btn(ui, ic::ARROW_UP, &if a > 0 { format!("Push {a}") } else { "Push".into() }, if need && !app.snap.unborn { Look::Primary } else { Look::Soft });
            if r.on_hover_text(RichText::new(git::show_cmd(&app.push_cmds()[0])).font(theme::mono(12.0))).clicked() {
                app.git_push();
            }
            let r = btn(ui, ic::ARROW_DOWN, &if b > 0 { format!("Pull {b}") } else { "Pull".into() }, if b > 0 { Look::Primary } else { Look::Soft });
            act(app, r, "Pull", vec![v(&["pull"])]);
            let r = icon_btn_c(ui, ic::REFRESH, "", p().mute, 32.0);
            act(app, r, "Fetch", vec![v(&["fetch", "--all", "--prune"])]);
        });
    });
    ui.painter().hline(line.x_range(), ui.cursor().top() - 4.0, Stroke::new(1.0, p().line));
    ui.add_space(6.0);
    if !app.snap.state.is_empty() {
        state_bar(app, ui);
    }
    match app.gs.tab {
        GTab::Changes => changes(app, ui),
        GTab::Log => log(app, ui),
        GTab::Branch => branches(app, ui),
        GTab::Stash => stash(app, ui),
        GTab::Tag => tag_page(app, ui),
        GTab::Remote => remotes(app, ui),
        GTab::Tools => tools(app, ui),
    }
}

fn state_bar(app: &mut App, ui: &mut Ui) {
    let s = app.snap.state;
    let conf = app.snap.files.iter().filter(|f| f.conflict).count();
    Frame::new().fill(p().kunyit.gamma_multiply(0.15)).corner_radius(12).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(ic::GIT_MERGE).font(FontId::new(16.0, theme::icons())).color(p().kunyit_text));
            ui.label(RichText::new(match s { "merge" => "Merge belum selesai", "rebase" => "Rebase belum selesai", "cherry-pick" => "Cherry-pick belum selesai", "revert" => "Revert belum selesai", _ => "Bisect sedang berjalan" }).font(theme::strong(13.5)));
            ui.label(RichText::new(if s == "bisect" { "Uji commit ini, lalu tandai.".into() } else if conf > 0 { format!("{conf} file konflik perlu dipilih dulu.") } else { "Semua konflik sudah beres, tinggal dilanjutkan.".to_string() }).color(p().mute));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if s == "bisect" {
                    for (l, c, k) in [("Akhiri", "reset", Look::Danger), ("Rusak", "bad", Look::Soft), ("Bagus", "good", Look::Soft)] {
                        let r = btn(ui, "", l, k);
                        act(app, r, "Bisect", vec![v(&["bisect", c])]);
                    }
                    return;
                }
                let r = btn(ui, "", "Batalkan", Look::Danger);
                act(app, r, "Batalkan", vec![v(&[s, "--abort"])]);
                if s == "rebase" {
                    let r = btn(ui, "", "Lewati commit ini", Look::Soft);
                    act(app, r, "Lewati", vec![v(&["rebase", "--skip"])]);
                }
                if conf == 0 {
                    let r = btn(ui, ic::CHECK, "Lanjutkan", Look::Primary);
                    act(app, r, "Lanjutkan", vec![v(&[s, "--continue"])]);
                }
            });
        });
    });
    ui.add_space(8.0);
}

/// Dua kolom dengan garis pemisah.
fn split(ui: &mut Ui, w: f32) -> (Ui, Ui) {
    let r = ui.available_rect_before_wrap();
    let w = w.min(r.width() * 0.5);
    ui.painter().vline(r.left() + w + 12.0, r.y_range(), Stroke::new(1.0, p().line));
    let a = ui.new_child(UiBuilder::new().id_salt("a").max_rect(Rect::from_min_size(r.min, vec2(w, r.height()))));
    let b = ui.new_child(UiBuilder::new().id_salt("b").max_rect(Rect::from_min_max(pos2(r.left() + w + 24.0, r.top()), r.max)));
    (a, b)
}

// ---------- perubahan ----------

fn kind(f: &FileSt, staged: bool) -> (&'static str, Color32) {
    let c = if f.conflict { '!' } else if staged { f.x } else if f.untracked() { '?' } else { f.y };
    match c {
        '!' => ("konflik", p().cabai),
        'A' | '?' => ("baru", p().pandan),
        'D' => ("dihapus", p().cabai),
        'R' | 'C' => ("pindah", p().manggis),
        _ => ("diubah", p().langit),
    }
}

fn changes(app: &mut App, ui: &mut Ui) {
    let (mut l, mut r) = split(ui, 330.0);
    let ui = &mut l;
    let box_h = 176.0;
    let full = ui.max_rect();
    let mut top = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(full.min, pos2(full.right(), full.bottom() - box_h - 8.0))));
    let files = app.snap.files.clone();
    let staged: Vec<&FileSt> = files.iter().filter(|f| f.staged()).collect();
    let un: Vec<&FileSt> = files.iter().filter(|f| f.unstaged()).collect();
    ScrollArea::vertical().id_salt("berkas").auto_shrink(false).show(&mut top, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if files.is_empty() {
            empty(ui, "Tidak ada perubahan", "Semua sudah tersimpan di riwayat.");
        }
        if !staged.is_empty() {
            ui.horizontal(|ui| {
                ui.set_height(30.0);
                ui.label(RichText::new(format!("Siap di-commit  {}", staged.len())).font(theme::strong(13.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let r = icon_btn(ui, ic::MINUS, "");
                    act(app, r, "Batal siapkan", vec![if app.snap.unborn { v(&["rm", "--cached", "-r", "-q", "."]) } else { v(&["restore", "--staged", ":/"]) }]);
                });
            });
            for f in &staged {
                file_row(app, ui, f, true);
            }
            ui.add_space(10.0);
        }
        if !un.is_empty() {
            ui.horizontal(|ui| {
                ui.set_height(30.0);
                ui.label(RichText::new(format!("Perubahan  {}", un.len())).font(theme::strong(13.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let r = icon_btn(ui, ic::PLUS, "");
                    act(app, r, "Siapkan semua", vec![v(&["add", "-A"])]);
                    if icon_btn(ui, ic::ROTATE, "Buang semua perubahan").clicked() {
                        app.git_form(Form::git("Buang semua perubahan?", "File yang belum di-commit kembali ke versi terakhir. Ini tidak bisa dibatalkan.", "Buang perubahan", vec![F::check("Hapus juga file baru yang belum dilacak", false)], |x| {
                            let mut c = vec![v(&["restore", ":/"])];
                            if !x[0].is_empty() {
                                c.push(v(&["clean", "-fd", ":/"]));
                            }
                            c
                        }).danger());
                    }
                });
            });
            for f in &un {
                file_row(app, ui, f, false);
            }
        }
    });
    commit_box(app, ui, Rect::from_min_max(pos2(full.left(), full.bottom() - box_h), full.max), staged.len(), un.len());

    if app.gs.sel.is_none() {
        app.gs.sel = un.first().map(|f| (f.path.clone(), false)).or(staged.first().map(|f| (f.path.clone(), true)));
        app.gs.diff = None;
    }
    let Some((path, st)) = app.gs.sel.clone() else {
        if !app.snap.unborn && files.is_empty() {
            last_commit(app, &mut r);
        }
        return;
    };
    let Some(f) = files.iter().find(|f| f.path == path).cloned() else { return };
    if f.conflict {
        return conflict(app, &mut r, &f);
    }
    if app.gs.diff.is_none() {
        let key = format!("diff:{}{}", st as u8, path);
        let args = if f.untracked() { v(&["diff", "--no-index", "--", "/dev/null", &path]) } else if st { v(&["diff", "--cached", "-M", "--", &path]) } else { v(&["diff", "--", &path]) };
        app.gs.diff = Some(Diff { header: "\u{0}".into(), ..Default::default() });
        let dir = app.git_dir();
        app.git.task(Task::Text { dir, key, args });
    }
    r.horizontal(|ui| {
        let (n, c) = kind(&f, st);
        ui.add(Label::new(RichText::new(&path).font(theme::mono(13.0))).truncate());
        ui.label(RichText::new(n).color(c).size(12.5));
    });
    r.add_space(4.0);
    let d = app.gs.diff.take().unwrap_or_default();
    let mut todo: Option<(usize, u8)> = None;
    if d.header != "\u{0}" {
        let h = if f.untracked() || app.snap.unborn { 0 } else if st { 2 } else { 1 };
        diff_ui(&mut r, &d, h, &mut todo);
    }
    if let Some((i, k)) = todo {
        let patch = format!("{}{}", d.header, d.hunks[i]);
        let (t, a) = match k {
            0 => ("Siapkan bagian", v(&["apply", "--cached", "--recount", "-"])),
            1 => ("Batal siapkan bagian", v(&["apply", "--cached", "-R", "--recount", "-"])),
            _ => ("Buang bagian", v(&["apply", "-R", "--recount", "-"])),
        };
        app.run_git_in(t, vec![a], Some(patch));
    }
    if app.gs.diff.is_none() {
        app.gs.diff = Some(d);
    }
}

fn last_commit(app: &App, ui: &mut Ui) {
    if let Some(c) = app.snap.log.iter().find(|c| c.refs.iter().any(|r| r.starts_with("HEAD"))) {
        ui.add_space(ui.available_height() * 0.28);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Commit terakhir").color(p().mute));
            ui.label(RichText::new(&c.subject).font(FontId::new(18.0, theme::display())));
            ui.label(RichText::new(format!("{}, {}", c.author, ago(c.time))).color(p().mute));
        });
    }
}

fn file_row(app: &mut App, ui: &mut Ui, f: &FileSt, staged: bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    let on = app.gs.sel.as_ref().is_some_and(|s| s.0 == f.path && s.1 == staged);
    let hov = resp.hovered() || resp.contains_pointer();
    if on || hov {
        ui.painter().rect_filled(r.shrink2(vec2(0.0, 1.0)), 8.0, if on { p().raised } else { p().raised.gamma_multiply(0.5) });
    }
    let mut c = ui.new_child(UiBuilder::new().id_salt((&f.path, staged)).max_rect(r.shrink2(vec2(6.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
    c.spacing_mut().item_spacing.x = 7.0;
    let mut s = staged;
    if !f.conflict {
        let k = check(&mut c, &mut s, "");
        let a = if staged { if app.snap.unborn { v(&["rm", "--cached", "-q", "--", &f.path]) } else { v(&["restore", "--staged", "--", &f.path]) } } else { v(&["add", "--", &f.path]) };
        act(app, k, if staged { "Batal siapkan" } else { "Siapkan" }, vec![a]);
    } else {
        c.label(RichText::new(ic::ALERT_TRIANGLE).font(FontId::new(16.0, theme::icons())).color(p().cabai));
    }
    let (_, col) = kind(f, staged);
    let (dir, name) = f.path.rsplit_once('/').map(|x| (x.0, x.1)).unwrap_or(("", &f.path));
    let del = (staged && f.x == 'D') || (!staged && f.y == 'D');
    let w = c.available_width() - if hov && !staged { 28.0 } else { 0.0 };
    let mut j = text::LayoutJob::default();
    let mut nf = TextFormat::simple(theme::body(13.5), col);
    if del {
        nf.strikethrough = Stroke::new(1.0, col);
    }
    j.append(name, 0.0, nf);
    j.append(dir, 8.0, TextFormat::simple(theme::body(12.0), p().faint));
    j.wrap = text::TextWrapping::truncate_at_width(w);
    let g = c.painter().layout_job(j);
    let at = pos2(c.cursor().left(), r.center().y - g.size().y / 2.0);
    c.painter().galley(at, g, p().text);
    if hov && !staged && !f.conflict {
        let b = ui.interact(Rect::from_center_size(r.right_center() - vec2(18.0, 0.0), Vec2::splat(24.0)), ui.scope_id().with(("buang", &f.path)), Sense::click()).on_hover_text("Buang perubahan di file ini").on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().text(b.rect.center(), Align2::CENTER_CENTER, ic::ROTATE, FontId::new(16.0, theme::icons()), if b.hovered() { p().cabai } else { p().mute });
        if b.clicked() {
            discard(app, f);
        }
    }
    if resp.clicked() {
        app.gs.sel = Some((f.path.clone(), staged));
        app.gs.diff = None;
        app.gs.conflict = None;
    }
    ctx_menu(&resp, |ui| {
        if !staged && item_c(ui, ic::ROTATE, "Buang perubahan", "", p().cabai).clicked() {
            discard(app, f);
        }
        if f.untracked() && item(ui, ic::EYE_OFF, "Abaikan file ini (.gitignore)").clicked() {
            let g = app.git_dir().join(".gitignore");
            let mut t = std::fs::read_to_string(&g).unwrap_or_default();
            if !t.is_empty() && !t.ends_with('\n') {
                t.push('\n');
            }
            t += &format!("/{}\n", f.path);
            if let Err(e) = crate::collection::write(&g, &t) {
                app.toast(&e, true);
            }
            app.touch();
        }
        if !f.untracked() {
            let r = item(ui, ic::MINUS, "Berhenti melacak file ini");
            act(app, r, "Berhenti melacak", vec![v(&["rm", "--cached", "--", &f.path])]);
            let r = item(ui, ic::HISTORY, "Riwayat file");
            if r.clicked() {
                let c = vec![v(&["log", "--oneline", "--follow", "-n", "50", "--", &f.path])];
                app.gs.tab = GTab::Tools;
                app.run_git("Riwayat file", c);
            }
        }
        if item(ui, ic::COPY, "Salin path").clicked() {
            ui.ctx().copy_text(f.path.clone());
        }
    });
}
fn discard(app: &mut App, f: &FileSt) {
    let (p1, u) = (f.path.clone(), f.untracked());
    app.git_form(Form::git("Buang perubahan?", &format!("{} {}", f.path, if u { "belum pernah di-commit, jadi file ini akan hilang." } else { "kembali ke versi terakhir yang disiapkan atau di-commit." }), "Buang", vec![], move |_| vec![if u { v(&["clean", "-f", "--", &p1]) } else { v(&["restore", "--", &p1]) }]).danger());
}

fn commit_box(app: &mut App, ui: &mut Ui, r: Rect, staged: usize, un: usize) {
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, p().line));
    let mut c = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(r.min + vec2(0.0, 10.0), r.max)));
    let ui = &mut c;
    if app.snap.user.is_empty() || app.snap.email.is_empty() {
        ui.label(RichText::new("Git perlu tahu namamu dulu").font(theme::strong(13.5)));
        ui.label(RichText::new("Nama dan email tercatat di setiap commit").color(p().mute).size(12.5));
        if btn(ui, ic::USER, "Isi nama dan email", Look::Primary).clicked() {
            app.git_form(identity(&app.snap));
        }
        return;
    }
    let w = ui.available_width();
    ui.allocate_ui(vec2(w, 78.0), |ui| {
        ui.set_height(78.0);
        let mut m = std::mem::take(&mut app.gs.msg);
        let id = Id::unique("pesan");
        let r = ui.available_rect_before_wrap();
        let focus = ui.memory(|m| m.has_focus(id));
        ui.painter().rect(r, 10.0, p().well, Stroke::new(if focus { 1.5 } else { 1.0 }, if focus { p().kunyit_text } else { p().line }), StrokeKind::Inside);
        let mut c = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(11.0, 8.0))));
        ScrollArea::vertical().auto_shrink(false).show(&mut c, |ui| {
            ui.add(TextEdit::multiline(&mut m).id(id).frame(Frame::NONE).margin(Margin::ZERO).desired_width(f32::INFINITY).desired_rows(3).hint_text(RichText::new("Apa yang berubah?").color(p().faint)));
        });
        app.gs.msg = m;
    });
    let was = app.gs.amend;
    if !app.snap.unborn {
        check(ui, &mut app.gs.amend, "Perbaiki commit terakhir").on_hover_text(RichText::new("git commit --amend").font(theme::mono(12.0)));
        if app.gs.amend && !was && app.gs.msg.trim().is_empty() {
            app.gs.msg = app.snap.log.first().map(|c| c.subject.clone()).unwrap_or_default();
        }
    } else {
        ui.add_space(4.0);
    }
    let all = staged == 0 && un > 0;
    let conf = app.snap.files.iter().any(|f| f.conflict);
    let can = (staged + un > 0 || app.gs.amend) && !app.gs.msg.trim().is_empty() && !conf;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let mut cmds = vec![];
        if all {
            cmds.push(v(&["add", "-A"]));
        }
        let mut c = v(&["commit", "-m", app.gs.msg.trim()]);
        if app.gs.amend {
            c.insert(1, "--amend".into());
        }
        cmds.push(c);
        // .env di tempat selain yang diabaikan hampir selalu tidak disengaja
        let env = app.snap.files.iter().any(|f| (all || f.staged()) && f.path.rsplit('/').next().is_some_and(|n| n == ".env" || n.starts_with(".env.")));
        let go = |app: &mut App, push: bool, cmds: Vec<Vec<String>>| {
            let mut c = cmds;
            if push {
                c.extend(app.push_cmds());
            }
            if env {
                app.git_form(Form::git("File .env ikut di-commit?", "File itu biasanya berisi password atau token. Setelah di-push, isinya terlihat oleh siapa pun yang punya akses.", "Tetap commit", vec![], move |_| c.clone()).danger());
            } else {
                app.run_git(if push { "Commit dan push" } else { "Commit" }, c);
            }
        };
        ui.add_enabled_ui(can, |ui| {
            let r = btn(ui, ic::CHECK, if all { "Commit semua" } else { "Commit" }, Look::Primary).on_hover_text(RichText::new(cmds.iter().map(|c| git::show_cmd(c)).collect::<Vec<_>>().join("\n")).font(theme::mono(12.0)));
            if r.clicked() || (can && ui.memory(|m| m.has_focus(Id::unique("pesan"))) && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))) {
                go(app, false, cmds.clone());
            }
            if !app.snap.remotes.is_empty() && btn(ui, ic::ARROW_UP, "Commit dan push", Look::Soft).clicked() {
                go(app, true, cmds);
            }
        });
    });
}
fn identity(s: &Snapshot) -> Form {
    Form::git("Nama dan email Git", "Dipakai sebagai penulis setiap commit.", "Simpan", vec![F::text("Nama", &s.user, "Budi Santoso"), F::text("Email", &s.email, "budi@example.com"), F::check("Pakai untuk semua repository di komputer ini", true)], |x| {
        let g = if x[2].is_empty() { "--local" } else { "--global" };
        vec![v(&["config", g, "user.name", must(&x[0])]), v(&["config", g, "user.email", must(&x[1])])]
    })
}

/// `mode`: 0 baca saja, 1 bisa disiapkan per bagian, 2 bisa dibatalkan per bagian
fn diff_ui(ui: &mut Ui, d: &Diff, mode: u8, todo: &mut Option<(usize, u8)>) {
    let pl = p();
    let r = ui.available_rect_before_wrap();
    ui.painter().rect_filled(r, 10.0, pl.well);
    if d.lines.is_empty() {
        return empty(ui, "Tidak ada isi untuk ditampilkan", "File kosong, atau hanya izin file yang berubah.");
    }
    let mut c = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(0.0, 6.0))));
    c.spacing_mut().item_spacing.y = 0.0;
    let h = 21.0;
    let off = (mode > 0 && matches!(d.lines[0], DLine::File(_))) as usize;
    ScrollArea::both().id_salt("diff").auto_shrink(false).show_rows(&mut c, h, d.lines.len() - off, |ui, range| {
        for i in range.start + off..range.end + off {
            let w = ui.available_width().max(r.width());
            let (rr, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            let t = rr.left() + 92.0;
            let num = |a: Option<u32>, b: Option<u32>| {
                for (n, x) in [(a, 40.0), (b, 78.0)] {
                    if let Some(n) = n {
                        ui.painter().text(pos2(rr.left() + x, rr.center().y), Align2::RIGHT_CENTER, n, theme::mono(11.5), pl.faint.gamma_multiply(0.8));
                    }
                }
            };
            let line = |s: &str, sign: &str, col: Color32| {
                let s: String = s.chars().take(2000).collect();
                ui.painter().text(pos2(t - 8.0, rr.center().y), Align2::CENTER_CENTER, sign, theme::mono(13.0), col);
                let g = super::hl::plain_job(&s, Lang::Plain, 13.0);
                let g = ui.fonts_mut(|f| f.layout_job(g));
                ui.painter().galley_with_override_text_color(pos2(t + 4.0, rr.center().y - g.size().y / 2.0), g, if col == pl.faint { pl.mute } else { pl.text });
            };
            match &d.lines[i] {
                DLine::Add(n, s) => {
                    ui.painter().rect_filled(rr, 0.0, pl.pandan.gamma_multiply(if pl.dark { 0.14 } else { 0.13 }));
                    num(None, Some(*n));
                    line(s, "+", pl.pandan);
                }
                DLine::Del(n, s) => {
                    ui.painter().rect_filled(rr, 0.0, pl.cabai.gamma_multiply(if pl.dark { 0.15 } else { 0.11 }));
                    num(Some(*n), None);
                    line(s, "-", pl.cabai);
                }
                DLine::Ctx(a, b, s) => {
                    num(Some(*a), Some(*b));
                    line(s, "", pl.faint);
                }
                DLine::File(f) => {
                    if mode == 0 {
                        ui.painter().rect_filled(rr, 0.0, pl.raised);
                        ui.painter().text(rr.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, f, theme::strong(12.5), pl.text);
                    }
                }
                DLine::Note(s) => {
                    ui.painter().text(pos2(t + 4.0, rr.center().y), Align2::LEFT_CENTER, s, theme::body(12.0), pl.faint);
                }
                DLine::Hunk(s, k) => {
                    let lab = s.split("@@").nth(2).unwrap_or("").trim();
                    let head = s.split("@@").nth(1).unwrap_or("").trim();
                    ui.painter().rect_filled(rr, 0.0, pl.langit.gamma_multiply(0.09));
                    ui.painter().text(rr.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, format!("{head}  {lab}"), theme::mono(11.5), pl.mute);
                    if mode > 0 {
                        let vis = ui.clip_rect();
                        let mut x = vis.right() - 12.0;
                        let opts: &[(&str, u8)] = if mode == 1 { &[("Buang", 2), ("Siapkan bagian ini", 0)] } else { &[("Batal siapkan", 1)] };
                        for (l, a) in opts {
                            let g = text(ui, l, theme::strong(12.0), if *a == 2 { pl.cabai } else { pl.kunyit_text });
                            let b = Rect::from_min_max(pos2(x - g.size().x, rr.top()), pos2(x, rr.bottom()));
                            let resp = ui.interact(b.expand2(vec2(5.0, 0.0)), ui.scope_id().with(("hunk", k, a)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                            if resp.hovered() {
                                ui.painter().rect_filled(b.expand2(vec2(5.0, 0.0)), 5.0, pl.raised);
                            }
                            ui.painter().galley(pos2(b.left(), rr.center().y - g.size().y / 2.0), g, pl.text);
                            if resp.clicked() {
                                *todo = Some((*k, *a));
                            }
                            x = b.left() - 18.0;
                        }
                    }
                }
            }
        }
    });
}

fn conflict(app: &mut App, ui: &mut Ui, f: &FileSt) {
    let full = app.git_dir().join(&f.path);
    if app.gs.conflict.as_ref().is_none_or(|c| c.0 != f.path) {
        let t = std::fs::read_to_string(&full).unwrap_or_default();
        app.gs.conflict = Some((f.path.clone(), parse_conflict(&t)));
    }
    let mut parts = app.gs.conflict.take().unwrap().1;
    ui.horizontal(|ui| {
        ui.add(Label::new(RichText::new(&f.path).font(theme::mono(13.0))).truncate());
    });
    let n = parts.iter().filter(|x| matches!(x, Part::Conflict { .. })).count();
    let left = parts.iter().filter(|x| matches!(x, Part::Conflict { pick: None, .. })).count();
    if n == 0 {
        ui.label(RichText::new("Satu sisi menghapus file ini, atau penandanya sudah dibereskan di editor lain. Pilih versi yang dipakai.").color(p().mute));
    } else {
        ui.label(RichText::new(if left > 0 { format!("{left} dari {n} bagian belum dipilih. Klik versi yang mau dipakai.") } else { "Semua bagian sudah dipilih.".into() }).color(p().mute));
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if n > 0 {
            ui.add_enabled_ui(left == 0, |ui| {
                if btn(ui, ic::CHECK, "Tandai selesai", Look::Primary).clicked() {
                    if let Some(t) = resolve(&parts) {
                        match crate::collection::write(&full, &t) {
                            Ok(()) => app.run_git("Selesaikan konflik", vec![v(&["add", "--", &f.path])]),
                            Err(e) => app.toast(&e, true),
                        }
                    }
                }
            });
        }
        let r = btn(ui, "", "Seluruh file versi A", Look::Soft);
        act(app, r, "Pakai versi A", vec![v(&["checkout", "--ours", "--", &f.path]), v(&["add", "--", &f.path])]);
        let r = btn(ui, "", "Seluruh file versi B", Look::Soft);
        act(app, r, "Pakai versi B", vec![v(&["checkout", "--theirs", "--", &f.path]), v(&["add", "--", &f.path])]);
        if n == 0 {
            let r = btn(ui, "", "Pakai yang ada di disk", Look::Soft);
            act(app, r, "Selesaikan konflik", vec![v(&["add", "--", &f.path])]);
            let r = btn(ui, "", "Hapus file", Look::Danger);
            act(app, r, "Selesaikan konflik", vec![v(&["rm", "--", &f.path])]);
        }
    });
    ui.add_space(6.0);
    ScrollArea::vertical().id_salt("konflik").auto_shrink(false).show(ui, |ui| {
        for (i, x) in parts.iter_mut().enumerate() {
            match x {
                Part::Same(s) => {
                    let l: Vec<&str> = s.lines().collect();
                    let t = if l.len() > 6 { format!("{}\n...\n{}", l[..3].join("\n"), l[l.len() - 3..].join("\n")) } else { l.join("\n") };
                    ui.add(Label::new(RichText::new(t).font(theme::mono(12.5)).color(p().faint)).wrap());
                }
                Part::Conflict { ours, theirs, a, b, pick } => {
                    let w = (ui.available_width() - 8.0) / 2.0;
                    ui.horizontal_top(|ui| {
                        for (k, t, who, l) in [(0u8, &*ours, &*a, "A"), (1, &*theirs, &*b, "B")] {
                            let on = *pick == Some(k) || *pick == Some(2);
                            let r = Frame::new().fill(if on { p().pandan.gamma_multiply(0.14) } else { p().well }).stroke(Stroke::new(if on { 1.5 } else { 1.0 }, if on { p().pandan } else { p().line })).corner_radius(10).inner_margin(Margin::same(10)).show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width((w - 22.0).max(10.0));
                                    let who = if who == "HEAD" { "punyamu" } else if who.len() == 40 && who.bytes().all(|b| b.is_ascii_hexdigit()) { "dari remote" } else { who };
                                    ui.add(Label::new(RichText::new(format!("{l}  {who}")).font(theme::strong(12.5)).color(if on { p().pandan } else { p().mute })).truncate());
                                    ui.add(Label::new(RichText::new(if t.is_empty() { "(dihapus)" } else { t.trim_end() }).font(theme::mono(12.5))).wrap());
                                });
                            });
                            if ui.interact(r.response.rect, ui.scope_id().with(("pilih", i, k)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                *pick = Some(k);
                            }
                        }
                    });
                    if btn_h(ui, "", "Pakai keduanya, A lalu B", if *pick == Some(2) { Look::Soft } else { Look::Ghost }, 26.0).clicked() {
                        *pick = Some(2);
                    }
                    ui.add_space(4.0);
                }
            }
        }
    });
    app.gs.conflict = Some((f.path.clone(), parts));
}

// ---------- riwayat ----------

fn lane_color(i: usize) -> Color32 {
    let p = p();
    [p.kunyit, p.langit, p.pandan, p.manggis, p.cabai][i % 5]
}

fn log(app: &mut App, ui: &mut Ui) {
    if app.snap.log.is_empty() {
        return empty(ui, "Belum ada commit", "Buat commit pertama di tab Perubahan.");
    }
    let has = app.gs.log_sel.is_some();
    let full = ui.available_width();
    let (mut l, mut r) = if has { split(ui, (full * 0.46).max(380.0)) } else { (ui.new_child(UiBuilder::new().max_rect(ui.available_rect_before_wrap())), ui.new_child(UiBuilder::new().id_salt("x").max_rect(Rect::from_min_size(ui.max_rect().max, Vec2::ZERO)))) };
    let ui = &mut l;
    let w0 = ui.available_width();
    let mut q = std::mem::take(&mut app.gs.q);
    field(ui, Id::unique("cari-log"), &mut q, w0.min(360.0), Field { hint: "Cari pesan, penulis, atau hash", ..Default::default() });
    app.gs.q = q;
    ui.add_space(4.0);
    let ql = app.gs.q.trim().to_lowercase();
    let rows: Vec<usize> = app.snap.log.iter().enumerate().filter(|(_, c)| ql.is_empty() || c.subject.to_lowercase().contains(&ql) || c.author.to_lowercase().contains(&ql) || c.hash.starts_with(&ql)).map(|x| x.0).collect();
    let lanes = if ql.is_empty() { app.snap.log.iter().map(|c| c.links.iter().map(|l| l.0.max(l.1)).max().unwrap_or(0).max(c.lane)).max().unwrap_or(0).min(9) + 1 } else { 1 };
    let h = 34.0;
    let mut clicked = None;
    let mut form = None;
    let mut run: Option<(&str, Vec<Vec<String>>)> = None;
    let head = app.snap.branch.clone();
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical().id_salt("log").auto_shrink(false).show_rows(ui, h, rows.len(), |ui, range| {
        for i in range {
            let c: &Commit = &app.snap.log[rows[i]];
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
            let on = app.gs.log_sel.as_deref() == Some(&c.hash);
            if on || resp.hovered() || resp.context_menu_opened() {
                ui.painter().rect_filled(r.shrink2(vec2(0.0, 1.0)), 9.0, if on { p().raised } else { p().raised.gamma_multiply(0.5) });
            }
            let lx = |n: usize| r.left() + 14.0 + n.min(9) as f32 * 14.0;
            let y = r.center().y;
            if ql.is_empty() {
                if let Some(pc) = rows[i].checked_sub(1).and_then(|k| app.snap.log.get(k)) {
                    for (_, b) in &pc.links {
                        ui.painter().vline(lx(*b), r.top()..=y, Stroke::new(2.0, lane_color(*b)));
                    }
                }
                for (a, b) in &c.links {
                    let col = lane_color(if a == b { *a } else { (*a).max(*b) });
                    if a == b {
                        ui.painter().vline(lx(*a), y..=r.bottom(), Stroke::new(2.0, col));
                    } else {
                        ui.painter().add(epaint::CubicBezierShape::from_points_stroke([pos2(lx(*a), y), pos2(lx(*a), r.bottom()), pos2(lx(*b), y), pos2(lx(*b), r.bottom())], false, Color32::TRANSPARENT, Stroke::new(2.0, col)));
                    }
                }
            }
            let cl = if ql.is_empty() { c.lane } else { 0 };
            ui.painter().circle(pos2(lx(cl), y), 5.0, if c.parents.len() > 1 { p().sheet } else { lane_color(cl) }, Stroke::new(2.0, lane_color(cl)));
            let mut x = lx(lanes - 1) + 18.0;
            let end = r.right() - 10.0;
            let t = ui.painter().text(pos2(end, y), Align2::RIGHT_CENTER, ago(c.time), theme::body(12.0), p().faint);
            let mut stop = t.left() - 12.0;
            if r.width() > 620.0 {
                let g = ui.painter().text(pos2(end - 100.0, y), Align2::RIGHT_CENTER, &c.author, theme::body(12.0), p().mute);
                stop = g.left() - 12.0;
            }
            for rf in &c.refs {
                let cur = rf.starts_with("HEAD");
                let tag = rf.starts_with("tag: ");
                let n = rf.trim_start_matches("HEAD -> ").trim_start_matches("tag: ");
                let remote = n.contains('/') && app.snap.remotes.iter().any(|r| n.starts_with(&format!("{}/", r.0)));
                let col = if cur { p().ink } else if tag { p().manggis } else if remote { p().mute } else { p().text };
                let g = text(ui, n, theme::strong(11.5), col);
                if x + g.size().x + 60.0 > stop {
                    break;
                }
                let b = Rect::from_min_size(pos2(x, y - 10.0), vec2(g.size().x + 14.0, 20.0));
                ui.painter().rect_filled(b, 6.0, if cur { p().kunyit } else if tag { p().manggis.gamma_multiply(0.18) } else { p().sel.gamma_multiply(if remote { 0.5 } else { 1.0 }) });
                ui.painter().galley(pos2(x + 7.0, y - g.size().y / 2.0), g, col);
                x = b.right() + 5.0;
            }
            let mut j = text::LayoutJob::simple_singleline(c.subject.clone(), theme::body(13.5), p().text);
            j.wrap = text::TextWrapping::truncate_at_width((stop - x - 4.0).max(20.0));
            let g = ui.painter().layout_job(j);
            ui.painter().galley(pos2(x + 3.0, y - g.size().y / 2.0), g, p().text);
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, &c.subject));
            if resp.clicked() {
                clicked = Some(c.hash.clone());
            }
            let hs = c.hash[..8].to_string();
            ctx_menu(&resp, |ui| {
                for (i, l, k) in [
                    (ic::GIT_BRANCH, "Branch baru dari sini", 0), (ic::TAG, "Beri tag", 1), (ic::CHERRY, "Cherry-pick ke branch ini", 2), (ic::ARROW_BACK_UP, "Batalkan dengan commit baru (revert)", 3),
                    (ic::EYE, "Lihat isi pada commit ini (checkout)", 4), (ic::ROTATE, "Mundurkan branch ke sini (reset)", 5), (ic::COPY, "Salin hash", 6),
                ] {
                    if !item(ui, i, l).clicked() {
                        continue;
                    }
                    let h2 = hs.clone();
                    match k {
                        0 => form = Some(branch_form(&hs)),
                        1 => form = Some(tag_form(&hs)),
                        2 => run = Some(("Cherry-pick", vec![if c.parents.len() > 1 { v(&["cherry-pick", "-m", "1", &hs]) } else { v(&["cherry-pick", &hs]) }])),
                        3 => run = Some(("Revert", vec![if c.parents.len() > 1 { v(&["revert", "--no-edit", "-m", "1", &hs]) } else { v(&["revert", "--no-edit", &hs]) }])),
                        4 => run = Some(("Checkout", vec![v(&["switch", "--detach", &hs])])),
                        5 => {
                            form = Some(
                                Form::git(&format!("Mundurkan {head} ke {hs}?"), "Commit setelahnya tidak lagi ada di branch ini.", "Mundurkan", vec![F::choice("Perubahan dari commit yang dilepas", "--mixed", &[("--soft", "Simpan, dan langsung siap di-commit"), ("--mixed", "Simpan sebagai perubahan biasa"), ("--hard", "Buang semuanya, tidak bisa dibatalkan")])], move |x| vec![v(&["reset", &x[0], &h2])])
                                    .danger(),
                            )
                        }
                        _ => ui.ctx().copy_text(c.hash.clone()),
                    }
                }
            });
        }
    });
    if let Some(h) = clicked {
        if app.gs.log_sel.as_ref() == Some(&h) {
            app.gs.log_sel = None;
        } else {
            let dir = app.git_dir();
            app.git.task(Task::Text { dir, key: format!("show:{h}"), args: v(&["show", "-m", "--first-parent", "--format=", "-M", &h]) });
            app.gs.log_sel = Some(h);
            app.gs.show = None;
        }
    }
    if let Some(f) = form {
        app.git_form(f);
    }
    if let Some((t, c)) = run {
        app.run_git(t, c);
    }
    if let Some(c) = app.gs.log_sel.as_ref().filter(|_| has).and_then(|h| app.snap.log.iter().find(|c| &c.hash == h)).cloned() {
        r.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 40.0).max(10.0));
                ui.add(Label::new(RichText::new(&c.subject).font(theme::strong(15.0))).wrap());
                ui.label(RichText::new(format!("{}, {}  {}", c.author, ago(c.time), &c.hash[..8])).color(p().mute).size(12.5));
            });
            if icon_btn(ui, ic::X, "Tutup detail").clicked() {
                app.gs.log_sel = None;
            }
        });
        r.add_space(4.0);
        if let Some(d) = &app.gs.show {
            diff_ui(&mut r, d, 0, &mut None);
        }
    }
}

// ---------- branch, stash, tag, remote ----------

fn list_row(ui: &mut Ui, title: &str, sub: &str, right: &str, on: bool, tools: impl FnOnce(&mut Ui)) -> Response {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 46.0), Sense::click());
    if resp.hovered() || resp.contains_pointer() {
        ui.painter().rect_filled(r, 10.0, p().raised.gamma_multiply(0.5));
    }
    if on {
        theme::hoof(ui.painter(), r.left_center() + vec2(16.0, 0.0), 17.0, 0.0, p().kunyit);
    }
    let mut c = ui.new_child(UiBuilder::new().id_salt(title).max_rect(Rect::from_min_max(r.min, r.max - vec2(8.0, 0.0))).layout(Layout::right_to_left(Align::Center)));
    c.spacing_mut().item_spacing.x = 4.0;
    tools(&mut c);
    if !right.is_empty() {
        c.label(RichText::new(right).color(p().faint).size(12.0));
    }
    let end = c.cursor().right() - 10.0;
    let x = r.left() + 34.0;
    for (s, f, col, dy) in [(title, theme::strong(13.5), p().text, if sub.is_empty() { 0.0 } else { -8.5 }), (sub, theme::body(12.0), p().mute, 9.0)] {
        let mut j = text::LayoutJob::simple_singleline(s.into(), f, col);
        j.wrap = text::TextWrapping::truncate_at_width((end - x).max(30.0));
        let g = ui.painter().layout_job(j);
        ui.painter().galley(pos2(x, r.center().y + dy - g.size().y / 2.0), g, col);
    }
    ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, p().line.gamma_multiply(0.5)));
    resp
}
fn head(ui: &mut Ui, t: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(t).font(theme::strong(13.0)).color(p().mute));
}

fn branches(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        if btn(ui, ic::PLUS, "Branch baru", Look::Primary).clicked() {
            app.git_form(branch_form(""));
        }
        if btn(ui, ic::GIT_MERGE, "Gabungkan branch", Look::Soft).clicked() {
            let f = merge_form(app, "");
            app.git_form(f);
        }
        if btn(ui, ic::GIT_COMPARE, "Rebase", Look::Soft).clicked() {
            let f = rebase_form(app, "");
            app.git_form(f);
        }
    });
    ui.add_space(4.0);
    let bs = app.snap.branches.clone();
    ScrollArea::vertical().id_salt("branch").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        head(ui, "Di komputer ini");
        for b in bs.iter().filter(|b| !b.remote) {
            let tr = b.track.replace("ahead ", "↑").replace("behind ", "↓").replace(", ", " ").replace("gone", "remote-nya sudah dihapus");
            let r = list_row(ui, &b.name, &b.subject, &format!("{}  {}", tr, ago(b.time)), b.current, |ui| {
                let m = icon_btn(ui, ic::DOTS_VERTICAL, "Lainnya");
                menu(&m, |ui| branch_menu(app, ui, b));
                if !b.current {
                    let r = btn_h(ui, "", "Pindah ke sini", Look::Soft, 28.0);
                    act(app, r, "Ganti branch", vec![v(&["switch", &b.name])]);
                }
            });
            ctx_menu(&r, |ui| branch_menu(app, ui, b));
        }
        if bs.iter().any(|b| b.remote) {
            ui.add_space(12.0);
            head(ui, "Di remote");
            for b in bs.iter().filter(|b| b.remote) {
                let (rem, name) = b.name.split_once('/').unwrap_or(("", &b.name));
                let local = bs.iter().any(|x| !x.remote && x.name == name);
                list_row(ui, &b.name, &b.subject, &ago(b.time), false, |ui| {
                    let m = icon_btn(ui, ic::DOTS_VERTICAL, "Lainnya");
                    menu(&m, |ui| {
                        if item(ui, ic::GIT_MERGE, "Gabungkan ke branch ini").clicked() {
                            let f = merge_form(app, &b.name);
                            app.git_form(f);
                        }
                        if item_c(ui, ic::TRASH, "Hapus dari remote", "", p().cabai).clicked() {
                            let (r2, n2) = (rem.to_string(), name.to_string());
                            app.git_form(Form::git(&format!("Hapus {name} dari {rem}?"), "Branch ini hilang untuk semua orang yang memakai remote yang sama.", "Hapus dari remote", vec![], move |_| vec![v(&["push", &r2, "--delete", &n2])]).danger());
                        }
                    });
                    if !local {
                        let r = btn_h(ui, "", "Ambil dan pindah", Look::Soft, 28.0);
                        act(app, r, "Ambil branch", vec![v(&["switch", "-c", name, "--track", &b.name])]);
                    }
                });
            }
        }
    });
}
fn branch_opts(app: &App) -> Vec<(String, String)> {
    app.snap.branches.iter().filter(|b| !b.current).map(|b| (b.name.clone(), b.name.clone())).collect()
}
fn choice(l: &str, val: &str, o: Vec<(String, String)>) -> F {
    let val = if val.is_empty() { o.first().map(|x| x.0.clone()).unwrap_or_default() } else { val.into() };
    F::Choice { label: l.into(), val, opts: o }
}
fn merge_form(app: &App, from: &str) -> Form {
    Form::git(&format!("Gabungkan ke {}", app.snap.branch), "", "Gabungkan", vec![choice("Branch yang digabungkan", from, branch_opts(app)), F::choice("Cara", "", &[("", "Otomatis"), ("--no-ff", "Selalu buat commit merge"), ("--squash", "Jadikan satu perubahan (squash)"), ("--ff-only", "Hanya fast-forward")])], |x| {
        let mut c = v(&["merge", must(&x[0])]);
        if !x[1].is_empty() {
            c.insert(1, x[1].clone());
        }
        vec![c]
    })
}
fn rebase_form(app: &App, onto: &str) -> Form {
    Form::git(&format!("Rebase {}", app.snap.branch), "Commit di branch ini disusun ulang di atas branch pilihan. Hindari bila branch ini sudah dipakai orang lain.", "Rebase", vec![choice("Di atas", onto, branch_opts(app)), F::check("Simpan perubahan yang belum di-commit secara otomatis", true)], |x| {
        let mut c = v(&["rebase", must(&x[0])]);
        if !x[1].is_empty() {
            c.insert(1, "--autostash".into());
        }
        vec![c]
    })
}
fn branch_menu(app: &mut App, ui: &mut Ui, b: &git::Branch) {
    let n = b.name.clone();
    if !b.current {
        if item(ui, ic::GIT_MERGE, "Gabungkan ke branch ini").clicked() {
            let f = merge_form(app, &n);
            app.git_form(f);
        }
        if item(ui, ic::GIT_COMPARE, "Rebase branch ini di atasnya").clicked() {
            let f = rebase_form(app, &n);
            app.git_form(f);
        }
    }
    if item(ui, ic::PENCIL, "Ganti nama").clicked() {
        let o = n.clone();
        app.git_form(Form::git("Ganti nama branch", "", "Ganti nama", vec![F::text("Nama", &n, "")], move |x| vec![v(&["branch", "-m", &o, must(&x[0])])]));
    }
    if let Some(r) = app.snap.remotes.first().map(|r| r.0.clone()) {
        let i = item(ui, ic::ARROW_UP, "Push branch ini");
        act(app, i, "Push", vec![v(&["push", "-u", &r, &n])]);
        let ups: Vec<(String, String)> = app.snap.branches.iter().filter(|b| b.remote).map(|b| (b.name.clone(), b.name.clone())).collect();
        if !ups.is_empty() && item(ui, ic::LINK, "Hubungkan ke branch remote").clicked() {
            let o = n.clone();
            app.git_form(Form::git(&format!("Hubungkan {n}"), "Menentukan tujuan bawaan untuk Pull dan Push.", "Hubungkan", vec![choice("Branch remote", &b.upstream, ups)], move |x| vec![v(&["branch", &format!("--set-upstream-to={}", must(&x[0])), &o])]));
        }
    }
    if !b.current && item_c(ui, ic::TRASH, "Hapus", "", p().cabai).clicked() {
        let o = n.clone();
        app.git_form(Form::git(&format!("Hapus branch {n}?"), "", "Hapus", vec![F::check("Hapus paksa walau belum digabung", false)], move |x| vec![v(&["branch", if x[0].is_empty() { "-d" } else { "-D" }, &o])]).danger());
    }
}

fn stash(app: &mut App, ui: &mut Ui) {
    let (mut l, mut r) = split(ui, 430.0);
    let ui = &mut l;
    if btn(ui, ic::ARCHIVE, "Simpan perubahan sementara", Look::Primary).clicked() {
        app.git_form(Form::git("Simpan perubahan sementara", "Folder kerja kembali bersih. Perubahannya bisa dipasang lagi kapan saja.", "Simpan", vec![F::text("Catatan", "", "Opsional"), F::check("Termasuk file baru", true)], |x| {
            let mut c = v(&["stash", "push"]);
            if !x[1].is_empty() {
                c.push("-u".into());
            }
            if !x[0].trim().is_empty() {
                c.extend(v(&["-m", x[0].trim()]));
            }
            vec![c]
        }));
    }
    ui.add_space(4.0);
    if app.snap.stashes.is_empty() {
        return empty(ui, "Stash kosong", "Berguna saat harus pindah branch tapi pekerjaan belum selesai.");
    }
    let s = app.snap.stashes.clone();
    ScrollArea::vertical().id_salt("stash").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (id, m, t) in &s {
            let (at, name) = m.split_once(": ").unwrap_or(("", m));
            let r = list_row(ui, name, &format!("{id}, {}", at.replace("WIP on ", "tanpa catatan di ").replace("On ", "di ")), &ago(*t), app.gs.stash_sel.as_ref() == Some(id), |ui| {
                if icon_btn(ui, ic::TRASH, "Hapus").clicked() {
                    let i = id.clone();
                    app.git_form(Form::git("Hapus stash ini?", m, "Hapus", vec![], move |_| vec![v(&["stash", "drop", &i])]).danger());
                }
                let r = btn_h(ui, "", "Pasang", Look::Soft, 28.0);
                act(app, r, "Pasang stash", vec![v(&["stash", "pop", id])]);
                let r = icon_btn(ui, ic::COPY, "");
                act(app, r, "Pasang tanpa menghapus", vec![v(&["stash", "apply", id])]);
            });
            if r.clicked() {
                app.gs.stash_sel = Some(id.clone());
                app.gs.stash = None;
                let dir = app.git_dir();
                app.git.task(Task::Text { dir, key: format!("stash:{id}"), args: v(&["stash", "show", "-p", "--include-untracked", id]) });
            }
        }
    });
    match (&app.gs.stash_sel, &app.gs.stash) {
        (Some(_), Some(d)) => diff_ui(&mut r, d, 0, &mut None),
        _ => empty(&mut r, "Pilih stash untuk melihat isinya", ""),
    }
}

fn tag_form(at: &str) -> Form {
    Form::git("Tag baru", "Tag menandai satu titik penting, misalnya versi rilis.", "Buat tag", vec![F::text("Nama", "", "v1.0.0"), F::text("Di", at, "Commit atau branch. Kosong berarti posisi sekarang"), F::text("Pesan", "", "Opsional")], |x| {
        let mut c = v(&["tag"]);
        if !x[2].trim().is_empty() {
            c.extend(v(&["-a", "-m", x[2].trim()]));
        }
        c.push(must(&x[0]).into());
        if !x[1].trim().is_empty() {
            c.push(x[1].trim().into());
        }
        vec![c]
    })
}
fn tag_page(app: &mut App, ui: &mut Ui) {
    if btn(ui, ic::PLUS, "Tag baru", Look::Primary).clicked() {
        app.git_form(tag_form(""));
    }
    ui.add_space(4.0);
    if app.snap.tags.is_empty() {
        return empty(ui, "Belum ada tag", "Beri tag pada versi yang ingin mudah ditemukan lagi.");
    }
    let tags = app.snap.tags.clone();
    let rem = app.snap.remotes.first().map(|r| r.0.clone());
    ScrollArea::vertical().id_salt("tag").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (n, s, t) in &tags {
            list_row(ui, n, s, &ago(*t), false, |ui| {
                if icon_btn(ui, ic::TRASH, "Hapus").clicked() {
                    let (n2, r2) = (n.clone(), rem.clone());
                    let mut f = vec![];
                    if rem.is_some() {
                        f.push(F::check("Hapus juga dari remote", false));
                    }
                    app.git_form(Form::git(&format!("Hapus tag {n}?"), "", "Hapus", f, move |x| {
                        let mut c = vec![v(&["tag", "-d", &n2])];
                        if let (Some(r), Some(true)) = (&r2, x.first().map(|x| !x.is_empty())) {
                            c.push(v(&["push", r, "--delete", &format!("refs/tags/{n2}")]));
                        }
                        c
                    }).danger());
                }
                if let Some(r) = &rem {
                    let b = btn_h(ui, ic::ARROW_UP, "Push", Look::Soft, 28.0);
                    act(app, b, "Push tag", vec![v(&["push", r, n])]);
                }
                let b = btn_h(ui, "", "Lihat", Look::Ghost, 28.0);
                act(app, b, "Checkout tag", vec![v(&["switch", "--detach", n])]);
            });
        }
    });
}

fn remotes(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        if btn(ui, ic::BRAND_GITHUB, "Repository baru di GitHub", if app.snap.remotes.is_empty() { Look::Primary } else { Look::Soft }).clicked() {
            if app.snap.remotes.iter().any(|r| r.0 == "origin") {
                app.note("Sudah ada remote bernama origin", "Hapus atau ganti nama yang lama dulu bila ingin memakai repository baru.", true);
            } else {
                app.publish_form();
            }
        }
        if btn(ui, ic::PLUS, "Tambah remote", Look::Soft).clicked() {
            let n = if app.snap.remotes.is_empty() { "origin" } else { "" };
            app.git_form(Form::git("Tambah remote", "Alamat repository di GitHub, GitLab, atau server lain.", "Tambah", vec![F::text("Alamat", "", "https://github.com/nama/repo.git"), F::text("Nama", n, "origin")], |x| vec![v(&["remote", "add", must(&x[1]), must(&x[0])]), v(&["fetch", x[1].trim()])]));
        }
        let host = app.snap.remotes.first().map(|r| git::host_of(&r.1)).unwrap_or("github.com".into());
        if btn(ui, ic::KEY, "Ganti login", Look::Ghost).clicked() {
            app.login_form(&host, None);
        }
    });
    ui.add_space(4.0);
    if app.snap.remotes.is_empty() {
        return empty(ui, "Belum terhubung ke mana pun", "Publikasikan ke GitHub supaya collection selalu punya cadangan dan bisa dipakai bersama.");
    }
    let rs = app.snap.remotes.clone();
    for (n, u) in &rs {
        list_row(ui, n, u, "", false, |ui| {
            if icon_btn(ui, ic::TRASH, "Lepas remote").clicked() {
                let o = n.clone();
                app.git_form(Form::git(&format!("Lepas remote {n}?"), "Hanya sambungannya yang dihapus. Repository di server tetap ada.", "Lepas", vec![], move |_| vec![v(&["remote", "remove", &o])]).danger());
            }
            if icon_btn(ui, ic::PENCIL, "Ubah").clicked() {
                let (o, ou) = (n.clone(), u.clone());
                app.git_form(Form::git("Ubah remote", "", "Simpan", vec![F::text("Alamat", u, ""), F::text("Nama", n, "")], move |x| {
                    let mut c = vec![];
                    if x[0].trim() != ou {
                        c.push(v(&["remote", "set-url", &o, must(&x[0])]));
                    }
                    if x[1].trim() != o {
                        c.push(v(&["remote", "rename", &o, must(&x[1])]));
                    }
                    c
                }));
            }
            if u.starts_with("https://") && icon_btn(ui, ic::EXTERNAL_LINK, "Buka di browser").clicked() {
                crate::http::open_browser(u.trim_end_matches(".git"));
            }
            let r = btn_h(ui, ic::BRUSH, "Bersihkan", Look::Ghost, 28.0);
            act(app, r, "Bersihkan branch remote", vec![v(&["remote", "prune", n])]);
        });
    }
}

// ---------- perintah ----------

fn tools(app: &mut App, ui: &mut Ui) {
    let (mut l, mut r) = split(ui, 360.0);
    let ui = &mut l;
    let mut form: Option<Form> = None;
    let mut run: Option<(&str, Vec<Vec<String>>)> = None;
    let fp = app.gs.sel.as_ref().map(|s| s.0.clone()).unwrap_or_default();
    ScrollArea::vertical().id_salt("alat").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let row = |ui: &mut Ui, i: &str, l: &str, n: &str| -> bool {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
            if resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(r, 9.0, p().raised);
            }
            ui.painter().text(r.left_center() + vec2(18.0, 0.0), Align2::CENTER_CENTER, i, FontId::new(16.0, theme::icons()), p().mute);
            ui.painter().text(r.left_center() + vec2(38.0, 0.0), Align2::LEFT_CENTER, l, theme::body(13.5), p().text);
            ui.painter().text(r.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, n, theme::mono(11.5), p().faint);
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, l));
            resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
        };
        head(ui, "Menelusuri");
        if row(ui, ic::USER, "Siapa mengubah tiap baris", "blame") {
            form = Some(Form::git("Siapa mengubah tiap baris", "", "Lihat", vec![F::text("File", &fp, "folder/nama.bru")], |x| vec![v(&["blame", "--date=short", "--", must(&x[0])])]));
        }
        if row(ui, ic::SEARCH, "Cari teks di semua file", "grep") {
            form = Some(Form::git("Cari teks di semua file", "", "Cari", vec![F::text("Teks", "", "")], |x| vec![v(&["grep", "-n", "-i", "-F", "-e", must(&x[0])])]));
        }
        if row(ui, ic::HISTORY, "Cari kapan teks ini berubah", "log -S") {
            form = Some(Form::git("Cari kapan teks ini berubah", "Menampilkan commit yang menambah atau menghapus teks itu.", "Cari", vec![F::text("Teks", "", "")], |x| vec![v(&["log", "--oneline", &format!("-S{}", must(&x[0]))])]));
        }
        if row(ui, ic::GIT_COMPARE, "Bandingkan dua titik", "diff") {
            form = Some(Form::git("Bandingkan dua titik", "", "Bandingkan", vec![F::text("Dari", "HEAD~1", "Branch, tag, atau commit"), F::text("Ke", "HEAD", ""), F::check("Ringkasan saja", true)], |x| {
                let mut c = v(&["diff", must(&x[0]), must(&x[1])]);
                if !x[2].is_empty() {
                    c.insert(1, "--stat".into());
                }
                vec![c]
            }));
        }
        if row(ui, ic::CLOCK, "Jejak semua posisi HEAD", "reflog") {
            run = Some(("Reflog", vec![v(&["reflog", "-n", "100"])]));
        }
        if row(ui, ic::USER, "Ringkasan per penulis", "shortlog") {
            run = Some(("Ringkasan penulis", vec![v(&["shortlog", "-s", "-n", "-e", "HEAD"])]));
        }
        if row(ui, ic::BUG, "Cari commit yang merusak", "bisect") {
            form = Some(Form::git("Cari commit yang merusak", "Git memilih commit di tengah untuk diuji. Tandai bagus atau rusak sampai ketemu.", "Mulai", vec![F::text("Commit yang rusak", "HEAD", ""), F::text("Commit terakhir yang masih bagus", "", "Hash atau tag")], |x| vec![v(&["bisect", "start", must(&x[0]), must(&x[1])])]));
        }
        ui.add_space(8.0);
        head(ui, "Mengubah");
        if row(ui, ic::ROTATE, "Ambil file dari commit lain", "restore") {
            form = Some(Form::git("Ambil file dari commit lain", "", "Ambil", vec![F::text("File", &fp, ""), F::text("Dari commit", "HEAD~1", "")], |x| vec![v(&["restore", "--source", must(&x[1]), "--", must(&x[0])])]));
        }
        if row(ui, ic::ARROW_BACK_UP, "Urungkan commit terakhir", "reset --soft") {
            form = Some(Form::git("Batalkan commit terakhir?", "Isinya kembali jadi perubahan yang siap di-commit.", "Batalkan commit", vec![], |_| vec![v(&["reset", "--soft", "HEAD~1"])]));
        }
        if row(ui, ic::SWITCH_HORIZONTAL, "Pindahkan atau ganti nama file", "mv") {
            form = Some(Form::git("Pindahkan file", "", "Pindahkan", vec![F::text("Dari", &fp, ""), F::text("Ke", &fp, "")], |x| vec![v(&["mv", "--", must(&x[0]), must(&x[1])])]));
        }
        if row(ui, ic::TRASH, "Hapus file dan catat", "rm") {
            form = Some(Form::git("Hapus file", "", "Hapus", vec![F::text("File", &fp, "")], |x| vec![v(&["rm", "--", must(&x[0])])]).danger());
        }
        if row(ui, ic::BRUSH, "Hapus file yang tidak dilacak", "clean") {
            form = Some(Form::git("Hapus file yang tidak dilacak", "Biarkan \"Lihat dulu\" aktif untuk memeriksa daftarnya sebelum menghapus.", "Jalankan", vec![F::check("Lihat dulu, jangan hapus", true), F::check("Termasuk yang diabaikan .gitignore", false)], |x| {
                let mut c = v(&["clean", if x[0].is_empty() { "-fd" } else { "-nd" }]);
                if !x[1].is_empty() {
                    c.push("-x".into());
                }
                vec![c]
            }).danger());
        }
        if row(ui, ic::FILE_TEXT, "Terapkan file patch", "apply") {
            form = Some(Form::git("Terapkan file patch", "", "Terapkan", vec![F::text("Lokasi file .patch", "", "")], |x| vec![v(&["apply", "--3way", must(&x[0])])]));
        }
        if row(ui, ic::FILE_TEXT, "Ekspor commit jadi patch", "format-patch") {
            form = Some(Form::git("Ekspor commit jadi patch", "", "Ekspor", vec![F::text("Berapa commit terakhir", "1", ""), F::text("Simpan di folder", "patch", "")], |x| vec![v(&["format-patch", &format!("-{}", must(&x[0])), "-o", must(&x[1])])]));
        }
        ui.add_space(8.0);
        head(ui, "Repository");
        if row(ui, ic::USER, "Nama dan email", "config") {
            form = Some(identity(&app.snap));
        }
        if row(ui, ic::SETTINGS, "Ubah konfigurasi", "config") {
            form = Some(Form::git("Ubah konfigurasi Git", "", "Simpan", vec![F::text("Kunci", "pull.rebase", ""), F::text("Nilai", "false", ""), F::check("Untuk semua repository", false)], |x| vec![v(&["config", if x[2].is_empty() { "--local" } else { "--global" }, must(&x[0]), must(&x[1])])]));
        }
        if row(ui, ic::LIST, "Lihat konfigurasi", "config --list") {
            run = Some(("Konfigurasi", vec![v(&["config", "--list", "--show-origin"])]));
        }
        if row(ui, ic::SITEMAP, "Tambah submodule", "submodule add") {
            form = Some(Form::git("Tambah submodule", "", "Tambah", vec![F::text("Alamat repository", "", ""), F::text("Folder", "", "")], |x| vec![v(&["submodule", "add", "--", must(&x[0]), must(&x[1])])]));
        }
        if row(ui, ic::REFRESH, "Perbarui submodule", "submodule update") {
            run = Some(("Perbarui submodule", vec![v(&["submodule", "update", "--init", "--recursive"])]));
        }
        if row(ui, ic::FOLDER_PLUS, "Buka branch di folder terpisah", "worktree add") {
            let o = branch_opts(app);
            form = Some(Form::git("Buka branch di folder terpisah", "", "Buat", vec![F::text("Folder baru", "../salinan", ""), choice("Branch", "", o)], |x| vec![v(&["worktree", "add", must(&x[0]), must(&x[1])])]));
        }
        if row(ui, ic::LIST, "Daftar folder terpisah", "worktree list") {
            run = Some(("Worktree", vec![v(&["worktree", "list"])]));
        }
        if row(ui, ic::ARCHIVE, "Ekspor isi jadi ZIP", "archive") {
            form = Some(Form::git("Ekspor isi jadi ZIP", "", "Ekspor", vec![F::text("Simpan sebagai", "../collection.zip", ""), F::text("Dari", "HEAD", "")], |x| vec![v(&["archive", "--format=zip", "-o", must(&x[0]), must(&x[1])])]));
        }
        if row(ui, ic::SHIELD_CHECK, "Periksa kesehatan repository", "fsck") {
            run = Some(("Periksa repository", vec![v(&["fsck"])]));
        }
        if row(ui, ic::BRUSH, "Rapikan dan padatkan", "gc") {
            run = Some(("Rapikan repository", vec![v(&["gc"])]));
        }
    });
    if let Some(f) = form {
        app.git_form(f);
    }
    if let Some((t, c)) = run {
        app.run_git(t, c);
    }

    let ui = &mut r;
    let mut go = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("git").font(FontId::new(14.0, FontFamily::Name("mono-bold".into()))).color(p().kunyit_text));
        let w = ui.available_width() - 104.0;
        let mut c = std::mem::take(&mut app.gs.cmd);
        let f = field(ui, Id::unique("git-cmd"), &mut c, w, Field { hint: "perintah apa saja, misalnya: log --oneline -5", mono: true, ..Default::default() });
        go = f.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        app.gs.cmd = c;
        go |= btn(ui, ic::PLAYER_PLAY, "Jalankan", Look::Soft).clicked();
    });
    if go && !app.gs.cmd.trim().is_empty() {
        let mut a = crate::import::shell_words(app.gs.cmd.trim());
        if a.first().is_some_and(|x| x == "git") {
            a.remove(0);
        }
        if a.first().is_some_and(|x| x == "clone") {
            app.toast("Untuk clone, pakai menu collection di kiri atas", true);
        } else if !a.is_empty() {
            app.run_git("Perintah", vec![a]);
            app.gs.cmd.clear();
        }
    }
    ui.add_space(6.0);
    if app.gs.history.is_empty() {
        return empty(ui, "Belum ada perintah yang dijalankan", "Semua yang dilakukan tombol di layar Git juga tercatat di sini.");
    }
    ScrollArea::vertical().id_salt("riwayat-cmd").auto_shrink(false).show(ui, |ui| {
        for (i, h) in app.gs.history.iter().enumerate().rev() {
            Frame::new().fill(p().well).corner_radius(10).inner_margin(Margin::symmetric(13, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if h.ok { ic::CIRCLE_CHECK } else { ic::CIRCLE_X }).font(FontId::new(16.0, theme::icons())).color(if h.ok { p().pandan } else { p().cabai }));
                    ui.add(Label::new(RichText::new(&h.cmd).font(theme::mono(12.5))).truncate().selectable(true));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(format!("{} ms", h.ms)).color(p().faint).size(11.5)));
                });
                if !h.out.trim().is_empty() {
                    let n = h.out.lines().count();
                    let cap = if i + 1 == app.gs.history.len() { 400 } else { 8 };
                    let mut t = h.out.lines().take(cap).collect::<Vec<_>>().join("\n");
                    if n > cap {
                        t += &format!("\n... {} baris lagi", n - cap);
                    }
                    ui.add(Label::new(RichText::new(t).font(theme::mono(12.0)).color(p().mute)).wrap().selectable(true));
                }
            });
        }
    });
}
