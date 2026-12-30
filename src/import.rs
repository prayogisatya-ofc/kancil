//! Impor: ekspor JSON Bruno, Postman v2.x, dan perintah cURL.
use crate::bru::{Env, Kv};
use crate::collection::{self, EnvFile};
use crate::model::{self, Fmt, Request, Scope};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Summary {
    pub root: PathBuf,
    pub requests: usize,
    pub skipped: Vec<String>,
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v if v.is_object() || v.is_array() => serde_json::to_string_pretty(v).unwrap_or_default(),
        v => v.to_string(),
    }
}
fn arr(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}

enum Item {
    Folder(String, Request, Vec<Item>),
    Req(Request),
}

fn write_items(root: &Path, dir: &Path, items: Vec<Item>, n: &mut usize) -> Result<(), String> {
    let c = collection::Collection::open(root)?;
    for it in items {
        match it {
            Item::Folder(name, defaults, ch) => {
                let p = c.create_folder(dir, &name)?;
                let mut d = c.scope_doc(&p)?;
                let meta = std::mem::take(&mut d.req.meta);
                d.req = Request { meta, ..defaults };
                if d.req.auth_mode.is_empty() || d.req.auth_mode == "none" {
                    d.req.auth_mode = "inherit".into();
                }
                d.save()?;
                write_items(root, &p, ch, n)?;
            }
            Item::Req(r) => {
                c.create_request(dir, "", r)?;
                *n += 1;
            }
        }
    }
    Ok(())
}

pub fn import_json(file: &Path, dest: &Path) -> Result<Summary, String> {
    let t = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let j: Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| format!("Bukan JSON yang valid: {e}"))?;
    let j = if j["collection"]["info"].is_object() { j["collection"].clone() } else { j };
    let mut skipped = vec![];
    let postman = j["info"]["schema"].is_string() || j["info"]["_postman_id"].is_string();
    let (name, defaults, items, envs) = if postman {
        let mut d = Request { auth_mode: "none".into(), body_mode: "none".into(), ..Default::default() };
        postman_common(&j, &mut d);
        d.vars_pre = arr(&j["variable"]).iter().map(|v| Kv::new(s(&v["key"]), s(&v["value"]))).filter(|k| !k.name.is_empty()).collect();
        (s(&j["info"]["name"]), d, arr(&j["item"]).iter().map(postman_item).collect::<Vec<_>>(), vec![])
    } else if j["items"].is_array() && j["name"].is_string() {
        let mut d = Request { auth_mode: "none".into(), body_mode: "none".into(), ..Default::default() };
        bruno_request(&j["root"]["request"], &mut d);
        d.docs = s(&j["root"]["docs"]);
        let envs = arr(&j["environments"])
            .iter()
            .map(|e| Env {
                name: s(&e["name"]),
                vars: arr(&e["variables"]).iter().map(|v| Kv { secret: v["secret"] == true, ..bkv(v) }).collect(),
                ..Default::default()
            })
            .collect();
        (s(&j["name"]), d, arr(&j["items"]).iter().filter_map(|i| bruno_item(i, &mut skipped)).collect(), envs)
    } else {
        return Err("Format tidak dikenali. Yang didukung: ekspor JSON dari Bruno dan Postman Collection v2.0/v2.1".into());
    };
    let name = if name.is_empty() { "Collection impor".into() } else { name };
    let root = collection::create(dest, &name, Fmt::Bru)?;
    let c = collection::Collection::open(&root)?;
    let has = defaults != Request { auth_mode: "none".into(), body_mode: "none".into(), ..Default::default() };
    if has {
        let mut d = c.scope_doc(&root)?;
        d.req = defaults;
        d.save()?;
    }
    for e in envs {
        c.save_env(&EnvFile { path: c.env_path(&e.name), env: e })?;
    }
    let mut n = 0;
    write_items(&root, &root, items, &mut n)?;
    Ok(Summary { root, requests: n, skipped })
}

