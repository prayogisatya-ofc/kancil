//! Pembungkus perintah `git`. Memakai git yang terpasang supaya SSH key, credential helper,
//! hooks, dan konfigurasi pengguna semuanya tetap berlaku.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc};
use std::time::Instant;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileSt {
    pub path: String,
    pub orig: String,
    /// status di index dan di folder kerja
    pub x: char,
    pub y: char,
    pub conflict: bool,
}
impl FileSt {
    pub fn staged(&self) -> bool {
        !self.conflict && self.x != '.' && self.x != '?'
    }
    pub fn unstaged(&self) -> bool {
        self.conflict || self.y != '.'
    }
    pub fn untracked(&self) -> bool {
        self.x == '?'
    }
}
#[derive(Clone, Debug, Default)]
pub struct Branch {
    pub name: String,
    pub remote: bool,
    pub current: bool,
    pub upstream: String,
    pub track: String,
    pub subject: String,
    pub time: i64,
}
#[derive(Clone, Debug, Default)]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub time: i64,
    pub refs: Vec<String>,
    pub subject: String,
    /// kolom graf, dan garis (dari kolom, ke kolom) menuju baris berikutnya
    pub lane: usize,
    pub links: Vec<(usize, usize)>,
}
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub installed: bool,
    pub repo: bool,
    pub root: PathBuf,
    pub branch: String,
    pub detached: bool,
    pub unborn: bool,
    pub upstream: String,
    pub ahead: usize,
    pub behind: usize,
    pub files: Vec<FileSt>,
    pub branches: Vec<Branch>,
    pub remotes: Vec<(String, String)>,
    pub stashes: Vec<(String, String, i64)>,
    pub tags: Vec<(String, String, i64)>,
    pub log: Vec<Commit>,
    /// merge / rebase / cherry-pick / revert / bisect yang sedang berjalan
    pub state: &'static str,
    pub user: String,
    pub email: String,
    pub error: String,
}

#[derive(Clone, Debug, Default)]
pub struct Creds {
    pub host: String,
    pub user: String,
    pub token: String,
}

#[derive(Clone, Debug)]
pub struct Ran {
    pub title: String,
    pub cmd: String,
    pub out: String,
    pub ok: bool,
    pub ms: u128,
    pub quiet: bool,
}

pub enum Task {
    Refresh(PathBuf),
    /// Jalankan berurutan, berhenti di kegagalan pertama
    Run { dir: PathBuf, title: String, cmds: Vec<Vec<String>>, stdin: Option<String>, creds: Option<Creds> },
    Text { dir: PathBuf, key: String, args: Vec<String> },
    CreateRepo { dir: PathBuf, name: String, private: bool, creds: Creds },
}
pub enum Event {
    Snap(PathBuf, Box<Snapshot>),
    Ran(Ran),
    Text(String, String),
    Cloned(PathBuf),
}

pub struct Git {
    tx: mpsc::Sender<Task>,
    pub rx: mpsc::Receiver<Event>,
    pub busy: usize,
}

fn command(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir).args(["-c", "core.quotepath=false", "-c", "color.ui=false"]);
    c.env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C.UTF-8").env("LANGUAGE", "").env("GIT_EDITOR", "true").env("GIT_MERGE_AUTOEDIT", "no");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // tanpa jendela konsol
    }
    c
}

fn exec(dir: &Path, args: &[String], stdin: Option<&str>, creds: Option<&Creds>) -> (bool, String, String) {
    let mut c = command(dir);
    c.args(args).stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let net = args.first().is_some_and(|a| matches!(a.as_str(), "push" | "pull" | "fetch" | "clone" | "ls-remote" | "submodule"));
    if net {
        // ssh tanpa terminal: gagal cepat daripada menggantung menunggu passphrase
        let custom = std::env::var_os("GIT_SSH_COMMAND").is_some() || std::env::var_os("GIT_SSH").is_some() || !line(dir, &["config", "core.sshCommand"]).is_empty();
        if !custom {
            c.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o StrictHostKeyChecking=accept-new");
        }
        if let (Some(k), Ok(exe)) = (creds.filter(|k| !k.token.is_empty()), std::env::current_exe()) {
            c.env("GIT_ASKPASS", exe).env("KANCIL_ASKPASS", &k.host).env("KANCIL_GIT_USER", &k.user).env("KANCIL_GIT_TOKEN", &k.token);
        }
    }
    let mut p = match c.spawn() {
        Ok(p) => p,
        Err(e) => return (false, String::new(), format!("git tidak bisa dijalankan: {e}")),
    };
    if let (Some(s), Some(mut i)) = (stdin, p.stdin.take()) {
        let _ = i.write_all(s.as_bytes());
    }
    match p.wait_with_output() {
        Ok(o) => (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned()),
        Err(e) => (false, String::new(), e.to_string()),
    }
}
fn out(dir: &Path, args: &[&str]) -> Option<String> {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (ok, o, _) = exec(dir, &a, None, None);
    ok.then_some(o)
}
fn line(dir: &Path, args: &[&str]) -> String {
    out(dir, args).unwrap_or_default().trim().to_string()
}

