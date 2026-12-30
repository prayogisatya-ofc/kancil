//! OpenCollection YAML, format baru Bruno. Bagian tingkat atas yang tidak berubah disalin apa adanya.
use crate::bru::{Env, Kv};
use crate::model::{get, set, Request, Scope};
use serde_yaml_ng::{Mapping, Value};

fn s(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}
fn at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(v, |v, k| v.get(*k))
}
fn seq<'a>(v: &'a Value, path: &[&str]) -> impl Iterator<Item = &'a Value> {
    at(v, path).and_then(|x| x.as_sequence()).into_iter().flatten()
}
fn desc(v: &Value) -> String {
    match v.get("description") {
        Some(d @ Value::Mapping(_)) => s(d.get("content")),
        d => s(d),
    }
}
fn kv(v: &Value) -> Kv {
    let mut k = Kv::new(s(v.get("name")), "");
    match v.get("value") {
        Some(t @ Value::Mapping(_)) => {
            k.value = s(t.get("data"));
            let d = s(t.get("type"));
            if d != "string" {
                k.dtype = d;
            }
        }
        Some(Value::Sequence(l)) => k.value = l.iter().map(|x| s(Some(x))).collect::<Vec<_>>().join("|"),
        x => k.value = s(x),
    }
    k.enabled = v.get("disabled").and_then(|b| b.as_bool()) != Some(true);
    k.desc = desc(v);
    k.ctype = s(v.get("contentType"));
    k.file = s(v.get("type")) == "file";
    k
}
fn kvs(v: &Value, p: &[&str]) -> Vec<Kv> {
    seq(v, p).map(kv).collect()
}

/// (kunci .bru, jalur di YAML)
const OAUTH2: [(&str, &[&str]); 17] = [
    ("callback_url", &["callbackUrl"]),
    ("authorization_url", &["authorizationUrl"]),
    ("access_token_url", &["accessTokenUrl"]),
    ("refresh_token_url", &["refreshTokenUrl"]),
    ("username", &["resourceOwner", "username"]),
    ("password", &["resourceOwner", "password"]),
    ("client_id", &["credentials", "clientId"]),
    ("client_secret", &["credentials", "clientSecret"]),
    ("credentials_placement", &["credentials", "placement"]),
    ("scope", &["scope"]),
    ("state", &["state"]),
    ("credentials_id", &["tokenConfig", "id"]),
    ("token_source", &["tokenConfig", "source"]),
    ("token_header_prefix", &["tokenConfig", "placement", "header"]),
    ("token_query_key", &["tokenConfig", "placement", "query"]),
    ("auto_fetch_token", &["settings", "autoFetchToken"]),
    ("auto_refresh_token", &["settings", "autoRefreshToken"]),
];

fn camel(k: &str) -> String {
    if k == "token_secret" {
        return "accessTokenSecret".into();
    }
    let mut o = String::new();
    let mut up = false;
    for c in k.chars() {
        if c == '_' {
            up = true
        } else if up {
            o.extend(c.to_uppercase());
            up = false
        } else {
            o.push(c)
        }
    }
    o
}
const OAUTH1: [&str; 14] = [
    "consumer_key", "consumer_secret", "access_token", "token_secret", "callback_url", "verifier", "signature_method", "private_key",
    "timestamp", "nonce", "version", "realm", "placement", "include_body_hash",
];

