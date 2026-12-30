//! Keadaan aplikasi dan penghubung antara layar, collection, HTTP, dan Git.
use super::forms::{self, v, Act, Cmds, Form, F};
use super::gitui::GitState;
use super::icons as ic;
use super::resp::RespView;
use super::theme::{self, p};
use super::varpop::Home;
use super::w::*;
use super::{side, work};
use crate::collection::{self, Collection, Doc, EnvFile, Kind, Node};
use crate::config::Config;
use crate::git::{self, Creds, Event, Git, Snapshot, Task};
use crate::http::{Engine, Options, Run, Sent};
use crate::model::{self, Fmt, Request, Scope};
use crate::script::Test;
use crate::vars::{self, VMap, Vars};
use crate::{bru::Kv, import};
use eframe::egui::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sec {
    Params,
    Headers,
    Body,
    Auth,
    Vars,
    Script,
    Test,
    Docs,
    Settings,
}
#[derive(Clone, Copy, PartialEq)]
pub enum RSec {
    Body,
    Headers,
    Tests,
    Console,
    Sent,
}
pub struct Runner {
    pub title: String,
    pub queue: Vec<PathBuf>,
    pub results: Vec<RunRow>,
    pub running: bool,
}
pub struct RunRow {
    pub name: String,
    pub method: String,
    pub path: PathBuf,
    pub status: u16,
    pub ms: u128,
    pub err: String,
    pub tests: Vec<Test>,
}
pub enum TabKind {
    Doc(Box<Doc>),
    Env(String),
    Runner(Runner),
}
pub struct Tab {
    pub id: u64,
    pub kind: TabKind,
    pub sec: Sec,
    pub sub: u8,
    pub rsec: RSec,
    pub resp: Option<RespView>,
    pub err: Option<String>,
    pub sent: Option<Sent>,
    pub tests: Vec<Test>,
    pub logs: Vec<(String, String)>,
    pub run: Option<u64>,
    pub started: f64,
    pub chain: Vec<(String, Request)>,
    pub vars: Vars,
}
impl Tab {
    fn new(id: u64, kind: TabKind) -> Tab {
        let sec = match &kind {
            TabKind::Doc(d) if d.scope != Scope::Request => Sec::Headers,
            TabKind::Doc(d) if d.req.body_mode != "none" => Sec::Body,
            _ => Sec::Params,
        };
        Tab { id, kind, sec, sub: 0, rsec: RSec::Body, resp: None, err: None, sent: None, tests: vec![], logs: vec![], run: None, started: 0.0, chain: vec![], vars: Vars::default() }
    }
    pub fn doc(&self) -> Option<&Doc> {
        if let TabKind::Doc(d) = &self.kind { Some(d) } else { None }
    }
    pub fn dirty(&self) -> bool {
        self.doc().is_some_and(|d| d.dirty())
    }
    pub fn path(&self) -> Option<&Path> {
        self.doc().map(|d| d.path.as_path())
    }
    pub fn title(&self) -> String {
        match &self.kind {
            TabKind::Doc(d) if d.scope == Scope::Collection => "Setelan collection".into(),
            TabKind::Doc(d) => d.req.name().into(),
            TabKind::Env(_) => "Environment".into(),
            TabKind::Runner(r) => r.title.clone(),
        }
    }
}

#[derive(Default, Clone)]
pub struct Session {
    pub runtime: VMap,
    pub env: HashMap<String, VMap>,
    pub global: VMap,
}

pub enum Pick {
    OpenCollection,
    Import,
    FormDir(usize),
    Files(u64, Id, usize),
    SaveBody(Vec<u8>, String),
    Export(String),
}
pub struct Toast {
    pub text: String,
    pub note: String,
    pub bad: bool,
    pub until: f64,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    NewRequest,
    NewFolder,
    Save,
    Send,
    GitPage,
    EnvPage,
    Theme,
    OpenCol,
    NewCol,
    Import,
    Clone,
    Settings,
    Pull,
    Push,
    Fetch,
    RunAll,
    Export,
    ColSettings,
}
#[derive(Clone)]
pub enum Go {
    Open(PathBuf),
    Env(String),
    Col(PathBuf),
    Cmd(Cmd),
}