/// Dipanggil git lewat GIT_ASKPASS. Token hanya diberikan bila host-nya cocok.
pub fn askpass() -> bool {
    let Ok(host) = std::env::var("KANCIL_ASKPASS") else { return false };
    let q = std::env::args().nth(1).unwrap_or_default();
    let from = q.split(['\'', '"']).nth(1).unwrap_or("").to_string();
    let h = from.split("://").nth(1).unwrap_or("").rsplit('@').next().unwrap_or("").split(['/', ':']).next().unwrap_or("");
    if !host.is_empty() && h == host {
        let k = if q.starts_with("Username") { "KANCIL_GIT_USER" } else { "KANCIL_GIT_TOKEN" };
        println!("{}", std::env::var(k).unwrap_or_default());
    }
    true
}

pub fn host_of(url: &str) -> String {
    let u = url.trim();
    match u.split_once("://") {
        Some((_, r)) => r.split('/').next().unwrap_or("").rsplit('@').next().unwrap_or("").split(':').next().unwrap_or("").into(),
        None => u.split(':').next().unwrap_or("").rsplit('@').next().unwrap_or("").into(),
    }
}

pub fn show_cmd(a: &[String]) -> String {
    let q = |s: &String| if s.is_empty() || s.contains([' ', '"', '\'', '\n', '*']) { format!("\"{}\"", s.replace('"', "\\\"")) } else { s.clone() };
    format!("git {}", a.iter().map(q).collect::<Vec<_>>().join(" "))
}

/// Sembunyikan kredensial yang tertanam di URL.
fn scrub(s: &str) -> String {
    let mut o = String::new();
    let mut r = s;
    while let Some(p) = r.find("://") {
        let (a, b) = r.split_at(p + 3);
        o += a;
        let e = b.find(|c: char| c == '/' || c.is_whitespace() || c == '\'').unwrap_or(b.len());
        match b[..e].rfind('@') {
            Some(at) => {
                o += "***";
                r = &b[at..];
            }
            None => r = b,
        }
    }
    o + r
}

pub fn is_auth_error(o: &str) -> bool {
    ["could not read Username", "could not read Password", "Authentication failed", "terminal prompts disabled", "Invalid username or", "HTTP Basic: Access denied", "error: 403", "error: 401"].iter().any(|k| o.contains(k))
}

/// Terjemahkan kegagalan umum jadi langkah yang bisa dilakukan.
pub fn advice(o: &str) -> &'static str {
    let h = |k: &str| o.contains(k);
    if h("fetch first") || h("non-fast-forward") {
        "Ada commit di remote yang belum kamu punya. Tekan Pull dulu, lalu Push lagi."
    } else if h("Need to specify how to reconcile") || h("divergent branches") {
        "Riwayat lokal dan remote bercabang. Pilih Pull dengan merge atau Pull dengan rebase."
    } else if h("CONFLICT") || h("fix conflicts") || h("unmerged files") {
        "Ada konflik. Buka tab Perubahan untuk memilih versi yang dipakai."
    } else if h("would be overwritten") {
        "Ada perubahan yang belum di-commit. Commit atau stash dulu."
    } else if h("Permission denied (publickey)") {
        "SSH key belum dikenali server. Tambahkan key ke akun GitHub dan pastikan ssh-agent berjalan, atau pakai remote HTTPS."
    } else if h("Please tell me who you are") || h("empty ident name") {
        "Nama dan email Git belum diisi. Isi di Git, tab Pengaturan."
    } else if h("Repository not found") || h("does not appear to be a git repository") {
        "Repository remote tidak ditemukan, atau akunmu tidak punya akses."
    } else if h("not fully merged") {
        "Branch ini punya commit yang belum digabung. Pakai Hapus paksa bila memang tidak diperlukan."
    } else if h("nothing to commit") {
        "Tidak ada perubahan untuk di-commit."
    } else if h("dubious ownership") {
        "Folder ini milik user lain. Jalankan perintah safe.directory yang ditampilkan bila kamu mempercayainya."
    } else if h("Could not resolve host") {
        "Server tidak terjangkau. Periksa koneksi internet."
    } else {
        ""
    }
}

