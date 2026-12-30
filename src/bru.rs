//! Pembaca dan penulis format `.bru`.
//!
//! File dipecah jadi blok mentah. Saat menyimpan, blok yang isinya tidak berubah
//! ditulis persis seperti aslinya, jadi diff Git hanya memuat perubahan yang nyata.

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    /// '{', '[' atau ':' (baris tunggal seperti `color: #fff`)
    pub open: char,
    pub inner: String,
    pub raw: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kv {
    pub name: String,
    pub value: String,
    pub enabled: bool,
    pub desc: String,
    /// number / boolean / object, kosong berarti string
    pub dtype: String,
    pub annots: Vec<String>,
    pub local: bool,
    pub secret: bool,
    pub ctype: String,
    pub file: bool,
    pub list: Option<Vec<String>>,
}

impl Default for Kv {
    fn default() -> Self {
        Kv {
            name: String::new(),
            value: String::new(),
            enabled: true,
            desc: String::new(),
            dtype: String::new(),
            annots: vec![],
            local: false,
            secret: false,
            ctype: String::new(),
            file: false,
            list: None,
        }
    }
}

impl Kv {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Kv { name: name.into(), value: value.into(), ..Default::default() }
    }
    pub fn is_blank(&self) -> bool {
        self.name.is_empty() && self.value.is_empty()
    }
}

pub fn split(src: &str) -> Result<Vec<Block>, String> {
    let mut out = vec![];
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if src[i..].starts_with('\u{feff}') {
            i += 3;
            continue;
        }
        let start = i;
        let eol = src[i..].find('\n').map(|p| i + p).unwrap_or(b.len());
        let line = &src[i..eol];
        let lineno = src[..i].matches('\n').count() + 1;
        let br = line.find(['{', '[']);
        let is_line = match (line.find(": "), br) {
            (Some(c), Some(b)) => c < b,
            (Some(_), None) => true,
            _ => false,
        };
        if is_line {
            let (k, v) = line.split_once(": ").unwrap();
            out.push(Block { name: k.trim().into(), open: ':', inner: v.trim().into(), raw: line.trim_end().into() });
            i = eol;
            continue;
        }
        let Some(p) = br else {
            return Err(format!("baris {lineno}: tidak dikenali: {}", line.chars().take(40).collect::<String>()));
        };
        let open = line.as_bytes()[p] as char;
        let close = if open == '{' { "\n}" } else { "\n]" };
        let body = i + p + 1;
        let end = match src[body..].find(close) {
            Some(e) => body + e,
            None if src[body..eol].trim() == if open == '{' { "}" } else { "]" } => {
                out.push(Block { name: line[..p].trim().into(), open, inner: String::new(), raw: line.trim_end().into() });
                i = eol;
                continue;
            }
            None => return Err(format!("baris {lineno}: blok \"{}\" tidak ditutup", line[..p].trim())),
        };
        // isi blok mulai setelah newline pertama
        let inner = src[body..end].split_once('\n').map(|x| x.1).unwrap_or("");
        out.push(Block { name: line[..p].trim().into(), open, inner: inner.into(), raw: src[start..end + 2].into() });
        i = end + 2;
    }
    Ok(out)
}

pub fn outdent(s: &str) -> String {
    s.split('\n').map(|l| l.strip_prefix("  ").unwrap_or(l)).collect::<Vec<_>>().join("\n")
}
pub fn indent(s: &str, lv: usize) -> String {
    if s.is_empty() {
        return String::new();
    }
    let p = "  ".repeat(lv);
    s.replace("\r\n", "\n").split('\n').map(|l| format!("{p}{l}")).collect::<Vec<_>>().join("\n")
}

/// Blok teks: buang indentasi dua spasi dan baris kosong di awal.
pub fn text(b: &Block) -> String {
    outdent(b.inner.trim_start_matches('\n'))
}

