//! Collection di disk: struktur folder yang sama dengan Bruno.
use crate::bru::{self, Env, Kv};
use crate::model::{self, Fmt, Request, Scope};
use crate::{vars, yaml};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub path: PathBuf,
    pub seq: Option<f64>,
    pub kind: Kind,
}
#[derive(Clone, Debug)]
pub enum Kind {
    Folder(Vec<Node>),
    Request { method: String, ty: String, url: String },
    Broken(String),
}
impl Node {
    pub fn is_folder(&self) -> bool {
        matches!(self.kind, Kind::Folder(_))
    }
    pub fn count(&self) -> usize {
        match &self.kind {
            Kind::Folder(c) => c.iter().map(|n| n.count()).sum(),
            _ => 1,
        }
    }
}

#[derive(Clone, Debug)]
pub struct EnvFile {
    pub path: PathBuf,
    pub env: Env,
}

/// Satu dokumen terbuka (request, folder, atau collection).
#[derive(Clone, Debug)]
pub struct Doc {
    pub path: PathBuf,
    pub fmt: Fmt,
    pub scope: Scope,
    pub text: String,
    pub saved: Request,
    pub req: Request,
}
impl Doc {
    pub fn load(path: &Path, fmt: Fmt, scope: Scope) -> Result<Doc, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let r = model::parse(fmt, scope, &text)?;
        Ok(Doc { path: path.into(), fmt, scope, text, saved: r.clone(), req: r })
    }
    pub fn dirty(&self) -> bool {
        self.req != self.saved
    }
    pub fn rendered(&self) -> String {
        let orig = (!self.text.is_empty()).then_some((self.text.as_str(), &self.saved));
        model::render(self.fmt, self.scope, orig, &self.req)
    }
    pub fn save(&mut self) -> Result<(), String> {
        let t = self.rendered();
        write(&self.path, &t)?;
        self.saved = self.req.clone();
        self.text = t;
        Ok(())
    }
}

/// Tulis lewat file sementara supaya file asli tidak rusak bila proses terputus.
pub fn write(p: &Path, t: &str) -> Result<(), String> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("kancil-tmp");
    fs::write(&tmp, t).and_then(|_| fs::rename(&tmp, p)).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("{}: {e}", p.display())
    })
}

#[derive(Clone, Debug)]
pub struct Collection {
    pub root: PathBuf,
    pub name: String,
    pub fmt: Fmt,
    pub tree: Vec<Node>,
    pub envs: Vec<EnvFile>,
    pub dotenv: HashMap<String, String>,
    pub stamp: u64,
}

pub fn detect(dir: &Path) -> Option<Fmt> {
    if dir.join("opencollection.yml").is_file() {
        Some(Fmt::Yml)
    } else if dir.join("bruno.json").is_file() {
        Some(Fmt::Bru)
    } else {
        None
    }
}
/// Cari collection di sebuah folder, termasuk repo yang menyimpan beberapa collection.
pub fn find(dir: &Path, depth: u8) -> Vec<PathBuf> {
    if detect(dir).is_some() {
        return vec![dir.into()];
    }
    if depth == 0 {
        return vec![];
    }
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() && !skip(&e.file_name().to_string_lossy()))
        .flat_map(|e| find(&e.path(), depth - 1))
        .collect();
    v.sort();
    v
}
fn skip(n: &str) -> bool {
    n.starts_with('.') || n == "node_modules"
}

