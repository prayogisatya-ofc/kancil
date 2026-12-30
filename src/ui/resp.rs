//! Penampil response: JSON yang bisa dilipat, pencarian, header, dan gambar.
use super::hl::{self, Lang};
use super::theme::{self, p};
use crate::http::Response;
use eframe::egui::*;
use std::collections::HashSet;

pub struct Line {
    pub text: Box<str>,
    /// indeks baris penutup bila baris ini membuka blok
    pub close: u32,
}
pub struct RespView {
    pub r: Response,
    pub lines: Vec<Line>,
    pub lang: Lang,
    pub raw: bool,
    pub folded: HashSet<u32>,
    vis: Vec<u32>,
    pub query: String,
    pub hits: Vec<u32>,
    pub at: usize,
    pub find: bool,
    pub jump: Option<u32>,
    pub image: Option<Option<TextureHandle>>,
    pub binary: bool,
    done_q: String,
}

const MAX: usize = 4000;

/// Susun ulang JSON jadi baris tanpa mengurai angka, supaya nilai besar tidak berubah.
pub fn json_lines(s: &str) -> Option<Vec<Line>> {
    serde_json::from_str::<serde::de::IgnoredAny>(s).ok()?;
    let b = s.as_bytes();
    let mut out: Vec<Line> = vec![];
    let mut cur = String::new();
    let mut stack: Vec<u32> = vec![];
    let mut i = 0;
    let ind = |n: usize| "  ".repeat(n);
    macro_rules! flush {
        () => {
            out.push(Line { text: std::mem::take(&mut cur).into(), close: 0 })
        };
    }
    while i < b.len() {
        match b[i] {
            b'"' => {
                let st = i;
                i += 1;
                while b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
                cur += &s[st..i];
                continue;
            }
            o @ (b'{' | b'[') => {
                let mut j = i + 1;
                while b[j].is_ascii_whitespace() {
                    j += 1;
                }
                cur.push(o as char);
                if b[j] == o + 2 {
                    cur.push(b[j] as char);
                    i = j + 1;
                    continue;
                }
                stack.push(out.len() as u32);
                flush!();
                cur = ind(stack.len());
            }
            c @ (b'}' | b']') => {
                flush!();
                let open = stack.pop()?;
                out[open as usize].close = out.len() as u32;
                cur = ind(stack.len());
                cur.push(c as char);
            }
            b',' => {
                cur.push(',');
                flush!();
                cur = ind(stack.len());
            }
            b':' => cur += ": ",
            c if c.is_ascii_whitespace() => {}
            _ => {
                let st = i;
                while i < b.len() && !b",]}".contains(&b[i]) && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                cur += &s[st..i];
                continue;
            }
        }
        i += 1;
    }
    flush!();
    Some(out)
}

fn plain(s: &str) -> Vec<Line> {
    s.lines().map(|l| Line { text: l.trim_end_matches('\r').into(), close: 0 }).collect()
}

