use crate::model::{Fmt, Scope};
use crate::*;
use std::path::{Path, PathBuf};

fn walk(d: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        if e.path().is_dir() { walk(&e.path(), out) } else { out.push(e.path()) }
    }
}

#[test]
fn script_basic() {
    let mut v = vars::Vars::default();
    v.env.insert("host".into(), "http://x".into());
    let o = script::run(&mut v, script::Job {
        req: None,
        res: Some(serde_json::json!({"status":200,"statusText":"OK","headers":{"X-A":"1"},"text":"{\"a\":{\"b\":[1,2,3]},\"token\":\"t0\"}","json":true,"time":12,"url":"u","size":3})),
        env_name: "Local", collection: "c", cwd: ".",
        post_vars: vec![("tok".into(), "res.body.token".into(), false), ("n".into(), "res('a.b[1]')".into(), false)],
        asserts: vec![("res.status".into(), "eq".into(), Some("200".into())), ("res.body.a.b".into(), "length".into(), Some("9".into())), ("res.body.a".into(), "isJson".into(), None)],
        scripts: vec![(r#"
            test("ok", () => { expect(res.getStatus()).to.equal(200); expect(res.body.a.b).to.be.an('array').that.includes(2); expect(res.getBody()).to.have.property('token'); expect([1]).to.have.lengthOf(1); expect(res.getHeader('x-a')).to.not.equal('2'); expect({a:1}).to.deep.equal({a:1}) });
            test("bad", () => { expect(1).to.equal(2) });
            test("async", async () => { await bru.sleep(1); expect(bru.getEnvVar('host')).to.eql('http://x') });
            bru.setVar("x", {k: 1}); bru.setEnvVar("e", 5, {persist: true}); console.log("hai", {a: 1});
        "#.into(), "tests".into()), ("throw new Error('boom')".into(), "s2".into())],
    }).unwrap();
    let ok: Vec<_> = o.tests.iter().map(|t| (t.name.as_str(), t.ok)).collect();
    assert_eq!(ok, vec![("res.status eq 200", true), ("res.body.a.b length 9", false), ("res.body.a isJson", true), ("ok", true), ("bad", false), ("async", true)], "{:?}", o.tests);
    assert_eq!(v.runtime["tok"], "t0");
    assert_eq!(v.runtime["n"], 2);
    assert_eq!(v.env["e"], 5);
    assert_eq!(o.persist, vec!["e"]);
    assert!(o.error.unwrap().contains("boom"));
    assert_eq!(v.fill("{{x.k}}-{{tok}}-{{nope}}"), "1-t0-{{nope}}");
}

/// Baca semua contoh resmi Bruno, simpan ulang, dan tulis hasilnya untuk dibandingkan parser asli Bruno.
#[test]
fn bruno_fixtures() {
    let Ok(dir) = std::env::var("BRUNO_FIXTURES") else { return };
    let out = std::env::var("KANCIL_OUT").unwrap();
    let mut fs = vec![];
    walk(Path::new(&dir), &mut fs);
    let (mut n, mut bad) = (0, vec![]);
    let mut list = vec![];
    for f in fs {
        let Some(fmt) = Fmt::of(&f) else { continue };
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        if name.contains("docker") || name == "workspace.yml" || f.to_string_lossy().contains("node_modules") { continue }
        let src = std::fs::read_to_string(&f).unwrap();
        let env = f.parent().unwrap().ends_with("environments");
        n += 1;
        let i = n;
        let ext = fmt.ext();
        let mut put = |tag: &str, t: &str| std::fs::write(format!("{out}/{i}.{tag}.{ext}"), t).unwrap();
        put("orig", &src);
        let kind;
        if env {
            kind = "env";
            let e = if fmt == Fmt::Bru { bru::parse_env("E", &src) } else { yaml::parse_env("E", &src) };
            match e {
                Ok(mut e) => {
                    if fmt == Fmt::Yml { e.name = src.lines().find_map(|l| l.strip_prefix("name: ")).unwrap_or("E").trim().into() }
                    put("new", &if fmt == Fmt::Bru { bru::write_env(&e, Some(&src)) } else { yaml::write_env(&e, Some(&src)) })
                }
                Err(e) => bad.push(format!("{}: {e}", f.display())),
            }
        } else {
            let scope = match name.as_str() { "collection.bru" | "opencollection.yml" => Scope::Collection, "folder.bru" | "folder.yml" => Scope::Folder, _ => Scope::Request };
            kind = if scope == Scope::Request { "request" } else if scope == Scope::Folder { "folder" } else { "collection" };
            match model::parse(fmt, scope, &src) {
                Ok(r) => {
                    // tanpa perubahan harus identik byte demi byte
                    assert_eq!(model::render(fmt, scope, Some((&src, &r)), &r), src);
                    // paksa semua blok ditulis ulang dari model
                    let blank = model::Request { body_mode: "\u{1}".into(), ..Default::default() };
                    let t = model::render(fmt, scope, Some((&src, &blank)), &r);
                    put("new", &t);
                    let r2 = model::parse(fmt, scope, &t).unwrap();
                    if r2 != r && fmt == Fmt::Yml { bad.push(format!("yaml beda setelah simpan: {}", f.display())) }
                }
                Err(e) => bad.push(format!("{}: {e}", f.display())),
            }
        }
        list.push(format!("{i}\t{ext}\t{kind}\t{}", f.display()));
    }
    std::fs::write(format!("{out}/list.tsv"), list.join("\n")).unwrap();
    println!("{n} file");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

fn go(req: model::Request, chain: Vec<(String, model::Request)>, v: vars::Vars) -> http::Done {
    let mut e = http::Engine::new(std::sync::Arc::new(|| {}));
    let vars = http::make_vars(&chain, &req, v.env.clone(), v);
    e.send(http::Run { id: 1, req, chain, vars, env_name: "L".into(), collection: "c".into(), root: std::env::temp_dir(), opt: http::Options { verify_tls: true, timeout_ms: 5000 } });
    e.rx.recv().unwrap()
}
fn body(d: &http::Done) -> serde_json::Value {
    let r = d.result.as_ref().unwrap_or_else(|e| panic!("{e}"));
    serde_json::from_slice(&r.body).unwrap()
}

/// Butuh server uji di 127.0.0.1:8787.
#[test]
fn http_flow() {
    if std::env::var("KANCIL_SERVER").is_err() { return }
    let base = "http://127.0.0.1:8787";
    let mk = |m: &str, u: &str| { let mut r = model::Request::new("t", "http", 1); r.method = m.into(); r.url = format!("{base}{u}"); r.auth_mode = "none".into(); r };
    let kv = |a: &str, b: &str| bru::Kv::new(a, b);
    assert_eq!(body(&go(mk("GET", "/gzip"), vec![], Default::default()))["gz"], true);
    let d = go(mk("GET", "/redir"), vec![], Default::default());
    assert_eq!(body(&d)["url"], "/echo?dari=redir");
    let mut r = mk("GET", "/redir");
    model::set(&mut r.settings, "followRedirects", "false");
    assert_eq!(go(r, vec![], Default::default()).result.unwrap().status, 302);
    // digest
    let mut r = mk("GET", "/digest?a=1");
    r.auth_mode = "digest".into();
    r.auth.insert("digest".into(), vec![kv("username", "budi"), kv("password", "rahasia")]);
    assert_eq!(body(&go(r, vec![], Default::default()))["digest"], true);
    // oauth2 client credentials
    let mut r = mk("GET", "/echo");
    r.auth_mode = "oauth2".into();
    let mut o = model::oauth2_default("client_credentials");
    model::set(&mut o, "access_token_url", format!("{base}/token"));
    model::set(&mut o, "client_id", "x");
    r.auth.insert("oauth2".into(), o);
    assert_eq!(body(&go(r, vec![], Default::default()))["headers"]["authorization"], "Bearer oa_1");
    // api key di query, warisan dari collection, header yang ditimpa
    let mut c = mk("", "");
    c.auth_mode = "apikey".into();
    c.auth.insert("apikey".into(), vec![kv("key", "k"), kv("value", "a b"), kv("placement", "queryparams")]);
    c.headers = vec![kv("X-A", "col"), kv("X-B", "col")];
    c.vars_pre = vec![kv("cv", "dari-collection")];
    let mut r = mk("POST", "/x/:id?q={{cv}}");
    r.auth_mode = "inherit".into();
    r.path = vec![kv("id", "7/8")];
    r.headers = vec![kv("x-a", "req")];
    r.body_mode = "formUrlEncoded".into();
    r.form = vec![kv("nama", "Sari & Budi"), bru::Kv { enabled: false, ..kv("mati", "1") }];
    let d = go(r, vec![("c".into(), c)], Default::default());
    let b = body(&d);
    assert_eq!(b["url"], "/x/7%2F8?q=dari-collection&k=a%20b");
    assert_eq!((b["headers"]["x-a"].as_str(), b["headers"]["x-b"].as_str()), (Some("req"), Some("col")));
    assert_eq!(b["body"], "nama=Sari%20%26%20Budi");
    assert_eq!(b["headers"]["content-type"], "application/x-www-form-urlencoded");
    // multipart dengan file
    std::fs::write(std::env::temp_dir().join("kancil-up.txt"), "isi file").unwrap();
    let mut r = mk("POST", "/x");
    r.body_mode = "multipartForm".into();
    r.multipart = vec![kv("a", "1"), bru::Kv { file: true, ctype: "text/csv".into(), ..kv("f", "kancil-up.txt") }];
    let b = body(&go(r, vec![], Default::default()));
    let t = b["body"].as_str().unwrap();
    assert!(t.contains("filename=\"kancil-up.txt\"") && t.contains("text/csv") && t.contains("isi file"), "{t}");
    // script pre-request mengubah request, JSON berkomentar, dan test
    let mut r = mk("POST", "/x");
    r.body_mode = "json".into();
    r.json = "{\n  // catatan\n  \"n\": {{n}}, \"u\": \"http://a//b\"\n}".into();
    r.script_pre = "bru.setVar('n', 5); req.setHeader('X-S', 'ya'); req.setUrl(req.getUrl() + '?s=1')".into();
    r.tests = "test('n', () => expect(JSON.parse(res.body.body).n).to.equal(5))".into();
    let d = go(r, vec![], Default::default());
    let b = body(&d);
    assert_eq!((b["url"].as_str(), b["headers"]["x-s"].as_str()), (Some("/x?s=1"), Some("ya")));
    assert!(d.tests[0].ok, "{:?}", d.tests);
    assert!(b["body"].as_str().unwrap().contains("http://a//b"));
    assert_eq!(d.runtime["n"], 5);
    let mut r = mk("POST", "/x");
    r.body_mode = "json".into();
    r.json = "{\"a\":1}".into();
    r.script_pre = "const b = req.getBody(); b.a = 2; req.setBody(b)".into();
    assert!(body(&go(r, vec![], Default::default()))["body"].as_str().unwrap().contains("\"a\": 2"));
    // graphql
    let mut r = model::Request::new("g", "graphql", 1);
    r.auth_mode = "none".into();
    r.url = format!("{base}/gql");
    r.gql = "query { a }".into();
    r.gql_vars = "{\"x\": 1}".into();
    let b = body(&go(r, vec![], Default::default()));
    let q: serde_json::Value = serde_json::from_str(b["body"].as_str().unwrap()).unwrap();
    assert_eq!((q["query"].as_str(), q["variables"]["x"].as_i64()), (Some("query { a }"), Some(1)));
    // pesan kesalahan yang jelas
    let mut r = mk("GET", "/"); r.url = "{{tidakada}}/x".into();
    let e = go(r, vec![], Default::default()).result.unwrap_err();
    assert!(e.contains("{{tidakada}}"), "{e}");
    let mut r = mk("GET", "/");
    r.url = "http://127.0.0.1:1/".into();
    let e = go(r, vec![], Default::default()).result.unwrap_err();
    assert!(e.contains("menolak koneksi"), "{e}");
}

/// Contoh resmi AWS (get-vanilla) tidak dipakai karena waktunya tetap; di sini cukup bentuk hasilnya.
#[test]
fn curl_import() {
    let r = import::from_curl("curl -X POST 'https://a.id/v1/users?x=1' \\\n -H 'Content-Type: application/json' -H \"Authorization: Bearer t\" --data-raw '{\"nama\":\"O'\\''Brien\"}' --compressed").unwrap();
    assert_eq!((r.method.as_str(), r.url.as_str(), r.body_mode.as_str(), r.name()), ("POST", "https://a.id/v1/users?x=1", "json", "users"));
    assert!(r.json.contains("O'Brien"));
    assert_eq!(r.query[0].name, "x");
    let r = import::from_curl("curl https://a.id -u budi:pw -F 'f=@/tmp/a.png' -F n=1").unwrap();
    assert_eq!((r.auth_mode.as_str(), r.body_mode.as_str(), r.multipart.len(), r.multipart[0].file), ("basic", "multipartForm", 2, true));
}

#[test]
fn collection_ops_and_import() {
    let tmp = std::env::temp_dir().join(format!("kancil-uji-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    for fmt in [Fmt::Bru, Fmt::Yml] {
        let root = collection::create(&tmp, &format!("Uji {fmt:?}"), fmt).unwrap();
        let mut c = collection::Collection::open(&root).unwrap();
        let d = c.create_folder(&root, "Folder: satu").unwrap();
        let a = c.create_request(&d, "", model::Request::new("A", "http", 1)).unwrap();
        let b = c.create_request(&d, "", model::Request::new("B", "graphql", 1)).unwrap();
        c.reload();
        let names = |c: &collection::Collection| match &c.tree[0].kind { collection::Kind::Folder(x) => x.iter().map(|n| n.name.clone()).collect::<Vec<_>>(), _ => vec![] };
        assert_eq!((c.tree[0].name.as_str(), names(&c)), ("Folder: satu", vec!["A".to_string(), "B".into()]));
        c.move_to(&b, &d, Some(&a)).unwrap();
        c.reload();
        assert_eq!(names(&c), ["B", "A"]);
        let n = c.rename(&a, "a").unwrap();
        c.duplicate(&n).unwrap();
        c.move_to(&n, &root, None).unwrap();
        c.reload();
        assert_eq!(names(&c), ["B", "a salinan"]);
        assert_eq!(c.tree.len(), 2);
        assert!(c.move_to(&d, &d, None).is_err());
        // ekspor lalu impor lagi harus menghasilkan isi yang sama
        let mut e = bru::Env { name: "Lokal".into(), ..Default::default() };
        e.vars = vec![bru::Kv::new("host", "x\ny"), bru::Kv { secret: true, ..bru::Kv::new("tok", "RAHASIA") }];
        c.save_env(&collection::EnvFile { path: c.env_path("Lokal"), env: e }).unwrap();
        c.reload();
        assert!(!std::fs::read_to_string(c.env_path("Lokal")).unwrap().contains("RAHASIA"));
        assert_eq!(c.envs[0].env.vars[0].value, "x\ny");
        let j = tmp.join("e.json");
        std::fs::write(&j, import::export_json(&c).unwrap()).unwrap();
        let s = import::import_json(&j, &tmp.join(format!("impor{fmt:?}"))).unwrap();
        assert_eq!((s.requests, s.skipped.len()), (3, 0));
        let c2 = collection::Collection::open(&s.root).unwrap();
        assert_eq!(names(&c2), ["B", "a salinan"]);
        assert_eq!(c2.envs[0].env.vars.len(), 2);
    }
    let pm = serde_json::json!({"info": {"name": "PM", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"}, "auth": {"type": "bearer", "bearer": [{"key": "token", "value": "{{t}}"}]}, "variable": [{"key": "base", "value": "http://x"}],
        "item": [{"name": "F", "item": [{"name": "Buat", "event": [{"listen": "test", "script": {"exec": ["pm.test('ok', function () { pm.expect(pm.response.json().a).to.eql(1); });"]}}], "request": {"method": "POST", "header": [{"key": "A", "value": "b", "disabled": true}], "url": {"raw": "{{base}}/u/:id?q=1", "query": [{"key": "q", "value": "1"}], "variable": [{"key": "id", "value": "3"}]}, "body": {"mode": "raw", "raw": "{\"a\":1}", "options": {"raw": {"language": "json"}}}}}]}]});
    let j = tmp.join("pm.json");
    std::fs::write(&j, pm.to_string()).unwrap();
    let s = import::import_json(&j, &tmp).unwrap();
    let t = std::fs::read_to_string(s.root.join("F/Buat.bru")).unwrap();
    for x in ["post {", "url: {{base}}/u/:id?q=1", "~A: b", "id: 3", "test('ok'", "res.getBody().a"] { assert!(t.contains(x), "{x}\n{t}") }
    assert!(std::fs::read_to_string(s.root.join("collection.bru")).unwrap().contains("token: {{t}}"));
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn minimal_diff() {
    let src = "meta {\n  name: A\n  type: http\n  seq: 1\n}\n\nget {\n  url: http://x\n  body: none\n  auth: none\n}\n\nheaders {\n  b: 1\n  ~a:   2\n}\n\nexample {\n  name: contoh\n}\n";
    let r = model::parse(Fmt::Bru, Scope::Request, src).unwrap();
    let mut n = r.clone();
    n.url = "http://y".into();
    assert_eq!(model::render(Fmt::Bru, Scope::Request, Some((src, &r)), &n), src.replace("http://x", "http://y"));
    n.tests = "test()".into();
    let t = model::render(Fmt::Bru, Scope::Request, Some((src, &r)), &n);
    assert!(t.contains("tests {\n  test()\n}\n\nexample {"), "{t}");
    // CRLF dari Git di Windows dipertahankan
    let crlf = src.replace('\n', "\r\n");
    let r = model::parse(Fmt::Bru, Scope::Request, &crlf).unwrap();
    let mut n = r.clone();
    n.method = "POST".into();
    assert_eq!(model::render(Fmt::Bru, Scope::Request, Some((&crlf, &r)), &n), crlf.replace("get {", "post {"));
    let y = "info:\n  name: A   # catatan\n  type: http\n\nhttp:\n  method: GET\n  url: 'http://x'\n\nsettings:\n  encodeUrl: true\n";
    let r = model::parse(Fmt::Yml, Scope::Request, y).unwrap();
    let mut n = r.clone();
    n.url = "http://y".into();
    let t = model::render(Fmt::Yml, Scope::Request, Some((y, &r)), &n);
    assert!(t.contains("name: A   # catatan") && t.contains("url: http://y"), "{t}");
}

#[test]
fn json_and_conflict() {
    let l = ui::resp::json_lines("{\"a\":[],\"b\":[1.0,{\"c\":9007199254740993}],\"s\":\"{,\\\"}\"}").unwrap();
    let t: Vec<&str> = l.iter().map(|x| &*x.text).collect();
    assert_eq!(t, ["{", "  \"a\": [],", "  \"b\": [", "    1.0,", "    {", "      \"c\": 9007199254740993", "    }", "  ],", "  \"s\": \"{,\\\"}\"", "}"]);
    assert_eq!((l[0].close, l[2].close, l[4].close), (9, 7, 6));
    let mut p = git::parse_conflict("a\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> b\nz\n");
    assert!(git::resolve(&p).is_none());
    if let git::Part::Conflict { pick, .. } = &mut p[1] { *pick = Some(2) }
    assert_eq!(git::resolve(&p).unwrap(), "a\nx\ny\nz\n");
    assert_eq!(git::host_of("https://u:p@github.com:443/a/b.git"), "github.com");
    assert_eq!(git::host_of("git@gitlab.com:a/b.git"), "gitlab.com");
}

/// Jalankan collection uji Bruno berurutan, seperti Runner.
#[test]
fn bruno_testbench() {
    let Ok(dir) = std::env::var("BRUNO_BENCH") else { return };
    let c = collection::Collection::open(Path::new(&dir)).unwrap();
    fn flat(n: &[collection::Node], o: &mut Vec<PathBuf>) {
        for x in n { match &x.kind { collection::Kind::Folder(c) => flat(c, o), collection::Kind::Request { ty, .. } if ty == "http" || ty == "graphql" => o.push(x.path.clone()), _ => {} } }
    }
    let mut l = vec![];
    flat(&c.tree, &mut l);
    let mut e = http::Engine::new(std::sync::Arc::new(|| {}));
    let mut env = vars::to_map(&c.env_vars("Local"));
    if let Ok(x) = std::env::var("KANCIL_ECHO") { env.insert("echo-host".into(), x.into()); }
    let (mut rt, mut gl) = (vars::VMap::new(), vars::VMap::new());
    let (mut ok, mut bad, mut err) = (0, 0, 0);
    for (i, p) in l.iter().enumerate() {
        let d = collection::Doc::load(p, c.fmt, Scope::Request).unwrap();
        let chain = c.chain(p);
        let v = vars::Vars { process: c.dotenv.clone(), runtime: rt.clone(), global: gl.clone(), ..Default::default() };
        let vars = http::make_vars(&chain, &d.req, env.clone(), v);
        e.send(http::Run { id: i as u64, req: d.req.clone(), chain, vars, env_name: "Local".into(), collection: c.name.clone(), root: c.root.clone(), opt: http::Options { verify_tls: true, timeout_ms: 8000 } });
        let r = e.rx.recv().unwrap();
        rt = r.runtime; env = r.env; gl = r.global;
        let rel = p.strip_prefix(&c.root).unwrap().display();
        if let Err(x) = &r.result { err += 1; println!("ERR  {rel}: {}", x.replace('\n', " | ")); continue }
        for t in &r.tests { if t.ok { ok += 1 } else { bad += 1; println!("FAIL {rel}: {} => {}", t.name, t.error.replace('\n', " ")) } }
    }
    println!("HASIL request {} | test lulus {ok} | gagal {bad} | request error {err}", l.len());
}