fn layout_graph(log: &mut [Commit]) {
    let mut lanes: Vec<Option<String>> = vec![];
    for c in log.iter_mut() {
        let mine: Vec<usize> = lanes.iter().enumerate().filter(|(_, l)| l.as_deref() == Some(&c.hash)).map(|(i, _)| i).collect();
        let lane = mine.first().copied().unwrap_or_else(|| match lanes.iter().position(|l| l.is_none()) {
            Some(i) => i,
            None => {
                lanes.push(None);
                lanes.len() - 1
            }
        });
        let before: Vec<usize> = lanes.iter().enumerate().filter(|(i, l)| l.is_some() && !mine.contains(i)).map(|(i, _)| i).collect();
        for i in mine {
            lanes[i] = None;
        }
        c.lane = lane;
        for i in &before {
            c.links.push((*i, *i));
        }
        for (k, p) in c.parents.iter().enumerate() {
            let to = match lanes.iter().position(|l| l.as_deref() == Some(p)) {
                Some(i) => i,
                None if k == 0 => lane,
                None => lanes.iter().enumerate().position(|(i, l)| l.is_none() && i != lane).unwrap_or(lanes.len()),
            };
            if to == lanes.len() {
                lanes.push(None);
            }
            lanes[to] = Some(p.clone());
            c.links.push((lane, to));
        }
        while lanes.last().is_some_and(|l| l.is_none()) {
            lanes.pop();
        }
    }
}

