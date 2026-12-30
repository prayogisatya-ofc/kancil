//! Mesin HTTP: satu thread latar dengan runtime Tokio satu-thread, dibuat saat pertama dipakai.
use crate::bru::Kv;
use crate::model::{get, Request};
use crate::script::{self, Outcome, Test};
use crate::vars::{self, to_map, VMap, Vars};
use base64::Engine as _;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use ring::{digest, hmac};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

#[derive(Clone, Debug)]
pub struct Options {
    pub verify_tls: bool,
    pub timeout_ms: u64,
}

pub struct Run {
    pub id: u64,
    pub req: Request,
    pub chain: Vec<(String, Request)>,
    pub vars: Vars,
    pub env_name: String,
    pub collection: String,
    pub root: PathBuf,
    pub opt: Options,
}

#[derive(Clone, Debug, Default)]
pub struct Response {
    pub status: u16,
    pub reason: String,
    pub version: String,
    pub url: String,
    pub remote: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub ttfb: Duration,
    pub total: Duration,
}
impl Response {
    pub fn header(&self, n: &str) -> &str {
        self.headers.iter().find(|h| h.0.eq_ignore_ascii_case(n)).map(|h| h.1.as_str()).unwrap_or("")
    }
    pub fn is_json(&self) -> bool {
        self.header("content-type").contains("json") || matches!(self.body.iter().find(|c| !c.is_ascii_whitespace()), Some(b'{' | b'['))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Sent {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

pub struct Done {
    pub id: u64,
    pub sent: Sent,
    pub result: Result<Response, String>,
    pub tests: Vec<Test>,
    pub logs: Vec<(String, String)>,
    pub runtime: VMap,
    pub env: VMap,
    pub global: VMap,
    pub persist: Vec<String>,
}

enum Msg {
    Run(Box<Run>, oneshot::Receiver<()>),
    ClearCookies,
}

pub struct Engine {
    tx: Option<tokio::sync::mpsc::UnboundedSender<Msg>>,
    out: mpsc::Sender<Done>,
    pub rx: mpsc::Receiver<Done>,
    wake: Arc<dyn Fn() + Send + Sync>,
    cancel: HashMap<u64, oneshot::Sender<()>>,
}

impl Engine {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (out, rx) = mpsc::channel();
        Engine { tx: None, out, rx, wake, cancel: HashMap::new() }
    }
    fn tx(&mut self) -> &tokio::sync::mpsc::UnboundedSender<Msg> {
        let (out, wake) = (self.out.clone(), self.wake.clone());
        self.tx.get_or_insert_with(|| {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Msg>();
            let _ = std::thread::Builder::new().name("http".into()).stack_size(4 << 20).spawn(move || {
                #[allow(deprecated)]
                let _ = rustls::crypto::ring::default_provider().install_default();
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
                let local = tokio::task::LocalSet::new();
                local.block_on(&rt, async move {
                    let pool = Arc::new(Pool::default());
                    while let Some(m) = rx.recv().await {
                        match m {
                            Msg::ClearCookies => pool.reset(),
                            Msg::Run(r, stop) => {
                                let (pool, out, wake) = (pool.clone(), out.clone(), wake.clone());
                                tokio::task::spawn_local(async move {
                                    let id = r.id;
                                    let d = tokio::select! {
                                        d = execute(*r, &pool) => d,
                                        _ = stop => Done { id, sent: Sent::default(), result: Err("Dibatalkan".into()), tests: vec![], logs: vec![], runtime: VMap::new(), env: VMap::new(), global: VMap::new(), persist: vec!["\u{0}".into()] },
                                    };
                                    let _ = out.send(d);
                                    wake();
                                });
                            }
                        }
                    }
                });
            });
            tx
        })
    }
    pub fn send(&mut self, r: Run) {
        let (tx, rx) = oneshot::channel();
        self.cancel.insert(r.id, tx);
        let _ = self.tx().send(Msg::Run(Box::new(r), rx));
    }
    pub fn cancel(&mut self, id: u64) {
        if let Some(c) = self.cancel.remove(&id) {
            let _ = c.send(());
        }
    }
    pub fn finished(&mut self, id: u64) {
        self.cancel.remove(&id);
    }
    pub fn clear_cookies(&mut self) {
        if self.tx.is_some() {
            let _ = self.tx().send(Msg::ClearCookies);
        }
    }
}

#[derive(Default)]
struct Pool {
    clients: Mutex<HashMap<(bool, usize), reqwest::Client>>,
    jar: Mutex<Arc<reqwest::cookie::Jar>>,
    tokens: Mutex<HashMap<String, (String, Instant)>>,
}
impl Pool {
    fn reset(&self) {
        *self.jar.lock().unwrap() = Default::default();
        self.clients.lock().unwrap().clear();
        self.tokens.lock().unwrap().clear();
    }
    fn client(&self, verify: bool, redirects: usize) -> Result<reqwest::Client, String> {
        let mut m = self.clients.lock().unwrap();
        if let Some(c) = m.get(&(verify, redirects)) {
            return Ok(c.clone());
        }
        let c = reqwest::Client::builder()
            .cookie_provider(self.jar.lock().unwrap().clone())
            .redirect(if redirects == 0 { reqwest::redirect::Policy::none() } else { reqwest::redirect::Policy::limited(redirects) })
            .tls_danger_accept_invalid_certs(!verify)
            .user_agent(concat!("kancil/", env!("CARGO_PKG_VERSION")))
            .pool_max_idle_per_host(2)
            .pool_idle_timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| explain(&e))?;
        m.insert((verify, redirects), c.clone());
        Ok(c)
    }
}

/// Rangkai pesan sampai ke penyebab dasarnya; pesan reqwest sendiri terlalu umum.
fn explain(e: &dyn std::error::Error) -> String {
    let mut parts = vec![e.to_string()];
    let mut s = e.source();
    while let Some(x) = s {
        parts.push(x.to_string());
        s = x.source();
    }
    let all = parts.join(": ");
    let l = all.to_lowercase();
    let hint = if l.contains("dns") || l.contains("lookup address") || l.contains("no such host") {
        "Alamat server tidak ditemukan. Periksa penulisan host atau koneksi internet."
    } else if l.contains("connection refused") || l.contains("actively refused") {
        "Server menolak koneksi. Pastikan servernya sedang berjalan di port tersebut."
    } else if l.contains("certificate") {
        "Sertifikat TLS server tidak dipercaya. Verifikasi bisa dimatikan di Pengaturan untuk server lokal."
    } else if l.contains("timed out") || l.contains("timeout") {
        "Waktu tunggu habis sebelum server menjawab."
    } else if l.contains("relative url") || l.contains("builder error") || l.contains("invalid") {
        "URL tidak valid."
    } else {
        ""
    };
    let last = parts.last().cloned().unwrap_or_default();
    if hint.is_empty() { all } else { format!("{hint}\n{last}") }
}

pub fn make_vars(chain: &[(String, Request)], req: &Request, env: VMap, base: Vars) -> Vars {
    let mut v = base;
    v.env = env;
    if let Some(c) = chain.first() {
        v.collection = to_map(&c.1.vars_pre);
    }
    v.folder = chain.iter().skip(1).flat_map(|f| to_map(&f.1.vars_pre)).collect();
    v.request = to_map(&req.vars_pre);
    v
}

/// Header dari collection, folder, lalu request; yang lebih dalam menang.
pub fn merged_headers(chain: &[(String, Request)], req: &Request) -> Vec<(String, String)> {
    let mut h: Vec<(String, String)> = vec![];
    for k in chain.iter().flat_map(|c| &c.1.headers).chain(&req.headers).filter(|k| k.enabled && !k.name.is_empty()) {
        match h.iter_mut().find(|x| x.0.eq_ignore_ascii_case(&k.name)) {
            Some(x) => *x = (k.name.clone(), k.value.clone()),
            None => h.push((k.name.clone(), k.value.clone())),
        }
    }
    h
}

fn disabled_headers(r: &Run) -> Vec<(String, String)> {
    let mut o: Vec<(String, String)> = vec![];
    for h in r.chain.iter().flat_map(|c| &c.1.headers).chain(&r.req.headers) {
        o.retain(|x| !x.0.eq_ignore_ascii_case(&h.name));
        if !h.enabled {
            o.push((h.name.clone(), h.value.clone()));
        }
    }
    o
}

/// Auth yang berlaku setelah menelusuri `inherit`.
pub fn effective_auth(chain: &[(String, Request)], req: &Request) -> (String, Vec<Kv>, String) {
    if req.auth_mode != "inherit" {
        return (req.auth_mode.clone(), req.auth.get(&req.auth_mode).cloned().unwrap_or_default(), String::new());
    }
    for (i, (n, c)) in chain.iter().enumerate().rev() {
        // seperti Bruno: folder dengan mode "none" meneruskan ke induknya
        if c.auth_mode != "inherit" && (i == 0 || c.auth_mode != "none") {
            return (c.auth_mode.clone(), c.auth.get(&c.auth_mode).cloned().unwrap_or_default(), n.clone());
        }
    }
    ("none".into(), vec![], String::new())
}

pub fn final_url(req_url: &str, path: &[Kv], v: &Vars) -> String {
    let (main, q) = match req_url.find(['?', '#']) {
        Some(p) => req_url.split_at(p),
        None => (req_url, ""),
    };
    let (scheme, rest) = match main.split_once("://") {
        Some((s, r)) => (format!("{s}://"), r),
        None => (String::new(), main),
    };
    let segs: Vec<String> = rest
        .split('/')
        .enumerate()
        .map(|(i, s)| match s.strip_prefix(':').filter(|_| i > 0) {
            Some(n) => path.iter().find(|p| p.name == n && !p.value.is_empty()).map(|p| enc(&v.fill(&p.value))).unwrap_or(s.into()),
            None => s.into(),
        })
        .collect();
    let u = v.fill(&format!("{scheme}{}{q}", segs.join("/")));
    let u = u.trim().to_string();
    if u.contains("://") || u.is_empty() { u } else { format!("http://{u}") }
}
pub fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub enum Body {
    None,
    Text(String),
    Form(Vec<(String, String)>),
    Multipart(Vec<Kv>),
    File(PathBuf),
}

fn resolve(root: &std::path::Path, p: &str) -> PathBuf {
    let x = PathBuf::from(p.trim());
    if x.is_absolute() { x } else { root.join(x) }
}

/// Buang komentar // dan /* */ dari body JSON, seperti Bruno.
fn strip_comments(s: &str) -> String {
    if !s.contains("//") && !s.contains("/*") || serde_json::from_str::<Value>(s).is_ok() {
        return s.into();
    }
    let c: Vec<char> = s.chars().collect();
    let (mut o, mut i, mut q) = (String::new(), 0, false);
    while i < c.len() {
        if q {
            o.push(c[i]);
            if c[i] == '\\' && i + 1 < c.len() {
                i += 1;
                o.push(c[i]);
            } else if c[i] == '"' {
                q = false;
            }
        } else if c[i] == '"' {
            q = true;
            o.push('"');
        } else if c[i] == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c[i] == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                i += 1;
            }
            i += 1;
        } else {
            o.push(c[i]);
        }
        i += 1;
    }
    o
}

