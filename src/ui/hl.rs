//! Pewarnaan sintaks sederhana untuk JSON, JavaScript, XML, dan `{{variabel}}`.
use super::theme::{self, p};
use crate::vars::Vars;
use eframe::egui::{text::LayoutJob, *};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Hash, Debug)]
pub enum Lang {
    Plain,
    Json,
    Js,
    Xml,
    Graphql,
}

#[derive(Clone, Copy, PartialEq)]
enum K {
    Text,
    Key,
    Str,
    Num,
    Word,
    Punct,
    Comment,
    VarOk,
    VarBad,
}
fn color(k: K) -> Color32 {
    let p = p();
    match k {
        K::Text => p.text,
        K::Key => p.langit,
        K::Str => p.pandan,
        K::Num => p.manggis,
        K::Word => p.manggis,
        K::Punct => p.faint,
        K::Comment => p.faint,
        K::VarOk => p.kunyit_text,
        K::VarBad => p.cabai,
    }
}

const JS: [&str; 34] = [
    "const", "let", "var", "function", "return", "if", "else", "for", "while", "new", "await", "async", "true", "false", "null", "undefined", "throw", "try",
    "catch", "typeof", "of", "in", "class", "switch", "case", "break", "continue", "this", "query", "mutation", "fragment", "on", "subscription", "finally",
];

fn tokens(s: &str, lang: Lang) -> Vec<(usize, usize, K)> {
    let b = s.as_bytes();
    let mut v = vec![];
    let mut i = 0;
    if lang == Lang::Plain {
        return vec![(0, s.len(), K::Text)];
    }
    if lang == Lang::Xml {
        while i < b.len() {
            let st = i;
            if b[i] == b'<' {
                let com = s[i..].starts_with("<!--");
                let e = if com { s[i..].find("-->").map(|e| i + e + 3) } else { s[i..].find('>').map(|e| i + e + 1) }.unwrap_or(b.len());
                if com {
                    v.push((st, e, K::Comment));
                } else {
                    // di dalam tag: nama, lalu nilai atribut dalam kutip
                    let mut j = st;
                    let mut q = st;
                    while j < e {
                        if b[j] == b'"' || b[j] == b'\'' {
                            let c = b[j];
                            v.push((q, j, K::Key));
                            let e2 = s[j + 1..e].find(c as char).map(|x| j + x + 2).unwrap_or(e);
                            v.push((j, e2, K::Str));
                            j = e2;
                            q = j;
                        } else {
                            j += 1;
                        }
                    }
                    v.push((q, e, K::Key));
                }
                i = e;
            } else {
                i = s[i..].find('<').map(|e| i + e).unwrap_or(b.len());
                v.push((st, i, K::Text));
            }
        }
        return v;
    }
    while i < b.len() {
        let st = i;
        let ch = b[i];
        if ch == b'"' || ((ch == b'\'' || ch == b'`') && lang == Lang::Js) {
            i += 1;
            while i < b.len() && b[i] != ch && (b[i] != b'\n' || ch == b'`') {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i = (i + 1).min(b.len());
            while !s.is_char_boundary(i) {
                i += 1;
            }
            let key = lang == Lang::Json && s[i..].trim_start().starts_with(':');
            v.push((st, i, if key { K::Key } else { K::Str }));
        } else if (lang != Lang::Graphql && s[i..].starts_with("//")) || (lang == Lang::Graphql && ch == b'#') {
            i = s[i..].find('\n').map(|e| i + e).unwrap_or(b.len());
            v.push((st, i, K::Comment));
        } else if s[i..].starts_with("/*") {
            i = s[i..].find("*/").map(|e| i + e + 2).unwrap_or(b.len());
            v.push((st, i, K::Comment));
        } else if ch.is_ascii_digit() || (ch == b'-' && b.get(i + 1).is_some_and(|c| c.is_ascii_digit())) {
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || ((b[i] == b'-' || b[i] == b'+') && matches!(b[i - 1], b'e' | b'E'))) {
                i += 1;
            }
            v.push((st, i, K::Num));
        } else if ch.is_ascii_alphabetic() || ch == b'_' || ch == b'$' {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$') {
                i += 1;
            }
            let w = &s[st..i];
            let k = if JS.contains(&w) {
                K::Word
            } else if lang == Lang::Js && matches!(w, "bru" | "req" | "res" | "test" | "expect" | "console") {
                K::Key
            } else {
                K::Text
            };
            v.push((st, i, k));
        } else if b"{}[](),:;=<>!&|+*/?.".contains(&ch) {
            i += 1;
            v.push((st, i, K::Punct));
        } else {
            i += 1;
            while !s.is_char_boundary(i) {
                i += 1;
            }
            v.push((st, i, K::Text));
        }
    }
    v
}

