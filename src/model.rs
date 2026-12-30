//! Model request/folder/collection yang sama untuk format `.bru` dan OpenCollection YAML.
use crate::bru::{self, Block, Kv, Style};
use crate::yaml;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fmt {
    Bru,
    Yml,
}
impl Fmt {
    pub fn ext(self) -> &'static str {
        if self == Fmt::Bru { "bru" } else { "yml" }
    }
    pub fn of(p: &Path) -> Option<Fmt> {
        match p.extension()?.to_str()? {
            "bru" => Some(Fmt::Bru),
            "yml" | "yaml" => Some(Fmt::Yml),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scope {
    Request,
    Folder,
    Collection,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Request {
    pub meta: Vec<Kv>,
    pub method: String,
    pub url: String,
    pub body_mode: String,
    pub auth_mode: String,
    pub query: Vec<Kv>,
    pub path: Vec<Kv>,
    pub headers: Vec<Kv>,
    pub auth: BTreeMap<String, Vec<Kv>>,
    pub json: String,
    pub text: String,
    pub xml: String,
    pub sparql: String,
    pub gql: String,
    pub gql_vars: String,
    pub form: Vec<Kv>,
    pub multipart: Vec<Kv>,
    pub files: Vec<Kv>,
    pub vars_pre: Vec<Kv>,
    pub vars_post: Vec<Kv>,
    pub asserts: Vec<Kv>,
    pub script_pre: String,
    pub script_post: String,
    pub tests: String,
    pub docs: String,
    pub settings: Vec<Kv>,
}

pub fn get<'a>(v: &'a [Kv], k: &str) -> &'a str {
    v.iter().find(|x| x.name == k).map(|x| x.value.as_str()).unwrap_or("")
}
pub fn set(v: &mut Vec<Kv>, k: &str, val: impl Into<String>) {
    match v.iter_mut().find(|x| x.name == k) {
        Some(x) => x.value = val.into(),
        None => v.push(Kv::new(k, val)),
    }
}

impl Request {
    pub fn new(name: &str, kind: &str, seq: i64) -> Self {
        let mut r = Request {
            meta: vec![Kv::new("name", name), Kv::new("type", kind), Kv::new("seq", seq.to_string())],
            method: if kind == "graphql" { "POST" } else { "GET" }.into(),
            body_mode: if kind == "graphql" { "graphql" } else { "none" }.into(),
            auth_mode: "inherit".into(),
            ..Default::default()
        };
        r.settings = vec![
            Kv::new("encodeUrl", "true"),
            Kv::new("timeout", "0"),
            Kv::new("followRedirects", "true"),
            Kv::new("maxRedirects", "5"),
        ];
        r
    }
    pub fn name(&self) -> &str {
        get(&self.meta, "name")
    }
    pub fn seq(&self) -> Option<f64> {
        get(&self.meta, "seq").parse().ok()
    }
    pub fn kind(&self) -> &str {
        match get(&self.meta, "type") {
            "" => "http",
            k => k,
        }
    }
    pub fn supported(&self) -> bool {
        matches!(self.kind(), "http" | "graphql")
    }
    pub fn setting(&self, k: &str) -> &str {
        get(&self.settings, k)
    }
    pub fn text_body_mut(&mut self) -> Option<&mut String> {
        Some(match self.body_mode.as_str() {
            "json" => &mut self.json,
            "text" => &mut self.text,
            "xml" => &mut self.xml,
            "sparql" => &mut self.sparql,
            _ => return None,
        })
    }

    /// Salin query string di URL ke tabel params. Entri nonaktif dan deskripsi dipertahankan.
    pub fn url_to_params(&mut self) {
        let u = self.url.split('#').next().unwrap_or("");
        let q = u.split_once('?').map(|x| x.1).unwrap_or("");
        let mut old = std::mem::take(&mut self.query);
        for p in q.split('&').filter(|s| !s.is_empty()) {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            let mut kv = match old.iter().position(|o| o.enabled && o.name == k) {
                Some(i) => old.remove(i),
                None => Kv::new(k, ""),
            };
            kv.value = v.into();
            self.query.push(kv);
        }
        self.query.extend(old.into_iter().filter(|o| !o.enabled));
        self.sync_path();
    }
    /// Bangun ulang query string di URL dari tabel params.
    pub fn params_to_url(&mut self) {
        let (main, frag) = match self.url.split_once('#') {
            Some((a, b)) => (a.to_string(), format!("#{b}")),
            None => (self.url.clone(), String::new()),
        };
        let base = main.split('?').next().unwrap_or("").to_string();
        let q: Vec<String> = self
            .query
            .iter()
            .filter(|k| k.enabled && !k.name.is_empty())
            .map(|k| if k.value.is_empty() { format!("{}=", k.name) } else { format!("{}={}", k.name, k.value) })
            .collect();
        self.url = if q.is_empty() { base + &frag } else { format!("{base}?{}{frag}", q.join("&")) };
    }
    pub fn sync_path(&mut self) {
        let names = path_names(&self.url);
        let mut old = std::mem::take(&mut self.path);
        self.path = names
            .into_iter()
            .map(|n| match old.iter().position(|o| o.name == n) {
                Some(i) => old.remove(i),
                None => Kv::new(n, ""),
            })
            .collect();
    }
}

pub fn path_names(url: &str) -> Vec<String> {
    let u = url.split(['?', '#']).next().unwrap_or("");
    let u = u.split_once("://").map(|x| x.1).unwrap_or(u);
    let mut v: Vec<String> = vec![];
    for s in u.split('/').skip(1) {
        if let Some(n) = s.strip_prefix(':') {
            if !n.is_empty() && !v.iter().any(|x| x == n) {
                v.push(n.into());
            }
        }
    }
    v
}

// ---------- .bru ----------

const METHODS: [&str; 9] = ["get", "post", "put", "delete", "patch", "options", "head", "connect", "trace"];
const ORDER: [&str; 31] = [
    "meta", "http", "grpc", "ws", "params:query", "params:path", "headers", "metadata", "auth", "auth:*", "body", "body:json", "body:text",
    "body:xml", "body:sparql", "body:form-urlencoded", "body:multipart-form", "body:file", "body:graphql", "body:graphql:vars",
    "body:grpc", "body:ws", "vars:pre-request", "vars:post-response", "assert", "script:pre-request", "script:post-response",
    "tests", "app", "settings", "docs",
];

fn canon(n: &str) -> &str {
    if METHODS.contains(&n) {
        "http"
    } else if n == "query" {
        "params:query"
    } else {
        n
    }
}
fn order(n: &str) -> usize {
    let c = if n.starts_with("auth:") { "auth:*" } else { canon(n) };
    ORDER.iter().position(|o| *o == c).unwrap_or(ORDER.len())
}

fn parse_bru(src: &str, scope: Scope) -> Result<Request, String> {
    let blocks = bru::split(src)?;
    let mut r = Request { body_mode: "none".into(), auth_mode: if scope == Scope::Folder { "inherit" } else { "none" }.into(), ..Default::default() };
    for b in &blocks {
        let d = || bru::dict(&b.inner);
        match b.name.as_str() {
            "meta" => r.meta = d(),
            n if METHODS.contains(&n) || n == "http" => {
                let v = d();
                r.method = if n == "http" { get(&v, "method").to_string() } else { n.to_uppercase() };
                r.url = get(&v, "url").into();
                for (k, t) in [("body", &mut r.body_mode), ("auth", &mut r.auth_mode)] {
                    if !get(&v, k).is_empty() {
                        *t = get(&v, k).into();
                    }
                }
            }
            "auth" => {
                let v = d();
                if !get(&v, "mode").is_empty() {
                    r.auth_mode = get(&v, "mode").into();
                }
            }
            "grpc" | "ws" => r.url = get(&d(), "url").into(),
            "query" | "params:query" => r.query.extend(d()),
            "params:path" => r.path.extend(d()),
            "headers" => r.headers.extend(d()),
            n if n.starts_with("auth:") && !n.starts_with("auth:oauth2:") => {
                r.auth.insert(n[5..].into(), d());
            }
            "body" | "body:json" => r.json = bru::text(b),
            "body:text" => r.text = bru::text(b),
            "body:xml" => r.xml = bru::text(b),
            "body:sparql" => r.sparql = bru::text(b),
            "body:graphql" => r.gql = bru::text(b),
            "body:graphql:vars" => r.gql_vars = bru::text(b),
            "body:form-urlencoded" => r.form.extend(d()),
            "body:multipart-form" => r.multipart.extend(bru::dict_files(&b.inner)),
            "body:file" => r.files.extend(bru::dict_files(&b.inner)),
            "vars:pre-request" => r.vars_pre.extend(d()),
            "vars:post-response" => r.vars_post.extend(d()),
            "assert" => r.asserts.extend(d()),
            "script:pre-request" => r.script_pre = bru::text(b),
            "script:post-response" => r.script_post = bru::text(b),
            "tests" => r.tests = bru::text(b),
            "docs" => r.docs = bru::text(b),
            "settings" => r.settings = d(),
            _ => {}
        }
    }
    Ok(r)
}

fn blocks_of(r: &Request, scope: Scope) -> Vec<(String, String)> {
    let mut o: Vec<(String, String)> = vec![];
    let mut put = |n: &str, t: String| o.push((canon(n).to_string(), t));
    if !r.meta.is_empty() {
        put("meta", bru::write_dict("meta", &r.meta, Style::Plain));
    }
    if scope == Scope::Request {
        if !r.method.is_empty() && r.supported() {
            let m = r.method.to_lowercase();
            let mut v = vec![];
            let name = if METHODS.contains(&m.as_str()) {
                m.as_str()
            } else {
                v.push(Kv::new("method", r.method.clone()));
                "http"
            };
            v.push(Kv::new("url", r.url.clone()));
            v.push(Kv::new("body", r.body_mode.clone()));
            v.push(Kv::new("auth", r.auth_mode.clone()));
            put(name, bru::write_dict(name, &v, Style::Plain));
        }
    } else if r.auth_mode != "none" || r.auth.contains_key("none") {
        put("auth", bru::write_dict("auth", &[Kv::new("mode", r.auth_mode.clone())], Style::Plain));
    }
    for (n, v, st) in [
        ("params:query", &r.query, Style::Quoted),
        ("params:path", &r.path, Style::Plain),
        ("headers", &r.headers, Style::Quoted),
    ] {
        if v.iter().any(|k| !k.is_blank()) {
            put(n, bru::write_dict_sorted(n, v, st));
        }
    }
    if let Some(a) = r.auth.get(&r.auth_mode) {
        let n = format!("auth:{}", r.auth_mode);
        put(&n, bru::write_dict(&n, a, Style::Plain));
    }
    for (n, t) in [("body:json", &r.json), ("body:text", &r.text), ("body:xml", &r.xml), ("body:sparql", &r.sparql)] {
        if !t.is_empty() {
            put(n, bru::write_text(n, t));
        }
    }
    for (n, v) in [("body:form-urlencoded", &r.form), ("body:multipart-form", &r.multipart), ("body:file", &r.files)] {
        if v.iter().any(|k| !k.is_blank()) {
            put(n, bru::write_dict_sorted(n, v, Style::Quoted));
        }
    }
    for (n, t) in [("body:graphql", &r.gql), ("body:graphql:vars", &r.gql_vars)] {
        if !t.is_empty() {
            put(n, bru::write_text(n, t));
        }
    }
    for (n, v) in [("vars:pre-request", &r.vars_pre), ("vars:post-response", &r.vars_post), ("assert", &r.asserts)] {
        if v.iter().any(|k| !k.is_blank()) {
            put(n, bru::write_dict_sorted(n, v, Style::Plain));
        }
    }
    for (n, t) in [("script:pre-request", &r.script_pre), ("script:post-response", &r.script_post), ("tests", &r.tests)] {
        if !t.is_empty() {
            put(n, bru::write_text(n, t));
        }
    }
    if !r.settings.is_empty() {
        put("settings", bru::write_dict("settings", &r.settings, Style::Plain));
    }
    if !r.docs.is_empty() {
        put("docs", bru::write_text("docs", &r.docs));
    }
    o
}

fn render_bru(orig: Option<(&str, &Request)>, new: &Request, scope: Scope) -> String {
    let newb = blocks_of(new, scope);
    let Some((src, old)) = orig else {
        return newb.into_iter().map(|x| x.1).collect::<Vec<_>>().join("\n\n") + "\n";
    };
    let oldb = blocks_of(old, scope);
    let find = |v: &[(String, String)], n: &str| v.iter().find(|x| x.0 == n).map(|x| x.1.clone());
    let mut used = std::collections::HashSet::new();
    let mut out: Vec<Block> = vec![];
    for b in bru::split(src).unwrap_or_default() {
        // "body {" lama setara dengan body:json
        let c = if b.name == "body" { "body:json".to_string() } else { canon(&b.name).to_string() };
        match (find(&oldb, &c), find(&newb, &c)) {
            (o, Some(n)) => {
                if used.contains(&c) {
                    if o == Some(n) {
                        out.push(b);
                    }
                    continue;
                }
                used.insert(c);
                if o.as_ref() == Some(&n) {
                    out.push(b)
                } else {
                    out.push(Block { raw: n, ..b })
                }
            }
            (Some(_), None) => {}
            (None, None) => out.push(b),
        }
    }
    for (n, t) in newb {
        if used.contains(&n) {
            continue;
        }
        let o = order(&n);
        let at = out.iter().position(|b| order(&b.name) > o).unwrap_or(out.len());
        out.insert(at, Block { name: n, open: '{', inner: String::new(), raw: t });
    }
    out.into_iter().map(|b| b.raw).collect::<Vec<_>>().join("\n\n") + "\n"
}

// ---------- pintu masuk ----------

pub fn parse(fmt: Fmt, scope: Scope, src: &str) -> Result<Request, String> {
    let s = src.replace("\r\n", "\n");
    match fmt {
        Fmt::Bru => parse_bru(&s, scope),
        Fmt::Yml => yaml::parse(&s, scope),
    }
}

/// Tulis `new`. Bila `orig` diberikan, bagian yang tidak berubah disalin apa adanya.
pub fn render(fmt: Fmt, scope: Scope, orig: Option<(&str, &Request)>, new: &Request) -> String {
    if let Some((s, old)) = orig {
        if old == new {
            return s.to_string();
        }
    }
    let crlf = orig.is_some_and(|o| o.0.contains("\r\n"));
    let lf = orig.map(|(s, o)| (s.replace("\r\n", "\n"), o));
    let o = lf.as_ref().map(|(s, o)| (s.as_str(), *o));
    let t = match fmt {
        Fmt::Bru => render_bru(o, new, scope),
        Fmt::Yml => yaml::render(o, new, scope),
    };
    if crlf { t.replace('\n', "\r\n") } else { t }
}

/// Kolom tiap jenis auth: (kunci di .bru, label, rahasia).
pub fn auth_fields(mode: &str) -> &'static [(&'static str, &'static str, bool)] {
    match mode {
        "basic" | "digest" | "wsse" => &[("username", "Username", false), ("password", "Password", true)],
        "ntlm" => &[("username", "Username", false), ("password", "Password", true), ("domain", "Domain", false)],
        "bearer" => &[("token", "Token", true)],
        "apikey" => &[("key", "Key", false), ("value", "Value", true), ("placement", "Placement", false)],
        "awsv4" => &[
            ("accessKeyId", "Access key ID", false),
            ("secretAccessKey", "Secret access key", true),
            ("sessionToken", "Session token", true),
            ("service", "Service", false),
            ("region", "Region", false),
            ("profileName", "Profile name", false),
        ],
        "oauth2" => &[
            ("grant_type", "Grant type", false),
            ("callback_url", "Callback URL", false),
            ("authorization_url", "Authorization URL", false),
            ("access_token_url", "Access token URL", false),
            ("refresh_token_url", "Refresh token URL", false),
            ("username", "Username", false),
            ("password", "Password", true),
            ("client_id", "Client ID", false),
            ("client_secret", "Client secret", true),
            ("scope", "Scope", false),
            ("state", "State", false),
            ("pkce", "PKCE", false),
            ("credentials_placement", "Credentials placement", false),
            ("credentials_id", "Credentials ID", false),
            ("token_source", "Token source", false),
            ("token_placement", "Token placement", false),
            ("token_header_prefix", "Header prefix", false),
            ("token_query_key", "Query key", false),
            ("auto_fetch_token", "Auto fetch token", false),
            ("auto_refresh_token", "Auto refresh token", false),
        ],
        _ => &[],
    }
}