impl Collection {
    pub fn open(root: &Path) -> Result<Collection, String> {
        let fmt = detect(root).ok_or("Folder ini bukan collection Bruno (tidak ada bruno.json atau opencollection.yml)")?;
        let mut name = root.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if fmt == Fmt::Bru {
            let t = fs::read_to_string(root.join("bruno.json")).map_err(|e| e.to_string())?;
            let j: serde_json::Value = serde_json::from_str(&t).map_err(|e| format!("bruno.json: {e}"))?;
            if let Some(n) = j["name"].as_str() {
                name = n.into();
            }
        } else if let Ok(d) = Doc::load(&root.join("opencollection.yml"), fmt, Scope::Collection) {
            if !d.req.name().is_empty() {
                name = d.req.name().into();
            }
        }
        let mut c = Collection { root: root.into(), name, fmt, tree: vec![], envs: vec![], dotenv: HashMap::new(), stamp: 0 };
        c.reload();
        Ok(c)
    }
    pub fn reload(&mut self) {
        self.tree = scan(&self.root, self.fmt, true);
        self.envs = self.load_envs();
        self.dotenv = fs::read_to_string(self.root.join(".env")).map(|s| vars::parse_dotenv(&s)).unwrap_or_default();
        self.stamp = stamp(&self.root);
    }
    pub fn env_dir(&self) -> PathBuf {
        self.root.join("environments")
    }
    fn load_envs(&self) -> Vec<EnvFile> {
        let mut v = vec![];
        for e in fs::read_dir(self.env_dir()).into_iter().flatten().flatten() {
            let p = e.path();
            if Fmt::of(&p) != Some(self.fmt) {
                continue;
            }
            let n = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let Ok(t) = fs::read_to_string(&p) else { continue };
            let env = if self.fmt == Fmt::Bru { bru::parse_env(&n, &t) } else { yaml::parse_env(&n, &t) };
            v.push(EnvFile { env: env.unwrap_or(Env { name: n, ..Default::default() }), path: p });
        }
        v.sort_by_key(|e| e.env.name.to_lowercase());
        v
    }
    pub fn save_env(&self, e: &EnvFile) -> Result<(), String> {
        let orig = fs::read_to_string(&e.path).ok();
        let t = if self.fmt == Fmt::Bru { bru::write_env(&e.env, orig.as_deref()) } else { yaml::write_env(&e.env, orig.as_deref()) };
        write(&e.path, &t)
    }
    pub fn env_path(&self, name: &str) -> PathBuf {
        self.env_dir().join(format!("{}.{}", safe_name(name), self.fmt.ext()))
    }
    /// Variabel env, mengikuti `extends`.
    pub fn env_vars(&self, name: &str) -> Vec<Kv> {
        fn go(c: &Collection, n: &str, d: u8, out: &mut Vec<Kv>) {
            if let Some(e) = c.envs.iter().find(|e| e.env.name == n) {
                if d > 0 {
                    for p in &e.env.extends {
                        go(c, p, d - 1, out);
                    }
                }
                for k in &e.env.vars {
                    out.retain(|x| x.name != k.name);
                    out.push(k.clone());
                }
            }
        }
        let mut v = vec![];
        go(self, name, 5, &mut v);
        v
    }
    pub fn scope_file(&self, dir: &Path) -> (PathBuf, Scope) {
        let (f, s) = match (self.fmt, dir == self.root) {
            (Fmt::Bru, true) => ("collection.bru", Scope::Collection),
            (Fmt::Bru, false) => ("folder.bru", Scope::Folder),
            (Fmt::Yml, true) => ("opencollection.yml", Scope::Collection),
            (Fmt::Yml, false) => ("folder.yml", Scope::Folder),
        };
        (dir.join(f), s)
    }
    pub fn scope_doc(&self, dir: &Path) -> Result<Doc, String> {
        let (p, s) = self.scope_file(dir);
        if p.is_file() {
            return Doc::load(&p, self.fmt, s);
        }
        let mut r = Request { body_mode: "none".into(), auth_mode: if s == Scope::Folder { "inherit" } else { "none" }.into(), ..Default::default() };
        if s == Scope::Folder {
            r.meta = folder_meta(&dir.file_name().unwrap_or_default().to_string_lossy(), None, self.fmt);
        }
        Ok(Doc { path: p, fmt: self.fmt, scope: s, text: String::new(), saved: r.clone(), req: r })
    }
    /// Collection lalu folder-folder induk, dari luar ke dalam.
    pub fn chain(&self, file: &Path) -> Vec<(String, Request)> {
        let mut dirs = vec![];
        let mut d = file.parent();
        while let Some(x) = d {
            dirs.push(x.to_path_buf());
            if x == self.root {
                break;
            }
            d = x.parent();
        }
        dirs.reverse();
        dirs.iter()
            .filter(|d| d.starts_with(&self.root))
            .filter_map(|d| Some((d.file_name()?.to_string_lossy().into_owned(), self.scope_doc(d).ok()?.req)))
            .collect()
    }
    fn next_seq(&self, dir: &Path) -> i64 {
        scan(dir, self.fmt, false).iter().filter(|n| !n.is_folder()).filter_map(|n| n.seq).fold(0.0, f64::max) as i64 + 1
    }
    fn free_path(&self, dir: &Path, name: &str, ext: &str) -> PathBuf {
        let n = safe_name(name);
        let mk = |s: &str| dir.join(if ext.is_empty() { s.to_string() } else { format!("{s}.{ext}") });
        let mut p = mk(&n);
        let mut i = 1;
        while p.exists() {
            i += 1;
            p = mk(&format!("{n} {i}"));
        }
        p
    }
    /// `file` kosong berarti nama filenya mengikuti nama request.
    pub fn create_request(&self, dir: &Path, file: &str, mut r: Request) -> Result<PathBuf, String> {
        model::set(&mut r.meta, "seq", self.next_seq(dir).to_string());
        let file = file.strip_suffix(&format!(".{}", self.fmt.ext())).unwrap_or(file);
        let p = self.free_path(dir, if file.is_empty() { r.name() } else { file }, self.fmt.ext());
        write(&p, &model::render(self.fmt, Scope::Request, None, &r))?;
        Ok(p)
    }
    pub fn create_folder(&self, dir: &Path, name: &str) -> Result<PathBuf, String> {
        let p = self.free_path(dir, name, "");
        fs::create_dir_all(&p).map_err(|e| e.to_string())?;
        let r = Request { meta: folder_meta(name, None, self.fmt), auth_mode: "inherit".into(), body_mode: "none".into(), ..Default::default() };
        write(&self.scope_file(&p).0, &model::render(self.fmt, Scope::Folder, None, &r))?;
        Ok(p)
    }
    pub fn rename(&self, p: &Path, name: &str) -> Result<PathBuf, String> {
        let dir = p.parent().ok_or("tanpa folder induk")?;
        let folder = p.is_dir();
        let ext = if folder { "" } else { self.fmt.ext() };
        let want = dir.join(if folder { safe_name(name) } else { format!("{}.{ext}", safe_name(name)) });
        // di Windows, ganti huruf besar-kecil menunjuk file yang sama
        let same = want == p || want.to_string_lossy().to_lowercase() == p.to_string_lossy().to_lowercase();
        let new = if same { want } else { self.free_path(dir, name, ext) };
        if new != p {
            fs::rename(p, &new).map_err(|e| e.to_string())?;
        }
        let mut d = if folder { self.scope_doc(&new)? } else { Doc::load(&new, self.fmt, Scope::Request)? };
        model::set(&mut d.req.meta, "name", name);
        d.save()?;
        Ok(new)
    }
    pub fn duplicate(&self, p: &Path) -> Result<PathBuf, String> {
        let dir = p.parent().ok_or("tanpa folder induk")?;
        if p.is_dir() {
            let n = format!("{} salinan", self.scope_doc(p)?.req.name());
            let to = self.free_path(dir, &n, "");
            copy_dir(p, &to).map_err(|e| e.to_string())?;
            return self.rename(&to, &n);
        }
        let mut d = Doc::load(p, self.fmt, Scope::Request)?;
        let n = format!("{} salinan", d.req.name());
        d.path = self.free_path(dir, &n, self.fmt.ext());
        model::set(&mut d.req.meta, "name", n);
        model::set(&mut d.req.meta, "seq", self.next_seq(dir).to_string());
        d.save()?;
        Ok(d.path)
    }
    /// Pindahkan ke `dir`, diletakkan sebelum `before` (atau di akhir), lalu urutkan ulang `seq`.
    pub fn move_to(&self, p: &Path, dir: &Path, before: Option<&Path>) -> Result<PathBuf, String> {
        if dir.starts_with(p) {
            return Err("Folder tidak bisa dipindah ke dalam dirinya sendiri".into());
        }
        let folder = p.is_dir();
        let mut new = p.to_path_buf();
        if p.parent() != Some(dir) {
            let stem = if folder { p.file_name() } else { p.file_stem() }.unwrap_or_default().to_string_lossy().into_owned();
            new = self.free_path(dir, &stem, if folder { "" } else { self.fmt.ext() });
            fs::rename(p, &new).map_err(|e| e.to_string())?;
        }
        let mut sib: Vec<PathBuf> = scan(dir, self.fmt, false).into_iter().filter(|n| n.is_folder() == folder && n.path != new).map(|n| n.path).collect();
        let at = before.and_then(|b| sib.iter().position(|s| s == b)).unwrap_or(sib.len());
        sib.insert(at, new.clone());
        for (i, s) in sib.iter().enumerate() {
            let d = if folder { self.scope_doc(s) } else { Doc::load(s, self.fmt, Scope::Request) };
            if let Ok(mut d) = d {
                if d.req.seq() != Some((i + 1) as f64) {
                    model::set(&mut d.req.meta, "seq", (i + 1).to_string());
                    d.save()?;
                }
            }
        }
        Ok(new)
    }
}

