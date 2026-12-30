//! Variabel dan interpolasi `{{nama}}`.
use crate::bru::Kv;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

pub type VMap = Map<String, Value>;

#[derive(Clone, Default, Debug)]
pub struct Vars {
    pub process: HashMap<String, String>,
    pub global: VMap,
    pub collection: VMap,
    pub env: VMap,
    pub folder: VMap,
    pub request: VMap,
    pub runtime: VMap,
    /// nama variabel rahasia di environment aktif, termasuk yang belum diisi
    pub secret: HashSet<String>,
}

pub fn typed(k: &Kv) -> Value {
    match k.dtype.as_str() {
        "number" => k.value.trim().parse::<i64>().map(Value::from).or_else(|_| k.value.trim().parse::<f64>().map(Value::from)).unwrap_or_else(|_| k.value.clone().into()),
        "boolean" => match k.value.trim() {
            "true" => true.into(),
            "false" => false.into(),
            _ => k.value.clone().into(),
        },
        "object" => serde_json::from_str::<Value>(&k.value).ok().filter(|v| v.is_object() || v.is_array()).unwrap_or_else(|| k.value.clone().into()),
        _ => k.value.clone().into(),
    }
}
pub fn to_map(v: &[Kv]) -> VMap {
    v.iter().filter(|k| k.enabled && !k.name.is_empty()).map(|k| (k.name.clone(), typed(k))).collect()
}
pub fn show(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

pub fn parse_dotenv(s: &str) -> HashMap<String, String> {
    s.lines()
        .filter_map(|l| {
            let l = l.trim();
            let l = l.strip_prefix("export ").unwrap_or(l);
            if l.starts_with('#') {
                return None;
            }
            let (k, v) = l.split_once('=')?;
            let v = v.trim();
            let v = if v.len() > 1 && (v.starts_with('"') && v.ends_with('"') || v.starts_with('\'') && v.ends_with('\'')) {
                v[1..v.len() - 1].replace("\\n", "\n")
            } else {
                v.split(" #").next().unwrap_or("").trim().to_string()
            };
            Some((k.trim().to_string(), v))
        })
        .collect()
}

pub fn random(n: u64) -> u64 {
    use ring::rand::SecureRandom;
    let mut b = [0u8; 8];
    let _ = ring::rand::SystemRandom::new().fill(&mut b);
    u64::from_le_bytes(b) % n.max(1)
}
pub fn uuid() -> String {
    let (a, b) = (random(u64::MAX), random(u64::MAX));
    format!("{:08x}-{:04x}-4{:03x}-{:x}{:03x}-{:012x}", a >> 32, (a >> 16) & 0xffff, a & 0xfff, 8 + (b >> 62), (b >> 48) & 0xfff, b & 0xffff_ffff_ffff)
}
pub fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}
/// (tahun, bulan, hari, jam, menit, detik) UTC
pub fn civil(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86400);
    let t = secs.rem_euclid(86400) as u32;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, d, t / 3600, t / 60 % 60, t % 60)
}
pub fn iso_now() -> String {
    let (y, m, d, h, mi, s) = civil((now_ms() / 1000) as i64);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{:03}Z", now_ms() % 1000)
}

const FIRST: [&str; 10] = ["Budi", "Siti", "Agus", "Dewi", "Rizky", "Putri", "Andi", "Ayu", "Bayu", "Citra"];
const LAST: [&str; 8] = ["Santoso", "Wijaya", "Saputra", "Lestari", "Pratama", "Hidayat", "Siregar", "Nugroho"];
const WORDS: [&str; 10] = ["hutan", "sungai", "daun", "angin", "batu", "embun", "akar", "kabut", "bukit", "senja"];
pub const DYNAMIC: [&str; 16] = [
    "$guid", "$randomUUID", "$timestamp", "$isoTimestamp", "$randomInt", "$randomBoolean", "$randomFirstName", "$randomLastName",
    "$randomFullName", "$randomEmail", "$randomUserName", "$randomWord", "$randomPassword", "$randomIP", "$randomPhoneNumber", "$randomColor",
];
pub fn dynamic(n: &str) -> Option<String> {
    let pick = |a: &[&str]| a[random(a.len() as u64) as usize].to_string();
    Some(match n {
        "$guid" | "$randomUUID" => uuid(),
        "$timestamp" => (now_ms() / 1000).to_string(),
        "$isoTimestamp" => iso_now(),
        "$randomInt" => random(1001).to_string(),
        "$randomBoolean" => (random(2) == 1).to_string(),
        "$randomFirstName" => pick(&FIRST),
        "$randomLastName" => pick(&LAST),
        "$randomFullName" => format!("{} {}", pick(&FIRST), pick(&LAST)),
        "$randomEmail" => format!("{}{}@example.com", pick(&FIRST).to_lowercase(), random(9999)),
        "$randomUserName" => format!("{}_{}", pick(&FIRST).to_lowercase(), random(9999)),
        "$randomWord" => pick(&WORDS),
        "$randomPassword" => uuid().replace('-', "")[..15].to_string(),
        "$randomIP" => format!("{}.{}.{}.{}", 1 + random(223), random(256), random(256), 1 + random(254)),
        "$randomPhoneNumber" => format!("08{}", 1_000_000_000 + random(8_999_999_999)),
        "$randomColor" => format!("#{:06x}", random(0x1000000)),
        _ => return None,
    })
}