pub fn job(s: &str, lang: Lang, size: f32, vars: Option<&Vars>) -> LayoutJob {
    build(s, lang, size, vars, true)
}
/// Untuk teks yang bukan milik pengguna (response, diff): `{{...}}` tidak diperlakukan sebagai variabel.
pub fn plain_job(s: &str, lang: Lang, size: f32) -> LayoutJob {
    build(s, lang, size, None, false)
}
fn build(s: &str, lang: Lang, size: f32, vars: Option<&Vars>, mark: bool) -> LayoutJob {
    let mut tk = tokens(s, lang);
    if mark && s.contains("{{") {
        // timpa bagian {{...}} dengan warna variabel
        let mut out = vec![];
        let mut spans = vec![];
        let mut at = 0;
        while let Some(a) = s[at..].find("{{") {
            let a = at + a;
            let Some(e) = s[a..].find("}}") else { break };
            let e = a + e + 2;
            let ok = vars.is_none_or(|v| v.has(s[a + 2..e - 2].trim()));
            spans.push((a, e, if ok { K::VarOk } else { K::VarBad }));
            at = e;
        }
        for (a, e, k) in tk {
            let mut a = a;
            for sp in &spans {
                if sp.1 <= a || sp.0 >= e {
                    continue;
                }
                if sp.0 > a {
                    out.push((a, sp.0, k));
                }
                a = sp.1;
            }
            if a < e {
                out.push((a, e, k));
            }
        }
        out.extend(spans);
        out.sort_by_key(|x| x.0);
        tk = out;
    }
    let mut j = LayoutJob::default();
    let mut run: Option<(usize, usize, K)> = None;
    let mut push = |r: (usize, usize, K)| {
        let mut f = TextFormat::simple(theme::mono(size), color(r.2));
        f.line_height = Some((size * 1.55).round());
        if r.2 == K::Comment {
            f.italics = true;
        }
        if r.2 == K::VarBad {
            f.underline = Stroke::new(1.0, p().cabai);
        }
        j.append(&s[r.0..r.1], 0.0, f);
    };
    for t in tk {
        match &mut run {
            Some(r) if r.2 == t.2 && r.1 == t.0 => r.1 = t.1,
            Some(r) => {
                push(*r);
                run = Some(t);
            }
            None => run = Some(t),
        }
    }
    if let Some(r) = run {
        push(r);
    }
    j
}

thread_local! {
    static CACHE: RefCell<HashMap<u64, (LayoutJob, u64)>> = RefCell::new(HashMap::new());
}
/// Versi ber-cache, supaya tidak mewarnai ulang teks yang sama tiap frame.
pub fn galley(ui: &Ui, s: &str, lang: Lang, size: f32, wrap: f32, vars: Option<&Vars>) -> Arc<Galley> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (s, lang, size.to_bits(), wrap.to_bits(), p().dark).hash(&mut h);
    if let Some(v) = vars.filter(|_| s.contains("{{")) {
        for m in [&v.runtime, &v.request, &v.folder, &v.env, &v.collection] {
            m.keys().for_each(|k| k.hash(&mut h));
            0u8.hash(&mut h);
        }
    }
    let key = h.finish();
    let now = ui.ctx().cumulative_frame_nr();
    let j = CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 400 {
            c.retain(|_, v| v.1 + 2 > now);
        }
        let e = c.entry(key).or_insert_with(|| {
            let mut j = job(s, lang, size, vars);
            j.wrap.max_width = wrap;
            (j, now)
        });
        e.1 = now;
        e.0.clone()
    });
    ui.fonts_mut(|f| f.layout_job(j))
}