fn bkv(v: &Value) -> Kv {
    Kv {
        name: s(&v["name"]),
        value: s(&v["value"]),
        enabled: v["enabled"] != false,
        desc: s(&v["description"]),
        local: v["local"] == true,
        dtype: s(&v["dataType"]).replace("string", ""),
        ctype: s(&v["contentType"]),
        ..Default::default()
    }
}
fn bkvs(v: &Value) -> Vec<Kv> {
    arr(v).iter().map(bkv).collect()
}
fn snake(k: &str) -> String {
    k.chars().flat_map(|c| if c.is_uppercase() { vec!['_', c.to_ascii_lowercase()] } else { vec![c] }).collect()
}

fn bruno_request(q: &Value, r: &mut Request) {
    r.headers = bkvs(&q["headers"]);
    for p in arr(&q["params"]) {
        if p["type"] == "path" { &mut r.path } else { &mut r.query }.push(bkv(p));
    }
    let a = &q["auth"];
    if let Some(m) = a["mode"].as_str() {
        r.auth_mode = m.into();
        let src = &a[if m == "akamai-edgegrid" { "akamaiEdgegrid" } else { m }];
        if let Some(o) = src.as_object() {
            if m == "oauth2" {
                let mut v = model::oauth2_default(&s(&src["grantType"]));
                for (k, x) in o {
                    let k = snake(k);
                    if model::auth_fields("oauth2").iter().any(|f| f.0 == k) && !x.is_null() {
                        model::set(&mut v, &k, s(x));
                    }
                }
                r.auth.insert(m.into(), v);
            } else if m == "oauth1" {
                let v = o.iter().filter(|(k, _)| *k != "privateKeyType").map(|(k, x)| Kv::new(if k == "accessTokenSecret" { "token_secret".into() } else { snake(k) }, s(x)));
                r.auth.insert(m.into(), v.collect());
            } else {
                r.auth.insert(m.into(), o.iter().map(|(k, x)| Kv::new(k.clone(), s(x))).collect());
            }
        }
    }
    let b = &q["body"];
    if let Some(m) = b["mode"].as_str() {
        r.body_mode = m.into();
        r.json = s(&b["json"]);
        r.text = s(&b["text"]);
        r.xml = s(&b["xml"]);
        r.sparql = s(&b["sparql"]);
        r.gql = s(&b["graphql"]["query"]);
        r.gql_vars = s(&b["graphql"]["variables"]);
        r.form = bkvs(&b["formUrlEncoded"]);
        r.multipart = arr(&b["multipartForm"])
            .iter()
            .map(|v| {
                let mut k = bkv(v);
                k.file = v["type"] == "file";
                if k.file {
                    k.value = if v["value"].is_array() { arr(&v["value"]).iter().map(s).collect::<Vec<_>>().join("|") } else { s(&v["value"]) };
                }
                k
            })
            .collect();
        r.files = arr(&b["file"])
            .iter()
            .map(|v| Kv { name: "file".into(), value: s(&v["filePath"]), ctype: s(&v["contentType"]), enabled: v["selected"] == true, file: true, ..Default::default() })
            .collect();
    }
    r.vars_pre = bkvs(&q["vars"]["req"]);
    r.vars_post = bkvs(&q["vars"]["res"]);
    r.asserts = bkvs(&q["assertions"]);
    r.script_pre = s(&q["script"]["req"]);
    r.script_post = s(&q["script"]["res"]);
    r.tests = s(&q["tests"]);
    r.docs = s(&q["docs"]);
}

