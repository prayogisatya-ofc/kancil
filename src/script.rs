//! Menjalankan script Bruno dengan QuickJS. Mesin hanya dibuat bila request memang punya script,
//! assert, atau vars post-response, jadi request biasa tidak menanggung biayanya.
use crate::vars::{uuid, VMap, Vars};
use base64::Engine;
use rquickjs::{Context, Function, Object, Runtime};
use serde_json::{json, Value};

const OPS: [&str; 28] = [
    "eq", "neq", "gt", "gte", "lt", "lte", "in", "notIn", "contains", "notContains", "length", "matches", "notMatches", "startsWith",
    "endsWith", "between", "isEmpty", "isNotEmpty", "isNull", "isUndefined", "isDefined", "isTruthy", "isFalsy", "isJson", "isNumber",
    "isString", "isBoolean", "isArray",
];
pub fn ops() -> &'static [&'static str] {
    &OPS
}
pub fn unary(op: &str) -> bool {
    OPS[16..].contains(&op)
}
/// `"eq 200"` menjadi `("eq", Some("200"))`.
pub fn split_op(v: &str) -> (String, Option<String>) {
    let t = v.trim();
    let (a, b) = t.split_once(' ').unwrap_or((t, ""));
    if unary(a) {
        (a.into(), None)
    } else if OPS.contains(&a) {
        (a.into(), Some(b.into()))
    } else {
        ("eq".into(), Some(v.into()))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Test {
    pub name: String,
    pub ok: bool,
    pub error: String,
    pub assert: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub logs: Vec<(String, String)>,
    pub tests: Vec<Test>,
    pub persist: Vec<String>,
    pub skip: bool,
    pub error: Option<String>,
    pub req: Option<Value>,
}

fn lib(n: &str) -> Option<&'static str> {
    Some(match n {
        "crypto-js" => include_str!("../assets/js/crypto-js.js"),
        "lodash" => include_str!("../assets/js/lodash.js"),
        "moment" => include_str!("../assets/js/moment.js"),
        "ajv" => include_str!("../assets/js/ajv.js"),
        "tv4" => include_str!("../assets/js/tv4.js"),
        _ => return None,
    })
}
/// `require("./file")` hanya boleh membaca file di dalam folder collection.
fn read_local(root: &std::path::Path, dir: &str, n: &str) -> Option<String> {
    let base = if dir.is_empty() { root.to_path_buf() } else { dir.into() };
    let root = root.canonicalize().ok()?;
    ["", ".js", ".cjs", ".json", "/index.js"].iter().find_map(|e| {
        let f = base.join(format!("{n}{e}")).canonicalize().ok()?;
        (f.is_file() && f.starts_with(&root)).then_some(())?;
        let t = std::fs::read_to_string(&f).ok()?;
        Some(json!([f.to_string_lossy(), f.parent()?.to_string_lossy(), t]).to_string())
    })
}

pub struct Job<'a> {
    pub req: Option<Value>,
    pub res: Option<Value>,
    pub env_name: &'a str,
    pub collection: &'a str,
    pub cwd: &'a str,
    pub post_vars: Vec<(String, String, bool)>,
    pub asserts: Vec<(String, String, Option<String>)>,
    /// (kode, asal)
    pub scripts: Vec<(String, String)>,
}