pub struct App {
    pub cfg: Config,
    pub col: Option<Collection>,
    pub tabs: Vec<Tab>,
    pub cur: usize,
    pub git_page: bool,
    parked: HashMap<PathBuf, (Vec<Tab>, usize)>,
    pub session: HashMap<PathBuf, Session>,
    pub engine: Engine,
    pub git: Git,
    pub snap: Snapshot,
    pub gs: GitState,
    pub form: Option<Form>,
    pub show_settings: bool,
    pub palette: Option<(String, usize)>,
    pub toasts: Vec<Toast>,
    pick_tx: mpsc::Sender<(Pick, Vec<PathBuf>)>,
    pick_rx: mpsc::Receiver<(Pick, Vec<PathBuf>)>,
    pub filter: String,
    pub open: HashSet<PathBuf>,
    pub file_pick: Option<(Id, usize)>,
    pub mem_creds: Option<Creds>,
    next: u64,
    pub ctx: Context,
    focused: bool,
    quit: bool,
    pub last_cmds: Option<(String, Cmds)>,
    pub form_title: Option<String>,
    mark: Option<TextureHandle>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, arg: Option<PathBuf>) -> App {
        let ctx = cc.egui_ctx.clone();
        theme::fonts(&ctx);
        let cfg = Config::load();
        theme::apply(&ctx, cfg.day);
        ctx.set_zoom_factor(cfg.zoom);
        let c2 = ctx.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || c2.request_repaint());
        let mark = image::load_from_memory(include_bytes!("../../assets/icons/tanda.png")).ok().map(|i| {
            let i = i.to_rgba8();
            ctx.load_texture("tanda", ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i), TextureOptions::LINEAR)
        });
        let (pick_tx, pick_rx) = mpsc::channel();
        let mut a = App {
            col: None,
            tabs: vec![],
            cur: 0,
            git_page: false,
            parked: HashMap::new(),
            session: HashMap::new(),
            engine: Engine::new(wake.clone()),
            git: Git::new(wake),
            snap: Snapshot { installed: true, ..Default::default() },
            gs: GitState::default(),
            form: None,
            show_settings: false,
            palette: None,
            toasts: vec![],
            pick_tx,
            pick_rx,
            filter: String::new(),
            open: HashSet::new(),
            file_pick: None,
            mem_creds: None,
            next: 1,
            ctx,
            focused: true,
            quit: false,
            last_cmds: None,
            form_title: None,
            mark,
            cfg,
        };
        if let Some(p) = arg.or_else(|| a.cfg.open.clone().map(Into::into)).filter(|p| p.is_dir()) {
            a.open_any(&p);
        }
        a
    }

    // ---------- umum ----------
    pub fn toast(&mut self, t: &str, bad: bool) {
        self.note(t, "", bad);
    }
    pub fn note(&mut self, t: &str, n: &str, bad: bool) {
        let now = self.ctx.input(|i| i.time);
        self.toasts.retain(|x| x.text != t && (bad || !x.bad));
        self.toasts.push(Toast { text: t.into(), note: n.into(), bad, until: now + if bad { 9.0 } else { 3.5 } });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }
    fn res<T>(&mut self, r: Result<T, String>) -> Option<T> {
        r.map_err(|e| self.toast(&e, true)).ok()
    }
    pub fn set_theme(&mut self, day: bool) {
        self.cfg.day = day;
        theme::apply(&self.ctx, day);
    }
    pub fn root(&self) -> PathBuf {
        self.col.as_ref().map(|c| c.root.clone()).unwrap_or_default()
    }
    fn key(&self) -> String {
        self.root().to_string_lossy().into_owned()
    }
    pub fn env_name(&self) -> String {
        let n = self.cfg.envs.get(&self.key()).and_then(|v| v.as_str()).unwrap_or("").to_string();
        if self.col.as_ref().is_some_and(|c| c.envs.iter().any(|e| e.env.name == n)) { n } else { String::new() }
    }
    pub fn set_env(&mut self, n: &str) {
        let k = self.key();
        self.cfg.envs.insert(k, n.into());
        self.cfg.save();
        self.refresh_ctx();
    }

    // ---------- collection ----------
    pub fn open_any(&mut self, dir: &Path) {
        let mut f = collection::find(dir, 3);
        match f.len() {
            0 => self.note("Tidak ada collection di folder itu", "Pilih folder yang berisi bruno.json atau opencollection.yml, atau buat collection baru.", true),
            _ => {
                for x in f.iter().skip(1) {
                    self.remember(x);
                }
                let first = f.remove(0);
                if !f.is_empty() {
                    self.note(&format!("{} collection ditemukan", f.len() + 1), "Berpindah lewat nama collection di kiri atas.", false);
                }
                self.open_collection(&first);
            }
        }
    }
    fn remember(&mut self, p: &Path) {
        let s = p.to_string_lossy().into_owned();
        self.cfg.recent.retain(|x| *x != s);
        self.cfg.recent.insert(0, s);
        self.cfg.recent.truncate(15);
    }
    pub fn open_collection(&mut self, p: &Path) {
        let p = p.canonicalize().map(strip_unc).unwrap_or(p.into());
        let Some(c) = self.res(Collection::open(&p)) else { return };
        if let Some(old) = self.col.take() {
            self.parked.insert(old.root, (std::mem::take(&mut self.tabs), self.cur));
        }
        let (t, cur) = self.parked.remove(&c.root).unwrap_or_default();
        self.tabs = t;
        self.cur = cur;
        self.remember(&c.root);
        self.cfg.open = Some(c.root.to_string_lossy().into_owned());
        self.cfg.save();
        self.git_page = false;
        self.gs = GitState::default();
        self.snap = Snapshot { installed: true, ..Default::default() };
        if c.tree.iter().map(|n| n.count()).sum::<usize>() <= 40 {
            self.open.extend(c.tree.iter().filter(|n| n.is_folder()).map(|n| n.path.clone()));
        }
        if let ([e], false) = (&c.envs[..], self.cfg.envs.contains_key(&*c.root.to_string_lossy())) {
            self.cfg.envs.insert(c.root.to_string_lossy().into_owned(), e.env.name.clone().into());
        }
        self.col = Some(c);
        self.ctx.send_viewport_cmd(ViewportCommand::Title(format!("{} · Kancil", self.col.as_ref().unwrap().name)));
        self.git.task(Task::Refresh(p.clone()));
        if self.cfg.fetch {
            self.gs.auto_fetch = true;
        }
        self.refresh_ctx();
    }
    /// Baca ulang dari disk; tab yang belum diubah ikut diperbarui.
    pub fn reload(&mut self) {
        let Some(c) = &mut self.col else { return };
        c.reload();
        let mut warn = vec![];
        self.tabs.retain_mut(|t| {
            let TabKind::Doc(d) = &mut t.kind else { return true };
            if d.text.is_empty() {
                return true;
            }
            match std::fs::read_to_string(&d.path) {
                Err(_) => d.dirty(),
                Ok(x) if x == d.text => true,
                Ok(_) if d.dirty() => {
                    warn.push(d.req.name().to_string());
                    true
                }
                Ok(_) => {
                    if let Ok(n) = Doc::load(&d.path, d.fmt, d.scope) {
                        **d = n;
                    }
                    true
                }
            }
        });
        self.cur = self.cur.min(self.tabs.len().saturating_sub(1));
        for n in warn {
            self.note(&format!("\"{n}\" berubah di disk"), "Tab ini punya perubahan yang belum disimpan. Menyimpan akan menimpa versi di disk.", true);
        }
        self.refresh_ctx();
    }
    pub fn touch(&mut self) {
        self.reload();
        let r = self.root();
        if !r.as_os_str().is_empty() {
            self.git.task(Task::Refresh(r));
        }
    }
    /// Variabel environment aktif beserta nilai rahasia dan perubahan dari script.
    fn env_map(&self, env: &str) -> VMap {
        let Some(c) = &self.col else { return VMap::new() };
        let k = self.key();
        let mut l = c.env_vars(env);
        for x in l.iter_mut().filter(|x| x.secret) {
            x.value = self.cfg.secret(&k, env, &x.name);
        }
        l.retain(|x| !x.secret || !x.value.is_empty());
        let mut m = vars::to_map(&l);
        if let Some(o) = self.session.get(&c.root).and_then(|s| s.env.get(env)) {
            m.extend(o.clone());
        }
        m
    }
    pub fn make_vars(&self, chain: &[(String, Request)], r: &Request) -> Vars {
        let Some(c) = &self.col else { return Vars::default() };
        let s = self.session.get(&c.root).cloned().unwrap_or_default();
        let base = Vars { process: c.dotenv.clone(), runtime: s.runtime, global: s.global, secret: c.env_vars(&self.env_name()).into_iter().filter(|k| k.secret && k.enabled).map(|k| k.name).collect(), ..Default::default() };
        crate::http::make_vars(chain, r, self.env_map(&self.env_name()), base)
    }
    /// File yang variabelnya sedang dibaca: request di tab, atau tujuan form request baru.
    fn var_file(&self) -> Option<PathBuf> {
        match self.form.as_ref().map(|f| &f.act) {
            Some(Act::NewRequest(d)) => Some(d.join("baru")),
            _ => self.tabs.get(self.cur).and_then(|t| t.path()).map(Into::into),
        }
    }
    /// Environment yang benar-benar memuat variabel itu, mengikuti `extends`.
    fn env_with(&self, env: &str, name: &str, depth: u8) -> Option<String> {
        let e = &self.col.as_ref()?.envs.iter().find(|e| e.env.name == env)?.env;
        if e.vars.iter().any(|k| k.name == name && k.enabled) {
            return Some(env.into());
        }
        e.extends.iter().rev().filter(|_| depth > 0).find_map(|p| self.env_with(p, name, depth - 1))
    }
    /// Di mana variabel itu disimpan, atau akan dibuat bila belum ada (nilai kedua true).
    pub fn var_home(&self, name: &str, src: Option<&str>) -> (Home, bool) {
        let env = self.env_name();
        let new = || if env.is_empty() { Home::Collection } else { Home::Env(env.clone()) };
        match src {
            _ if name.starts_with("process.env.") => (Home::Dotenv, src.is_none()),
            Some("environment") => (Home::Env(self.env_with(&env, name, 5).unwrap_or(env.clone())), false),
            Some("collection") => (Home::Collection, false),
            Some("request") => (Home::Request, false),
            Some("folder") => {
                let root = self.root();
                let mut d = self.var_file().and_then(|p| p.parent().map(PathBuf::from));
                while let Some(x) = d.filter(|x| *x != root && x.starts_with(&root)) {
                    if self.col.as_ref().and_then(|c| c.scope_doc(&x).ok()).is_some_and(|s| s.req.vars_pre.iter().any(|k| k.enabled && k.name == name)) {
                        return (Home::Folder(x), false);
                    }
                    d = x.parent().map(Into::into);
                }
                (new(), false)
            }
            Some(_) => (Home::Script, false),
            None if vars::DYNAMIC.contains(&name) => (Home::Random, false),
            None => match self.env_with(&env, name, 5) {
                Some(e) => (Home::Env(e), false),
                None => (new(), true),
            },
        }
    }
    pub fn set_var(&mut self, home: &Home, name: &str, val: &str, secret: bool) {
        let put = |l: &mut Vec<Kv>| match l.iter_mut().rev().find(|k| k.name == name) {
            Some(k) => {
                k.value = val.into();
                k.enabled = true;
            }
            None => l.push(Kv { name: name.into(), value: val.into(), enabled: true, ..Default::default() }),
        };
        let root = self.root();
        let r = match home {
            Home::Env(env) if secret => {
                let k = self.key();
                self.cfg.set_secret(&k, env, name, Some(val));
                self.cfg.save();
                Ok(())
            }
            Home::Env(env) => (|| {
                let c = self.col.as_mut().ok_or("Belum ada collection terbuka")?;
                let i = c.envs.iter().position(|e| &e.env.name == env).ok_or("Environment tidak ditemukan")?;
                let mut e = c.envs[i].clone();
                put(&mut e.env.vars);
                c.save_env(&e)?;
                c.envs[i] = e;
                c.stamp = collection::stamp(&c.root);
                Ok(())
            })(),
            Home::Request => {
                if let Some(TabKind::Doc(d)) = self.tabs.get_mut(self.cur).map(|t| &mut t.kind) {
                    put(&mut d.req.vars_pre);
                }
                Ok(())
            }
            Home::Collection | Home::Folder(_) => {
                let dir = if let Home::Folder(d) = home { d.clone() } else { root.clone() };
                let file = self.col.as_ref().map(|c| c.scope_file(&dir).0);
                // tab setelan yang sedang terbuka ikut berubah, dan perubahan lain di sana tidak ikut tersimpan diam-diam
                let open = self.tabs.iter_mut().filter(|t| t.path() == file.as_deref()).find_map(|t| if let TabKind::Doc(d) = &mut t.kind { Some(d) } else { None });
                if let Some(d) = open {
                    let clean = !d.dirty();
                    put(&mut d.req.vars_pre);
                    if clean { d.save() } else { Ok(()) }
                } else {
                    self.col.as_ref().ok_or("Belum ada collection terbuka".to_string()).and_then(|c| c.scope_doc(&dir)).and_then(|mut d| {
                        put(&mut d.req.vars_pre);
                        d.save()
                    })
                }
            }
            Home::Script => {
                let s = self.session.entry(root.clone()).or_default();
                let m = if s.runtime.contains_key(name) || !s.global.contains_key(name) { &mut s.runtime } else { &mut s.global };
                m.insert(name.into(), val.into());
                Ok(())
            }
            Home::Dotenv | Home::Random => Ok(()),
        };
        if self.res(r).is_none() {
            return;
        }
        // nilai yang diisi script tidak boleh menutupi yang baru diketik
        if let Home::Env(_) = home {
            let act = self.env_name();
            if let Some(m) = self.session.get_mut(&root).and_then(|s| s.env.get_mut(&act)) {
                m.shift_remove(name);
            }
        }
        if matches!(home, Home::Collection | Home::Folder(_)) {
            self.touch();
        } else {
            self.gs.stale = true;
            self.refresh_ctx();
        }
        if let Some(f) = &self.form {
            if let Act::NewRequest(d) = &f.act {
                let v = self.vars_in(&d.clone());
                self.form.as_mut().unwrap().vars = v;
            }
        }
        self.toast(&format!("{name} diganti"), false);
    }
    /// Variabel yang berlaku untuk request baru di folder ini.
    pub fn vars_in(&self, dir: &Path) -> Vars {
        let chain = self.col.as_ref().map(|c| c.chain(&dir.join("baru"))).unwrap_or_default();
        self.make_vars(&chain, &Request::default())
    }
    /// Hitung ulang rantai warisan dan variabel untuk semua tab.
    pub fn refresh_ctx(&mut self) {
        for i in 0..self.tabs.len() {
            let Some(d) = self.tabs[i].doc() else { continue };
            let Some(c) = &self.col else { return };
            let mut chain = c.chain(&d.path);
            if d.scope != Scope::Request {
                chain.pop();
            }
            let v = self.make_vars(&chain, &d.req.clone());
            self.tabs[i].chain = chain;
            self.tabs[i].vars = v;
        }
    }

    // ---------- tab ----------
    fn push(&mut self, k: TabKind) {
        let id = self.next;
        self.next += 1;
        self.tabs.push(Tab::new(id, k));
        self.cur = self.tabs.len() - 1;
        self.git_page = false;
        self.refresh_ctx();
    }
    pub fn open_path(&mut self, p: &Path) {
        if let Some(i) = self.tabs.iter().position(|t| t.path() == Some(p)) {
            self.cur = i;
            self.git_page = false;
            return;
        }
        let Some(c) = &self.col else { return };
        let r = Doc::load(p, c.fmt, Scope::Request);
        if let Some(d) = self.res(r) {
            // tab yang belum disentuh dipakai ulang supaya tab tidak menumpuk
            let reuse = self.tabs.get(self.cur).is_some_and(|t| t.doc().is_some_and(|d| d.scope == Scope::Request && !d.dirty()) && t.resp.is_none() && t.run.is_none() && t.err.is_none());
            if reuse && !self.git_page {
                let id = self.next;
                self.next += 1;
                self.tabs[self.cur] = Tab::new(id, TabKind::Doc(Box::new(d)));
                self.refresh_ctx();
            } else {
                self.push(TabKind::Doc(Box::new(d)));
            }
        }
    }
    pub fn open_scope(&mut self, dir: &Path) {
        let Some(c) = &self.col else { return };
        let f = c.scope_file(dir).0;
        if let Some(i) = self.tabs.iter().position(|t| t.path() == Some(&f)) {
            self.cur = i;
            self.git_page = false;
            return;
        }
        let r = c.scope_doc(dir);
        if let Some(d) = self.res(r) {
            self.push(TabKind::Doc(Box::new(d)));
        }
    }
    pub fn open_env(&mut self, name: Option<String>) {
        let n = name.unwrap_or_else(|| self.env_name());
        let n = if n.is_empty() { self.col.as_ref().and_then(|c| c.envs.first()).map(|e| e.env.name.clone()).unwrap_or_default() } else { n };
        if let Some(i) = self.tabs.iter().position(|t| matches!(t.kind, TabKind::Env(_))) {
            self.tabs[i].kind = TabKind::Env(n);
            self.cur = i;
            self.git_page = false;
        } else {
            self.push(TabKind::Env(n));
        }
    }
    pub fn ask_close(&mut self, i: usize) {
        let Some(t) = self.tabs.get(i) else { return };
        if t.dirty() {
            self.form = Some(Form::new("Tutup tanpa menyimpan?", &format!("Perubahan di \"{}\" belum disimpan dan akan hilang.", t.title()), "Tutup tanpa menyimpan", vec![], Act::CloseTab(t.id)).danger());
        } else {
            self.close_tab(i);
        }
    }
    fn close_tab(&mut self, i: usize) {
        if let Some(r) = self.tabs[i].run {
            self.engine.cancel(r);
        }
        self.tabs.remove(i);
        if self.cur > i || self.cur >= self.tabs.len() {
            self.cur = self.cur.saturating_sub(1);
        }
    }
    pub fn save(&mut self) {
        let cur = self.cur;
        let Some(TabKind::Doc(d)) = self.tabs.get_mut(cur).map(|t| &mut t.kind) else { return };
        if !d.dirty() {
            return;
        }
        let r = d.save();
        if self.res(r).is_some() {
            self.touch();
        }
    }

    // ---------- kirim ----------
    fn run_of(&self, d: &Doc, id: u64) -> Option<Run> {
        let c = self.col.as_ref()?;
        let chain = c.chain(&d.path);
        let vars = self.make_vars(&chain, &d.req);
        Some(Run {
            id,
            req: d.req.clone(),
            chain,
            vars,
            env_name: self.env_name(),
            collection: c.name.clone(),
            root: c.root.clone(),
            opt: Options { verify_tls: self.cfg.verify_tls, timeout_ms: self.cfg.timeout },
        })
    }
    pub fn send(&mut self) {
        let cur = self.cur;
        let Some(t) = self.tabs.get(cur) else { return };
        if let Some(r) = t.run {
            self.engine.cancel(r);
            return;
        }
        let Some(d) = t.doc().filter(|d| d.scope == Scope::Request) else { return };
        if d.req.url.trim().is_empty() {
            return self.toast("Isi URL dulu", true);
        }
        let id = self.next;
        self.next += 1;
        if let Some(r) = self.run_of(d, id) {
            self.engine.send(r);
            let now = self.ctx.input(|i| i.time);
            let t = &mut self.tabs[cur];
            t.run = Some(id);
            t.started = now;
            t.err = None;
        }
    }
    pub fn start_runner(&mut self, dir: &Path) {
        fn flat(n: &[Node], o: &mut Vec<PathBuf>) {
            for x in n {
                match &x.kind {
                    Kind::Folder(c) => flat(c, o),
                    Kind::Request { ty, .. } if matches!(ty.as_str(), "http" | "graphql") => o.push(x.path.clone()),
                    _ => {}
                }
            }
        }
        fn at<'a>(n: &'a [Node], d: &Path) -> Option<&'a [Node]> {
            n.iter().find_map(|x| match &x.kind {
                Kind::Folder(c) if x.path == d => Some(&c[..]),
                Kind::Folder(c) => at(c, d),
                _ => None,
            })
        }
        let Some(c) = &self.col else { return };
        let mut q = vec![];
        let (nodes, name) = if dir == c.root { (&c.tree[..], c.name.clone()) } else { (at(&c.tree, dir).unwrap_or(&[]), dir.file_name().unwrap_or_default().to_string_lossy().into_owned()) };
        flat(nodes, &mut q);
        if q.is_empty() {
            return self.toast("Tidak ada request untuk dijalankan", true);
        }
        self.push(TabKind::Runner(Runner { title: format!("Jalankan {name}"), queue: q, results: vec![], running: true }));
        let i = self.cur;
        self.runner_next(i);
    }
    pub fn runner_next(&mut self, i: usize) {
        let id = self.next;
        self.next += 1;
        let fmt = self.col.as_ref().map(|c| c.fmt).unwrap_or(Fmt::Bru);
        let TabKind::Runner(r) = &mut self.tabs[i].kind else { return };
        if !r.running || r.queue.is_empty() {
            r.running = false;
            self.tabs[i].run = None;
            return;
        }
        let path = r.queue.remove(0);
        match Doc::load(&path, fmt, Scope::Request) {
            Ok(d) => {
                let row = RunRow { name: d.req.name().into(), method: d.req.method.clone(), path, status: 0, ms: 0, err: String::new(), tests: vec![] };
                if let TabKind::Runner(r) = &mut self.tabs[i].kind {
                    r.results.push(row);
                }
                if let Some(x) = self.run_of(&d, id) {
                    self.tabs[i].run = Some(id);
                    self.engine.send(x);
                }
            }
            Err(_) => self.runner_next(i),
        }
    }
    fn http_done(&mut self, d: crate::http::Done) {
        self.engine.finished(d.id);
        let cancelled = d.persist.first().is_some_and(|x| x == "\u{0}");
        let root = self.root();
        let env = self.env_name();
        let all = self.parked.iter_mut().flat_map(|(r, t)| t.0.iter_mut().map(move |x| (Some(r.clone()), x))).chain(self.tabs.iter_mut().map(|t| (None, t)));
        let mut owner = None;
        let mut runner = false;
        for (r, t) in all {
            if t.run != Some(d.id) {
                continue;
            }
            owner = Some(r.unwrap_or(root.clone()));
            t.run = None;
            if let TabKind::Runner(r) = &mut t.kind {
                if let Some(x) = r.results.last_mut() {
                    match &d.result {
                        Ok(o) => {
                            x.status = o.status;
                            x.ms = o.total.as_millis();
                        }
                        Err(e) => x.err = e.clone(),
                    }
                    x.tests = d.tests.clone();
                }
                runner = true;
                break;
            }
            if cancelled {
                t.err = Some("Dibatalkan".into());
                t.resp = None;
                break;
            }
            t.tests = d.tests.clone();
            t.logs = d.logs.clone();
            t.sent = Some(d.sent.clone());
            match d.result {
                Ok(r) => {
                    t.resp = Some(RespView::new(r));
                    t.err = None;
                }
                Err(e) => {
                    t.resp = None;
                    t.err = Some(e);
                }
            }
            break;
        }
        if let (Some(o), false) = (owner, cancelled) {
            let before = if o == root { self.env_map(&env) } else { VMap::new() };
            let s = self.session.entry(o.clone()).or_default();
            s.runtime = d.runtime;
            s.global = d.global;
            if o == root && !env.is_empty() {
                let diff: VMap = d.env.iter().filter(|(k, v)| before.get(*k) != Some(v)).map(|(k, v)| (k.clone(), v.clone())).collect();
                s.env.entry(env.clone()).or_default().extend(diff);
                if !d.persist.is_empty() {
                    self.persist_env(&env, &d.persist, &d.env);
                }
            }
            self.refresh_ctx();
        }
        if runner {
            if let Some(i) = self.tabs.iter().position(|t| matches!(&t.kind, TabKind::Runner(r) if r.running) && t.run.is_none()) {
                self.runner_next(i);
            }
        }
    }
    fn persist_env(&mut self, env: &str, keys: &[String], m: &VMap) {
        let k = self.key();
        let Some(c) = &mut self.col else { return };
        let Some(e) = c.envs.iter_mut().find(|e| e.env.name == env) else { return };
        for n in keys {
            let val = m.get(n).map(vars::show).unwrap_or_default();
            match e.env.vars.iter_mut().find(|x| &x.name == n) {
                Some(x) if x.secret => self.cfg.set_secret(&k, env, n, Some(&val)),
                Some(x) => x.value = val,
                None => e.env.vars.push(Kv::new(n.clone(), val)),
            }
        }
        let e = e.clone();
        let r = c.save_env(&e);
        self.res(r);
    }

    // ---------- git ----------
    pub fn creds(&self) -> Option<Creds> {
        let url = self.snap.remotes.iter().find(|r| self.snap.upstream.starts_with(&format!("{}/", r.0))).or(self.snap.remotes.first()).map(|r| r.1.clone())?;
        self.creds_for(&git::host_of(&url))
    }
    fn creds_for(&self, h: &str) -> Option<Creds> {
        if let Some(c) = self.mem_creds.as_ref().filter(|c| c.host == h) {
            return Some(c.clone());
        }
        let t = self.cfg.tokens.get(h)?;
        Some(Creds { host: h.into(), user: t["user"].as_str()?.into(), token: t["token"].as_str()?.into() })
    }
    pub fn git_dir(&self) -> PathBuf {
        if self.snap.repo { self.snap.root.clone() } else { self.root() }
    }
    pub fn run_git(&mut self, title: &str, cmds: Cmds) {
        self.run_git_in(title, cmds, None);
    }
    pub fn run_git_in(&mut self, title: &str, cmds: Cmds, stdin: Option<String>) {
        if cmds.is_empty() {
            return;
        }
        let dir = self.git_dir();
        let creds = self.creds();
        self.last_cmds = Some((title.into(), cmds.clone()));
        self.git.task(Task::Run { dir, title: title.into(), cmds, stdin, creds });
    }
    pub fn push_cmds(&self) -> Cmds {
        if self.snap.upstream.is_empty() {
            let r = self.snap.remotes.first().map(|r| r.0.clone()).unwrap_or("origin".into());
            vec![v(&["push", "-u", &r, "HEAD"])]
        } else {
            vec![v(&["push"])]
        }
    }
    pub fn git_push(&mut self) {
        if self.snap.remotes.is_empty() {
            return self.publish_form();
        }
        if self.snap.unborn {
            return self.note("Belum ada commit", "Buat commit pertama dulu, lalu Push.", true);
        }
        let c = self.push_cmds();
        self.run_git("Push", c);
    }
    pub fn publish_form(&mut self) {
        let name = self.col.as_ref().map(|c| collection::safe_name(&c.name).replace(' ', "-").to_lowercase()).unwrap_or_default();
        let has = self.creds_for("github.com").is_some();
        let mut tok = F::text("Token GitHub", "", if has { "Kosongkan untuk memakai token yang tersimpan" } else { "ghp_... dengan izin repo" });
        if let F::Text { secret, .. } = &mut tok {
            *secret = true;
        }
        self.form = Some(Form::new(
            "Publikasikan ke GitHub",
            "Kancil membuat repository baru di akunmu lalu mengirim semua commit. Sudah punya repository? Tambahkan alamatnya lewat Git, tab Remote.",
            "Buat dan push",
            vec![F::text("Nama repository", &name, ""), F::choice("Siapa yang bisa melihat", "1", &[("1", "Privat, hanya kamu dan yang diundang"), ("", "Publik, semua orang")]), tok, F::check("Ingat token di komputer ini", true)],
            Act::Publish,
        ));
    }
    pub fn login_form(&mut self, host: &str, retry: Option<(String, Cmds)>) {
        let user = self.creds_for(host).map(|c| c.user).unwrap_or_default();
        let mut tok = F::text("Token", "", "Personal access token, bukan password akun");
        if let F::Text { secret, .. } = &mut tok {
            *secret = true;
        }
        let note = if host == "github.com" { "GitHub butuh token. Buat di github.com/settings/tokens dengan scope \"repo\", lalu tempel di sini." } else { "Server ini butuh username dan token." };
        self.form = Some(Form::new(&format!("Masuk ke {host}"), note, "Masuk", vec![F::text("Username", &user, ""), tok, F::check("Ingat di komputer ini", true)], Act::Login { host: host.into(), retry }));
    }
    fn git_event(&mut self, e: Event) {
        match e {
            Event::Snap(d, s) => {
                self.git.busy = self.git.busy.saturating_sub(1);
                if d == self.root() || d == self.snap.root {
                    let head = self.snap.log.first().map(|c| c.hash.clone());
                    let changed = head != s.log.first().map(|c| c.hash.clone()) || self.snap.branch != s.branch || self.snap.files != s.files;
                    self.snap = *s;
                    self.gs.on_snapshot(&self.snap);
                    if changed {
                        self.reload();
                    }
                    if std::mem::take(&mut self.gs.auto_fetch) && !self.snap.remotes.is_empty() && self.snap.repo {
                        self.gs.silent_fetch = true;
                        self.run_git("Fetch otomatis", vec![v(&["fetch", "--all", "--prune"])]);
                    }
                }
            }
            Event::Ran(r) => {
                let silent = r.title == "Fetch otomatis";
                // pesan dihapus hanya setelah commit benar-benar jadi
                if r.ok && r.cmd.starts_with("git commit") {
                    self.gs.msg.clear();
                    self.gs.amend = false;
                }
                let small = r.ok && (r.title.starts_with("Siapkan") && r.title != "Siapkan Git" || r.title.starts_with("Batal siapkan"));
                if !r.quiet && !silent && !small {
                    if r.ok {
                        let line = r.out.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").chars().take(140).collect::<String>();
                        self.note(&format!("{} selesai", r.title), &line, false);
                    } else if git::is_auth_error(&r.out) {
                        let host = r.out.split("https://").nth(1).map(|x| git::host_of(&format!("https://{}", x.split(['\'', '/']).next().unwrap_or("")))).or_else(|| self.snap.remotes.first().map(|x| git::host_of(&x.1))).unwrap_or("github.com".into());
                        let retry = self.last_cmds.clone();
                        self.login_form(&host, retry);
                    } else if (r.out.contains("Need to specify how to reconcile") || r.out.contains("divergent branches")) && r.cmd.starts_with("git pull") {
                        let f = super::gitui::diverged_form(&self.snap);
                        self.git_form(f);
                    } else if r.out.contains("CONFLICT") {
                        self.gs.tab = super::gitui::GTab::Changes;
                        self.git_page = true;
                        self.note("Ada konflik", "Beberapa bagian diubah di dua tempat. Pilih versi yang dipakai di tab Perubahan.", true);
                    } else {
                        let a = git::advice(&r.out);
                        let n = if a.is_empty() { r.out.lines().filter(|l| !l.trim().is_empty() && !l.starts_with("hint:")).take(4).collect::<Vec<_>>().join("\n") } else { a.into() };
                        self.note(&format!("{} gagal", r.title), &n, true);
                    }
                }
                if !(silent && r.ok) {
                    self.gs.history.push(r);
                    if self.gs.history.len() > 200 {
                        self.gs.history.remove(0);
                    }
                }
            }
            Event::Text(k, t) => self.gs.on_text(k, t),
            Event::Cloned(p) => {
                self.git.busy = self.git.busy.saturating_sub(1);
                self.open_any(&p);
            }
        }
    }

    // ---------- dialog ----------
    pub fn pick_dir(&mut self, k: Pick) {
        self.pick(k)
    }
    pub fn pick(&mut self, k: Pick) {
        let tx = self.pick_tx.clone();
        let ctx = self.ctx.clone();
        let start = self.col.as_ref().map(|c| c.root.clone()).or_else(crate::config::home);
        std::thread::spawn(move || {
            let mut d = rfd::FileDialog::new();
            if let Some(s) = start {
                d = d.set_directory(s);
            }
            let r: Vec<PathBuf> = match &k {
                Pick::OpenCollection => d.set_title("Buka collection").pick_folder().into_iter().collect(),
                Pick::FormDir(_) => d.set_title("Pilih folder").pick_folder().into_iter().collect(),
                Pick::Import => d.set_title("Impor collection").add_filter("Bruno atau Postman (JSON)", &["json"]).pick_file().into_iter().collect(),
                Pick::Files(..) => d.set_title("Pilih file").pick_files().unwrap_or_default(),
                Pick::SaveBody(_, n) | Pick::Export(n) => d.set_title("Simpan").set_file_name(n.as_str()).save_file().into_iter().collect(),
            };
            let _ = tx.send((k, r));
            ctx.request_repaint();
        });
    }
    fn picked(&mut self, k: Pick, r: Vec<PathBuf>) {
        let Some(first) = r.first().cloned() else { return };
        match k {
            Pick::OpenCollection => self.open_any(&first),
            Pick::Import => self.import_form(first),
            Pick::FormDir(i) => {
                if let Some(F::Dir { val, .. }) = self.form.as_mut().and_then(|f| f.fields.get_mut(i)) {
                    *val = first.to_string_lossy().into_owned();
                }
            }
            Pick::SaveBody(b, _) => {
                let r = std::fs::write(&first, b).map_err(|e| e.to_string());
                if self.res(r).is_some() {
                    self.note("Response disimpan", &first.to_string_lossy(), false);
                }
            }
            Pick::Export(_) => {
                let Some(c) = &self.col else { return };
                let r = import::export_json(c).and_then(|t| collection::write(&first, &t));
                if self.res(r).is_some() {
                    self.note("Collection diekspor", &first.to_string_lossy(), false);
                }
            }
            Pick::Files(tab, id, row) => {
                let root = self.root();
                if let Some(TabKind::Doc(d)) = self.tabs.iter_mut().find(|t| t.id == tab).map(|t| &mut t.kind) {
                    // di dalam collection dipakai path relatif supaya jalan juga di komputer rekan
                    let s = r.iter().map(|p| p.strip_prefix(&root).unwrap_or(p).to_string_lossy().replace('\\', "/")).collect::<Vec<_>>();
                    if id == Id::unique("files") {
                        if row >= d.req.files.len() {
                            d.req.files.iter_mut().for_each(|f| f.enabled = false);
                            d.req.files.push(Kv { file: true, ..Kv::new("file", "") });
                        }
                        d.req.files[row].value = s[0].clone();
                    } else if let Some(k) = d.req.multipart.get_mut(row) {
                        k.value = s.join("|");
                    }
                }
            }
        }
    }
    pub fn base_dir() -> String {
        crate::config::home().map(|h| h.join("Kancil").to_string_lossy().into_owned()).unwrap_or_default()
    }
    fn import_form(&mut self, f: PathBuf) {
        let n = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.form = Some(Form::new("Impor collection", &format!("{n} akan diubah menjadi folder berisi file .bru, siap dibuka di Kancil maupun Bruno."), "Impor", vec![F::dir("Simpan di", App::base_dir())], Act::Import(f)));
    }
    pub fn new_request_form(&mut self, dir: PathBuf) {
        fn walk(l: &[Node], pre: &str, o: &mut Vec<(String, String)>) {
            for n in l {
                if let Kind::Folder(c) = &n.kind {
                    let t = format!("{pre}{}", n.name);
                    o.push((n.path.to_string_lossy().into_owned(), t.clone()));
                    walk(c, &format!("{t} / "), o);
                }
            }
        }
        let mut dirs = vec![(self.root().to_string_lossy().into_owned(), "Paling atas".to_string())];
        walk(self.col.as_ref().map(|c| &c.tree[..]).unwrap_or_default(), "", &mut dirs);
        let o = |a: &[(&str, &str)]| a.iter().map(|x| (x.0.to_string(), x.1.to_string())).collect();
        let mut f = Form::new(
            "Request baru",
            "",
            "Buat request",
            vec![
                F::Radio { label: "Jenis".into(), val: "http".into(), opts: o(&[("http", "HTTP"), ("graphql", "GraphQL")]) },
                F::text("Nama request", "", "Misalnya: Ambil daftar user"),
                F::Url { method: "GET".into(), val: String::new() },
                F::Choice { label: "Simpan di".into(), val: dir.to_string_lossy().into_owned(), opts: dirs },
                F::text("Nama file", "", "Sama dengan nama request"),
            ],
            Act::NewRequest(dir.clone()),
        );
        f.more = Some((3, false));
        f.vars = self.vars_in(&dir);
        self.form = Some(f);
    }
    pub fn target_dir(&self) -> PathBuf {
        self.tabs.get(self.cur).and_then(|t| t.path()).and_then(|p| p.parent()).map(Into::into).unwrap_or_else(|| self.root())
    }

    pub fn submit(&mut self, a: &Act, x: &[String]) -> Result<(), String> {
        let need = |s: &str, w: &str| if s.trim().is_empty() { Err(format!("{w} belum diisi")) } else { Ok(s.trim().to_string()) };
        let col = |s: &App| s.col.clone().ok_or("Belum ada collection terbuka".to_string());
        match a {
            Act::NewCollection => {
                let n = need(&x[0], "Nama")?;
                let r = collection::create(Path::new(&need(&x[1], "Lokasi")?), &n, if x[2] == "yml" { Fmt::Yml } else { Fmt::Bru })?;
                self.open_collection(&r);
                if !x[3].is_empty() {
                    self.git.task(Task::Run { dir: r, title: "Siapkan Git".into(), cmds: vec![v(&["init", "-b", "main"])], stdin: None, creds: None });
                }
            }
            Act::NewRequest(_) => {
                let c = col(self)?;
                let name = need(&x[1], "Nama request")?;
                let dir = PathBuf::from(&x[3]);
                let (method, url) = x[2].split_once(' ').unwrap_or(("GET", ""));
                let mut r = Request::new(&name, &x[0], 1);
                if import::is_curl(url) {
                    r = import::from_curl(url).ok_or("Perintah cURL itu tidak dikenali")?;
                    model::set(&mut r.meta, "name", &name);
                } else {
                    r.method = method.into();
                    r.url = url.into();
                    r.url_to_params();
                }
                let p = c.create_request(&dir, x[4].trim(), r)?;
                self.open.insert(dir);
                self.touch();
                self.open_path(&p);
            }
            Act::NewFolder(dir) => {
                let p = col(self)?.create_folder(dir, &need(&x[0], "Nama")?)?;
                self.open.insert(dir.clone());
                self.open.insert(p);
                self.touch();
            }
            Act::Rename(p) => {
                if self.tabs.iter().any(|t| t.dirty() && t.path().is_some_and(|q| q.starts_with(p))) {
                    return Err("Simpan dulu perubahan di tab yang terbuka".into());
                }
                let new = col(self)?.rename(p, &need(&x[0], "Nama")?)?;
                self.moved(p, &new);
            }
            Act::Delete(p) => {
                let r = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
                r.map_err(|e| e.to_string())?;
                self.tabs.retain(|t| !t.path().is_some_and(|q| q.starts_with(p)));
                self.cur = self.cur.min(self.tabs.len().saturating_sub(1));
                self.touch();
            }
            Act::Clone => {
                let u = need(&x[0], "Alamat repository")?;
                let dir = PathBuf::from(need(&x[1], "Lokasi")?);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let name = u.trim_end_matches('/').trim_end_matches(".git").rsplit(['/', ':']).next().unwrap_or("repo").to_string();
                if dir.join(&name).exists() {
                    return Err(format!("Folder {name} sudah ada di lokasi itu"));
                }
                let cmds = vec![v(&["clone", "--", &u, &name])];
                let creds = self.creds_for(&git::host_of(&u));
                self.last_cmds = Some((format!("Clone\u{0}{}", dir.display()), cmds.clone()));
                self.toast("Mengambil repository...", false);
                self.git.task(Task::Run { dir, title: "Clone".into(), cmds, stdin: None, creds });
            }
            Act::Import(f) => {
                let s = import::import_json(f, Path::new(&need(&x[0], "Lokasi")?))?;
                self.open_collection(&s.root);
                let n = if s.skipped.is_empty() { String::new() } else { format!("Dilewati karena jenisnya belum didukung: {}", s.skipped.join(", ")) };
                self.note(&format!("{} request diimpor", s.requests), &n, false);
            }
            Act::CloseTab(id) => {
                if let Some(i) = self.tabs.iter().position(|t| t.id == *id) {
                    self.close_tab(i);
                }
            }
            Act::Quit => {
                self.quit = true;
                self.ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Act::EnvNew(from) => {
                let c = col(self)?;
                let n = need(&x[0], "Nama")?;
                let p = c.env_path(&n);
                if p.exists() {
                    return Err("Nama itu sudah dipakai".into());
                }
                let mut e = from.as_ref().and_then(|f| c.envs.iter().find(|e| &e.env.name == f)).map(|e| e.env.clone()).unwrap_or_default();
                e.name = n.clone();
                c.save_env(&EnvFile { path: p, env: e })?;
                self.touch();
                self.set_env(&n);
                self.open_env(Some(n));
            }
            Act::EnvRename(old) => {
                let c = col(self)?;
                let n = need(&x[0], "Nama")?;
                let e = c.envs.iter().find(|e| &e.env.name == old).ok_or("Environment tidak ditemukan")?;
                let mut e2 = e.clone();
                e2.path = c.env_path(&n);
                e2.env.name = n.clone();
                if e2.path != e.path {
                    if e2.path.exists() {
                        return Err("Nama itu sudah dipakai".into());
                    }
                    std::fs::rename(&e.path, &e2.path).map_err(|e| e.to_string())?;
                    c.save_env(&e2)?;
                }
                let k = self.key();
                if let Some(o) = self.cfg.secrets.get_mut(&k).and_then(|r| r.as_object_mut()) {
                    if let Some(s) = o.shift_remove(old) {
                        o.insert(n.clone(), s);
                    }
                }
                self.touch();
                self.set_env(&n);
                self.open_env(Some(n));
            }
            Act::EnvDelete(n) => {
                let c = col(self)?;
                if let Some(e) = c.envs.iter().find(|e| &e.env.name == n) {
                    std::fs::remove_file(&e.path).map_err(|e| e.to_string())?;
                }
                self.touch();
                self.open_env(None);
            }
            Act::Git(b) => {
                let c = b(x);
                if c.iter().flatten().any(|a| a == "\u{0}") {
                    return Err("Isian wajib masih kosong".into());
                }
                let t = self.form_title.take().unwrap_or("Git".into());
                self.run_git(&t, c);
            }
            Act::Login { host, retry } => {
                let c = Creds { host: host.clone(), user: need(&x[0], "Username")?, token: need(&x[1], "Token")? };
                if x[2].is_empty() {
                    self.mem_creds = Some(c.clone());
                } else {
                    self.cfg.tokens.insert(host.clone(), serde_json::json!({"user": c.user, "token": c.token}));
                    self.cfg.save();
                }
                if let Some((t, cmds)) = retry {
                    match t.split_once('\u{0}') {
                        Some((t, dir)) => self.git.task(Task::Run { dir: dir.into(), title: t.into(), cmds: cmds.clone(), stdin: None, creds: Some(c) }),
                        None => self.run_git(t, cmds.clone()),
                    }
                }
            }
            Act::Publish => {
                let n = need(&x[0], "Nama repository")?;
                if self.snap.unborn || !self.snap.repo {
                    return Err("Buat commit pertama dulu di tab Perubahan".into());
                }
                let c = if x[2].trim().is_empty() { self.creds_for("github.com").ok_or("Token belum diisi")? } else { Creds { host: "github.com".into(), user: "git".into(), token: x[2].trim().into() } };
                if x[3].is_empty() {
                    self.mem_creds = Some(c.clone());
                } else {
                    self.cfg.tokens.insert("github.com".into(), serde_json::json!({"user": c.user, "token": c.token}));
                    self.cfg.save();
                }
                let dir = self.git_dir();
                self.git.task(Task::CreateRepo { dir, name: n, private: !x[1].is_empty(), creds: c });
            }
        }
        Ok(())
    }
    /// Setelah rename atau pindah: sesuaikan path tab yang terbuka.
    pub fn moved(&mut self, from: &Path, to: &Path) {
        for t in &mut self.tabs {
            if let TabKind::Doc(d) = &mut t.kind {
                if let Ok(r) = d.path.strip_prefix(from) {
                    d.path = if r.as_os_str().is_empty() { to.into() } else { to.join(r) };
                    if !d.dirty() {
                        if let Ok(n) = Doc::load(&d.path, d.fmt, d.scope) {
                            **d = n;
                        }
                    }
                }
            }
        }
        if self.open.remove(from) {
            self.open.insert(to.into());
        }
        self.touch();
    }

    // ---------- palet ----------
    pub fn palette_items(&self, q: &str) -> Vec<(&'static str, String, String, Go)> {
        let q = q.trim().to_lowercase();
        let hit = |s: &str| q.split_whitespace().all(|w| s.to_lowercase().contains(w));
        let mut o: Vec<(&'static str, String, String, Go)> = vec![];
        fn go(n: &[Node], at: &str, o: &mut Vec<(&'static str, String, String, Go)>, hit: &dyn Fn(&str) -> bool) {
            for x in n {
                match &x.kind {
                    Kind::Folder(c) => go(c, &if at.is_empty() { x.name.clone() } else { format!("{at} / {}", x.name) }, o, hit),
                    Kind::Request { method, url, .. } if o.len() < 60 && hit(&format!("{method} {} {url} {at}", x.name)) => {
                        let m = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"].iter().find(|m| *m == method).copied().unwrap_or("REQ");
                        o.push((m, x.name.clone(), at.into(), Go::Open(x.path.clone())));
                    }
                    _ => {}
                }
            }
        }
        if let Some(c) = &self.col {
            go(&c.tree, "", &mut o, &hit);
            for e in &c.envs {
                if !q.is_empty() && hit(&format!("environment {}", e.env.name)) {
                    o.push((ic::WORLD, format!("Pakai environment {}", e.env.name), String::new(), Go::Env(e.env.name.clone())));
                }
            }
        }
        for (i, l, k, c, need) in [
            (ic::SEND, "Kirim request", "Ctrl Enter", Cmd::Send, true),
            (ic::DEVICE_FLOPPY, "Simpan", "Ctrl S", Cmd::Save, true),
            (ic::FILE_PLUS, "Request baru", "Ctrl N", Cmd::NewRequest, true),
            (ic::FOLDER_PLUS, "Folder baru", "", Cmd::NewFolder, true),
            (ic::GIT_BRANCH, "Buka Git", "Ctrl G", Cmd::GitPage, true),
            (ic::ARROW_UP, "Git push", "", Cmd::Push, true),
            (ic::ARROW_DOWN, "Git pull", "", Cmd::Pull, true),
            (ic::REFRESH, "Git fetch", "", Cmd::Fetch, true),
            (ic::WORLD, "Kelola environment", "Ctrl E", Cmd::EnvPage, true),
            (ic::PLAYER_PLAY, "Jalankan semua request", "", Cmd::RunAll, true),
            (ic::ADJUSTMENTS_HORIZONTAL, "Setelan collection", "", Cmd::ColSettings, true),
            (ic::UPLOAD, "Ekspor collection ke JSON Bruno", "", Cmd::Export, true),
            (ic::FOLDER_OPEN, "Buka collection", "Ctrl O", Cmd::OpenCol, false),
            (ic::PLUS, "Collection baru", "", Cmd::NewCol, false),
            (ic::DOWNLOAD, "Impor dari Bruno atau Postman", "", Cmd::Import, false),
            (ic::GIT_FORK, "Clone dari GitHub", "", Cmd::Clone, false),
            (if self.cfg.day { ic::MOON } else { ic::SUN }, "Ganti tema", "", Cmd::Theme, false),
            (ic::SETTINGS, "Pengaturan", "Ctrl ,", Cmd::Settings, false),
        ] {
            if (!need || self.col.is_some()) && hit(l) {
                o.push((i, l.into(), k.into(), Go::Cmd(c)));
            }
        }
        for r in &self.cfg.recent {
            if !q.is_empty() && Path::new(r) != self.root() && hit(&format!("collection {r}")) {
                o.push((ic::FOLDER, format!("Buka {}", Path::new(r).file_name().unwrap_or_default().to_string_lossy()), "collection".into(), Go::Col(r.into())));
            }
        }
        o
    }
    pub fn go(&mut self, g: Go, _ctx: &Context) {
        match g {
            Go::Open(p) => self.open_path(&p),
            Go::Env(n) => self.set_env(&n),
            Go::Col(p) => self.open_collection(&p),
            Go::Cmd(c) => self.cmd(c),
        }
    }
    pub fn cmd(&mut self, c: Cmd) {
        let need = !matches!(c, Cmd::Theme | Cmd::OpenCol | Cmd::NewCol | Cmd::Import | Cmd::Clone | Cmd::Settings);
        if need && self.col.is_none() {
            return;
        }
        match c {
            Cmd::NewRequest => {
                let d = self.target_dir();
                self.new_request_form(d)
            }
            Cmd::NewFolder => self.form = Some(Form::new("Folder baru", "", "Buat folder", vec![F::text("Nama", "", "Misalnya: Auth")], Act::NewFolder(self.root()))),
            Cmd::Save => self.save(),
            Cmd::Send => self.send(),
            Cmd::GitPage => {
                self.git_page = !self.git_page;
                if self.git_page {
                    let r = self.root();
                    self.git.task(Task::Refresh(r));
                }
            }
            Cmd::EnvPage => self.open_env(None),
            Cmd::Theme => {
                self.set_theme(!self.cfg.day);
                self.cfg.save();
            }
            Cmd::OpenCol => self.pick(Pick::OpenCollection),
            Cmd::NewCol => {
                self.form = Some(Form::new(
                    "Collection baru",
                    "Setiap request disimpan sebagai file teks, jadi mudah dilacak dengan Git.",
                    "Buat collection",
                    vec![
                        F::text("Nama", "", "Misalnya: API Toko"),
                        F::dir("Simpan di", App::base_dir()),
                        F::choice("Format file", "bru", &[("bru", ".bru, cocok dengan semua versi Bruno"), ("yml", "YAML (OpenCollection), untuk Bruno 3 ke atas")]),
                        F::check("Siapkan Git di folder ini", true),
                    ],
                    Act::NewCollection,
                ))
            }
            Cmd::Import => self.pick(Pick::Import),
            Cmd::Clone => self.form = Some(Form::new("Clone repository", "Ambil collection yang sudah ada di GitHub atau server Git lain.", "Clone", vec![F::text("Alamat repository", "", "https://github.com/nama/repo.git"), F::dir("Simpan di", App::base_dir())], Act::Clone)),
            Cmd::Settings => self.show_settings = true,
            Cmd::Pull => self.run_git("Pull", vec![v(&["pull"])]),
            Cmd::Push => self.git_push(),
            Cmd::Fetch => self.run_git("Fetch", vec![v(&["fetch", "--all", "--prune"])]),
            Cmd::RunAll => {
                let r = self.root();
                self.start_runner(&r)
            }
            Cmd::Export => {
                let n = format!("{}.json", collection::safe_name(&self.col.as_ref().unwrap().name));
                self.pick(Pick::Export(n))
            }
            Cmd::ColSettings => {
                let r = self.root();
                self.open_scope(&r)
            }
        }
    }
    fn keys(&mut self, ctx: &Context) {
        if self.form.is_some() || self.show_settings {
            return;
        }
        let k = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        let c = Modifiers::COMMAND;
        if k(c, Key::K) || k(c, Key::P) {
            self.palette = if self.palette.is_some() { None } else { Some(Default::default()) };
        }
        if self.palette.is_some() {
            return;
        }
        for (key, cmd) in [
            (Key::Enter, Cmd::Send), (Key::S, Cmd::Save), (Key::N, Cmd::NewRequest), (Key::G, Cmd::GitPage),
            (Key::E, Cmd::EnvPage), (Key::O, Cmd::OpenCol), (Key::Comma, Cmd::Settings),
        ] {
            if k(c, key) {
                self.cmd(cmd);
            }
        }
        if k(c, Key::W) && !self.git_page {
            self.ask_close(self.cur);
        }
        if k(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) && !self.tabs.is_empty() {
            self.cur = (self.cur + self.tabs.len() - 1) % self.tabs.len();
        } else if k(Modifiers::CTRL, Key::Tab) && !self.tabs.is_empty() {
            self.cur = (self.cur + 1) % self.tabs.len();
        }
    }

    // ---------- bingkai jendela ----------
    fn titlebar(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let bar = ui.interact(r, Id::unique("bar"), Sense::click_and_drag());
        let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        if bar.drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if bar.double_clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max));
        }
        // palet perintah di tengah
        let pw = (r.width() * 0.32).clamp(220.0, 420.0);
        let pr = Rect::from_center_size(r.center(), vec2(pw, 30.0));
        let pal = ui.interact(pr, Id::unique("palet-tombol"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().rect(pr, 10.0, if pal.hovered() { p().raised } else { p().sheet }, Stroke::new(1.0, p().line), StrokeKind::Inside);
        ui.painter().text(pr.left_center() + vec2(16.0, 0.0), Align2::CENTER_CENTER, ic::SEARCH, FontId::new(14.0, theme::icons()), p().faint);
        ui.painter().text(pr.left_center() + vec2(29.0, 0.0), Align2::LEFT_CENTER, "Cari", theme::body(13.0), p().mute);
        keycap(ui, pr.right_center() - vec2(6.0, 0.0), "Ctrl K");
        if pal.clicked() {
            self.palette = Some(Default::default());
        }

        let mut left = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(r.min, pos2(pr.left() - 10.0, r.bottom()))).layout(Layout::left_to_right(Align::Center)));
        left.add_space(14.0);
        let (m, _) = left.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
        if let Some(t) = &self.mark {
            left.painter().image(t.id(), m.expand(3.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        let name = self.col.as_ref().map(|c| c.name.clone());
        let lab = name.clone().unwrap_or("Kancil".into());
        let mut j = text::LayoutJob::simple_singleline(lab, FontId::new(15.0, theme::display()), p().text);
        j.wrap = text::TextWrapping::truncate_at_width(230.0);
        let g = left.painter().layout_job(j);
        let (cr, resp) = left.allocate_exact_size(g.size() + vec2(36.0, 12.0), Sense::click());
        if resp.hovered() {
            left.painter().rect_filled(cr, 9.0, p().raised);
        }
        left.painter().galley(cr.left_center() + vec2(9.0, -g.size().y / 2.0), g, p().text);
        left.painter().text(cr.right_center() - vec2(13.0, 0.0), Align2::CENTER_CENTER, ic::CHEVRON_DOWN, FontId::new(14.0, theme::icons()), p().mute);
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let mut go = None;
        menu(&resp, |ui| {
            let here = self.root();
            for r in self.cfg.recent.iter().take(8) {
                let pth = Path::new(r);
                let on = pth == here;
                if item_c(ui, if on { ic::CHECK } else { ic::FOLDER }, &pth.file_name().unwrap_or_default().to_string_lossy(), &shorten(pth.parent().unwrap_or(pth)), p().text).clicked() && !on {
                    go = Some(Go::Col(r.into()));
                }
            }
            if !self.cfg.recent.is_empty() {
                sep(ui);
            }
            for (i, l, c) in [(ic::PLUS, "Collection baru", Cmd::NewCol), (ic::FOLDER_OPEN, "Buka folder collection", Cmd::OpenCol), (ic::GIT_FORK, "Clone dari GitHub", Cmd::Clone), (ic::DOWNLOAD, "Impor Bruno atau Postman", Cmd::Import)] {
                if item(ui, i, l).clicked() {
                    go = Some(Go::Cmd(c));
                }
            }
            if self.col.is_some() {
                sep(ui);
                if item(ui, ic::ADJUSTMENTS_HORIZONTAL, "Setelan collection").clicked() {
                    go = Some(Go::Cmd(Cmd::ColSettings));
                }
                if item(ui, ic::UPLOAD, "Ekspor ke JSON Bruno").clicked() {
                    go = Some(Go::Cmd(Cmd::Export));
                }
            }
        });
        if let Some(g) = go {
            let c = ui.ctx().clone();
            self.go(g, &c);
        }

        let mut right = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(pos2(pr.right() + 10.0, r.top()), r.max)).layout(Layout::right_to_left(Align::Center)));
        right.spacing_mut().item_spacing.x = 0.0;
        for (k, tip) in [(0, "Tutup"), (1, if max { "Kecilkan" } else { "Penuhi layar" }), (2, "Sembunyikan")] {
            let (b, resp) = right.allocate_exact_size(vec2(44.0, r.height()), Sense::click());
            if resp.hovered() {
                right.painter().rect_filled(b, 0.0, if k == 0 { p().cabai } else { p().raised });
            }
            let c = b.center();
            let s = Stroke::new(1.2, if resp.hovered() && k == 0 { p().ink } else { p().mute });
            let q = right.painter();
            match k {
                0 => {
                    q.line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], s);
                    q.line_segment([c + vec2(4.5, -4.5), c + vec2(-4.5, 4.5)], s);
                }
                1 => {
                    q.rect_stroke(Rect::from_center_size(c, Vec2::splat(if max { 8.0 } else { 9.5 })), 2.0, s, StrokeKind::Middle);
                }
                _ => {
                    q.hline(c.x - 5.0..=c.x + 5.0, c.y, s);
                }
            }
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, tip));
            if resp.clicked() {
                ui.ctx().send_viewport_cmd(match k {
                    0 => ViewportCommand::Close,
                    1 => ViewportCommand::Maximized(!max),
                    _ => ViewportCommand::Minimized(true),
                });
            }
        }
        right.add_space(6.0);
        right.spacing_mut().item_spacing.x = 4.0;
        if icon_btn(&mut right, ic::SETTINGS, "Pengaturan").clicked() {
            self.show_settings = true;
        }
        if icon_btn(&mut right, if self.cfg.day { ic::MOON } else { ic::SUN }, "Ganti tema").clicked() {
            self.cmd(Cmd::Theme);
        }
        if self.col.is_some() {
            right.add_space(4.0);
            self.env_picker(&mut right);
        }
    }
    fn env_picker(&mut self, ui: &mut Ui) {
        let cur = self.env_name();
        let lab = if cur.is_empty() { "Tanpa environment".to_string() } else { cur.clone() };
        let r = drop_btn(ui, &lab, if cur.is_empty() { p().mute } else { p().text }, theme::strong(13.0), 0.0).on_hover_text("Environment aktif");
        let envs: Vec<String> = self.col.iter().flat_map(|c| c.envs.iter().map(|e| e.env.name.clone())).collect();
        let mut set = None;
        let mut manage = false;
        menu(&r, |ui| {
            for e in &envs {
                if item(ui, if *e == cur { ic::CHECK } else { "" }, e).clicked() {
                    set = Some(e.clone());
                }
            }
            if item_c(ui, if cur.is_empty() { ic::CHECK } else { "" }, "Tanpa environment", "", p().mute).clicked() {
                set = Some(String::new());
            }
            sep(ui);
            manage = item(ui, ic::ADJUSTMENTS_HORIZONTAL, "Kelola environment").clicked();
        });
        if let Some(e) = set {
            self.set_env(&e);
        }
        if manage {
            self.open_env(None);
        }
    }
    fn resize_edges(&self, ctx: &Context) {
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) {
            return;
        }
        let r = ctx.content_rect();
        let Some(m) = ctx.input(|i| i.pointer.latest_pos()) else { return };
        let e = 5.0;
        let (l, rr, t, b) = (m.x < r.left() + e, m.x > r.right() - e, m.y < r.top() + e, m.y > r.bottom() - e);
        use viewport::ResizeDirection as D;
        let (d, c) = match (l, rr, t, b) {
            (true, _, true, _) => (D::NorthWest, CursorIcon::ResizeNwSe),
            (_, true, _, true) => (D::SouthEast, CursorIcon::ResizeNwSe),
            (_, true, true, _) => (D::NorthEast, CursorIcon::ResizeNeSw),
            (true, _, _, true) => (D::SouthWest, CursorIcon::ResizeNeSw),
            (true, ..) => (D::West, CursorIcon::ResizeHorizontal),
            (_, true, ..) => (D::East, CursorIcon::ResizeHorizontal),
            (_, _, true, _) => (D::North, CursorIcon::ResizeVertical),
            (_, _, _, true) => (D::South, CursorIcon::ResizeVertical),
            _ => return,
        };
        ctx.set_cursor_icon(c);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }

    fn poll(&mut self, ctx: &Context) {
        while let Ok(d) = self.engine.rx.try_recv() {
            self.http_done(d);
        }
        while let Ok(e) = self.git.rx.try_recv() {
            self.git_event(e);
        }
        while let Ok((k, r)) = self.pick_rx.try_recv() {
            self.picked(k, r);
        }
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            {
                let p = f.path().to_path_buf();
                if p.is_dir() {
                    self.open_any(&p);
                } else if p.extension().is_some_and(|e| e == "json") {
                    self.import_form(p);
                }
            }
        }
        // saat jendela kembali aktif, cek perubahan dari editor lain atau Bruno
        let f = ctx.input(|i| i.focused);
        if f && !self.focused {
            if let Some(c) = &self.col {
                if collection::stamp(&c.root) != c.stamp {
                    self.touch();
                }
            }
        }
        self.focused = f;
        // environment disimpan sambil mengetik; status Git cukup disegarkan setelah selesai
        if self.gs.stale && ctx.memory(|m| m.focused().is_none()) {
            self.gs.stale = false;
            let r = self.root();
            self.git.task(Task::Refresh(r));
        }
        if let Some((id, row)) = self.file_pick.take() {
            if let Some(t) = self.tabs.get(self.cur) {
                let k = Pick::Files(t.id, id, row);
                self.pick(k);
            }
        }
        self.cfg.zoom = ctx.zoom_factor();
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit {
            let n = self.tabs.iter().chain(self.parked.values().flat_map(|x| &x.0)).filter(|t| t.dirty()).count();
            if n > 0 {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.form = Some(Form::new("Keluar tanpa menyimpan?", &format!("{n} request punya perubahan yang belum disimpan."), "Keluar tanpa menyimpan", vec![], Act::Quit).danger());
            }
        }
    }
    pub fn git_form(&mut self, f: Form) {
        self.form_title = Some(f.ok.clone());
        self.form = Some(f);
    }
}