fn bruno_item(i: &Value, skipped: &mut Vec<String>) -> Option<Item> {
    let name = s(&i["name"]);
    match i["type"].as_str().unwrap_or("") {
        "folder" => {
            let mut d = Request { auth_mode: "inherit".into(), body_mode: "none".into(), ..Default::default() };
            bruno_request(&i["root"]["request"], &mut d);
            d.docs = s(&i["root"]["docs"]);
            Some(Item::Folder(name, d, arr(&i["items"]).iter().filter_map(|x| bruno_item(x, skipped)).collect()))
        }
        t @ ("http" | "http-request" | "graphql" | "graphql-request") => {
            let mut r = Request::new(&name, t.trim_end_matches("-request"), 1);
            r.auth_mode = "none".into();
            r.method = s(&i["request"]["method"]).to_uppercase();
            r.url = s(&i["request"]["url"]);
            bruno_request(&i["request"], &mut r);
            if let Some(o) = i["settings"].as_object() {
                r.settings = o.iter().filter(|(_, v)| !v.is_array()).map(|(k, v)| Kv::new(k.clone(), s(v))).collect();
            }
            Some(Item::Req(r))
        }
        t => {
            skipped.push(format!("{name} ({t})"));
            None
        }
    }
}

// ---------- Postman ----------