fn unescape_dq(s: &str) -> String {
    let mut o = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            o.push(c);
            continue;
        }
        match it.next() {
            Some('n') => o.push('\n'),
            Some('r') => o.push('\r'),
            Some('t') => o.push('\t'),
            Some(c @ ('"' | '\\')) => o.push(c),
            Some(c) => {
                o.push('\\');
                o.push(c)
            }
            None => o.push('\\'),
        }
    }
    o
}

fn dedent_min(lines: &[&str]) -> String {
    let m = lines.iter().filter(|l| !l.trim().is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    lines.iter().map(|l| if l.trim().is_empty() { "" } else { &l[m..] }).collect::<Vec<_>>().join("\n")
}

fn apply_annot(kv: &mut Kv, name: &str, arg: Option<String>, raw: String) {
    match name {
        "description" => kv.desc = arg.unwrap_or_default().replace("\\'\\'\\'", "'''").replace("\\\\'", "\\'"),
        "number" | "boolean" | "object" if arg.is_none() => kv.dtype = name.into(),
        "string" if arg.is_none() => kv.dtype.clear(),
        _ => kv.annots.push(raw),
    }
}

/// Coba baca satu anotasi mulai baris `i`. Mengembalikan baris berikutnya.
fn annotation(lines: &[&str], i: usize, kv: &mut Kv) -> Option<usize> {
    let l = lines[i].trim();
    let rest = l.strip_prefix('@')?;
    let nend = rest.find(['(', ' ', '\t', ':']).unwrap_or(rest.len());
    let name = &rest[..nend];
    if name.is_empty() {
        return None;
    }
    let after = rest[nend..].trim();
    if after.is_empty() {
        apply_annot(kv, name, None, l.into());
        return Some(i + 1);
    }
    let arg = after.strip_prefix('(')?;
    if let Some(m) = arg.strip_prefix("'''") {
        if let Some(e) = m.find("''')") {
            if m[e + 4..].trim().is_empty() {
                apply_annot(kv, name, Some(m[..e].into()), l.into());
                return Some(i + 1);
            }
            return None;
        }
        let mut j = i + 1;
        while j < lines.len() {
            if lines[j].trim() == "''')" {
                let raw = outdent(&lines[i..=j].join("\n"));
                apply_annot(kv, name, Some(dedent_min(&lines[i + 1..j])), raw);
                return Some(j + 1);
            }
            j += 1;
        }
        return None;
    }
    let inner = arg.strip_suffix(')')?;
    let v = if inner.len() >= 2 && inner.starts_with('\'') && inner.ends_with('\'') {
        inner[1..inner.len() - 1].to_string()
    } else if inner.len() >= 2 && inner.starts_with('"') && inner.ends_with('"') {
        unescape_dq(&inner[1..inner.len() - 1])
    } else {
        inner.to_string()
    };
    apply_annot(kv, name, Some(v), l.into());
    Some(i + 1)
}

fn split_ctype(v: &str) -> (String, String) {
    if let Some(p) = v.rfind("@contentType(") {
        if let Some(c) = v[p + 13..].trim_end().strip_suffix(')') {
            return (v[..p].trim().into(), c.trim().into());
        }
    }
    (v.into(), String::new())
}

pub fn dict(inner: &str) -> Vec<Kv> {
    let lines: Vec<&str> = inner.split('\n').collect();
    let mut out = vec![];
    let mut i = 0;
    let mut cur = Kv::default();
    while i < lines.len() {
        let l = lines[i].trim();
        if l.is_empty() {
            i += 1;
            continue;
        }
        if l.starts_with('@') {
            if let Some(n) = annotation(&lines, i, &mut cur) {
                i = n;
                continue;
            }
        }
        let mut s = l;
        if let Some(r) = s.strip_prefix('~') {
            cur.enabled = false;
            s = r;
        }
        let rest;
        if s.starts_with('"') && quoted_end(s).is_some() {
            let e = quoted_end(s).unwrap();
            cur.name = s[1..e].replace("\\\"", "\"");
            rest = s[e + 1..].trim_start().strip_prefix(':').unwrap_or("");
        } else {
            if let Some(r) = s.strip_prefix('@') {
                cur.local = true;
                s = r;
            }
            match s.split_once(':') {
                Some((k, v)) => {
                    cur.name = k.trim().into();
                    rest = v;
                }
                None => {
                    cur.name = s.trim_end_matches(',').into();
                    rest = "";
                }
            }
        }
        let v = rest.trim();
        i += 1;
        if let Some(m) = v.strip_prefix("'''") {
            if let Some(e) = m.find("'''") {
                cur.value = format!("{}{}", m[..e].trim(), if m[e + 3..].trim().is_empty() { String::new() } else { format!(" {}", m[e + 3..].trim()) });
            } else {
                let mut buf: Vec<String> = vec![m.into()];
                let mut tail = String::new();
                while i < lines.len() {
                    let l = lines[i];
                    i += 1;
                    if let Some(e) = l.find("'''") {
                        buf.push(l[..e].into());
                        tail = l[e + 3..].trim().into();
                        break;
                    }
                    let n = l.bytes().take(4).take_while(|c| *c == b' ').count();
                    buf.push(l[n..].into());
                }
                cur.value = buf.join("\n").trim().to_string();
                if !tail.is_empty() {
                    cur.value += &format!(" {tail}");
                }
            }
        } else if v == "[" {
            let mut items = vec![];
            while i < lines.len() {
                let l = lines[i].trim();
                i += 1;
                if l == "]" {
                    break;
                }
                if !l.is_empty() {
                    items.push(l.to_string());
                }
            }
            cur.list = Some(items);
        } else {
            cur.value = v.into();
        }
        out.push(std::mem::take(&mut cur));
    }
    out
}

fn quoted_end(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 1;
    while i < b.len() {
        match b[i] {
            b'\\' if b.get(i + 1) == Some(&b'"') => i += 2,
            b'"' => return if s[i + 1..].trim_start().starts_with(':') { Some(i) } else { None },
            _ => i += 1,
        }
    }
    None
}

/// Uraikan `@file(...)` dan `@contentType(...)` untuk body multipart dan file.
pub fn dict_files(inner: &str) -> Vec<Kv> {
    let mut v = dict(inner);
    for k in &mut v {
        let (val, ct) = split_ctype(&k.value);
        k.ctype = ct;
        if let Some(f) = val.strip_prefix("@file(").and_then(|x| x.strip_suffix(')')) {
            k.file = true;
            k.value = f.into();
        } else {
            k.value = val;
        }
    }
    v
}

pub fn value_str(v: &str) -> String {
    if v.contains('\n') || v.contains('\r') {
        format!("'''\n{}\n'''", indent(v, 1))
    } else {
        v.into()
    }
}

fn key_str(k: &str) -> String {
    if k.contains([':', '"', '{', '}', ' ']) {
        format!("\"{}\"", k.replace('"', "\\\""))
    } else {
        k.into()
    }
}

fn annots_str(k: &Kv) -> String {
    let mut o = String::new();
    if !k.dtype.is_empty() {
        o += &format!("@{}\n", k.dtype);
    }
    if !k.desc.is_empty() {
        if k.desc.contains('\n') {
            let d = k.desc.replace("\\'", "\\\\'").replace("'''", "\\'\\'\\'");
            o += &format!("@description('''\n{}\n''')\n", indent(&d, 1));
        } else if k.desc.contains('\'') {
            o += &format!("@description(\"{}\")\n", k.desc.replace('\\', "\\\\").replace('"', "\\\""));
        } else {
            o += &format!("@description('{}')\n", k.desc);
        }
    }
    for a in &k.annots {
        o += a;
        o.push('\n');
    }
    o
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    /// urutan tetap, kunci dikutip bila perlu (headers, params, form)
    Quoted,
    /// tanpa kutip (vars, assert, meta, auth)
    Plain,
}

pub fn write_kv(k: &Kv, st: Style) -> String {
    let mut s = annots_str(k);
    if !k.enabled {
        s.push('~');
    }
    if k.local {
        s.push('@');
    }
    s += &if st == Style::Quoted { key_str(&k.name) } else { k.name.clone() };
    s += ": ";
    if let Some(l) = &k.list {
        s += "[\n";
        for i in l {
            s += &format!("  {i}\n");
        }
        s.push(']');
        return s;
    }
    s += &if k.file { format!("@file({})", k.value) } else { value_str(&k.value) };
    if !k.ctype.is_empty() {
        s += &format!(" @contentType({})", k.ctype);
    }
    s
}

pub fn write_dict(name: &str, items: &[Kv], st: Style) -> String {
    if items.is_empty() {
        return format!("{name} {{\n}}");
    }
    let body = items.iter().map(|k| write_kv(k, st)).collect::<Vec<_>>().join("\n");
    format!("{name} {{\n{}\n}}", indent(&body, 1))
}

/// Bruno menaruh entri aktif dulu, lalu yang nonaktif.
pub fn write_dict_sorted(name: &str, items: &[Kv], st: Style) -> String {
    let mut v: Vec<Kv> = items.iter().filter(|k| !k.is_blank()).cloned().collect();
    v.sort_by_key(|k| (!k.enabled, k.local));
    write_dict(name, &v, st)
}

pub fn write_text(name: &str, t: &str) -> String {
    format!("{name} {{\n{}\n}}", indent(t, 1))
}

// ---------- environment ----------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Env {
    pub name: String,
    pub vars: Vec<Kv>,
    pub color: String,
    pub extends: Vec<String>,
}