pub fn snapshot(dir: &Path) -> Snapshot {
    let mut s = Snapshot { installed: true, ..Default::default() };
    let (ok, o, e) = exec(dir, &["rev-parse".into(), "--show-toplevel".into()], None, None);
    if !ok {
        s.installed = !e.starts_with("git tidak bisa");
        if !e.contains("not a git repository") {
            s.error = e.trim().into();
        }
        s.user = line(dir, &["config", "user.name"]);
        s.email = line(dir, &["config", "user.email"]);
        return s;
    }
    s.repo = true;
    s.root = PathBuf::from(o.trim());
    let root = s.root.clone();
    let st = out(&root, &["--no-optional-locks", "status", "--porcelain=v2", "--branch", "-z", "-uall"]).unwrap_or_default();
    let mut it = st.split('\0');
    while let Some(l) = it.next() {
        if let Some(h) = l.strip_prefix("# branch.") {
            let (k, v) = h.split_once(' ').unwrap_or((h, ""));
            match k {
                "oid" => s.unborn = v == "(initial)",
                "head" => {
                    s.detached = v == "(detached)";
                    s.branch = v.into();
                }
                "upstream" => s.upstream = v.into(),
                "ab" => {
                    let mut p = v.split(' ').map(|x| x[1..].parse().unwrap_or(0));
                    s.ahead = p.next().unwrap_or(0);
                    s.behind = p.next().unwrap_or(0);
                }
                _ => {}
            }
            continue;
        }
        let t = l.chars().next().unwrap_or(' ');
        let xy = |i: usize| l.chars().nth(i).unwrap_or('.');
        match t {
            '1' => s.files.push(FileSt { path: l.splitn(9, ' ').nth(8).unwrap_or("").into(), x: xy(2), y: xy(3), ..Default::default() }),
            '2' => s.files.push(FileSt { path: l.splitn(10, ' ').nth(9).unwrap_or("").into(), orig: it.next().unwrap_or("").into(), x: xy(2), y: xy(3), conflict: false }),
            'u' => s.files.push(FileSt { path: l.splitn(11, ' ').nth(10).unwrap_or("").into(), x: xy(2), y: xy(3), conflict: true, ..Default::default() }),
            '?' => s.files.push(FileSt { path: l[2..].into(), x: '?', y: '?', ..Default::default() }),
            _ => {}
        }
    }
    let fmt = "%(refname)%1f%(HEAD)%1f%(upstream:short)%1f%(upstream:track,nobracket)%1f%(committerdate:unix)%1f%(contents:subject)";
    for l in out(&root, &["for-each-ref", "--sort=-committerdate", &format!("--format={fmt}"), "refs/heads", "refs/remotes"]).unwrap_or_default().lines() {
        let f: Vec<&str> = l.split('\u{1f}').collect();
        if f.len() < 6 || f[0].ends_with("/HEAD") {
            continue;
        }
        let remote = f[0].starts_with("refs/remotes/");
        s.branches.push(Branch {
            name: f[0].trim_start_matches("refs/heads/").trim_start_matches("refs/remotes/").into(),
            remote,
            current: f[1] == "*",
            upstream: f[2].into(),
            track: f[3].into(),
            time: f[4].parse().unwrap_or(0),
            subject: f[5].into(),
        });
    }
    for l in out(&root, &["for-each-ref", "--sort=-creatordate", "--format=%(refname:short)%1f%(contents:subject)%1f%(creatordate:unix)", "refs/tags"]).unwrap_or_default().lines() {
        let f: Vec<&str> = l.split('\u{1f}').collect();
        s.tags.push((f[0].into(), f.get(1).unwrap_or(&"").to_string(), f.get(2).and_then(|x| x.parse().ok()).unwrap_or(0)));
    }
    for r in line(&root, &["remote"]).lines() {
        s.remotes.push((r.into(), line(&root, &["remote", "get-url", r])));
    }
    for l in out(&root, &["stash", "list", "--format=%gd%x1f%gs%x1f%ct"]).unwrap_or_default().lines() {
        let f: Vec<&str> = l.split('\u{1f}').collect();
        s.stashes.push((f[0].into(), f.get(1).unwrap_or(&"").to_string(), f.get(2).and_then(|x| x.parse().ok()).unwrap_or(0)));
    }
    if !s.unborn {
        let l = out(&root, &["log", "-n", "400", "--date-order", "--pretty=format:%H%x1f%P%x1f%an%x1f%at%x1f%D%x1f%s", "HEAD", "--branches", "--remotes", "--tags"]).unwrap_or_default();
        s.log = l
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.splitn(6, '\u{1f}').collect();
                (f.len() == 6).then(|| Commit {
                    hash: f[0].into(),
                    parents: f[1].split_whitespace().map(Into::into).collect(),
                    author: f[2].into(),
                    time: f[3].parse().unwrap_or(0),
                    refs: f[4].split(", ").filter(|x| !x.is_empty() && !x.ends_with("/HEAD")).map(Into::into).collect(),
                    subject: f[5].into(),
                    ..Default::default()
                })
            })
            .collect();
        layout_graph(&mut s.log);
    }
    let gd = PathBuf::from(line(&root, &["rev-parse", "--absolute-git-dir"]));
    s.state = if gd.join("rebase-merge").exists() || gd.join("rebase-apply").exists() {
        "rebase"
    } else if gd.join("MERGE_HEAD").exists() {
        "merge"
    } else if gd.join("CHERRY_PICK_HEAD").exists() {
        "cherry-pick"
    } else if gd.join("REVERT_HEAD").exists() {
        "revert"
    } else if gd.join("BISECT_LOG").exists() {
        "bisect"
    } else {
        ""
    };
    s.user = line(&root, &["config", "user.name"]);
    s.email = line(&root, &["config", "user.email"]);
    s
}