impl RespView {
    pub fn new(r: Response) -> RespView {
        let mut v = RespView {
            lines: vec![], lang: Lang::Plain, raw: false, folded: HashSet::new(), vis: vec![], query: String::new(), hits: vec![], at: 0, find: false, jump: None, image: None,
            binary: false, done_q: String::new(), r,
        };
        let ct = v.r.header("content-type").to_lowercase();
        if ct.starts_with("image/") && !ct.contains("svg") {
            v.image = Some(None);
        }
        v.binary = v.image.is_some() || v.r.body.iter().take(4000).filter(|c| **c == 0).count() > 0;
        v.build();
        v
    }
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.r.body).into_owned()
    }
    pub fn pretty(&self) -> String {
        self.lines.iter().map(|l| &*l.text).collect::<Vec<_>>().join("\n")
    }
    pub fn build(&mut self) {
        self.folded.clear();
        self.lines.clear();
        if !self.binary {
            let t = String::from_utf8_lossy(&self.r.body);
            let ct = self.r.header("content-type").to_lowercase();
            let j = if self.r.is_json() && !self.raw { json_lines(&t) } else { None };
            self.lang = if self.r.is_json() { Lang::Json } else if ct.contains("xml") || ct.contains("html") || t.trim_start().starts_with('<') { Lang::Xml } else if ct.contains("javascript") { Lang::Js } else { Lang::Plain };
            self.lines = j.unwrap_or_else(|| plain(&t));
        }
        self.refold();
        self.done_q.clear();
        self.search();
    }
    fn refold(&mut self) {
        self.vis.clear();
        let mut i = 0u32;
        while (i as usize) < self.lines.len() {
            self.vis.push(i);
            let c = self.lines[i as usize].close;
            i = if c > 0 && self.folded.contains(&i) { c + 1 } else { i + 1 };
        }
    }
    pub fn fold_all(&mut self, on: bool) {
        self.folded = if on { (1..self.lines.len() as u32).filter(|i| self.lines[*i as usize].close > 0).collect() } else { HashSet::new() };
        self.refold();
    }
    pub fn search(&mut self) {
        if self.query == self.done_q {
            return;
        }
        self.done_q = self.query.clone();
        let q = self.query.to_lowercase();
        self.hits = if q.is_empty() { vec![] } else { self.lines.iter().enumerate().filter(|(_, l)| l.text.to_lowercase().contains(&q)).map(|x| x.0 as u32).collect() };
        self.at = 0;
        self.go_hit();
    }
    pub fn go_hit(&mut self) {
        if let Some(h) = self.hits.get(self.at).copied() {
            let n = self.folded.len();
            let lines = &self.lines;
            self.folded.retain(|f| !(*f < h && lines[*f as usize].close >= h));
            if self.folded.len() != n {
                self.refold();
            }
            self.jump = Some(h);
        }
    }
    pub fn step(&mut self, d: isize) {
        if !self.hits.is_empty() {
            self.at = (self.at as isize + d).rem_euclid(self.hits.len() as isize) as usize;
            self.go_hit();
        }
    }

    pub fn body_ui(&mut self, ui: &mut Ui) {
        let pl = p();
        if let Some(im) = &mut self.image {
            if im.is_none() {
                match image::load_from_memory(&self.r.body) {
                    Ok(i) => {
                        let i = if i.width() > 2048 || i.height() > 2048 { i.thumbnail(2048, 2048) } else { i }.to_rgba8();
                        let c = ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i);
                        *im = Some(ui.ctx().load_texture("gambar", c, TextureOptions::LINEAR));
                    }
                    Err(_) => {
                        super::w::empty(ui, "Pratinjau tidak tersedia", "Format gambar ini belum didukung. Simpan ke file untuk membukanya.");
                        return;
                    }
                }
            }
            if let Some(t) = im {
                ScrollArea::both().auto_shrink(false).show(ui, |ui| ui.add(Image::new(&*t).max_width(ui.available_width()).fit_to_original_size(1.0).corner_radius(8)));
            }
            return;
        }
        if self.binary {
            super::w::empty(ui, "Isi berupa data biner", &format!("{}. Simpan ke file untuk membukanya.", super::w::size(self.r.body.len())));
            return;
        }
        if self.r.body.is_empty() {
            super::w::empty(ui, "Body kosong", "Server menjawab tanpa isi.");
            return;
        }
        let r = ui.available_rect_before_wrap();
        ui.painter().rect_filled(r, 10.0, pl.well);
        let mut c = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(0.0, 6.0))));
        let h = 20.0;
        let digits = self.lines.len().to_string().len() as f32;
        let gut = 26.0 + digits * 7.6;
        let mut sa = ScrollArea::both().auto_shrink(false).id_salt("isi");
        if let Some(j) = self.jump.take() {
            let row = self.vis.partition_point(|x| *x < j);
            sa = sa.vertical_scroll_offset((row as f32 * h - r.height() / 2.0).max(0.0));
        }
        let mut toggle = None;
        let q = self.query.to_lowercase();
        let hit = self.hits.get(self.at).copied();
        c.spacing_mut().item_spacing.y = 0.0;
        // tanpa ini tiap baris lebih tinggi dari hitungan show_rows, dan lompatan pencarian meleset
        c.spacing_mut().interact_size.y = h;
        sa.show_rows(&mut c, h, self.vis.len(), |ui, range| {
            for i in range {
                let n = self.vis[i];
                let l = &self.lines[n as usize];
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.set_height(h);
                    let (g, _) = ui.allocate_exact_size(vec2(gut, h), Sense::hover());
                    ui.painter().text(g.right_center() - vec2(18.0, 0.0), Align2::RIGHT_CENTER, n + 1, theme::mono(12.0), pl.faint.gamma_multiply(0.75));
                    let folded = self.folded.contains(&n);
                    if l.close > 0 {
                        let a = ui.interact(Rect::from_center_size(g.right_center() - vec2(8.0, 0.0), Vec2::splat(16.0)), ui.scope_id().with(("lipat", n)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                        ui.painter().text(a.rect.center(), Align2::CENTER_CENTER, if folded { super::icons::CHEVRON_RIGHT } else { super::icons::CHEVRON_DOWN }, FontId::new(14.0, theme::icons()), if a.hovered() || folded { pl.kunyit_text } else { pl.faint });
                        if a.clicked() {
                            toggle = Some(n);
                        }
                    }
                    let mut t: String = if l.text.len() > MAX { l.text.chars().take(MAX).collect::<String>() + " ..." } else { l.text.to_string() };
                    if folded {
                        let end = self.lines[l.close as usize].text.trim_start();
                        t += &format!(" {} baris {end}", l.close - n - 1);
                    }
                    let mut j = hl::plain_job(&t, self.lang, 13.0);
                    j.wrap.max_width = f32::INFINITY;
                    let g = ui.fonts_mut(|f| f.layout_job(j));
                    if !q.is_empty() {
                        let low = t.to_lowercase();
                        let mut at = 0;
                        while let Some(x) = low[at..].find(&q) {
                            let (a, b) = (at + x, at + x + q.len());
                            at = b;
                            let cc = |b: usize| g.pos_from_cursor(text::CCursor::new(low[..b].chars().count())).left();
                            let o = ui.cursor().min;
                            ui.painter().rect_filled(Rect::from_min_max(pos2(o.x + cc(a), o.y + 1.0), pos2(o.x + cc(b), o.y + h - 1.0)), 3.0, if hit == Some(n) { pl.kunyit.gamma_multiply(0.55) } else { pl.kunyit.gamma_multiply(0.22) });
                        }
                    }
                    ui.add(Label::new(g).selectable(true).extend());
                    ui.add_space(12.0);
                });
            }
        });
        if let Some(n) = toggle {
            if !self.folded.remove(&n) {
                self.folded.insert(n);
            }
            self.refold();
        }
        ui.allocate_rect(r, Sense::hover());
    }
}