/// Kolom OAuth2 yang dipakai per grant type, dalam urutan yang ditulis Bruno.
pub fn oauth2_keys(grant: &str) -> Vec<&'static str> {
    let skip: &[&str] = match grant {
        "password" => &["callback_url", "authorization_url", "state", "pkce"],
        "client_credentials" => &["callback_url", "authorization_url", "state", "pkce", "username", "password"],
        "implicit" => &["access_token_url", "refresh_token_url", "username", "password", "client_secret", "pkce", "credentials_placement", "auto_refresh_token"],
        _ => &["username", "password"],
    };
    auth_fields("oauth2").iter().map(|f| f.0).filter(|k| !skip.contains(k)).collect()
}

pub fn auth_default(mode: &str) -> Vec<Kv> {
    if mode == "oauth2" {
        return oauth2_default("client_credentials");
    }
    auth_fields(mode).iter().map(|f| Kv::new(f.0, if f.0 == "placement" { "header" } else { "" })).collect()
}
pub fn oauth2_default(grant: &str) -> Vec<Kv> {
    oauth2_keys(grant)
        .into_iter()
        .filter(|k| *k != "token_query_key")
        .map(|k| {
            let v = match k {
                "grant_type" => grant,
                "credentials_placement" => "body",
                "credentials_id" => "credentials",
                "token_source" => "access_token",
                "token_placement" => "header",
                "token_header_prefix" => "Bearer",
                "auto_fetch_token" => "true",
                "auto_refresh_token" | "pkce" => "false",
                _ => "",
            };
            Kv::new(k, v)
        })
        .collect()
}