pub fn parse_env(name: &str, src: &str) -> Result<Env, String> {
    let mut e = Env { name: name.into(), ..Default::default() };
    for b in split(&src.replace("\r\n", "\n"))? {
        match (b.name.as_str(), b.open) {
            ("vars", '{') => e.vars.extend(dict(&b.inner)),
            ("vars:secret", _) => {
                for mut k in dict(&b.inner) {
                    k.name = k.name.trim_end_matches(',').trim().into();
                    k.value.clear();
                    k.secret = true;
                    if !k.name.is_empty() {
                        e.vars.push(k);
                    }
                }
            }
            ("color", ':') => e.color = b.inner,
            ("extends", ':') => e.extends = vec![b.inner],
            ("extends", '[') => {
                e.extends = b.inner.split(['\n', ',']).map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty()).collect()
            }
            _ => {}
        }
    }
    Ok(e)
}

pub fn write_env(e: &Env, orig: Option<&str>) -> String {
    let vars: Vec<Kv> = e.vars.iter().filter(|k| !k.secret && !k.is_blank()).cloned().collect();
    let secrets: Vec<Kv> = e.vars.iter().filter(|k| k.secret && !k.name.is_empty()).cloned().collect();
    let mut parts: Vec<String> = vec![];
    // blok yang tidak dikelola di sini (extends, externalsecrets, color) dibawa apa adanya
    let orig_blocks = orig.and_then(|o| split(&o.replace("\r\n", "\n")).ok()).unwrap_or_default();
    parts.extend(orig_blocks.iter().filter(|b| b.name == "extends").map(|b| b.raw.clone()));
    if !vars.is_empty() || secrets.is_empty() {
        parts.push(write_dict("vars", &vars, Style::Plain));
    }
    if !secrets.is_empty() {
        let s = secrets
            .iter()
            .map(|k| indent(&format!("{}{}{}", annots_str(k), if k.enabled { "" } else { "~" }, k.name), 1))
            .collect::<Vec<_>>()
            .join(",\n");
        parts.push(format!("vars:secret [\n{s}\n]"));
    }
    parts.extend(orig_blocks.iter().filter(|b| b.name.starts_with("vars:externalsecrets") || b.name == "color").map(|b| b.raw.clone()));
    parts.join("\n") + "\n"
}