fn create_repo(name: &str, private: bool, c: &Creds) -> Result<(String, String), String> {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let cl = reqwest::Client::builder().user_agent("kancil").timeout(std::time::Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
        let call = |r: reqwest::RequestBuilder| async {
            let r = r.bearer_auth(&c.token).header("accept", "application/vnd.github+json").send().await.map_err(|e| format!("GitHub tidak terjangkau: {e}"))?;
            let st = r.status();
            let j: serde_json::Value = serde_json::from_str(&r.text().await.unwrap_or_default()).unwrap_or_default();
            if st.is_success() {
                return Ok(j);
            }
            let m = j["errors"][0]["message"].as_str().or(j["message"].as_str()).unwrap_or("");
            Err(match st.as_u16() {
                401 => "Token GitHub tidak valid atau sudah kedaluwarsa".to_string(),
                403 | 404 => format!("Token tidak punya izin membuat repository. Pakai token classic dengan scope \"repo\". ({m})"),
                _ => format!("GitHub menjawab {st}: {m}"),
            })
        };
        let me = call(cl.get("https://api.github.com/user")).await?;
        let b = serde_json::json!({"name": name, "private": private}).to_string();
        let r = call(cl.post("https://api.github.com/user/repos").header("content-type", "application/json").body(b)).await?;
        Ok((r["clone_url"].as_str().unwrap_or("").to_string(), me["login"].as_str().unwrap_or("").to_string()))
    })
}