fn parse_auth(a: Option<&Value>, r: &mut Request) {
    match a {
        Some(Value::String(m)) => r.auth_mode = m.clone(),
        Some(m @ Value::Mapping(map)) => {
            let ty = s(m.get("type"));
            let mut v = vec![];
            if ty == "oauth2" {
                let grant = match s(m.get("flow")).as_str() {
                    "resource_owner_password_credentials" => "password".to_string(),
                    f => f.to_string(),
                };
                v = crate::model::oauth2_default(&grant);
                for (k, p) in OAUTH2 {
                    if let Some(x) = at(m, p) {
                        set(&mut v, k, s(Some(x)));
                        if k == "token_query_key" {
                            set(&mut v, "token_placement", "url");
                            v.retain(|k| k.name != "token_header_prefix");
                        }
                    }
                }
                if let Some(p) = m.get("pkce") {
                    set(&mut v, "pkce", (p.get("disabled").and_then(|b| b.as_bool()) != Some(true)).to_string());
                }
            } else if ty == "oauth1" {
                for k in OAUTH1 {
                    let x = m.get(camel(k).as_str());
                    let val = match x {
                        Some(p @ Value::Mapping(_)) if s(p.get("type")) == "file" => format!("@file({})", s(p.get("value"))),
                        Some(p @ Value::Mapping(_)) => s(p.get("value")),
                        x => s(x),
                    };
                    v.push(Kv::new(k, val));
                }
            } else {
                for (k, x) in map {
                    let k = s(Some(k));
                    if k != "type" {
                        let mut x = s(Some(x));
                        if ty == "apikey" && k == "placement" && x == "query" {
                            x = "queryparams".into();
                        }
                        v.push(Kv::new(k, x));
                    }
                }
            }
            r.auth.insert(ty.clone(), v);
            r.auth_mode = ty;
        }
        _ => {}
    }
}

pub fn parse(src: &str, scope: Scope) -> Result<Request, String> {
    let d: Value = serde_yaml_ng::from_str(src).map_err(|e| e.to_string())?;
    let mut r = Request { body_mode: "none".into(), auth_mode: "none".into(), ..Default::default() };
    if let Some(Value::Mapping(m)) = d.get("info") {
        for (k, v) in m {
            let mut e = Kv::new(s(Some(k)), s(Some(v)));
            if let Value::Sequence(l) = v {
                e.list = Some(l.iter().map(|x| s(Some(x))).collect());
            }
            r.meta.push(e);
        }
    }
    let (net, rt) = match scope {
        Scope::Request => (if d.get("graphql").is_some() { "graphql" } else if d.get("grpc").is_some() { "grpc" } else if d.get("websocket").is_some() { "websocket" } else { "http" }, "runtime"),
        _ => ("request", "request"),
    };
    if scope == Scope::Request {
        r.method = s(at(&d, &[net, "method"]));
        if r.method.is_empty() {
            r.method = if net == "graphql" { "POST" } else { "GET" }.into();
        }
        r.url = s(at(&d, &[net, "url"]));
        if get(&r.meta, "type").is_empty() {
            set(&mut r.meta, "type", net);
        }
        for v in seq(&d, &[net, "params"]) {
            if s(v.get("type")) == "path" { &mut r.path } else { &mut r.query }.push(kv(v));
        }
        if let Some(b) = at(&d, &[net, "body"]) {
            let data = s(b.get("data"));
            match s(b.get("type")).as_str() {
                "form-urlencoded" => {
                    r.body_mode = "formUrlEncoded".into();
                    r.form = kvs(b, &["data"]);
                }
                "multipart-form" => {
                    r.body_mode = "multipartForm".into();
                    r.multipart = kvs(b, &["data"]);
                }
                "file" => {
                    r.body_mode = "file".into();
                    r.files = seq(b, &["data"])
                        .map(|f| Kv {
                            name: "file".into(),
                            value: s(f.get("filePath")),
                            ctype: s(f.get("contentType")),
                            enabled: f.get("selected").and_then(|b| b.as_bool()) == Some(true),
                            desc: desc(f),
                            file: true,
                            ..Default::default()
                        })
                        .collect();
                }
                "" => {}
                t => {
                    r.body_mode = t.into();
                    if let Some(x) = r.text_body_mut() {
                        *x = data;
                    }
                }
            }
            if net == "graphql" {
                r.gql = s(b.get("query"));
                r.gql_vars = s(b.get("variables"));
            }
        }
        if net == "graphql" {
            r.body_mode = "graphql".into();
        }
    }
    r.headers = kvs(&d, &[net, "headers"]);
    parse_auth(at(&d, &[net, "auth"]), &mut r);
    r.vars_pre = kvs(&d, &[rt, "variables"]);
    for a in seq(&d, &[rt, "actions"]).filter(|a| s(a.get("type")) == "set-variable") {
        r.vars_post.push(Kv {
            name: s(at(a, &["variable", "name"])),
            value: s(at(a, &["selector", "expression"])),
            enabled: a.get("disabled").and_then(|b| b.as_bool()) != Some(true),
            local: s(at(a, &["variable", "scope"])) == "request",
            desc: desc(a),
            ..Default::default()
        });
    }
    for c in seq(&d, &[rt, "scripts"]) {
        let code = s(c.get("code"));
        match s(c.get("type")).as_str() {
            "before-request" => r.script_pre = code,
            "after-response" => r.script_post = code,
            "tests" => r.tests = code,
            _ => {}
        }
    }
    for a in seq(&d, &[rt, "assertions"]) {
        let (op, v) = (s(a.get("operator")), s(a.get("value")));
        r.asserts.push(Kv {
            name: s(a.get("expression")),
            value: if a.get("value").is_some() { format!("{op} {v}") } else { op },
            enabled: a.get("disabled").and_then(|b| b.as_bool()) != Some(true),
            desc: desc(a),
            ..Default::default()
        });
    }
    if let Some(Value::Mapping(m)) = d.get("settings") {
        for (k, v) in m {
            let mut e = Kv::new(s(Some(k)), s(Some(v)));
            if let Value::Sequence(l) = v {
                e.list = Some(l.iter().map(|x| s(Some(x))).collect());
            }
            r.settings.push(e);
        }
    }
    r.docs = match d.get("docs") {
        Some(m @ Value::Mapping(_)) => s(m.get("content")),
        x => s(x),
    };
    Ok(r)
}