fn pm_script(v: &Value) -> String {
    let t = if v["exec"].is_array() { arr(&v["exec"]).iter().map(s).collect::<Vec<_>>().join("\n") } else { s(&v["exec"]) };
    let mut t = t.trim_end().to_string();
    for (a, b) in [
        ("pm.environment.set(", "bru.setEnvVar("), ("pm.environment.get(", "bru.getEnvVar("), ("pm.environment.unset(", "bru.deleteEnvVar("),
        ("pm.collectionVariables.set(", "bru.setVar("), ("pm.collectionVariables.get(", "bru.getVar("), ("pm.globals.set(", "bru.setGlobalEnvVar("),
        ("pm.globals.get(", "bru.getGlobalEnvVar("), ("pm.variables.set(", "bru.setVar("), ("pm.variables.get(", "bru.getVar("),
        ("postman.setEnvironmentVariable(", "bru.setEnvVar("), ("pm.response.json()", "res.getBody()"), ("pm.response.text()", "JSON.stringify(res.getBody())"),
        ("pm.response.code", "res.getStatus()"), ("pm.response.responseTime", "res.getResponseTime()"), ("pm.response.headers.get(", "res.getHeader("),
        ("pm.response.to.have.status(", "expect(res.getStatus()).to.equal("), ("pm.expect(", "expect("), ("pm.test(", "test("),
    ] {
        t = t.replace(a, b);
    }
    t
}
fn postman_common(i: &Value, r: &mut Request) {
    for e in arr(&i["event"]) {
        let c = pm_script(&e["script"]);
        match e["listen"].as_str() {
            Some("prerequest") => r.script_pre = c,
            Some("test") if c.contains("test(") => r.tests = c,
            Some("test") => r.script_post = c,
            _ => {}
        }
    }
    let a = if i["request"]["auth"].is_object() { &i["request"]["auth"] } else { &i["auth"] };
    if let Some(t) = a["type"].as_str() {
        let g = |k: &str| match &a[t] {
            Value::Array(l) => l.iter().find(|x| x["key"] == k).map(|x| s(&x["value"])).unwrap_or_default(),
            o => s(&o[k]),
        };
        let mode = match t { "noauth" => "none", t => t };
        let v = match mode {
            "basic" | "digest" => vec![Kv::new("username", g("username")), Kv::new("password", g("password"))],
            "ntlm" => vec![Kv::new("username", g("username")), Kv::new("password", g("password")), Kv::new("domain", g("domain"))],
            "bearer" => vec![Kv::new("token", g("token"))],
            "apikey" => vec![Kv::new("key", g("key")), Kv::new("value", g("value")), Kv::new("placement", if g("in") == "query" { "queryparams" } else { "header" })],
            "awsv4" => vec![
                Kv::new("accessKeyId", g("accessKey")), Kv::new("secretAccessKey", g("secretKey")), Kv::new("sessionToken", g("sessionToken")),
                Kv::new("service", g("service")), Kv::new("region", g("region")), Kv::new("profileName", ""),
            ],
            "oauth2" => {
                let gt = match g("grant_type").as_str() { "" => "authorization_code".to_string(), "password_credentials" => "password".into(), x if x.starts_with("authorization_code") => "authorization_code".into(), x => x.into() };
                let mut v = model::oauth2_default(&gt);
                for (k, p) in [("authorization_url", "authUrl"), ("access_token_url", "accessTokenUrl"), ("client_id", "clientId"), ("client_secret", "clientSecret"), ("scope", "scope"), ("callback_url", "redirect_uri"), ("username", "username"), ("password", "password"), ("state", "state")] {
                    if v.iter().any(|x| x.name == k) {
                        model::set(&mut v, k, g(p));
                    }
                }
                v
            }
            _ => vec![],
        };
        r.auth_mode = mode.into();
        if !v.is_empty() {
            r.auth.insert(mode.into(), v);
        }
    }
}
fn pm_desc(v: &Value) -> String {
    if v.is_object() { s(&v["content"]) } else { s(v) }
}
fn pm_kvs(v: &Value) -> Vec<Kv> {
    arr(v).iter().map(|h| Kv { enabled: h["disabled"] != true, desc: pm_desc(&h["description"]), ..Kv::new(s(&h["key"]), s(&h["value"])) }).collect()
}
fn postman_item(i: &Value) -> Item {
    let name = s(&i["name"]);
    if i["item"].is_array() {
        let mut d = Request { auth_mode: "inherit".into(), body_mode: "none".into(), ..Default::default() };
        postman_common(i, &mut d);
        d.docs = pm_desc(&i["description"]);
        return Item::Folder(name, d, arr(&i["item"]).iter().map(postman_item).collect());
    }
    let q = &i["request"];
    let mut r = Request::new(&name, "http", 1);
    if q.is_string() {
        r.url = s(q);
        return Item::Req(r);
    }
    r.method = Some(s(&q["method"])).filter(|m| !m.is_empty()).unwrap_or("GET".into()).to_uppercase();
    r.url = if q["url"].is_object() { s(&q["url"]["raw"]) } else { s(&q["url"]) };
    r.headers = pm_kvs(&q["header"]);
    r.query = pm_kvs(&q["url"]["query"]);
    r.path = pm_kvs(&q["url"]["variable"]);
    r.docs = pm_desc(&q["description"]);
    if r.query.is_empty() {
        r.url_to_params();
    }
    postman_common(i, &mut r);
    let b = &q["body"];
    match b["mode"].as_str() {
        Some("raw") => {
            let raw = s(&b["raw"]);
            let lang = s(&b["options"]["raw"]["language"]);
            let xml = lang == "xml" || r.headers.iter().any(|h| h.name.eq_ignore_ascii_case("content-type") && h.value.contains("xml"));
            let js = lang == "json" || raw.trim_start().starts_with(['{', '[']);
            if xml {
                r.body_mode = "xml".into();
                r.xml = raw;
            } else if js {
                r.body_mode = "json".into();
                r.json = raw;
            } else if !raw.is_empty() {
                r.body_mode = "text".into();
                r.text = raw;
            }
        }
        Some("urlencoded") => {
            r.body_mode = "formUrlEncoded".into();
            r.form = pm_kvs(&b["urlencoded"]);
        }
        Some("formdata") => {
            r.body_mode = "multipartForm".into();
            r.multipart = pm_kvs(&b["formdata"]);
            for (k, v) in r.multipart.iter_mut().zip(arr(&b["formdata"])) {
                if v["type"] == "file" {
                    k.file = true;
                    k.value = if v["src"].is_array() { arr(&v["src"]).iter().map(s).collect::<Vec<_>>().join("|") } else { s(&v["src"]) };
                }
            }
        }
        Some("file") => {
            r.body_mode = "file".into();
            r.files = vec![Kv { file: true, ..Kv::new("file", s(&b["file"]["src"])) }];
        }
        Some("graphql") => {
            model::set(&mut r.meta, "type", "graphql");
            r.body_mode = "graphql".into();
            r.gql = s(&b["graphql"]["query"]);
            r.gql_vars = s(&b["graphql"]["variables"]);
        }
        _ => {}
    }
    Item::Req(r)
}