impl Git {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Git {
        let (tx, trx) = mpsc::channel::<Task>();
        let (etx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("git".into()).spawn(move || {
            while let Ok(t) = trx.recv() {
                let refresh = |d: &Path| {
                    let _ = etx.send(Event::Snap(d.into(), Box::new(snapshot(d))));
                };
                let run = |dir: &Path, title: &str, cmds: Vec<Vec<String>>, stdin: Option<String>, creds: Option<Creds>| -> bool {
                    for (i, a) in cmds.iter().enumerate() {
                        let t = Instant::now();
                        let (ok, o, e) = exec(dir, a, stdin.as_deref().filter(|_| i == 0), creds.as_ref());
                        let text = [o.trim_end(), e.trim_end()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join("\n");
                        let last = i + 1 == cmds.len();
                        let _ = etx.send(Event::Ran(Ran { title: title.into(), cmd: scrub(&show_cmd(a)), out: scrub(&text), ok, ms: t.elapsed().as_millis(), quiet: ok && !last }));
                        if !ok {
                            return false;
                        }
                    }
                    true
                };
                match t {
                    Task::Refresh(d) => refresh(&d),
                    Task::Run { dir, title, cmds, stdin, creds } => {
                        let clone = cmds.first().filter(|c| c[0] == "clone").and_then(|c| c.last().cloned());
                        let ok = run(&dir, &title, cmds, stdin, creds);
                        match clone {
                            Some(p) if ok => {
                                let _ = etx.send(Event::Cloned(dir.join(p)));
                            }
                            Some(_) => {}
                            None => refresh(&dir),
                        }
                    }
                    Task::Text { dir, key, args } => {
                        let (_, o, e) = exec(&dir, &args, None, None);
                        let _ = etx.send(Event::Text(key, if o.is_empty() { e } else { o }));
                    }
                    Task::CreateRepo { dir, name, private, creds } => {
                        let t = Instant::now();
                        match create_repo(&name, private, &creds) {
                            Ok((url, user)) => {
                                let c = Creds { user, ..creds };
                                let s = |x: &[&str]| x.iter().map(|y| y.to_string()).collect::<Vec<_>>();
                                let _ = etx.send(Event::Ran(Ran { title: "Buat repository GitHub".into(), cmd: format!("POST api.github.com/user/repos ({name})"), out: url.clone(), ok: true, ms: t.elapsed().as_millis(), quiet: true }));
                                run(&dir, "Publikasikan ke GitHub", vec![s(&["remote", "add", "origin", &url]), s(&["push", "-u", "origin", "HEAD"])], None, Some(c));
                            }
                            Err(e) => {
                                let _ = etx.send(Event::Ran(Ran { title: "Buat repository GitHub".into(), cmd: format!("POST api.github.com/user/repos ({name})"), out: e, ok: false, ms: t.elapsed().as_millis(), quiet: false }));
                            }
                        }
                        refresh(&dir);
                    }
                }
                wake();
            }
        });
        Git { tx, rx, busy: 0 }
    }
    pub fn task(&mut self, t: Task) {
        self.busy += match t {
            Task::Text { .. } => 0,
            _ => 1,
        };
        let _ = self.tx.send(t);
    }
}

// ---------- diff ----------

#[derive(Clone, Debug, PartialEq)]
pub enum DLine {
    File(String),
    Hunk(String, usize),
    Add(u32, String),
    Del(u32, String),
    Ctx(u32, u32, String),
    Note(String),
}
#[derive(Clone, Debug, Default)]
pub struct Diff {
    pub lines: Vec<DLine>,
    /// header file dan teks tiap hunk, untuk stage per bagian
    pub header: String,
    pub hunks: Vec<String>,
}
pub fn parse_diff(t: &str) -> Diff {
    let mut d = Diff::default();
    let (mut a, mut b) = (0u32, 0u32);
    let mut in_hunk = false;
    let mut files = 0;
    for l in t.lines() {
        if l.starts_with("diff --git") {
            in_hunk = false;
            files += 1;
            if files == 1 {
                d.header = format!("{l}\n");
            }
            d.lines.push(DLine::File(l.split(" b/").last().unwrap_or("").into()));
        } else if l.starts_with("@@") {
            in_hunk = true;
            let n = |p: char| l.split(' ').find(|x| x.starts_with(p)).and_then(|x| x[1..].split(',').next()?.parse().ok()).unwrap_or(0);
            a = n('-');
            b = n('+');
            d.lines.push(DLine::Hunk(l.into(), d.hunks.len()));
            d.hunks.push(format!("{l}\n"));
        } else if in_hunk {
            if let Some(h) = d.hunks.last_mut() {
                *h += l;
                h.push('\n');
            }
            match l.chars().next() {
                Some('+') => {
                    d.lines.push(DLine::Add(b, l[1..].into()));
                    b += 1;
                }
                Some('-') => {
                    d.lines.push(DLine::Del(a, l[1..].into()));
                    a += 1;
                }
                Some('\\') => d.lines.push(DLine::Note(l[2..].into())),
                _ => {
                    d.lines.push(DLine::Ctx(a, b, l.get(1..).unwrap_or("").into()));
                    a += 1;
                    b += 1;
                }
            }
        } else if files > 0 {
            if files == 1 {
                d.header += &format!("{l}\n");
            }
            let n = if l.starts_with("Binary") {
                "File biner, isinya tidak ditampilkan".to_string()
            } else if l.starts_with("new file") {
                "File baru".into()
            } else if l.starts_with("deleted file") {
                "File dihapus".into()
            } else if let Some(x) = l.strip_prefix("rename from ") {
                format!("Sebelumnya {x}")
            } else {
                continue;
            };
            d.lines.push(DLine::Note(n));
        }
    }
    d
}

// ---------- konflik ----------

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Same(String),
    Conflict { ours: String, theirs: String, a: String, b: String, pick: Option<u8> },
}
pub fn parse_conflict(t: &str) -> Vec<Part> {
    let mut v = vec![];
    let mut same = String::new();
    let mut it = t.split_inclusive('\n');
    while let Some(l) = it.next() {
        if !l.starts_with("<<<<<<< ") {
            same += l;
            continue;
        }
        if !same.is_empty() {
            v.push(Part::Same(std::mem::take(&mut same)));
        }
        let (mut o, mut th, mut b, mut side) = (String::new(), String::new(), String::new(), 0);
        for m in it.by_ref() {
            if m.starts_with("||||||| ") {
                side = 1;
            } else if m.trim_end() == "=======" {
                side = 2;
            } else if m.starts_with(">>>>>>> ") {
                b = m[8..].trim().into();
                break;
            } else if side == 0 {
                o += m;
            } else if side == 2 {
                th += m;
            }
        }
        v.push(Part::Conflict { ours: o, theirs: th, a: l[8..].trim().into(), b, pick: None });
    }
    if !same.is_empty() {
        v.push(Part::Same(same));
    }
    v
}
/// None bila masih ada bagian yang belum dipilih.
pub fn resolve(p: &[Part]) -> Option<String> {
    let mut o = String::new();
    for x in p {
        match x {
            Part::Same(s) => o += s,
            Part::Conflict { ours, theirs, pick, .. } => match pick {
                Some(0) => o += ours,
                Some(1) => o += theirs,
                Some(_) => {
                    o += ours;
                    o += theirs
                }
                None => return None,
            },
        }
    }
    Some(o)
}

impl Snapshot {
    /// (nama branch, HEAD lepas)
    pub fn clone_head(&self) -> (String, bool) {
        (self.branch.clone(), self.detached)
    }
}