fn map(items: Vec<(&str, Value)>) -> Value {
    Value::Mapping(items.into_iter().map(|(k, v)| (Value::from(k), v)).collect::<Mapping>())
}
/// Angka dan boolean di info/settings kembali ke tipe aslinya.
fn scalar(v: &str) -> Value {
    match v {
        "true" => true.into(),
        "false" => false.into(),
        _ => v.parse::<i64>().map(Value::from).or_else(|_| v.parse::<f64>().map(Value::from)).unwrap_or_else(|_| v.into()),
    }
}
fn put(v: &mut Value, k: &str, x: Option<Value>) {
    let m = v.as_mapping_mut().unwrap();
    match x {
        Some(x) => {
            m.insert(k.into(), x);
        }
        None => {
            m.shift_remove(k);
        }
    }
}
fn tail(k: &Kv, v: &mut Value) {
    if !k.desc.is_empty() {
        put(v, "description", Some(k.desc.clone().into()));
    }
    if !k.enabled {
        put(v, "disabled", Some(true.into()));
    }
}
fn list(items: &[Kv], f: impl Fn(&Kv) -> Value) -> Option<Value> {
    let l: Vec<Value> = items
        .iter()
        .filter(|k| !k.is_blank())
        .map(|k| {
            let mut v = f(k);
            tail(k, &mut v);
            v
        })
        .collect();
    (!l.is_empty()).then_some(Value::Sequence(l))
}
fn pair(k: &Kv) -> Value {
    let v = if k.dtype.is_empty() { k.value.clone().into() } else { map(vec![("type", k.dtype.clone().into()), ("data", k.value.clone().into())]) };
    map(vec![("name", k.name.clone().into()), ("value", v)])
}
fn set_path(v: &mut Value, p: &[&str], x: Value) {
    if p.len() == 1 {
        return put(v, p[0], Some(x));
    }
    if v.get(p[0]).is_none() {
        put(v, p[0], Some(map(vec![])));
    }
    set_path(v.get_mut(p[0]).unwrap(), &p[1..], x)
}