fn strip_unc(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(r) if !r.starts_with("UNC") => r.into(),
        _ => p,
    }
}
pub fn shorten(p: &Path) -> String {
    let s = p.to_string_lossy().into_owned();
    let s = match crate::config::home().map(|h| h.to_string_lossy().into_owned()) {
        Some(h) if s.starts_with(&h) => format!("~{}", &s[h.len()..]),
        _ => s,
    };
    let n = s.chars().count();
    if n > 34 { format!("...{}", s.chars().skip(n - 31).collect::<String>()) } else { s }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _f: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        self.keys(&ctx);
        self.resize_edges(&ctx);
        let base = Frame::new().fill(p().base);
        Panel::top("judul").exact_size(46.0).frame(base).show_separator_line(false).show(ui, |ui| self.titlebar(ui));
        if self.col.is_none() {
            CentralPanel::no_frame().frame(base).show(ui, |ui| side::welcome(self, ui));
        } else {
            let sp = Panel::left("samping").resizable(true).default_size(self.cfg.side).size_range(210.0..=460.0).frame(base.inner_margin(Margin { left: 10, right: 6, top: 0, bottom: 10 })).show_separator_line(false).show(ui, |ui| side::show(self, ui));
            self.cfg.side = sp.response.rect.width();
            CentralPanel::no_frame().frame(base.inner_margin(Margin { left: 2, right: 10, top: 0, bottom: 10 })).show(ui, |ui| work::show(self, ui));
        }
        if !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("tepi"))).rect_stroke(ctx.content_rect(), 0.0, Stroke::new(1.0, p().line), StrokeKind::Inside);
        }
        forms::show(self, &ctx);
        forms::settings(self, &ctx);
        forms::palette(self, &ctx);
        super::varpop::show(self, &ctx);
        forms::toasts(self, &ctx);
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.cfg.save();
    }
}