pub fn body_of(req: &Request, v: &Vars, root: &std::path::Path) -> (Body, &'static str) {
    let kv = |l: &[Kv]| l.iter().filter(|k| k.enabled && !k.name.is_empty()).map(|k| (v.fill(&k.name), v.fill(&k.value))).collect::<Vec<_>>();
    match req.body_mode.as_str() {
        "json" => (Body::Text(v.fill(&strip_comments(&req.json))), "application/json"),
        "text" => (Body::Text(v.fill(&req.text)), "text/plain"),
        "xml" => (Body::Text(v.fill(&req.xml)), "application/xml"),
        "sparql" => (Body::Text(v.fill(&req.sparql)), "application/sparql-query"),
        "graphql" => {
            let vs = v.fill(&req.gql_vars);
            let vs: Value = serde_json::from_str(&strip_comments(&vs)).unwrap_or(json!({}));
            (Body::Text(json!({"query": v.fill(&req.gql), "variables": vs}).to_string()), "application/json")
        }
        "formUrlEncoded" => (Body::Form(kv(&req.form)), "application/x-www-form-urlencoded"),
        "multipartForm" => (
            Body::Multipart(
                req.multipart
                    .iter()
                    .filter(|k| k.enabled && !k.name.is_empty())
                    .map(|k| Kv { name: v.fill(&k.name), value: v.fill(&k.value), ctype: v.fill(&k.ctype), ..k.clone() })
                    .collect(),
            ),
            "",
        ),
        "file" => match req.files.iter().find(|k| k.enabled) {
            Some(f) => (Body::File(resolve(root, &v.fill(&f.value))), ""),
            None => (Body::None, ""),
        },
        _ => (Body::None, ""),
    }
}