fn copy_dir(a: &Path, b: &Path) -> std::io::Result<()> {
    fs::create_dir_all(b)?;
    for e in fs::read_dir(a)? {
        let e = e?;
        let t = b.join(e.file_name());
        if e.path().is_dir() { copy_dir(&e.path(), &t)? } else { fs::copy(e.path(), t).map(|_| ())? }
    }
    Ok(())
}

pub fn folder_meta(name: &str, seq: Option<i64>, fmt: Fmt) -> Vec<Kv> {
    let mut m = vec![Kv::new("name", name)];
    if fmt == Fmt::Yml {
        m.push(Kv::new("type", "folder"));
    }
    if let Some(s) = seq {
        m.push(Kv::new("seq", s.to_string()));
    }
    m
}

pub fn safe_name(n: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
    let s = s.trim().trim_end_matches('.').trim_start_matches('.').trim().to_string();
    let up = s.split('.').next().unwrap_or("").to_uppercase();
    let reserved = matches!(up.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (up.len() == 4 && (up.starts_with("COM") || up.starts_with("LPT")) && up.as_bytes()[3].is_ascii_digit());
    if s.is_empty() {
        "tanpa nama".into()
    } else if reserved {
        format!("{s}_")
    } else {
        s.chars().take(120).collect()
    }
}

fn scan(dir: &Path, fmt: Fmt, deep: bool) -> Vec<Node> {
    let root = detect(dir).is_some();
    let mut v = vec![];
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let f = e.file_name().to_string_lossy().into_owned();
        if skip(&f) {
            continue;
        }
        if p.is_dir() {
            if root && f == "environments" {
                continue;
            }
            let meta = Doc::load(&dir.join(&f).join(if fmt == Fmt::Bru { "folder.bru" } else { "folder.yml" }), fmt, Scope::Folder).ok().map(|d| d.req);
            let name = meta.as_ref().map(|m| m.name().to_string()).filter(|n| !n.is_empty()).unwrap_or(f);
            let ch = if deep { scan(&p, fmt, true) } else { vec![] };
            v.push(Node { name, seq: meta.and_then(|m| m.seq()), path: p, kind: Kind::Folder(ch) });
        } else if Fmt::of(&p) == Some(fmt) && !matches!(f.as_str(), "collection.bru" | "folder.bru" | "opencollection.yml" | "folder.yml" | "workspace.yml") {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            v.push(match Doc::load(&p, fmt, Scope::Request) {
                Ok(d) if fmt == Fmt::Yml && d.text.lines().all(|l| !l.starts_with("info")) => continue,
                Ok(d) => Node {
                    name: Some(d.req.name()).filter(|n| !n.is_empty()).map(Into::into).unwrap_or(stem),
                    seq: d.req.seq(),
                    kind: Kind::Request { method: d.req.method.clone(), ty: d.req.kind().into(), url: d.req.url.clone() },
                    path: p,
                },
                Err(e) => Node { name: stem, path: p, seq: None, kind: Kind::Broken(e) },
            });
        }
    }
    v.sort_by(|a, b| {
        b.is_folder().cmp(&a.is_folder()).then(a.seq.unwrap_or(1e9).total_cmp(&b.seq.unwrap_or(1e9))).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    v
}

/// Sidik jari murah (path, ukuran, waktu ubah) untuk mendeteksi perubahan dari luar.
pub fn stamp(dir: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    fn go(d: &Path, h: &mut std::collections::hash_map::DefaultHasher) {
        let mut es: Vec<_> = fs::read_dir(d).into_iter().flatten().flatten().collect();
        es.sort_by_key(|e| e.file_name());
        for e in es {
            let n = e.file_name();
            let s = n.to_string_lossy();
            if skip(&s) && s != ".env" {
                continue;
            }
            s.hash(h);
            if let Ok(m) = e.metadata() {
                if m.is_dir() {
                    go(&e.path(), h)
                } else {
                    m.len().hash(h);
                    m.modified().ok().hash(h);
                }
            }
        }
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    go(dir, &mut h);
    h.finish()
}

pub fn create(dir: &Path, name: &str, fmt: Fmt) -> Result<PathBuf, String> {
    let root = dir.join(safe_name(name));
    if root.exists() && fs::read_dir(&root).map(|mut d| d.next().is_some()).unwrap_or(false) {
        return Err(format!("Folder {} sudah ada dan tidak kosong", root.display()));
    }
    fs::create_dir_all(root.join("environments")).map_err(|e| e.to_string())?;
    match fmt {
        Fmt::Bru => {
            let j = serde_json::json!({"version": "1", "name": name, "type": "collection", "ignore": ["node_modules", ".git"]});
            write(&root.join("bruno.json"), &(serde_json::to_string_pretty(&j).unwrap() + "\n"))?;
        }
        Fmt::Yml => {
            let r = Request { meta: vec![Kv::new("name", name)], auth_mode: "none".into(), ..Default::default() };
            write(&root.join("opencollection.yml"), &model::render(fmt, Scope::Collection, None, &r))?;
        }
    }
    write(&root.join(".gitignore"), "# rahasia lokal, jangan ikut ter-push\n.env\nnode_modules\n")?;
    Ok(root)
}