fn dig(m: &VMap, k: &str) -> Option<Value> {
    if let Some(v) = m.get(k) {
        return Some(v.clone());
    }
    // {{obj.a.b[0]}}
    let cut = k.find(['.', '['])?;
    let mut v = m.get(&k[..cut])?;
    let mut rest = &k[cut..];
    while !rest.is_empty() {
        // ['kunci.bertitik'], [0], atau .nama
        let q = rest.strip_prefix("['").map(|r| (r, "']")).or_else(|| rest.strip_prefix("[\"").map(|r| (r, "\"]")));
        let p = if let Some((r, end)) = q {
            let e = r.find(end)?;
            rest = &r[e + 2..];
            &r[..e]
        } else {
            let r = rest.trim_start_matches(['.', '[', ']']);
            let e = r.find(['.', '[', ']']).unwrap_or(r.len());
            rest = &r[e..];
            &r[..e]
        };
        if p.is_empty() {
            continue;
        }
        v = match v {
            Value::Array(a) => a.get(p.parse::<usize>().ok()?)?,
            v => v.get(p)?,
        };
    }
    Some(v.clone())
}

impl Vars {
    pub fn lookup(&self, k: &str) -> Option<(Value, &'static str)> {
        if let Some(e) = k.strip_prefix("process.env.") {
            return self.process.get(e).cloned().or_else(|| std::env::var(e).ok()).map(|v| (v.into(), ".env"));
        }
        for (m, n) in [
            (&self.runtime, "runtime"),
            (&self.request, "request"),
            (&self.folder, "folder"),
            (&self.env, "environment"),
            (&self.collection, "collection"),
            (&self.global, "global"),
        ] {
            if let Some(v) = dig(m, k) {
                return Some((v, n));
            }
        }
        None
    }
    pub fn has(&self, k: &str) -> bool {
        DYNAMIC.contains(&k) || self.lookup(k).is_some()
    }
    pub fn fill(&self, s: &str) -> String {
        self.fill_n(s, 6)
    }
    fn fill_n(&self, s: &str, depth: u8) -> String {
        if !s.contains("{{") {
            return s.into();
        }
        let mut o = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(p) = rest.find("{{") {
            o += &rest[..p];
            let after = &rest[p + 2..];
            let Some(e) = after.find("}}") else {
                o += &rest[p..];
                return o;
            };
            let k = after[..e].trim();
            match dynamic(k).or_else(|| self.lookup(k).map(|v| show(&v.0))) {
                Some(v) if depth > 0 => o += &self.fill_n(&v, depth - 1),
                _ => o += &rest[p..p + 4 + e],
            }
            rest = &after[e + 2..];
        }
        o + rest
    }
    pub fn names(&self) -> Vec<(String, String, &'static str)> {
        let mut v: Vec<(String, String, &'static str)> = vec![];
        for (m, n) in [
            (&self.runtime, "runtime"),
            (&self.request, "request"),
            (&self.folder, "folder"),
            (&self.env, "environment"),
            (&self.collection, "collection"),
        ] {
            for (k, x) in m {
                if !v.iter().any(|y| &y.0 == k) {
                    let hide = n == "environment" && self.secret.contains(k);
                    v.push((k.clone(), if hide { "••••••".into() } else { show(x) }, n));
                }
            }
        }
        for k in self.process.keys() {
            v.push((format!("process.env.{k}"), String::new(), ".env"));
        }
        v.extend(DYNAMIC.iter().map(|d| (d.to_string(), String::new(), "acak")));
        v
    }
}