// ---------- cURL ----------

pub fn shell_words(t: &str) -> Vec<String> {
    let t = t.replace("\\\r\n", " ").replace("\\\n", " ").replace("^\r\n", " ").replace("^\n", " ");
    let mut out = vec![];
    let mut cur = String::new();
    let mut has = false;
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\'' => {
                has = true;
                for c in it.by_ref() {
                    if c == '\'' {
                        break;
                    }
                    cur.push(c);
                }
            }
            '$' if it.peek() == Some(&'\'') => {
                it.next();
                has = true;
                while let Some(c) = it.next() {
                    match c {
                        '\'' => break,
                        '\\' => match it.next() {
                            Some('n') => cur.push('\n'),
                            Some('t') => cur.push('\t'),
                            Some('r') => cur.push('\r'),
                            Some(c) => cur.push(c),
                            None => {}
                        },
                        c => cur.push(c),
                    }
                }
            }
            '"' => {
                has = true;
                while let Some(c) = it.next() {
                    match c {
                        '"' => break,
                        '\\' => match it.next() {
                            Some(c @ ('"' | '\\' | '$' | '`')) => cur.push(c),
                            Some(c) => {
                                cur.push('\\');
                                cur.push(c)
                            }
                            None => {}
                        },
                        c => cur.push(c),
                    }
                }
            }
            '\\' => {
                if let Some(c) = it.next() {
                    cur.push(c);
                    has = true;
                }
            }
            c if c.is_whitespace() => {
                if has || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                has = false;
            }
            c => cur.push(c),
        }
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn is_curl(t: &str) -> bool {
    let t = t.trim_start();
    t.starts_with("curl ") || t.starts_with("curl.exe ")
}

pub fn from_curl(t: &str) -> Option<Request> {
    if !is_curl(t) {
        return None;
    }
    let mut r = Request::new("", "http", 1);
    r.auth_mode = "none".into();
    let mut method = None;
    let mut data: Vec<String> = vec![];
    let (mut get, mut form) = (false, false);
    let mut w = shell_words(t).into_iter().skip(1);
    while let Some(a) = w.next() {
        let (flag, mut inline) = match a.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ if a.len() > 2 && a.starts_with('-') && !a.starts_with("--") && "XHdFuAbe".contains(a.as_bytes()[1] as char) => (a[..2].into(), Some(a[2..].into())),
            _ => (a.clone(), None),
        };
        let mut next = || inline.take().or_else(|| w.next()).unwrap_or_default();
        match flag.as_str() {
            "-X" | "--request" => method = Some(next().to_uppercase()),
            "--url" => r.url = next(),
            "-H" | "--header" => {
                let h = next();
                if let Some((k, v)) = h.split_once(':') {
                    r.headers.push(Kv::new(k.trim(), v.trim()));
                }
            }
            "-A" | "--user-agent" => r.headers.push(Kv::new("User-Agent", next())),
            "-e" | "--referer" => r.headers.push(Kv::new("Referer", next())),
            "-b" | "--cookie" => r.headers.push(Kv::new("Cookie", next())),
            "-d" | "--data" | "--data-raw" | "--data-binary" | "--data-ascii" => data.push(next()),
            "--json" => {
                data.push(next());
                r.headers.push(Kv::new("Content-Type", "application/json"));
            }
            "--data-urlencode" => {
                data.push(next());
                form = true
            }
            "-F" | "--form" | "--form-string" => {
                let f = next();
                let (k, v) = f.split_once('=').unwrap_or((&f, ""));
                r.body_mode = "multipartForm".into();
                r.multipart.push(match v.strip_prefix('@') {
                    Some(p) => Kv { file: true, ..Kv::new(k, p.split(';').next().unwrap_or(p)) },
                    None => Kv::new(k, v),
                });
            }
            "-u" | "--user" => {
                let u = next();
                let (a, b) = u.split_once(':').unwrap_or((&u, ""));
                r.auth_mode = "basic".into();
                r.auth.insert("basic".into(), vec![Kv::new("username", a), Kv::new("password", b)]);
            }
            "-G" | "--get" => get = true,
            "-I" | "--head" => method = Some("HEAD".into()),
            "-o" | "--output" | "-w" | "--write-out" | "-m" | "--max-time" | "--connect-timeout" | "--cacert" | "--cert" | "--key" | "-x" | "--proxy" | "--resolve" | "--retry" => {
                next();
            }
            f if !f.starts_with('-') && r.url.is_empty() => r.url = f.into(),
            _ => {}
        }
    }
    if !data.is_empty() {
        let d = data.join("&");
        if get {
            r.url += &format!("{}{d}", if r.url.contains('?') { "&" } else { "?" });
        } else {
            let ct = r.headers.iter().find(|h| h.name.eq_ignore_ascii_case("content-type")).map(|h| h.value.to_lowercase()).unwrap_or_default();
            if ct.contains("json") || (ct.is_empty() && serde_json::from_str::<Value>(&d).is_ok_and(|v| v.is_object() || v.is_array())) {
                r.body_mode = "json".into();
                r.json = serde_json::from_str::<Value>(&d).ok().and_then(|v| serde_json::to_string_pretty(&v).ok()).unwrap_or(d);
            } else if ct.contains("xml") {
                r.body_mode = "xml".into();
                r.xml = d;
            } else if form || ct.is_empty() || ct.contains("urlencoded") {
                r.body_mode = "formUrlEncoded".into();
                r.form = d.split('&').map(|p| p.split_once('=').unwrap_or((p, ""))).map(|(k, v)| Kv::new(unpct(k), unpct(v))).collect();
                r.headers.retain(|h| !h.name.eq_ignore_ascii_case("content-type"));
            } else {
                r.body_mode = "text".into();
                r.text = d;
            }
        }
    }
    let body = r.body_mode != "none";
    r.method = method.unwrap_or(if body { "POST" } else { "GET" }.into());
    r.url_to_params();
    let u = r.url.split('?').next().unwrap_or("").trim_end_matches('/');
    let n = u.rsplit('/').next().filter(|x| !x.is_empty()).unwrap_or(u).to_string();
    model::set(&mut r.meta, "name", if n.is_empty() { "Request baru".into() } else { n });
    Some(r)
}