fn auth_value(r: &Request) -> Option<Value> {
    let m = r.auth_mode.as_str();
    if m == "none" {
        return None;
    }
    if m == "inherit" {
        return Some("inherit".into());
    }
    let mut v = map(vec![("type", m.into())]);
    let e = vec![];
    let f = r.auth.get(m).unwrap_or(&e);
    if m == "oauth2" {
        let g = get(f, "grant_type");
        put(&mut v, "flow", Some(if g == "password" { "resource_owner_password_credentials" } else { g }.into()));
        for (k, p) in OAUTH2 {
            let x = get(f, k);
            let by_place = match k {
                "token_header_prefix" => get(f, "token_placement") != "url",
                "token_query_key" => get(f, "token_placement") == "url",
                _ => !x.is_empty(),
            };
            if by_place {
                set_path(&mut v, p, if k.starts_with("auto_") { scalar(x) } else { x.into() });
            }
        }
        if g == "authorization_code" {
            put(&mut v, "pkce", Some(if get(f, "pkce") == "true" { map(vec![]) } else { map(vec![("disabled", true.into())]) }));
        }
    } else {
        for k in f {
            let key = if m == "oauth1" { camel(&k.name) } else { k.name.clone() };
            let x: Value = match (m, k.name.as_str()) {
                ("apikey", "placement") => if k.value == "queryparams" { "query" } else { "header" }.into(),
                ("oauth1", "include_body_hash") => scalar(&k.value),
                ("oauth1", "private_key") => match k.value.strip_prefix("@file(").and_then(|x| x.strip_suffix(')')) {
                    Some(p) => map(vec![("type", "file".into()), ("value", p.into())]),
                    None => map(vec![("type", "text".into()), ("value", k.value.clone().into())]),
                },
                ("akamai-edgegrid", "maxBodySize") => scalar(&k.value),
                _ => k.value.clone().into(),
            };
            put(&mut v, &key, Some(x));
        }
    }
    Some(v)
}

fn body_value(r: &Request) -> Option<Value> {
    let data = |t: &str, d: Option<Value>| {
        let mut v = map(vec![("type", t.into())]);
        if d.is_some() {
            put(&mut v, "data", d);
        }
        Some(v)
    };
    match r.body_mode.as_str() {
        "json" => data("json", Some(r.json.clone().into())),
        "text" => data("text", Some(r.text.clone().into())),
        "xml" => data("xml", Some(r.xml.clone().into())),
        "sparql" => data("sparql", Some(r.sparql.clone().into())),
        "formUrlEncoded" => data("form-urlencoded", list(&r.form, pair)),
        "multipartForm" => data(
            "multipart-form",
            list(&r.multipart, |k| {
                let v: Value = if k.file { Value::Sequence(k.value.split('|').filter(|x| !x.is_empty()).map(Value::from).collect()) } else { k.value.clone().into() };
                let mut m = map(vec![("name", k.name.clone().into()), ("type", if k.file { "file" } else { "text" }.into()), ("value", v)]);
                if !k.ctype.is_empty() {
                    put(&mut m, "contentType", Some(k.ctype.clone().into()));
                }
                m
            }),
        ),
        "file" => {
            let l: Vec<Value> = r
                .files
                .iter()
                .map(|k| map(vec![("filePath", k.value.clone().into()), ("contentType", k.ctype.clone().into()), ("selected", k.enabled.into())]))
                .collect();
            data("file", (!l.is_empty()).then_some(Value::Sequence(l)))
        }
        "graphql" => Some(map(vec![("query", r.gql.clone().into()), ("variables", r.gql_vars.clone().into())])),
        _ => None,
    }
}

type Part = (&'static [&'static str], Option<Value>);