struct Prepared {
    client: reqwest::Client,
    method: reqwest::Method,
    url: reqwest::Url,
    headers: HeaderMap,
    body: Body,
    root: PathBuf,
    timeout: Option<Duration>,
}
impl Prepared {
    async fn build(&self, extra: Option<HeaderValue>) -> Result<reqwest::RequestBuilder, String> {
        let mut h = self.headers.clone();
        if let Some(e) = extra {
            h.insert("authorization", e);
        }
        let mut b = self.client.request(self.method.clone(), self.url.clone()).headers(h);
        if let Some(t) = self.timeout {
            b = b.timeout(t);
        }
        Ok(match &self.body {
            Body::None => b,
            Body::Text(t) => b.body(t.clone()),
            Body::Form(f) => b.body(f.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")),
            Body::File(p) => b.body(std::fs::read(p).map_err(|e| format!("File body tidak bisa dibaca: {}\n{e}", p.display()))?),
            Body::Multipart(l) => {
                // disusun sebagai byte utuh supaya bisa dikirim ulang saat redirect 307/308
                let bound = format!("----kancil{}", vars::uuid().replace('-', ""));
                let mut o: Vec<u8> = vec![];
                let q = |x: &str| x.replace('"', "%22").replace('\r', "%0D").replace('\n', "%0A");
                let mut part = |name: &str, file: Option<(&str, &str)>, ct: &str, data: &[u8]| {
                    o.extend(format!("--{bound}\r\nContent-Disposition: form-data; name=\"{}\"", q(name)).bytes());
                    if let Some((f, _)) = file {
                        o.extend(format!("; filename=\"{}\"", q(f)).bytes());
                    }
                    let ct = if ct.is_empty() { file.map(|f| f.1).unwrap_or("") } else { ct };
                    if !ct.is_empty() {
                        o.extend(format!("\r\nContent-Type: {ct}").bytes());
                    }
                    o.extend(b"\r\n\r\n");
                    o.extend(data);
                    o.extend(b"\r\n");
                };
                for k in l {
                    if !k.file {
                        part(&k.name, None, &k.ctype, k.value.as_bytes());
                        continue;
                    }
                    for p in k.value.split('|').filter(|p| !p.is_empty()) {
                        let p = resolve(&self.root, p);
                        let d = std::fs::read(&p).map_err(|e| format!("File tidak bisa dibaca: {}\n{e}", p.display()))?;
                        part(&k.name, Some((&p.file_name().unwrap_or_default().to_string_lossy(), mime(&p))), &k.ctype, &d);
                    }
                }
                o.extend(format!("--{bound}--\r\n").bytes());
                b.header("content-type", format!("multipart/form-data; boundary={bound}")).body(o)
            }
        })
    }
}

fn mime(p: &std::path::Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "xml" => "application/xml",
        "csv" => "text/csv",
        "txt" | "md" => "text/plain",
        "html" => "text/html",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Request dari dalam script (axios, bru.sendRequest). Script berjalan sinkron, jadi hasilnya ditunggu di sini.
pub fn fetch_blocking(j: &str) -> String {
    let q: Value = serde_json::from_str(j).unwrap_or(Value::Null);
    let r = std::thread::spawn(move || -> Result<Value, String> {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
        rt.block_on(async {
            let c = reqwest::Client::builder().user_agent(concat!("kancil/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| explain(&e))?;
            let m = reqwest::Method::from_bytes(q["method"].as_str().unwrap_or("GET").as_bytes()).map_err(|e| e.to_string())?;
            let mut b = c.request(m, q["url"].as_str().unwrap_or("")).timeout(Duration::from_millis(q["timeout"].as_u64().unwrap_or(30000)));
            for (k, v) in q["headers"].as_object().into_iter().flatten() {
                b = b.header(k.as_str(), vars::show(v));
            }
            if let Some(d) = q["data"].as_str().filter(|d| !d.is_empty()) {
                b = b.body(d.to_string());
            }
            let r = b.send().await.map_err(|e| explain(&e))?;
            let (st, h) = (r.status(), r.headers().iter().map(|(k, v)| (k.to_string(), Value::from(String::from_utf8_lossy(v.as_bytes()).into_owned()))).collect::<VMap>());
            Ok(json!({"status": st.as_u16(), "statusText": st.canonical_reason().unwrap_or(""), "headers": h, "data": r.text().await.map_err(|e| explain(&e))?}))
        })
    })
    .join()
    .unwrap_or_else(|_| Err("request dari script gagal".into()));
    r.unwrap_or_else(|e| json!({ "error": e })).to_string()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn b64(b: impl AsRef<[u8]>) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

fn digest_header(ch: &str, user: &str, pass: &str, method: &str, url: &reqwest::Url) -> Option<String> {
    let ch = ch.trim();
    if !ch.get(..6)?.eq_ignore_ascii_case("digest") {
        return None;
    }
    let mut p: HashMap<String, String> = HashMap::new();
    let mut rest = ch[6..].trim();
    while let Some((k, r)) = rest.split_once('=') {
        let (v, r2) = if let Some(q) = r.strip_prefix('"') {
            q.split_once('"').unwrap_or((q, ""))
        } else {
            let e = r.find(',').unwrap_or(r.len());
            r.split_at(e)
        };
        p.insert(k.trim().to_lowercase(), v.trim().into());
        rest = r2.trim_start().trim_start_matches(',').trim_start();
    }
    let algo = p.get("algorithm").cloned().unwrap_or("MD5".into());
    let h = |s: String| if algo.to_uppercase().starts_with("SHA-256") { hex(digest::digest(&digest::SHA256, s.as_bytes()).as_ref()) } else { format!("{:x}", md5::compute(s)) };
    let (realm, nonce) = (p.get("realm").cloned().unwrap_or_default(), p.get("nonce")?.clone());
    let uri = format!("{}{}", url.path(), url.query().map(|q| format!("?{q}")).unwrap_or_default());
    let cn = vars::uuid().replace('-', "");
    let mut ha1 = h(format!("{user}:{realm}:{pass}"));
    if algo.to_lowercase().ends_with("-sess") {
        ha1 = h(format!("{ha1}:{nonce}:{cn}"));
    }
    let ha2 = h(format!("{method}:{uri}"));
    let qop = p.get("qop").map(|q| q.split(',').any(|x| x.trim() == "auth")).unwrap_or(false);
    let r = if qop { h(format!("{ha1}:{nonce}:00000001:{cn}:auth:{ha2}")) } else { h(format!("{ha1}:{nonce}:{ha2}")) };
    let mut o = format!("Digest username=\"{user}\", realm=\"{realm}\", nonce=\"{nonce}\", uri=\"{uri}\", algorithm={algo}, response=\"{r}\"");
    if qop {
        o += &format!(", qop=auth, nc=00000001, cnonce=\"{cn}\"");
    }
    if let Some(x) = p.get("opaque") {
        o += &format!(", opaque=\"{x}\"");
    }
    Some(o)
}

fn aws_sign(f: &impl Fn(&str) -> String, method: &str, url: &reqwest::Url, body: &[u8], h: &mut HeaderMap) -> Result<(), String> {
    let (y, m, d, hh, mm, ss) = vars::civil((vars::now_ms() / 1000) as i64);
    let day = format!("{y:04}{m:02}{d:02}");
    let ts = format!("{day}T{hh:02}{mm:02}{ss:02}Z");
    let (ak, sk, tok, svc, reg) = (f("accessKeyId"), f("secretAccessKey"), f("sessionToken"), f("service"), f("region"));
    let host = url.host_str().unwrap_or("").to_string() + &url.port().map(|p| format!(":{p}")).unwrap_or_default();
    let ph = hex(digest::digest(&digest::SHA256, body).as_ref());
    let hv = |s: &str| HeaderValue::from_str(s).map_err(|e| e.to_string());
    h.insert("x-amz-date", hv(&ts)?);
    let mut sh = vec![("host".to_string(), host), ("x-amz-date".into(), ts.clone())];
    if svc == "s3" {
        h.insert("x-amz-content-sha256", hv(&ph)?);
        sh.push(("x-amz-content-sha256".into(), ph.clone()));
    }
    if !tok.is_empty() {
        h.insert("x-amz-security-token", hv(&tok)?);
        sh.push(("x-amz-security-token".into(), tok));
    }
    sh.sort();
    let mut q: Vec<(String, String)> = url.query_pairs().map(|(k, v)| (enc(&k), enc(&v))).collect();
    q.sort();
    let q = q.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
    let names = sh.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(";");
    // S3 memakai path sekali-encode, layanan lain dua kali
    let path = if svc == "s3" { url.path().to_string() } else { url.path().split('/').map(enc).collect::<Vec<_>>().join("/") };
    let canon = format!("{method}\n{path}\n{q}\n{}\n{names}\n{ph}", sh.iter().map(|(k, v)| format!("{k}:{}\n", v.trim())).collect::<String>());
    let scope = format!("{day}/{reg}/{svc}/aws4_request");
    let sts = format!("AWS4-HMAC-SHA256\n{ts}\n{scope}\n{}", hex(digest::digest(&digest::SHA256, canon.as_bytes()).as_ref()));
    let mac = |k: &[u8], s: &str| hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, k), s.as_bytes()).as_ref().to_vec();
    let k = [reg.as_str(), svc.as_str(), "aws4_request"].iter().fold(mac(format!("AWS4{sk}").as_bytes(), &day), |k, s| mac(&k, s));
    let sig = hex(&mac(&k, &sts));
    h.insert("authorization", hv(&format!("AWS4-HMAC-SHA256 Credential={ak}/{scope}, SignedHeaders={names}, Signature={sig}"))?);
    Ok(())
}

pub fn open_browser(u: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", u]).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(u).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(u).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
}

async fn wait_code(cb: &str, state: &str) -> Result<String, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let u = reqwest::Url::parse(cb).map_err(|_| "Callback URL tidak valid".to_string())?;
    if !matches!(u.host_str(), Some("localhost" | "127.0.0.1")) {
        return Err("Authorization code memerlukan callback ke http://localhost:PORT/... supaya Kancil bisa menerima kodenya".into());
    }
    let port = u.port_or_known_default().unwrap_or(80);
    let l = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| format!("Port {port} tidak bisa dibuka: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        let (mut c, _) = tokio::time::timeout_at(deadline.into(), l.accept()).await.map_err(|_| "Login tidak diselesaikan dalam 3 menit".to_string())?.map_err(|e| e.to_string())?;
        let mut b = vec![0u8; 8192];
        let n = c.read(&mut b).await.unwrap_or(0);
        let t = String::from_utf8_lossy(&b[..n]).into_owned();
        let target = t.split_whitespace().nth(1).unwrap_or("").to_string();
        let q = reqwest::Url::parse(&format!("http://localhost{target}")).ok();
        let g = |k: &str| q.as_ref().and_then(|u| u.query_pairs().find(|p| p.0 == k).map(|p| p.1.into_owned()));
        let (code, err) = (g("code"), g("error"));
        let msg = if code.is_some() { "Login selesai. Silakan kembali ke Kancil." } else { "Menunggu login." };
        let _ = c.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}", msg.len()).as_bytes()).await;
        if let Some(e) = err {
            return Err(format!("Server login menolak: {e} {}", g("error_description").unwrap_or_default()));
        }
        if let Some(code) = code {
            if g("state").as_deref().unwrap_or("") != state {
                return Err("Nilai state dari server login tidak cocok".into());
            }
            return Ok(code);
        }
    }
}

async fn oauth2(f: &impl Fn(&str) -> String, pool: &Pool, client: &reqwest::Client, logs: &mut Vec<(String, String)>) -> Result<String, String> {
    let grant = f("grant_type");
    let key = format!("{grant}|{}|{}|{}|{}|{}", f("access_token_url"), f("client_id"), f("username"), f("scope"), f("credentials_id"));
    if let Some((t, exp)) = pool.tokens.lock().unwrap().get(&key) {
        if *exp > Instant::now() {
            return Ok(t.clone());
        }
    }
    let mut p: Vec<(String, String)> = vec![("grant_type".into(), grant.clone())];
    match grant.as_str() {
        "client_credentials" => {}
        "password" => p.extend([("username".into(), f("username")), ("password".into(), f("password"))]),
        "authorization_code" => {
            let cb = f("callback_url");
            let state = Some(f("state")).filter(|s| !s.is_empty()).unwrap_or_else(vars::uuid);
            let ver = format!("{}{}", vars::uuid(), vars::uuid()).replace('-', "");
            let mut u = reqwest::Url::parse(&f("authorization_url")).map_err(|_| "Authorization URL tidak valid".to_string())?;
            {
                let mut q = u.query_pairs_mut();
                q.append_pair("response_type", "code").append_pair("client_id", &f("client_id")).append_pair("redirect_uri", &cb).append_pair("state", &state);
                if !f("scope").is_empty() {
                    q.append_pair("scope", &f("scope"));
                }
                if f("pkce") == "true" {
                    let c = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, ver.as_bytes()));
                    q.append_pair("code_challenge", &c).append_pair("code_challenge_method", "S256");
                }
            }
            logs.push(("log".into(), "OAuth2: membuka browser untuk login".into()));
            open_browser(u.as_str());
            let code = wait_code(&cb, &state).await?;
            p.extend([("code".into(), code), ("redirect_uri".into(), cb)]);
            if f("pkce") == "true" {
                p.push(("code_verifier".into(), ver));
            }
        }
        g => return Err(format!("Grant type OAuth2 \"{g}\" belum didukung")),
    }
    if !f("scope").is_empty() && grant != "authorization_code" {
        p.push(("scope".into(), f("scope")));
    }
    let mut rb = client.post(f("access_token_url")).header("accept", "application/json").header("content-type", "application/x-www-form-urlencoded");
    if f("credentials_placement") == "basic_auth_header" {
        rb = rb.basic_auth(f("client_id"), Some(f("client_secret")));
    } else {
        p.push(("client_id".into(), f("client_id")));
        if !f("client_secret").is_empty() {
            p.push(("client_secret".into(), f("client_secret")));
        }
    }
    let r = rb.body(p.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")).timeout(Duration::from_secs(30)).send().await.map_err(|e| format!("OAuth2: {}", explain(&e)))?;
    let st = r.status();
    let t = r.text().await.unwrap_or_default();
    let j: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
    let src = if f("token_source") == "id_token" { "id_token" } else { "access_token" };
    let Some(tok) = j[src].as_str() else {
        return Err(format!("OAuth2: server token menjawab {st} tanpa {src}\n{}", t.chars().take(400).collect::<String>()));
    };
    let exp = j["expires_in"].as_u64().or_else(|| j["expires_in"].as_str().and_then(|s| s.parse().ok())).unwrap_or(300);
    pool.tokens.lock().unwrap().insert(key, (tok.into(), Instant::now() + Duration::from_secs(exp.saturating_sub(15))));
    logs.push(("log".into(), format!("OAuth2: token baru, berlaku {exp} detik")));
    Ok(tok.into())
}