pub fn unpct(t: &str) -> String {
    let b = t.as_bytes();
    let mut o = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && t.is_char_boundary(i + 1) {
            if let Some(x) = t.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                o.push(x);
                i += 3;
                continue;
            }
        }
        o.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

pub fn to_curl(method: &str, url: &str, headers: &[(String, String)], body: &str) -> String {
    let q = |x: &str| format!("'{}'", x.replace('\'', "'\\''"));
    let mut o = format!("curl -X {method} {}", q(url));
    for (k, v) in headers {
        o += &format!(" \\\n  -H {}", q(&format!("{k}: {v}")));
    }
    if !body.is_empty() {
        o += &format!(" \\\n  --data-raw {}", q(body));
    }
    o
}

/// Satu file JSON dalam format ekspor Bruno, untuk cadangan atau dibagikan.
pub fn export_json(c: &collection::Collection) -> Result<String, String> {
    use serde_json::json;
    fn kvs(v: &[Kv]) -> Value {
        v.iter()
            .map(|k| {
                let mut o = json!({"name": k.name, "value": k.value, "enabled": k.enabled});
                if !k.desc.is_empty() {
                    o["description"] = k.desc.clone().into();
                }
                if k.local {
                    o["local"] = true.into();
                }
                o
            })
            .collect()
    }
    fn camel(k: &str) -> String {
        let mut up = false;
        k.chars().filter_map(|c| if c == '_' { up = true; None } else if up { up = false; Some(c.to_ascii_uppercase()) } else { Some(c) }).collect()
    }
    fn req(r: &Request) -> Value {
        let mut params: Vec<Value> = vec![];
        for (t, l) in [("query", &r.query), ("path", &r.path)] {
            for k in l {
                params.push(json!({"name": k.name, "value": k.value, "type": t, "enabled": k.enabled}));
            }
        }
        let mut auth = json!({"mode": r.auth_mode});
        if let Some(a) = r.auth.get(&r.auth_mode) {
            let snake = matches!(r.auth_mode.as_str(), "oauth2" | "oauth1");
            let o: serde_json::Map<String, Value> = a
                .iter()
                .map(|k| {
                    let n = if k.name == "token_secret" { "accessTokenSecret".into() } else if snake { camel(&k.name) } else { k.name.clone() };
                    let v = match k.value.as_str() { "true" if snake => true.into(), "false" if snake => false.into(), x => Value::from(x) };
                    (n, v)
                })
                .collect();
            auth[if r.auth_mode == "akamai-edgegrid" { "akamaiEdgegrid" } else { r.auth_mode.as_str() }] = o.into();
        }
        let mp: Vec<Value> = r.multipart.iter().map(|k| {
            let v: Value = if k.file { k.value.split('|').map(Value::from).collect() } else { k.value.clone().into() };
            json!({"type": if k.file { "file" } else { "text" }, "name": k.name, "value": v, "contentType": k.ctype, "enabled": k.enabled})
        }).collect();
        let files: Vec<Value> = r.files.iter().map(|k| json!({"filePath": k.value, "contentType": k.ctype, "selected": k.enabled})).collect();
        json!({
            "url": r.url, "method": r.method, "headers": kvs(&r.headers), "params": params, "auth": auth,
            "body": {"mode": r.body_mode, "json": r.json, "text": r.text, "xml": r.xml, "sparql": r.sparql, "graphql": {"query": r.gql, "variables": r.gql_vars}, "formUrlEncoded": kvs(&r.form), "multipartForm": mp, "file": files},
            "script": {"req": r.script_pre, "res": r.script_post}, "vars": {"req": kvs(&r.vars_pre), "res": kvs(&r.vars_post)},
            "assertions": kvs(&r.asserts), "tests": r.tests, "docs": r.docs
        })
    }
    fn go(c: &collection::Collection, v: &[collection::Node]) -> Vec<Value> {
        v.iter()
            .enumerate()
            .filter_map(|(i, n)| match &n.kind {
                collection::Kind::Folder(ch) => {
                    let d = c.scope_doc(&n.path).ok()?.req;
                    let mut q = req(&d);
                    for k in ["url", "method", "params", "body", "assertions", "docs"] {
                        q.as_object_mut()?.remove(k);
                    }
                    Some(json!({"type": "folder", "name": n.name, "seq": i + 1, "root": {"request": q, "docs": d.docs, "meta": {"name": n.name}}, "items": go(c, ch)}))
                }
                collection::Kind::Request { .. } => {
                    let d = collection::Doc::load(&n.path, c.fmt, Scope::Request).ok()?.req;
                    d.supported().then(|| json!({"type": d.kind(), "name": n.name, "seq": i + 1, "request": req(&d)}))
                }
                _ => None,
            })
            .collect()
    }
    let root = c.scope_doc(&c.root)?.req;
    let mut q = req(&root);
    for k in ["url", "method", "params", "body", "assertions", "docs"] {
        q.as_object_mut().unwrap().remove(k);
    }
    let envs: Vec<Value> = c
        .envs
        .iter()
        .map(|e| {
            let v: Vec<Value> = e.env.vars.iter().map(|k| json!({"name": k.name, "value": if k.secret { "" } else { &k.value }, "enabled": k.enabled, "secret": k.secret, "type": "text"})).collect();
            json!({"name": e.env.name, "variables": v})
        })
        .collect();
    let j = json!({"name": c.name, "version": "1", "items": go(c, &c.tree), "environments": envs, "root": {"request": q, "docs": root.docs}, "brunoConfig": {"version": "1", "name": c.name, "type": "collection", "ignore": ["node_modules", ".git"]}});
    serde_json::to_string_pretty(&j).map_err(|e| e.to_string())
}