fn parts(r: &Request, scope: Scope, orig: &Value) -> Vec<Part> {
    let mut o: Vec<Part> = vec![];
    let meta = r.meta.iter().map(|k| {
        let v = match &k.list {
            Some(l) => Value::Sequence(l.iter().map(|x| x.clone().into()).collect()),
            None if k.name == "seq" => scalar(&k.value),
            None => k.value.clone().into(),
        };
        (Value::from(k.name.as_str()), v)
    });
    o.push((&["info"], Some(Value::Mapping(meta.collect()))));
    let gql = r.kind() == "graphql";
    let params = {
        let mut p = vec![];
        for (t, l) in [("query", &r.query), ("path", &r.path)] {
            if let Some(Value::Sequence(x)) = list(l, |k| map(vec![("name", k.name.clone().into()), ("value", k.value.clone().into()), ("type", t.into())])) {
                p.extend(x);
            }
        }
        (!p.is_empty()).then_some(Value::Sequence(p))
    };
    let headers = list(&r.headers, pair);
    let vars = list(&r.vars_pre, pair);
    let actions = list(&r.vars_post, |k| {
        map(vec![
            ("type", "set-variable".into()),
            ("phase", "after-response".into()),
            ("selector", map(vec![("expression", k.value.clone().into()), ("method", "jsonq".into())])),
            ("variable", map(vec![("name", k.name.clone().into()), ("scope", if k.local { "request" } else { "runtime" }.into())])),
        ])
    });
    let rt = if scope == Scope::Request { "runtime" } else { "request" };
    let mut sc: Vec<Value> = vec![];
    for (t, c) in [("before-request", &r.script_pre), ("after-response", &r.script_post), ("tests", &r.tests)] {
        if !c.is_empty() {
            sc.push(map(vec![("type", t.into()), ("code", c.clone().into())]));
        }
    }
    sc.extend(seq(orig, &[rt, "scripts"]).filter(|x| s(x.get("type")).starts_with("grpc:")).cloned());
    let scripts = (!sc.is_empty()).then_some(Value::Sequence(sc));
    if scope == Scope::Request {
        macro_rules! net {
            ($n:literal) => {
                o.push((&[$n, "method"], Some(r.method.clone().into())));
                o.push((&[$n, "url"], Some(r.url.clone().into())));
                o.push((&[$n, "headers"], headers));
                o.push((&[$n, "params"], params));
                o.push((&[$n, "body"], body_value(r)));
                o.push((&[$n, "auth"], auth_value(r)));
            };
        }
        if gql {
            net!("graphql");
        } else if r.kind() == "http" {
            net!("http");
        }
        o.push((&["runtime", "variables"], vars));
        o.push((&["runtime", "scripts"], scripts));
        o.push((
            &["runtime", "assertions"],
            list(&r.asserts, |k| {
                let (op, v) = crate::script::split_op(&k.value);
                let mut m = map(vec![("expression", k.name.clone().into()), ("operator", op.into())]);
                if let Some(v) = v {
                    put(&mut m, "value", Some(v.into()));
                }
                m
            }),
        ));
        o.push((&["runtime", "actions"], actions));
        let st = r.settings.iter().map(|k| {
            (Value::from(k.name.as_str()), match &k.list {
                Some(l) => Value::Sequence(l.iter().map(|x| x.clone().into()).collect()),
                None => scalar(&k.value),
            })
        });
        o.push((&["settings"], (!r.settings.is_empty()).then(|| Value::Mapping(st.collect()))));
        o.push((&["docs"], (!r.docs.is_empty()).then(|| r.docs.clone().into())));
    } else {
        o.push((&["request", "headers"], headers));
        o.push((&["request", "auth"], auth_value(r)));
        o.push((&["request", "variables"], vars));
        o.push((&["request", "scripts"], scripts));
        o.push((&["request", "actions"], actions));
        o.push((&["docs"], (!r.docs.is_empty()).then(|| map(vec![("content", r.docs.clone().into()), ("type", "text/markdown".into())]))));
    }
    o
}

fn dump(k: &str, v: &Value) -> String {
    let t = serde_yaml_ng::to_string(&map(vec![(k, v.clone())])).unwrap_or_default();
    t.trim_end().to_string()
}

/// Pisahkan teks YAML per kunci tingkat atas.
fn segments(src: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for l in src.lines() {
        let top = !l.is_empty() && !l.starts_with([' ', '\t', '#', '-', '}', ']']) && l.contains(':');
        if top {
            out.push((l.split(':').next().unwrap().trim_matches(['"', '\'']).to_string(), l.to_string()));
        } else if let Some(x) = out.last_mut() {
            x.1.push('\n');
            x.1 += l;
        } else if !l.trim().is_empty() {
            out.push((String::new(), l.into()));
        }
    }
    out
}