async fn execute(mut r: Run, pool: &Pool) -> Done {
    let mut d = Done { id: r.id, sent: Sent::default(), result: Err(String::new()), tests: vec![], logs: vec![], runtime: VMap::new(), env: VMap::new(), global: VMap::new(), persist: vec![] };
    d.result = inner(&mut r, pool, &mut d.sent, &mut d.tests, &mut d.logs, &mut d.persist).await;
    d.runtime = r.vars.runtime;
    d.env = r.vars.env;
    d.global = r.vars.global;
    d
}

async fn inner(r: &mut Run, pool: &Pool, sent: &mut Sent, tests: &mut Vec<Test>, logs: &mut Vec<(String, String)>, persist: &mut Vec<String>) -> Result<Response, String> {
    let mut headers = merged_headers(&r.chain, &r.req);
    let mut override_body: Option<String> = None;
    let mut timeout = r.req.setting("timeout").parse::<u64>().ok().filter(|t| *t > 0).unwrap_or(r.opt.timeout_ms);
    let mut redirects = if r.req.setting("followRedirects") == "false" { 0 } else { r.req.setting("maxRedirects").parse().unwrap_or(5) };
    let mut take = |o: Outcome, logs: &mut Vec<_>, tests: &mut Vec<_>| {
        logs.extend(o.logs);
        tests.extend(o.tests);
        persist.extend(o.persist);
    };
    let cwd = r.root.to_string_lossy().into_owned();
    let n = r.chain.len();
    let label = |i: usize| if i == 0 { "collection".to_string() } else { format!("folder {}", r.chain[i].0) };

    let mut tags: Vec<String> = vec![];
    for c in [&r.req].into_iter().chain(r.chain.iter().map(|c| &c.1)) {
        for t in c.meta.iter().find(|k| k.name == "tags").and_then(|k| k.list.as_ref()).into_iter().flatten() {
            if !tags.contains(t) {
                tags.push(t.clone());
            }
        }
    }
    let pathp: Vec<Value> = r.req.path.iter().map(|k| json!({"name": k.name, "value": r.vars.fill(&k.value), "type": "path"})).collect();
    // --- script pre-request: collection, folder, request
    let mut pre: Vec<(String, String)> = (0..n).map(|i| (r.chain[i].1.script_pre.clone(), label(i))).collect();
    pre.push((r.req.script_pre.clone(), "pre-request".into()));
    if pre.iter().any(|s| !s.0.trim().is_empty()) {
        let form = r.req.body_mode == "formUrlEncoded";
        let raw = if form { r.req.form.iter().filter(|k| k.enabled).map(|k| format!("{}={}", enc(&k.name), enc(&k.value))).collect::<Vec<_>>().join("&") } else { r.req.clone().text_body_mut().cloned().unwrap_or_default() };
        let off = disabled_headers(r);
        let jr = json!({
            "url": r.req.url, "method": r.req.method, "name": r.req.name(), "authMode": r.req.auth_mode, "body": raw, "timeout": timeout, "maxRedirects": redirects, "form": form, "disabled": off, "tags": tags, "pathParams": pathp,
            "headers": headers.iter().map(|(k, v)| (k.clone(), Value::from(v.clone()))).collect::<VMap>(),
        });
        let o = script::run(&mut r.vars, script::Job { req: Some(jr), res: None, env_name: &r.env_name, collection: &r.collection, cwd: &cwd, post_vars: vec![], asserts: vec![], scripts: pre })?;
        if let Some(q) = &o.req {
            let s = |k: &str| q[k].as_str().unwrap_or("").to_string();
            r.req.url = s("url");
            r.req.method = s("method").to_uppercase();
            timeout = q["timeout"].as_u64().unwrap_or(timeout);
            redirects = q["maxRedirects"].as_u64().map(|x| x as usize).unwrap_or(redirects);
            headers = q["headers"].as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), vars::show(v))).collect()).unwrap_or_default();
            if q["bodySet"] == true {
                override_body = Some(s("body"));
            }
        }
        let (err, skip) = (o.error.clone(), o.skip);
        take(o, logs, tests);
        if let Some(e) = err {
            return Err(format!("Script pre-request gagal\n{e}"));
        }
        if skip {
            return Err("Dilewati oleh script".into());
        }
    }
    let v = &r.vars;
    if let Some(b) = override_body {
        let form_ct = r.req.body_mode == "formUrlEncoded" && !headers.iter().any(|h| h.0.eq_ignore_ascii_case("content-type"));
        if form_ct {
            headers.push(("Content-Type".into(), "application/x-www-form-urlencoded".into()));
        }
        if r.req.text_body_mut().is_none() {
            r.req.body_mode = if form_ct { "text" } else if serde_json::from_str::<Value>(&b).is_ok() { "json" } else { "text" }.into();
        }
        *r.req.text_body_mut().unwrap() = b;
    }

    // --- susun request
    let mut url = final_url(&r.req.url, &r.req.path, v);
    if let Some(p) = url.find("{{") {
        let n = url[p + 2..].split("}}").next().unwrap_or("").to_string();
        let host_end = url.find("://").map(|i| i + 3).and_then(|i| url[i..].find(['/', '?', '#']).map(|e| i + e)).unwrap_or(url.len());
        if p >= host_end {
            logs.push(("warn".into(), format!("URL: variabel {{{{{n}}}}} belum punya nilai, dikirim apa adanya")));
        } else {
            return Err(format!("Variabel {{{{{n}}}}} belum punya nilai\nIsi di environment, atau pilih environment yang tepat di kanan atas."));
        }
    }
    let (mut body, ctype) = body_of(&r.req, v, &r.root);
    if let Body::Text(t) = &body {
        if t.is_empty() {
            body = Body::None;
        }
    }
    let mut hm = HeaderMap::new();
    for (k, val) in &headers {
        let (k, val) = (v.fill(k), v.fill(val));
        let hk = HeaderName::from_bytes(k.trim().as_bytes()).map_err(|_| format!("Nama header tidak valid: {k}"))?;
        hm.append(hk, HeaderValue::from_bytes(val.trim().as_bytes()).map_err(|_| format!("Isi header {k} tidak valid"))?);
    }
    if !hm.contains_key("content-type") && !matches!(body, Body::None) {
        let c = if let Body::File(_) = body { r.req.files.iter().find(|k| k.enabled).map(|k| k.ctype.clone()).filter(|c| !c.is_empty()).unwrap_or("application/octet-stream".into()) } else { ctype.into() };
        if !c.is_empty() {
            hm.insert("content-type", HeaderValue::from_str(&c).map_err(|e| e.to_string())?);
        }
    }
    if !hm.contains_key("accept") {
        hm.insert("accept", HeaderValue::from_static("application/json, text/plain, */*"));
    }
    let client = pool.client(r.opt.verify_tls, redirects)?;

    // --- auth
    let (mode, fields, _) = effective_auth(&r.chain, &r.req);
    let f = |k: &str| v.fill(get(&fields, k));
    let hv = |s: String| HeaderValue::from_str(&s).map_err(|_| "Isi auth mengandung karakter yang tidak valid untuk header".to_string());
    match mode.as_str() {
        "basic" => {
            hm.insert("authorization", hv(format!("Basic {}", b64(format!("{}:{}", f("username"), f("password")))))?);
        }
        "bearer" => {
            hm.insert("authorization", hv(format!("Bearer {}", f("token")))?);
        }
        "apikey" if !f("key").is_empty() => {
            if f("placement") == "queryparams" {
                url += &format!("{}{}={}", if url.contains('?') { "&" } else { "?" }, enc(&f("key")), enc(&f("value")));
            } else {
                hm.insert(HeaderName::from_bytes(f("key").as_bytes()).map_err(|_| "Nama header API key tidak valid".to_string())?, hv(f("value"))?);
            }
        }
        "wsse" => {
            let nonce = vars::uuid().replace('-', "");
            let ts = vars::iso_now();
            let dg = b64(digest::digest(&digest::SHA1_FOR_LEGACY_USE_ONLY, format!("{nonce}{ts}{}", f("password")).as_bytes()));
            hm.insert("x-wsse", hv(format!("UsernameToken Username=\"{}\", PasswordDigest=\"{dg}\", Nonce=\"{}\", Created=\"{ts}\"", f("username"), b64(&nonce)))?);
        }
        "oauth2" => {
            let t = oauth2(&f, pool, &client, logs).await?;
            if f("token_placement") == "url" {
                url += &format!("{}{}={}", if url.contains('?') { "&" } else { "?" }, enc(&f("token_query_key")), enc(&t));
            } else {
                hm.insert("authorization", hv(format!("{} {t}", f("token_header_prefix")).trim().to_string())?);
            }
        }
        "ntlm" | "oauth1" | "akamai-edgegrid" => return Err(format!("Auth {mode} belum didukung di Kancil. Pengaturannya tetap tersimpan utuh di file.")),
        _ => {}
    }
    let u = reqwest::Url::parse(&url).map_err(|e| format!("URL tidak valid: {url}\n{e}"))?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err(format!("Skema {}:// belum didukung", u.scheme()));
    }
    let method = reqwest::Method::from_bytes(r.req.method.trim().as_bytes()).map_err(|_| format!("Method tidak valid: {}", r.req.method))?;
    if mode == "awsv4" {
        let b = match &body {
            Body::Text(t) => t.clone().into_bytes(),
            Body::Form(l) => l.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&").into_bytes(),
            Body::File(p) => std::fs::read(p).unwrap_or_default(),
            _ => vec![],
        };
        aws_sign(&f, method.as_str(), &u, &b, &mut hm)?;
    }
    sent.method = method.to_string();
    sent.url = u.to_string();
    sent.headers = hm.iter().map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect();
    sent.body = match &body {
        Body::Text(t) => t.clone(),
        Body::Form(l) => l.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&"),
        Body::Multipart(l) => l.iter().map(|k| format!("{}: {}{}", k.name, if k.file { "@" } else { "" }, k.value)).collect::<Vec<_>>().join("\n"),
        Body::File(p) => format!("@{}", p.display()),
        Body::None => String::new(),
    };
    for (k, x) in &sent.headers {
        if let Some((_, r)) = x.split_once("{{") {
            logs.push(("warn".into(), format!("Header {k}: variabel {{{{{}}}}} belum punya nilai, dikirim apa adanya", r.split("}}").next().unwrap_or(""))));
        }
    }
    let p = Prepared { client, method, url: u, headers: hm, body, root: r.root.clone(), timeout: (timeout > 0).then(|| Duration::from_millis(timeout)) };

    // --- kirim
    let b = p.build(None).await?;
    let t0 = Instant::now();
    let mut res = b.send().await.map_err(|e| explain(&e))?;
    if mode == "digest" && res.status() == 401 {
        let ch = res.headers().get_all("www-authenticate").iter().filter_map(|h| h.to_str().ok()).find_map(|c| digest_header(c, &f("username"), &f("password"), p.method.as_str(), &p.url));
        if let Some(h) = ch {
            sent.headers.push(("authorization".into(), h.clone()));
            res = p.build(Some(hv(h)?)).await?.send().await.map_err(|e| explain(&e))?;
        }
    }
    let ttfb = t0.elapsed();
    let mut out = Response {
        status: res.status().as_u16(),
        reason: res.status().canonical_reason().unwrap_or("").into(),
        version: format!("{:?}", res.version()),
        url: res.url().to_string(),
        remote: res.remote_addr().map(|a| a.to_string()).unwrap_or_default(),
        headers: res.headers().iter().map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect(),
        ttfb,
        ..Default::default()
    };
    while let Some(c) = res.chunk().await.map_err(|e| explain(&e))? {
        out.body.extend_from_slice(&c);
        if out.body.len() > 200 << 20 {
            return Err("Response lebih dari 200 MB, dihentikan supaya memori tidak habis".into());
        }
    }
    out.body.shrink_to_fit();
    out.total = t0.elapsed();

    // --- vars post-response, assert, script, test
    let mut post_vars: Vec<(String, String, bool)> = vec![];
    for c in r.chain.iter().map(|c| &c.1).chain([&r.req]) {
        post_vars.extend(c.vars_post.iter().filter(|k| k.enabled && !k.name.is_empty()).map(|k| (k.name.clone(), k.value.clone(), k.local)));
    }
    let asserts: Vec<_> = r.req.asserts.iter().filter(|k| k.enabled && !k.name.is_empty()).map(|k| { let (o, v) = script::split_op(&k.value); (k.name.clone(), o, v) }).collect();
    // urutan "sandwich" bawaan Bruno: request, folder, collection
    let mut scripts = vec![(r.req.script_post.clone(), "post-response".to_string())];
    scripts.extend((0..n).rev().map(|i| (r.chain[i].1.script_post.clone(), label(i))));
    scripts.push((r.req.tests.clone(), "tests".into()));
    scripts.extend((0..n).rev().map(|i| (r.chain[i].1.tests.clone(), format!("tests {}", label(i)))));
    if !post_vars.is_empty() || !asserts.is_empty() || scripts.iter().any(|s| !s.0.trim().is_empty()) {
        let mut hs = VMap::new();
        for (k, x) in &out.headers {
            match hs.get_mut(k) {
                Some(Value::Array(a)) => a.push(x.clone().into()),
                Some(o) => *o = json!([o.clone(), x]),
                None => { hs.insert(k.clone(), x.clone().into()); }
            }
        }
        let jres = json!({"status": out.status, "statusText": out.reason, "headers": hs, "text": String::from_utf8_lossy(&out.body), "json": out.is_json(), "time": (out.total.as_millis() as u64).max(1), "url": out.url, "size": out.body.len()});
        let jreq = json!({"url": sent.url, "method": sent.method, "name": r.req.name(), "authMode": mode, "tags": tags, "pathParams": pathp, "disabled": disabled_headers(r), "body": sent.body, "timeout": timeout, "headers": sent.headers.iter().map(|(k, v)| (k.clone(), Value::from(v.clone()))).collect::<VMap>()});
        match script::run(&mut r.vars, script::Job { req: Some(jreq), res: Some(jres), env_name: &r.env_name, collection: &r.collection, cwd: &cwd, post_vars, asserts, scripts }) {
            Ok(o) => {
                if let Some(e) = &o.error {
                    tests.push(Test { name: "script".into(), ok: false, error: e.clone(), assert: false });
                }
                take(o, logs, tests)
            }
            Err(e) => logs.push(("error".into(), e)),
        }
    }
    Ok(out)
}
