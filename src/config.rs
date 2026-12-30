//! Pengaturan lokal. Nilai variabel rahasia dan token disimpan di sini, tidak pernah di folder collection.
use crate::vars::VMap;
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct Config {
    pub day: bool,
    pub recent: Vec<String>,
    pub open: Option<String>,
    pub verify_tls: bool,
    pub timeout: u64,
    pub side: f32,
    pub split: f32,
    pub stacked: bool,
    pub zoom: f32,
    pub fetch: bool,
    pub envs: VMap,
    pub secrets: VMap,
    pub tokens: VMap,
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}
pub fn dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home().map(|h| h.join(".config")))
    };
    base.unwrap_or_else(|| ".".into()).join("kancil")
}

impl Config {
    pub fn load() -> Config {
        let j: Value = std::fs::read_to_string(dir().join("config.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        let m = |k: &str| j[k].as_object().cloned().unwrap_or_default();
        Config {
            day: j["day"] == true,
            recent: j["recent"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(Into::into)).collect()).unwrap_or_default(),
            open: j["open"].as_str().map(Into::into),
            verify_tls: j["verify_tls"] != false,
            timeout: j["timeout"].as_u64().unwrap_or(0),
            side: j["side"].as_f64().unwrap_or(276.0) as f32,
            split: j["split"].as_f64().unwrap_or(0.5) as f32,
            stacked: j["stacked"] == true,
            zoom: j["zoom"].as_f64().unwrap_or(1.0) as f32,
            fetch: j["fetch"] != false,
            envs: m("envs"),
            secrets: m("secrets"),
            tokens: m("tokens"),
        }
    }
    pub fn save(&self) {
        let j = json!({
            "day": self.day, "recent": self.recent, "open": self.open, "verify_tls": self.verify_tls, "timeout": self.timeout, "side": self.side,
            "split": self.split, "stacked": self.stacked, "zoom": self.zoom, "fetch": self.fetch, "envs": self.envs, "secrets": self.secrets, "tokens": self.tokens,
        });
        let d = dir();
        let _ = std::fs::create_dir_all(&d);
        let (f, tmp) = (d.join("config.json"), d.join("config.json.tmp"));
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        if let Ok(mut h) = o.open(&tmp) {
            use std::io::Write;
            if h.write_all(serde_json::to_string_pretty(&j).unwrap_or_default().as_bytes()).is_ok() {
                drop(h);
                let _ = std::fs::rename(tmp, f);
            }
        }
    }
    pub fn secret(&self, root: &str, env: &str, k: &str) -> String {
        self.secrets.get(root).and_then(|r| r.get(env)).and_then(|e| e.get(k)).and_then(|v| v.as_str()).unwrap_or("").into()
    }
    pub fn set_secret(&mut self, root: &str, env: &str, k: &str, v: Option<&str>) {
        let r = self.secrets.entry(root).or_insert(json!({}));
        if r.get(env).is_none() {
            r[env] = json!({});
        }
        match v {
            Some(v) if !v.is_empty() => r[env][k] = v.into(),
            _ => {
                if let Some(m) = r[env].as_object_mut() {
                    m.shift_remove(k);
                }
            }
        }
    }
}