fn join(doc: &Value, before: Option<(&str, &Value)>) -> String {
    let segs = before.map(|b| segments(b.0)).unwrap_or_default();
    let mut o = String::new();
    if let Some(s) = segs.iter().find(|s| s.0.is_empty()) {
        o += &s.1;
        o.push('\n');
    }
    for (k, v) in doc.as_mapping().unwrap() {
        let k = s(Some(k));
        let raw = segs.iter().find(|s| s.0 == k && before.is_some_and(|b| b.1.get(k.as_str()) == Some(v)));
        let t = raw.map(|r| r.1.trim_end().to_string()).unwrap_or_else(|| dump(&k, v));
        if !o.is_empty() && !matches!(k.as_str(), "bundled" | "extensions" | "info" | "variables" | "color" | "name") {
            o.push('\n');
        } else if k == "info" && !o.is_empty() {
            o.push('\n');
        }
        o += &t;
        o.push('\n');
    }
    o
}

pub fn render(orig: Option<(&str, &Request)>, new: &Request, scope: Scope) -> String {
    let base: Value = orig.and_then(|o| serde_yaml_ng::from_str(o.0).ok()).filter(|v: &Value| v.is_mapping()).unwrap_or_else(|| {
        if scope == Scope::Collection { map(vec![("opencollection", "1.0.0".into())]) } else { map(vec![]) }
    });
    let mut doc = base.clone();
    let oldp = orig.map(|o| parts(o.1, scope, &base));
    for (i, (p, v)) in parts(new, scope, &base).into_iter().enumerate() {
        if oldp.as_ref().is_some_and(|o| o.get(i).is_some_and(|x| x.0 == p && x.1 == v)) {
            continue;
        }
        if p.len() == 1 {
            put(&mut doc, p[0], v);
        } else if let Some(v) = v {
            set_path(&mut doc, p, v);
        } else if let Some(x) = doc.get_mut(p[0]) {
            put(x, p[1], None);
            if x.as_mapping().is_some_and(|m| m.is_empty()) {
                put(&mut doc, p[0], None);
            }
        }
    }
    join(&doc, orig.map(|o| (o.0, &base)))
}

// ---------- environment ----------

pub fn parse_env(name: &str, src: &str) -> Result<Env, String> {
    let d: Value = serde_yaml_ng::from_str(src).map_err(|e| e.to_string())?;
    let mut e = Env { name: name.into(), color: s(d.get("color")), ..Default::default() };
    e.extends = match d.get("extends") {
        Some(Value::Sequence(l)) => l.iter().map(|x| s(Some(x))).collect(),
        Some(x) => vec![s(Some(x))],
        None => vec![],
    };
    for v in seq(&d, &["variables"]) {
        let mut k = kv(v);
        k.secret = v.get("secret").and_then(|b| b.as_bool()) == Some(true);
        if k.secret {
            k.dtype = s(v.get("type"));
        }
        k.file = false;
        e.vars.push(k);
    }
    Ok(e)
}

pub fn write_env(e: &Env, orig: Option<&str>) -> String {
    let base: Value = orig.and_then(|o| serde_yaml_ng::from_str(o).ok()).filter(|v: &Value| v.is_mapping()).unwrap_or_else(|| map(vec![]));
    let mut d = base.clone();
    put(&mut d, "name", Some(e.name.clone().into()));
    let vars = list(&e.vars, |k| {
        if k.secret {
            let mut m = map(vec![("secret", true.into()), ("name", k.name.clone().into())]);
            if !k.dtype.is_empty() {
                put(&mut m, "type", Some(k.dtype.clone().into()));
            }
            m
        } else {
            pair(k)
        }
    });
    put(&mut d, "variables", vars);
    join(&d, orig.map(|o| (o, &base)))
}