pub fn run(vars: &mut Vars, job: Job) -> Result<Outcome, String> {
    let e = |e: rquickjs::Error| e.to_string();
    let rt = Runtime::new().map_err(e)?;
    rt.set_memory_limit(128 << 20);
    rt.set_max_stack_size(1 << 20);
    let start = std::time::Instant::now();
    rt.set_interrupt_handler(Some(Box::new(move || start.elapsed().as_secs() > 120)));
    let ctx = Context::full(&rt).map_err(e)?;
    let input = json!({
        "runtime": vars.runtime, "env": vars.env, "collection": vars.collection, "folder": vars.folder, "request": vars.request,
        "global": vars.global, "process": vars.process, "req": job.req, "res": job.res,
        "envName": job.env_name, "collectionName": job.collection, "cwd": job.cwd,
    })
    .to_string();
    let api = ctx.with(|c| -> rquickjs::Result<rquickjs::Persistent<Object<'static>>> {
        let host = Object::new(c.clone())?;
        host.set("sleep", Function::new(c.clone(), |ms: i32| std::thread::sleep(std::time::Duration::from_millis(ms.max(0) as u64)))?)?;
        host.set("uuid", Function::new(c.clone(), uuid)?)?;
        let b = base64::engine::general_purpose::STANDARD;
        host.set("btoa", Function::new(c.clone(), move |s: String| b.encode(s.as_bytes()))?)?;
        let b = base64::engine::general_purpose::STANDARD;
        host.set("atob", Function::new(c.clone(), move |s: String| String::from_utf8_lossy(&b.decode(s.trim()).unwrap_or_default()).into_owned())?)?;
        host.set("dynamic", Function::new(c.clone(), |k: String| crate::vars::dynamic(&k))?)?;
        host.set("random", Function::new(c.clone(), |n: usize| {
            use ring::rand::SecureRandom;
            let mut b = vec![0u8; n.min(65536)];
            let _ = ring::rand::SystemRandom::new().fill(&mut b);
            base64::engine::general_purpose::STANDARD.encode(b)
        })?)?;
        host.set("lib", Function::new(c.clone(), |n: String| lib(&n))?)?;
        let root = std::path::PathBuf::from(job.cwd);
        host.set("read", Function::new(c.clone(), move |d: String, n: String| read_local(&root, &d, &n))?)?;
        host.set("http", Function::new(c.clone(), |j: String| crate::http::fetch_blocking(&j))?)?;
        let f: Function = c.eval(include_str!("prelude.js"))?;
        let o: Object = f.call((input, host))?;
        Ok(rquickjs::Persistent::save(&c, o))
    });
    let api = api.map_err(e)?;
    let call = |name: &str, args: Vec<String>| -> Result<String, String> {
        ctx.with(|c| {
            let o = api.clone().restore(&c).map_err(e)?;
            let f: Function = o.get(name).map_err(e)?;
            let mut a = rquickjs::function::Args::new(c.clone(), args.len());
            a.push_args(args).map_err(e)?;
            let v: rquickjs::Value = f.call_arg(a).map_err(e)?;
            Ok(v.as_string().and_then(|s| s.to_string().ok()).unwrap_or_default())
        })
    };
    if !job.post_vars.is_empty() {
        call("postVars", vec![json!(job.post_vars).to_string()])?;
    }
    if !job.asserts.is_empty() {
        call("asserts", vec![json!(job.asserts).to_string()])?;
    }
    for (code, at) in job.scripts {
        if !code.trim().is_empty() {
            call("run", vec![code, at])?;
            ctx.with(|c| {
                let _ = c.drain_jobs();
            });
        }
    }
    let raw = call("finish", vec![])?;
    drop(api);
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let m = |k: &str| v[k].as_object().cloned().unwrap_or_else(VMap::new);
    vars.runtime = m("runtime");
    vars.env = m("env");
    vars.global = m("global");
    vars.request = m("request");
    vars.collection = m("collection");
    let st = |x: &Value| x.as_str().unwrap_or("").to_string();
    let arr = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    Ok(Outcome {
        logs: arr("logs").iter().map(|l| (st(&l[0]), st(&l[1]))).collect(),
        tests: arr("tests").iter().map(|t| Test { name: st(&t["name"]), ok: t["ok"] == true, error: st(&t["error"]), assert: t["assert"] == true }).collect(),
        persist: arr("persist").iter().map(st).collect(),
        skip: v["skip"] == true,
        error: v["error"].as_str().map(Into::into),
        req: v.get("req").filter(|r| r.is_object()).cloned(),
    })
}
