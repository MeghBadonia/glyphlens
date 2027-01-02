//! The window, in the style of meghbadonia.com: black, a line grid, Audiowide, hairline cells.
use crate::capture::Screen;
use crate::ollama::{self, Answer, Model, Sure};
use crate::icons::{self, Icon};
use crate::shapes::*;
use crate::store::Store;
use crate::watch::{Busy, Cmd, Msg};
use eframe::egui::{self, *};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

const TEXT: Color32 = Color32::from_rgb(245, 245, 245);
const SOFT: Color32 = Color32::from_rgb(160, 160, 160);
const FAINT: Color32 = Color32::from_rgb(105, 105, 105);
const LINE: Color32 = Color32::from_rgb(42, 42, 42);
const RED: Color32 = Color32::from_rgb(255, 92, 92);
const TOP: f32 = 58.0;
const DOCK: f32 = 72.0;
const NUMS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];

fn hash(x: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

fn display() -> FontFamily {
    FontFamily::Name("display".into())
}

/// How many answers the window can go back through.
const HISTORY: usize = 200;

pub const GAPS: [(u64, &str); 3] = [(3, "Instant"), (10, "Every 10s"), (30, "Every 30s")];

enum Stage {
    Picking,
    Choose(Vec<Screen>),
    Waiting,
    NoQuestion,
    Error(String),
    Show,
}

/// The model picker. It stays hidden while it checks at the start that the model is there.
struct Menu {
    shown: bool,
    rx: Receiver<Result<Vec<Model>, String>>,
    /// Nothing until Ollama has answered.
    list: Option<Result<Vec<Model>, String>>,
    asked: f64,
    waiting: bool,
    /// The highlighted row, and whether the keyboard just moved to it.
    row: usize,
    jump: bool,
}

/// Asks Ollama on another thread, so the window never waits.
fn fetch(ctx: &Context) -> Receiver<Result<Vec<Model>, String>> {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(ollama::models().map_err(|e| e.to_string()));
        ctx.request_repaint();
    });
    rx
}

fn about(m: &Model) -> String {
    let mut v = vec![];
    if !m.params.is_empty() {
        v.push(m.params.clone());
    }
    if m.cloud {
        v.push("Cloud: pictures leave this computer".into());
    } else if m.bytes > 0 {
        v.push(format!("{:.1} GB", m.bytes as f64 / 1e9));
    }
    if m.thinks {
        v.push("Can think harder".into());
    }
    v.join("  \u{b7}  ")
}

/// The system prompt being edited.
struct Editor {
    text: String,
    new: bool,
    /// "Delete saved answers" was clicked once.
    sure: bool,
}

pub struct App {
    tx: Sender<Cmd>,
    rx: Receiver<Msg>,
    stage: Stage,
    busy: Busy,
    paused: bool,
    model: String,
    gap: usize,
    pages: usize,
    history: Vec<Answer>,
    at: usize,
    live: Option<Answer>,
    seen: HashMap<u64, f64>,
    sizes: HashMap<u64, f32>,
    toast: Option<(String, f64)>,
    copied: f64,
    moving: bool,
    type_: Lettering,
    mouse: Pos2,
    tip: Option<(Rect, String, String)>,
    ghost: (&'static str, f64),
    menu: Option<Menu>,
    editor: Option<Editor>,
    prompt: String,
    store: Store,
    /// An answer has come in since the app opened.
    answered: bool,
}

/// Wide-set small capitals, like the site's labels.
fn label(p: &Painter, s: &str, size: f32, gap: f32) -> Arc<Galley> {
    let f = TextFormat { font_id: FontId::new(size, display()), extra_letter_spacing: gap, color: Color32::PLACEHOLDER, ..Default::default() };
    let mut j = text::LayoutJob::default();
    j.append(&s.to_uppercase(), 0.0, f);
    j.wrap.max_width = f32::INFINITY;
    p.layout_job(j)
}

impl App {
    pub fn new(cc: &eframe::CreationContext, tx: Sender<Cmd>, rx: Receiver<Msg>, store: Store, model: String, prompt: String, gap: usize) -> Self {
        const DISPLAY: &[u8] = include_bytes!("../fonts/display.ttf");
        let mut f = FontDefinitions::default();
        for (n, b) in [("display", DISPLAY), ("sans", &include_bytes!("../fonts/sans.ttf")[..]), ("code", &include_bytes!("../fonts/mono.ttf")[..])] {
            f.font_data.insert(n.into(), Arc::new(FontData::from_static(b)));
        }
        f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "sans".into());
        f.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "code".into());
        let mut d = f.families[&FontFamily::Proportional].clone();
        d.insert(0, "display".into());
        f.families.insert(display(), d);
        cc.egui_ctx.set_fonts(f);
        cc.egui_ctx.set_theme(Theme::Dark);
        cc.egui_ctx.all_styles_mut(|s| {
            s.visuals.panel_fill = Color32::BLACK;
            s.interaction.selectable_labels = false;
        });
        let history = store.answers(HISTORY as u32).into_iter().map(|(a, _)| a).collect::<Vec<_>>();
        let mut app = App {
            tx, rx, stage: Stage::Waiting, busy: Busy::No, paused: false, model, gap, pages: 0,
            at: history.len().saturating_sub(1), history, live: None, seen: HashMap::new(), sizes: HashMap::new(), toast: None, copied: -9.0,
            moving: false, type_: Lettering::new(DISPLAY), mouse: pos2(-999.0, -999.0), tip: None, ghost: ("", 0.0), menu: None,
            editor: None, prompt, store, answered: false,
        };
        app.open_models(&cc.egui_ctx, false);
        app
    }

    fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    fn say(&mut self, ctx: &Context, s: impl Into<String>) {
        self.toast = Some((s.into(), ctx.input(|i| i.time)));
    }

    fn receive(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Picking => {
                    self.live = None;
                    self.stage = Stage::Picking;
                }
                Msg::Choose(v) => self.stage = Stage::Choose(v),
                Msg::Watching => self.stage = if !self.answered { Stage::Waiting } else { Stage::Show },
                Msg::Busy(b) => {
                    self.busy = b;
                }
                Msg::Pages(n) => self.pages = n,
                Msg::Solving(a) => {
                    self.live = Some(a);
                    self.stage = Stage::Show;
                }
                Msg::Same(a) => {
                    self.live = None;
                    self.answered = true;
                    self.at = self.history.iter().rposition(|h| *h == a).unwrap_or_else(|| {
                        self.history.push(a);
                        self.history.len() - 1
                    });
                    self.stage = Stage::Show;
                }
                Msg::Answer(a, full) => {
                    self.live = None;
                    self.answered = true;
                    self.store.save(&a, &full);
                    self.history.push(a);
                    if self.history.len() > HISTORY {
                        self.history.remove(0);
                    }
                    self.at = self.history.len() - 1;
                    self.stage = Stage::Show;
                }
                Msg::NoQuestion => {
                    self.live = None;
                    self.stage = Stage::NoQuestion;
                }
                Msg::Error(e) => self.stage = Stage::Error(e),
            }
        }
    }

    /// 0 to 1 since `key` first appeared, after `delay`.
    fn appear(&mut self, now: f64, key: u64, delay: f64, dur: f64) -> f32 {
        if self.seen.len() > 2000 {
            self.seen.clear();
        }
        let t = *self.seen.entry(key).or_insert(now);
        let p = ((now - t - delay) / dur).clamp(0.0, 1.0);
        if p < 1.0 {
            self.moving = true;
        }
        p as f32
    }

    /// Largest font size at which `s` fits `r`.
    fn fit(&mut self, ui: &Ui, s: &str, fam: &FontFamily, r: Vec2, min: f32, max: f32) -> f32 {
        let key = hash((s, format!("{fam:?}"), r.x as i32, r.y as i32, max as i32));
        if let Some(v) = self.sizes.get(&key) {
            return *v;
        }
        let ok = |size: f32| {
            let g = ui.painter().layout(s.into(), FontId::new(size, fam.clone()), TEXT, r.x);
            // A word wider than the line gets broken, so check words on their own too.
            let word = s.split_whitespace().max_by_key(|w| w.len()).unwrap_or("");
            let ww = ui.painter().layout_no_wrap(word.into(), FontId::new(size, fam.clone()), TEXT).size().x;
            g.size().y <= r.y && ww <= r.x
        };
        let mut v = max;
        while v > min && !ok(v) {
            v = (v * 0.92).floor().max(min);
        }
        if self.sizes.len() > 1000 {
            self.sizes.clear();
        }
        self.sizes.insert(key, v);
        v
    }

    /// Text whose lines rise into view one after another from behind an edge.
    fn text(&mut self, ui: &Ui, now: f64, key: u64, delay: f64, s: &str, fam: FontFamily, r: Rect, (min, max): (f32, f32), col: Color32) {
        if s.is_empty() || r.width() < 10.0 || r.height() < 8.0 {
            return;
        }
        let size = self.fit(ui, s, &fam, r.size(), min, max);
        let mut job = text::LayoutJob::simple(s.into(), FontId::new(size, fam), Color32::PLACEHOLDER, r.width());
        job.wrap.max_rows = (r.height() / (size * 1.2)).floor().max(1.0) as usize;
        let g = ui.fonts(|f| f.layout_job(job));
        let rows = g.rows.len();
        if self.appear(now, key, delay, 0.55 + 0.07 * rows as f64) >= 1.0 {
            ui.painter().galley(r.min, g, col);
            return;
        }
        for (i, row) in g.rows.iter().enumerate() {
            let p = ease(self.appear(now, key, delay + 0.07 * i as f64, 0.55));
            let line = row.rect.translate(r.min.to_vec2());
            let clip = Rect::from_x_y_ranges(r.left() - 4.0..=r.right() + 4.0, line.y_range());
            let off = vec2(0.0, line.height() * 1.05 * (1.0 - p));
            ui.painter().with_clip_rect(clip).galley(r.min + off, g.clone(), col.gamma_multiply(p));
        }
    }

    /// The site's section heading: a line that grows, then a spaced label.
    fn heading(&mut self, ui: &Ui, now: f64, key: u64, delay: f64, s: &str, at: Pos2, fade: f32) {
        let p = ease(self.appear(now, hash((key, s, "head")), delay, 0.6));
        let y = at.y + 7.0;
        ui.painter().line_segment([pos2(at.x, y), pos2(at.x + 28.0 * p, y)], Stroke::new(1.0_f32, SOFT.gamma_multiply(fade)));
        let g = label(ui.painter(), s, 10.0, 3.0);
        ui.painter().galley(pos2(at.x + 42.0 - 10.0 * (1.0 - p), y - g.size().y / 2.0), g, SOFT.gamma_multiply(p * fade));
    }

    /// Hairline that draws itself from the left.
    fn rule(&mut self, ui: &Ui, now: f64, key: u64, a: Pos2, b: Pos2) {
        let p = ease(self.appear(now, hash((key, "rule", (a.y - a.x) as i32)), 0.05, 0.8));
        ui.painter().line_segment([a, a + (b - a) * p], Stroke::new(1.0_f32, LINE));
    }

    /// Giant centred letters: the outline is traced, then the fill rises inside it.
    fn letters(&mut self, ui: &Ui, now: f64, key: u64, l: &[char], r: Rect, fade: f32) {
        let gl: Vec<_> = l.iter().map(|c| self.type_.glyph(*c)).collect();
        let gap = 0.16;
        let wide: f32 = gl.iter().map(|g| g.ink.width()).sum::<f32>() + gap * (l.len() - 1) as f32;
        let size = (r.height() / self.type_.cap).min(r.width() / wide);
        let mut x = r.center().x - wide * size / 2.0;
        let base = r.center().y + self.type_.cap * size / 2.0;
        for (i, (g, c)) in gl.iter().zip(l).enumerate() {
            let k = hash((key, c, i, "letter"));
            let d = 0.09 * i as f64;
            let t = smooth(self.appear(now, k, d, 0.65));
            let f = ease(self.appear(now, k, d + 0.38, 0.75));
            let at = pos2(x - g.ink.left() * size, base);
            let ink = Rect::from_min_max(at + g.ink.min.to_vec2() * size, at + g.ink.max.to_vec2() * size);
            let col = gray(245.0 * fade); // solid, so nothing shows through
            if f > 0.0 {
                let clip = Rect::from_min_max(pos2(ink.left(), ink.bottom() - ink.height() * f), ink.max).expand2(vec2(2.0, 0.0));
                g.paint_fill(&ui.painter().with_clip_rect(clip), at, size, col);
            }
            // Once filled, a hair of outline keeps the edges smooth.
            g.paint_line(ui.painter(), at, size, t, if f >= 1.0 { 1.0 } else { 1.0 + 1.4 * (1.0 - f) }, col);
            x += (g.ink.width() + gap) * size;
        }
    }

    fn answer(&mut self, ui: &mut Ui, now: f64, a: &Answer, body: Rect, fade: f32) {
        let key = hash(&a.question);
        let col = |c: Color32| c.gamma_multiply(fade);
        let pad = (body.width() * 0.045).clamp(16.0, 56.0);
        // Long or wordy text reads better in the plain face.
        let face = |s: &str, n: usize| if s.chars().count() > n { FontFamily::Proportional } else { display() };
        let x = body.left() + pad;
        let inside = |r: Rect| Rect::from_min_max(pos2(r.left() + pad, r.top() + 46.0), pos2(r.right() - pad, r.bottom() - 14.0));
        if !a.code.is_empty() {
            let side = body.width() > 820.0;
            let (l, r) = if side {
                body.split_left_right_at_fraction(0.40)
            } else {
                body.split_top_bottom_at_fraction(0.42)
            };
            let h = l.height();
            let part = |f: f32, t: f32| Rect::from_min_max(pos2(l.left(), l.top() + h * f), pos2(l.right(), l.top() + h * t));
            let (q, s, w) = (part(0.0, 0.40), part(0.40, 0.74), part(0.74, 1.0));
            for (r, title, d) in [(q, "Question", 0.0), (s, "Approach", 0.1), (w, "Why", 0.18)] {
                self.heading(ui, now, key, d, title, pos2(x, r.top() + 18.0), fade);
            }
            self.text(ui, now, hash((key, 'q')), 0.05, &a.question, face(&a.question, 120), inside(q), (11.0, 24.0), col(TEXT));
            self.text(ui, now, hash((key, &a.answer)), 0.15, &a.answer, face(&a.answer, 120), inside(s), (11.0, 24.0), col(TEXT));
            self.text(ui, now, hash((key, &a.why)), 0.22, &a.why, FontFamily::Proportional, inside(w), (11.0, 17.0), col(SOFT));
            for r in [s, w] {
                self.rule(ui, now, key, r.left_top(), r.right_top());
            }
            self.code(ui, now, key, &a.code, r, fade);
            return;
        }
        if a.question.is_empty() && a.why.is_empty() && a.letters.is_empty() {
            self.heading(ui, now, key, 0.0, "Answer", pos2(x, body.top() + 18.0), fade);
            self.text(ui, now, hash((key, &a.answer)), 0.05, &a.answer, face(&a.answer, 200), inside(body), (11.0, 64.0), col(TEXT));
            return;
        }
        let h = body.height();
        let (q_end, s_top) = if a.letters.is_empty() { (0.34, 0.34) } else { (0.27, 0.72) };
        let q = Rect::from_min_max(body.min, pos2(body.right(), body.top() + h * q_end));
        self.heading(ui, now, key, 0.0, "Question", pos2(x, q.top() + 18.0), fade);
        self.text(ui, now, hash((key, 'q')), 0.05, &a.question, face(&a.question, 170), inside(q), (12.0, 38.0), col(TEXT));
        if !a.letters.is_empty() {
            let r = Rect::from_min_max(pos2(body.left(), q.bottom()), pos2(body.right(), body.top() + h * s_top));
            self.letters(ui, now, key, &a.letters, r.shrink2(vec2(pad, h * 0.035)), fade);
        }
        let low = Rect::from_min_max(pos2(body.left(), body.top() + h * s_top), body.max);
        self.rule(ui, now, key, low.left_top(), low.right_top());
        let (s, w) = if a.letters.is_empty() {
            low.split_top_bottom_at_fraction(0.68)
        } else {
            low.split_left_right_at_fraction(0.56)
        };
        if a.letters.is_empty() {
            self.rule(ui, now, key, w.left_top(), w.right_top());
        } else {
            self.rule(ui, now, key, w.left_top(), w.left_bottom());
        }
        self.heading(ui, now, key, 0.12, if a.letters.len() > 1 { "Choose all" } else { "Answer" }, pos2(s.left() + pad, s.top() + 18.0), fade);
        self.heading(ui, now, key, 0.2, "Why", pos2(w.left() + pad, w.top() + 18.0), fade);
        let big = if a.letters.is_empty() { 96.0 } else { 46.0 };
        self.text(ui, now, hash((key, &a.answer)), 0.18, &a.answer, face(&a.answer, 200), inside(s), (12.0, big), col(TEXT));
        self.text(ui, now, hash((key, &a.why)), 0.26, &a.why, FontFamily::Proportional, inside(w), (11.0, 21.0), col(SOFT));
    }

    fn code(&mut self, ui: &mut Ui, now: f64, key: u64, s: &str, r: Rect, fade: f32) {
        let p = ease(self.appear(now, hash((key, "code")), 0.12, 0.9));
        // The panel unrolls downwards.
        let show = Rect::from_min_max(r.min, pos2(r.right(), r.top() + r.height() * p));
        ui.painter().rect_filled(show, 0.0, gray(9.0));
        ui.painter().rect_stroke(show, 0.0, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
        self.heading(ui, now, key, 0.2, "Solution", r.min + vec2(24.0, 18.0), fade);
        let inner = Rect::from_min_max(r.min + vec2(24.0, 46.0), r.max - vec2(18.0, 14.0));
        let cols = s.lines().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f32;
        let rows = s.lines().count().max(1) as f32;
        let gutter = 3.0;
        // Fit every line if that stays readable, else scroll.
        let size = ((inner.width() - 16.0) / (cols + gutter + 0.5) / 0.615).min(inner.height() / rows / 1.42).clamp(11.0, 22.0).floor();
        let job = highlight(s, size, fade);
        let mut c = ui.new_child(UiBuilder::new().max_rect(inner).id_salt(("code", key)));
        c.set_clip_rect(show.intersect(inner));
        ScrollArea::both().auto_shrink(false).show(&mut c, |ui| {
            let g = ui.fonts(|f| f.layout_job(job));
            let off = vec2(gutter * size * 0.6 + 6.0, 0.0);
            let (rect, _) = ui.allocate_exact_size(g.size() + off, Sense::hover());
            for (i, row) in g.rows.iter().enumerate() {
                let at = pos2(rect.left() + off.x - 14.0, rect.top() + row.rect.center().y);
                ui.painter().text(at, Align2::RIGHT_CENTER, (i + 1).to_string(), FontId::monospace(size * 0.8), gray(58.0));
            }
            ui.painter().galley(rect.min + off, g, TEXT);
        });
    }

    /// Two-line hero, solid then outlined, like the name on the site.
    fn hero(&mut self, ui: &Ui, now: f64, tag: &str, one: &str, two: &str, sub: &str, body: Rect, dim: f32) {
        let key = hash((one, two, "hero"));
        let pad = (body.width() * 0.045).clamp(16.0, 56.0);
        let wide = self.type_.width(one).max(self.type_.width(two));
        let size = ((body.width() - 2.0 * pad) / wide).min(body.height() * 0.25).min(150.0);
        let cap = self.type_.cap * size;
        let x0 = body.left() + pad;
        let y0 = body.center().y - 16.0;
        self.heading(ui, now, key, 0.0, tag, pos2(x0, y0 - cap - 46.0), dim);
        let mut n = 0;
        for (row, word) in [one, two].iter().enumerate() {
            let mut x = x0;
            let base = y0 + row as f32 * (cap + size * 0.17);
            for c in word.chars() {
                let g = self.type_.glyph(c);
                let d = 0.035 * n as f64;
                let at = pos2(x, base);
                if row == 0 {
                    let p = ease(self.appear(now, hash((key, n)), d, 0.7));
                    let clip = Rect::from_min_max(pos2(x - 4.0, base - cap * 1.08), pos2(x + g.advance * size + 4.0, base + size * 0.26));
                    let q = ui.painter().with_clip_rect(clip);
                    let at = at + vec2(0.0, (cap * 1.1 + size * 0.26) * (1.0 - p));
                    g.paint_fill(&q, at, size, TEXT.gamma_multiply(dim));
                    g.paint_line(&q, at, size, 1.0, 1.0, TEXT.gamma_multiply(dim));
                } else {
                    let p = smooth(self.appear(now, hash((key, n)), d, 0.9));
                    g.paint_line(ui.painter(), at, size, p, (size * 0.022).clamp(1.4, 3.0), TEXT.gamma_multiply(dim));
                }
                x += g.advance * size;
                n += 1;
            }
        }
        let y = y0 + cap + size * 0.17 + 30.0;
        let r = Rect::from_min_max(pos2(x0, y), pos2((x0 + 560.0).min(body.right() - pad), body.bottom() - 4.0));
        self.text(ui, now, hash((key, sub)), 0.35, sub, FontFamily::Proportional, r, (11.0, 17.0), SOFT);
    }

    /// List of monitors, for systems without a share dialog of their own.
    fn choose(&mut self, ui: &Ui, now: f64, list: &[Screen], body: Rect) {
        let key = hash("choose");
        let pad = (body.width() * 0.045).clamp(16.0, 56.0);
        self.heading(ui, now, key, 0.0, "Which screen has the questions?", pos2(body.left() + pad, body.top() + 26.0), 1.0);
        let area = Rect::from_min_max(pos2(body.left() + pad, body.top() + 66.0), pos2(body.right() - pad, body.bottom() - 24.0));
        let cols = (list.len() as f32).min((area.width() / 240.0).floor().max(1.0));
        let rows = (list.len() as f32 / cols).ceil();
        let size = vec2(area.width() / cols, (area.height() / rows).min(300.0));
        let mut picked = None;
        for (i, m) in list.iter().enumerate() {
            let at = area.min + vec2((i as f32 % cols) * size.x, (i as f32 / cols).floor() * size.y);
            let r = Rect::from_min_size(at, size);
            let res = ui.interact(r, Id::new(("screen", m.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let h = ui.ctx().animate_bool_with_time_and_easing(Id::new(("screen", m.id, "h")), res.hovered(), 0.25, ease);
            let p = ease(self.appear(now, hash((key, m.id)), 0.08 * i as f64, 0.7));
            ui.painter().rect_filled(r, 0.0, gray(24.0 * h));
            ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0_f32, LINE.gamma_multiply(p)), StrokeKind::Middle);
            ui.painter().line_segment([r.left_bottom(), pos2(r.left() + r.width() * h, r.bottom())], Stroke::new(2.0_f32, TEXT.gamma_multiply(h)));
            // Number traced on arrival, filled on hover.
            let g = self.type_.glyph(char::from_digit(i as u32 + 1, 10).unwrap_or('+'));
            let big = (r.height() * 0.5).min(r.width() * 0.45);
            let base = pos2(r.left() + 24.0 - g.ink.left() * big, r.top() + 26.0 + self.type_.cap * big);
            if h > 0.0 {
                g.paint_fill(ui.painter(), base, big, gray(245.0 * h));
            }
            g.paint_line(ui.painter(), base, big, p, 1.8, TEXT);
            let text = r.width() - 48.0;
            let line = |s: String, size: f32, fam: FontFamily| {
                let mut j = text::LayoutJob::simple_singleline(s, FontId::new(size, fam), Color32::PLACEHOLDER);
                j.wrap = text::TextWrapping::truncate_at_width(text);
                ui.fonts(|f| f.layout_job(j))
            };
            let info = format!("{} x {}{}", m.size.0, m.size.1, if m.main { ", main screen" } else { "" });
            ui.painter().galley(pos2(r.left() + 24.0, r.bottom() - 66.0), line(m.name.clone(), 17.0, display()), TEXT.gamma_multiply(p));
            ui.painter().galley(pos2(r.left() + 24.0, r.bottom() - 40.0), line(info, 13.0, FontFamily::Proportional), SOFT.gamma_multiply(p));
            if res.clicked() || self.editor.is_none() && self.menu.as_ref().map_or(true, |m| !m.shown) && NUMS.get(i).is_some_and(|k| ui.input(|s| s.key_pressed(*k))) {
                picked = Some(m.id);
            }
        }
        if let Some(id) = picked {
            self.seen.clear();
            self.send(Cmd::Pick(id));
        }
    }

    /// Huge, almost invisible word in the corner.
    fn ghost(&mut self, ui: &Ui, now: f64, body: Rect) {
        let word = match (self.busy, self.paused) {
            (Busy::Try(_) | Busy::Judging, _) => "CHECK",
            (Busy::Reading, _) => "READ",
            (_, true) => "PAUSE",
            _ => "LIVE",
        };
        if self.ghost.0 != word {
            self.ghost = (word, now);
        }
        let p = ease(((now - self.ghost.1) / 0.9) as f32);
        self.moving |= p < 1.0;
        let size = (body.width() * 0.19).min(body.height() * 0.42);
        let mut x = body.right() - self.type_.width(word) * size + size * 0.12 + 50.0 * (1.0 - p);
        let clip = ui.painter().with_clip_rect(body);
        for c in word.chars() {
            let g = self.type_.glyph(c);
            g.paint_fill(&clip, pos2(x, body.bottom() - size * 0.10), size, gray(19.0 * p));
            x += g.advance * size;
        }
    }

    /// A square icon cell: fills, lifts and underlines on hover, flashes on click.
    fn cell(&mut self, ui: &Ui, now: f64, id: &str, r: Rect, ic: Icon, tip: &str, cap: &str, key: Key, on: bool) -> bool {
        let res = ui.interact(r, Id::new(id), if on { Sense::click() } else { Sense::hover() });
        let ctx = ui.ctx();
        let h = ctx.animate_bool_with_time_and_easing(Id::new((id, "h")), res.hovered() && on, 0.22, ease);
        let flash = hash((id, "flash"));
        if res.clicked() {
            self.seen.insert(flash, now);
            self.act(ctx, key);
        }
        let hov = hash((id, "trace"));
        if !res.hovered() {
            self.seen.remove(&hov);
        }
        let t = if res.hovered() && on { smooth(self.appear(now, hov, 0.0, 0.42)).max(0.02) } else { 1.0 };
        let f = if self.seen.contains_key(&flash) { 1.0 - self.appear(now, flash, 0.0, 0.35) } else { 0.0 };
        ui.painter().rect_filled(r.shrink(0.5), 0.0, gray(26.0 * h + 210.0 * f));
        ui.painter().line_segment([r.left_bottom() - vec2(0.0, 1.0), pos2(r.left() + r.width() * h, r.bottom() - 1.0)], Stroke::new(1.5_f32, TEXT.gamma_multiply(h)));
        let press = if res.is_pointer_button_down_on() { 0.9 } else { 1.0 };
        let c = r.center() - vec2(0.0, 2.0 * h);
        let col = if on { gray(150.0 + 95.0 * h - 240.0 * f) } else { gray(52.0) };
        if t < 1.0 {
            icon(ui.painter(), ic, c, 21.0 * press, 1.0, gray(70.0));
        }
        icon(ui.painter(), ic, c, 21.0 * press, t, col);
        if res.hovered() {
            self.tip = Some((r, tip.into(), cap.into()));
        }
        let clicked = res.clicked();
        if on {
            res.on_hover_cursor(CursorIcon::PointingHand);
        }
        clicked
    }

    fn top(&mut self, ui: &mut Ui, now: f64, bar: Rect) {
        let ctx = ui.ctx().clone();
        let drag = ui.interact(bar, Id::new("bar"), Sense::click_and_drag());
        if drag.drag_started_by(PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!m));
        }
        ui.painter().rect_filled(bar, 0.0, Color32::BLACK);
        let y = bar.center().y;
        let g = label(ui.painter(), "GL", 17.0, 2.0);
        let x = bar.left() + 24.0;
        let end = x + g.size().x;
        ui.painter().galley(pos2(x, y - g.size().y / 2.0), g, TEXT);
        let err = matches!(self.stage, Stage::Error(_));
        // The dot blinks slowly while watching, holds still when paused.
        let lit = self.paused || (now / 0.8) as i64 % 2 == 0 || self.busy != Busy::No;
        let c = pos2(end + 8.0, y);
        let dot = if err { RED } else { TEXT };
        if self.paused {
            ui.painter().circle_stroke(c, 3.5, Stroke::new(1.4_f32, SOFT));
        } else {
            ui.painter().circle_filled(c, 4.0, if lit { dot } else { gray(48.0) });
        }
        let st = match (self.busy, self.paused) {
            (Busy::Reading, _) => "Reading",
            (Busy::Try(1), _) => "Check 1 of 3",
            (Busy::Try(2), _) => "Check 2 of 3",
            (Busy::Try(_), _) => "Check 3 of 3",
            (Busy::Judging, _) => "Comparing",
            (_, true) => "Paused",
            _ if err => "Problem",
            _ if matches!(self.stage, Stage::Picking | Stage::Choose(_)) => "Choose a screen",
            _ => "Watching",
        };
        let p = ease(self.appear(now, hash((st, self.ghost.1 as i64)), 0.0, 0.5));
        let g = label(ui.painter(), st, 10.5, 3.0);
        let at = pos2(bar.center().x - g.size().x / 2.0, y - g.size().y / 2.0);
        let clip = Rect::from_min_size(at, g.size()).expand2(vec2(4.0, 1.0));
        let roomy = bar.width() > 760.0;
        if roomy {
            ui.painter().with_clip_rect(clip).galley(at + vec2(0.0, 14.0 * (1.0 - p)), g, SOFT);
        }

        let mt = format!("Model: {}", self.model);
        let gt = format!("Pace: {}", GAPS[self.gap].1);
        let items: [(&str, Icon, &str, &str, Key); 6] = [
            ("close", icons::CLOSE, "Quit", "Q", Key::Q),
            ("full", icons::MAX, "Full screen", "F", Key::F),
            ("screen", icons::MONITOR, "Choose screen", "W", Key::W),
            ("gap", if self.gap == 0 { icons::ZAP } else { icons::TIMER }, &gt, "T", Key::T),
            ("model", icons::SPARKLES, &mt, "M", Key::M),
            ("prompt", icons::SLIDERS, "System prompt", "S", Key::S),
        ];
        let w = 48.0;
        for (i, (id, ic, tip, cap, key)) in items.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(bar.right() - w * (i + 1) as f32, bar.top()), vec2(w, bar.height()));
            if r.left() < end + 24.0 && i > 0 {
                break;
            }
            self.cell(ui, now, id, r, ic, tip, cap, key, true);
        }
        ui.painter().hline(bar.x_range(), bar.bottom(), Stroke::new(1.0_f32, LINE));
    }

    fn dock(&mut self, ui: &mut Ui, now: f64, bar: Rect) {
        ui.painter().rect_filled(bar, 0.0, Color32::BLACK);
        ui.painter().hline(bar.x_range(), bar.top(), Stroke::new(1.0_f32, LINE));
        let has = !self.history.is_empty();
        let copied = now - self.copied < 1.4;
        if copied {
            self.moving = true;
        }
        let pages = if self.pages > 0 { format!("Clear {} added page{}", self.pages, if self.pages == 1 { "" } else { "s" }) } else { "No pages added".into() };
        let left: [(&str, Icon, &str, &str, Key, bool); 4] = [
            ("clear", icons::LAYERSX, &pages, "X", Key::X, self.pages > 0),
            ("page", icons::LAYERS, "Add this page", "A", Key::A, true),
            ("deep", icons::BRAIN, "Think harder", "D", Key::D, true),
            ("now", icons::SCAN, "Answer now", "Enter", Key::Enter, true),
        ];
        let right: [(&str, Icon, &str, &str, Key, bool); 3] = [
            ("copy", if copied { icons::CHECK } else { icons::COPY }, "Copy answer", "C", Key::C, has),
            ("prev", icons::LEFT, "Earlier answer", "\u{2190}", Key::ArrowLeft, has && (self.at > 0 || !matches!(self.stage, Stage::Show))),
            ("next", icons::RIGHT, "Later answer", "\u{2192}", Key::ArrowRight, has && self.at + 1 < self.history.len()),
        ];
        let (w, pw) = (54.0f32.min(bar.width() / 9.0), 88.0f32.min(bar.width() / 5.5));
        let mid = bar.center().x;
        let mut x = mid - pw / 2.0 - w * 4.0;
        let span_l = x;
        for (id, ic, tip, cap, key, on) in left {
            let r = Rect::from_min_size(pos2(x, bar.top()), vec2(w, bar.height()));
            self.cell(ui, now, id, r, ic, tip, cap, key, on);
            ui.painter().vline(x, bar.y_range(), Stroke::new(1.0_f32, LINE));
            x += w;
        }
        // Number of added pages, on the add button.
        if self.pages > 0 {
            let c = pos2(span_l + w * 1.76, bar.top() + 19.0);
            ui.painter().circle_filled(c, 8.0, TEXT);
            ui.painter().text(c, Align2::CENTER_CENTER, self.pages.to_string(), FontId::proportional(11.0), Color32::BLACK);
        }
        self.pause_button(ui, now, Rect::from_min_size(pos2(x, bar.top()), vec2(pw, bar.height())));
        x += pw;
        for (id, ic, tip, cap, key, on) in right {
            let r = Rect::from_min_size(pos2(x, bar.top()), vec2(w, bar.height()));
            self.cell(ui, now, id, r, ic, tip, cap, key, on);
            x += w;
            ui.painter().vline(x, bar.y_range(), Stroke::new(1.0_f32, LINE));
        }
        let span_r = x;
        if !has || self.live.is_some() {
            return;
        }
        let a = &self.history[self.at];
        let y = bar.center().y;
        let info = if a.checked { format!("{} checked", a.model) } else { format!("{} {:.1}s", a.model, a.secs) };
        let g = label(ui.painter(), &info, 10.0, 2.0);
        if bar.left() + 24.0 + g.size().x < span_l - 12.0 {
            ui.painter().galley(pos2(bar.left() + 24.0, y - g.size().y / 2.0), g, FAINT);
        }
        // Count, then confidence as three bars.
        let g = label(ui.painter(), &format!("{:02} / {:02}", self.at + 1, self.history.len()), 10.0, 2.0);
        let gx = bar.right() - 24.0 - g.size().x;
        if gx - 44.0 < span_r + 8.0 {
            return;
        }
        ui.painter().galley(pos2(gx, y - g.size().y / 2.0), g, FAINT);
        let n = match a.sure {
            Sure::High => 3,
            Sure::Medium => 2,
            Sure::Low => 1,
            Sure::Unknown => return,
        };
        let sure = format!("{:?} confidence", a.sure);
        let k = hash((&a.question, self.at, a.checked, "sure"));
        for i in 0..3 {
            let p = ease(self.appear(now, k, 0.4 + 0.1 * i as f64, 0.5));
            let h = (6.0 + 4.0 * i as f32) * p;
            let bx = gx - 36.0 + 7.0 * i as f32;
            ui.painter().rect_filled(Rect::from_min_max(pos2(bx, y + 7.0 - h), pos2(bx + 4.0, y + 7.0)), 0.0, if i < n { TEXT } else { gray(48.0) });
        }
        let hit = Rect::from_center_size(pos2(gx - 26.0, y), vec2(34.0, 34.0));
        if ui.interact(hit, Id::new("sure"), Sense::hover()).hovered() {
            self.tip = Some((hit, sure, String::new()));
        }
    }

    fn pause_button(&mut self, ui: &Ui, now: f64, r: Rect) {
        let res = ui.interact(r, Id::new("pause"), Sense::click());
        let ctx = ui.ctx();
        let h = ctx.animate_bool_with_time_and_easing(Id::new("pauseh"), res.hovered(), 0.25, ease);
        if res.clicked() {
            self.act(ctx, Key::P);
        }
        let t = ctx.animate_bool_with_time_and_easing(Id::new("pauset"), self.paused, 0.38, smooth);
        // A solid white block, the one filled shape on screen. Paused, it inverts.
        let fill = gray(245.0 * (1.0 - t) + 14.0 * t);
        ui.painter().rect_filled(r, 0.0, fill);
        if t > 0.0 {
            ui.painter().rect_stroke(r.shrink(1.0), 0.0, Stroke::new(1.5_f32, TEXT.gamma_multiply(t)), StrokeKind::Inside);
        }
        // Hover wipes a soft shade up from the bottom.
        let wipe = Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * h), r.max);
        ui.painter().rect_filled(wipe, 0.0, if self.paused { gray(40.0) } else { gray(205.0) });
        let press = if res.is_pointer_button_down_on() { 0.86 } else { 1.0 + 0.08 * h };
        // The icon dips while it changes shape.
        let dip = 1.0 - 0.25 * (t * std::f32::consts::PI).sin();
        pause_play(ui.painter(), r.center(), 25.0 * press * dip, t, gray(245.0 * t));
        if t > 0.0 && t < 1.0 {
            self.moving = true;
            let out = r.expand(26.0 * t);
            let p = ui.ctx().layer_painter(LayerId::new(Order::Foreground, Id::new("ring")));
            p.rect_stroke(out, 0.0, Stroke::new(1.5_f32, TEXT.gamma_multiply(0.7 * (1.0 - t))), StrokeKind::Inside);
        }
        if res.hovered() {
            self.tip = Some((r, if self.paused { "Resume" } else { "Pause" }.into(), "Space".into()));
        }
        let _ = now;
        res.on_hover_cursor(CursorIcon::PointingHand);
    }

    /// The name of a hovered icon, sliding out from its cell.
    fn tooltip(&mut self, ui: &Ui, now: f64, w: Rect) {
        let k = hash("tip");
        let Some((r, s, cap)) = self.tip.take() else {
            self.seen.remove(&k);
            return;
        };
        let p = ease(self.appear(now, k, 0.05, 0.28));
        let q = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::new("tips")));
        let g = label(&q, &s, 10.5, 2.0);
        let c = q.layout_no_wrap(cap.clone(), FontId::proportional(12.0), Color32::PLACEHOLDER);
        let cw = if cap.is_empty() { 0.0 } else { c.size().x + 24.0 };
        let size = vec2(g.size().x + cw + 26.0, 34.0);
        let up = r.center().y > w.center().y;
        let y = if up { r.top() - size.y - 10.0 + 8.0 * (1.0 - p) } else { r.bottom() + 10.0 - 8.0 * (1.0 - p) };
        let x = (r.center().x - size.x / 2.0).clamp(w.left() + 8.0, (w.right() - size.x - 8.0).max(w.left() + 8.0));
        let b = Rect::from_min_size(pos2(x, y), size);
        q.rect_filled(b, 0.0, Color32::BLACK.gamma_multiply(p));
        q.rect_stroke(b, 0.0, Stroke::new(1.0_f32, gray(74.0).gamma_multiply(p)), StrokeKind::Inside);
        let gx = b.left() + 13.0;
        let gw = g.size().x;
        q.galley(pos2(gx, b.center().y - g.size().y / 2.0), g, TEXT.gamma_multiply(p));
        if !cap.is_empty() {
            let kr = Rect::from_min_size(pos2(gx + gw + 10.0, b.center().y - 9.0), vec2(c.size().x + 12.0, 18.0));
            q.rect_stroke(kr, 0.0, Stroke::new(1.0_f32, gray(74.0).gamma_multiply(p)), StrokeKind::Inside);
            q.galley(kr.center() - c.size() / 2.0, c, SOFT.gamma_multiply(p));
        }
    }

    fn save_prompt(&mut self, ctx: &Context) {
        let Some(e) = self.editor.take() else { return };
        self.prompt = e.text;
        // The built-in prompt isn't stored, so a better one in a later version gets used.
        let own = (self.prompt != ollama::SYSTEM).then_some(self.prompt.as_str());
        let saved = self.store.set("prompt", own);
        self.say(ctx, if saved { "Prompt saved" } else { "Prompt changed until you quit" });
        self.send(Cmd::Prompt(self.prompt.clone()));
    }

    fn button(&self, ui: &Ui, id: &str, r: Rect, s: &str, solid: bool) -> bool {
        let res = ui.interact(r, Id::new(id), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let h = ui.ctx().animate_bool_with_time_and_easing(Id::new((id, "h")), res.hovered(), 0.18, ease);
        ui.painter().rect_filled(r, 0.0, if solid { gray(245.0 - 40.0 * h) } else { gray(8.0 + 30.0 * h) });
        ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0_f32, gray(74.0)), StrokeKind::Inside);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, s, FontId::proportional(13.0), if solid { Color32::BLACK } else { TEXT });
        res.clicked()
    }

    /// Popup for editing the system prompt.
    fn prompt_editor(&mut self, ctx: &Context, now: f64, w: Rect) {
        // Taken out while it is drawn, and put back unless something closed it.
        let Some(mut e) = self.editor.take() else { return };
        let p = ease(self.appear(now, hash("prompt"), 0.0, 0.3));
        let size = vec2((w.width() - 32.0).min(720.0), (w.height() - 32.0).min(540.0));
        let r = Rect::from_center_size(w.center() + vec2(0.0, 14.0 * (1.0 - p)), size);
        let (mut close, mut save) = (false, false);
        Area::new(Id::new("prompt-editor")).order(Order::Foreground).fixed_pos(w.min).show(ctx, |ui| {
            // Covers the window, so nothing behind it can be clicked. Clicks here don't close it,
            // because that could lose what was typed.
            ui.allocate_rect(w, Sense::click());
            ui.painter().rect_filled(w, 0.0, Color32::from_black_alpha((190.0 * p) as u8));
            ui.painter().rect_filled(r, 0.0, gray(8.0).gamma_multiply(p));
            self.heading(ui, now, hash("prompt"), 0.0, "System prompt", r.min + vec2(24.0, 21.0), p);
            let x = Rect::from_min_size(pos2(r.right() - 56.0, r.top()), Vec2::splat(56.0));
            close = self.cell(ui, now, "prompt-close", x, icons::CLOSE, "Cancel", "Esc", Key::Escape, true);

            let hint = "To fill each part of the window, keep names such as QUESTION: and ANSWER: at the start of a line. Leave this empty to send no system prompt.";
            let g = ui.painter().layout(hint.into(), FontId::proportional(12.5), Color32::PLACEHOLDER, r.width() - 48.0);
            let foot = r.bottom() - 62.0;
            let top = foot - g.size().y - 10.0;
            ui.painter().galley(pos2(r.left() + 24.0, top + 8.0), g, SOFT.gamma_multiply(p));

            let b = Rect::from_min_max(pos2(r.left() + 24.0, r.top() + 56.0), pos2(r.right() - 24.0, top));
            ui.painter().rect_filled(b, 0.0, Color32::BLACK);
            ui.painter().rect_stroke(b, 0.0, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
            let inner = b.shrink2(vec2(12.0, 8.0));
            let mut c = ui.new_child(UiBuilder::new().max_rect(inner).id_salt("prompt-text"));
            c.set_clip_rect(inner);
            ScrollArea::vertical().auto_shrink(false).show(&mut c, |ui| {
                let edit = TextEdit::multiline(&mut e.text).font(FontId::monospace(13.0)).text_color(TEXT).frame(false).margin(Margin::ZERO).desired_width(f32::INFINITY);
                let res = ui.add_sized(vec2(ui.available_width(), inner.height()), edit);
                if std::mem::take(&mut e.new) {
                    res.request_focus();
                }
            });

            let at = |right: f32, width: f32| Rect::from_min_size(pos2(r.right() - 24.0 - right - width, foot + 12.0), vec2(width, 34.0));
            save = self.button(ui, "prompt-save", at(0.0, 84.0), "Save", true);
            if self.button(ui, "prompt-default", at(94.0, 104.0), "Use default", false) {
                e.text = ollama::SYSTEM.into();
            }
            let d = Rect::from_min_size(pos2(r.left() + 24.0, foot + 12.0), vec2((r.width() - 48.0 - 208.0).min(176.0), 34.0));
            if !self.history.is_empty() && self.button(ui, "forget", d, if e.sure { "Click again to delete" } else { "Delete all answers" }, false) {
                if e.sure {
                    self.forget(ui.ctx());
                }
                e.sure = !e.sure;
            }
            ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0_f32, gray(74.0).gamma_multiply(p)), StrokeKind::Inside);
        });
        if !close {
            self.editor = Some(e);
        }
        if save {
            self.save_prompt(ctx);
        }
    }

    fn forget(&mut self, ctx: &Context) {
        self.send(Cmd::Forget);
        self.live = None;
        let gone = self.store.clear() || !self.store.works();
        (self.history, self.at) = (vec![], 0);
        if matches!(self.stage, Stage::Show) {
            self.stage = Stage::Waiting;
        }
        self.say(ctx, if gone { "Answers deleted" } else { "Could not delete the saved answers" });
    }

    fn open_models(&mut self, ctx: &Context, shown: bool) {
        self.seen.remove(&hash("models"));
        self.menu = Some(Menu { shown, rx: fetch(ctx), list: None, asked: ctx.input(|i| i.time), waiting: true, row: 0, jump: false });
    }

    /// Takes in the list from Ollama, and keeps it fresh while the picker is open.
    fn refresh_models(&mut self, ctx: &Context, now: f64) {
        let Some(m) = &mut self.menu else { return };
        if let Ok(mut got) = m.rx.try_recv() {
            m.waiting = false;
            if let Ok(v) = &mut got {
                // Usable ones first, so rows and numbers match.
                v.sort_by_key(|m| !m.usable);
                let have = v.iter().any(|x| x.usable && ollama::same(&x.name, &self.model));
                if !m.shown && have {
                    self.menu = None;
                    return;
                }
                m.shown = true;
                // Stay on the same model when the list changes.
                let keep = match &m.list {
                    Some(Ok(old)) => old.get(m.row).map(|o| o.name.clone()),
                    _ => None,
                };
                let keep = keep.unwrap_or(self.model.clone());
                m.row = v.iter().position(|x| x.usable && ollama::same(&x.name, &keep)).unwrap_or(0);
            } else if !m.shown {
                self.menu = None; // the first request will show the problem
                return;
            }
            m.list = Some(got);
        }
        if m.shown && !m.waiting && now - m.asked > 3.0 {
            (m.rx, m.asked, m.waiting) = (fetch(ctx), now, true);
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn pick_model(&mut self, ctx: &Context, name: String) {
        self.menu = None;
        self.say(ctx, format!("Model: {name}"));
        self.store.set("model", Some(&name));
        self.model = name;
        self.send(Cmd::Model(self.model.clone()));
    }

    /// Keys while the picker is open.
    fn menu_key(&mut self, ctx: &Context, k: Key) {
        let Some(m) = &mut self.menu else { return };
        let names: Vec<String> = match &m.list {
            Some(Ok(v)) => v.iter().filter(|x| x.usable).map(|x| x.name.clone()).collect(),
            _ => vec![],
        };
        match k {
            Key::Escape | Key::M => self.menu = None,
            Key::ArrowUp => (m.row, m.jump) = (m.row.saturating_sub(1), true),
            Key::ArrowDown => (m.row, m.jump) = ((m.row + 1).min(names.len().saturating_sub(1)), true),
            Key::Enter => {
                if let Some(n) = names.get(m.row) {
                    self.pick_model(ctx, n.clone());
                }
            }
            _ => {
                if let Some(n) = NUMS.iter().position(|n| *n == k).and_then(|i| names.get(i)) {
                    self.pick_model(ctx, n.clone());
                }
            }
        }
    }

    /// Popup with the models Ollama has.
    fn models(&mut self, ctx: &Context, now: f64, w: Rect) {
        let Some(m) = self.menu.as_mut().filter(|m| m.shown) else { return };
        let (list, row, jump) = (m.list.clone(), m.row, std::mem::take(&mut m.jump));
        let p = ease(self.appear(now, hash("models"), 0.0, 0.3));
        let (rows, hidden, note) = match list {
            None => (vec![], vec![], "Asking Ollama...".to_string()),
            Some(Err(e)) => (vec![], vec![], e),
            Some(Ok(v)) => {
                let (yes, no): (Vec<_>, Vec<_>) = v.into_iter().partition(|m| m.usable);
                let note = if yes.is_empty() { format!("Ollama has no model that can read pictures. Run this in a terminal, and it will show up here: ollama pull {}", ollama::DEFAULT) } else { String::new() };
                (yes, no, note)
            }
        };
        const ROW: f32 = 62.0;
        const HEAD: f32 = 56.0;
        let foot = if hidden.is_empty() { 0.0 } else { 42.0 };
        let tall = if rows.is_empty() { 110.0 } else { rows.len() as f32 * ROW };
        let size = vec2((w.width() - 32.0).min(560.0), (HEAD + tall + foot).min(w.height() - 32.0));
        let r = Rect::from_center_size(w.center() + vec2(0.0, 14.0 * (1.0 - p)), size);
        let (mut picked, mut aimed) = (None, None);
        Area::new(Id::new("models")).order(Order::Foreground).fixed_pos(w.min).show(ctx, |ui| {
            // Covers the window, so nothing behind it can be clicked.
            let back = ui.allocate_rect(w, Sense::click());
            ui.painter().rect_filled(w, 0.0, Color32::from_black_alpha((190.0 * p) as u8));
            ui.painter().rect_filled(r, 0.0, gray(8.0).gamma_multiply(p));
            let inner = Rect::from_min_max(pos2(r.left(), r.top() + HEAD), pos2(r.right(), r.bottom() - foot));
            self.heading(ui, now, hash("models"), 0.0, "Choose a model", r.min + vec2(24.0, 21.0), p);
            let x = Rect::from_min_size(pos2(r.right() - HEAD, r.top()), Vec2::splat(HEAD));
            self.cell(ui, now, "models-close", x, icons::CLOSE, "Close", "Esc", Key::Escape, true);
            let line = |ui: &Ui, s: String, size: f32, fam: FontFamily, width: f32| {
                let mut j = text::LayoutJob::simple_singleline(s, FontId::new(size, fam), Color32::PLACEHOLDER);
                j.wrap = text::TextWrapping::truncate_at_width(width);
                ui.fonts(|f| f.layout_job(j))
            };
            if !note.is_empty() {
                let g = ui.painter().layout(note, FontId::proportional(15.0), Color32::PLACEHOLDER, r.width() - 48.0);
                ui.painter().galley(inner.min + vec2(24.0, 18.0), g, SOFT.gamma_multiply(p));
            }
            let mut c = ui.new_child(UiBuilder::new().max_rect(inner).id_salt("model-rows"));
            c.set_clip_rect(inner);
            ScrollArea::vertical().auto_shrink(false).show(&mut c, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for (i, m) in rows.iter().enumerate() {
                    let (b, res) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                    let on = i == row;
                    if on && jump {
                        ui.scroll_to_rect(b, None);
                    }
                    let h = ui.ctx().animate_bool_with_time_and_easing(Id::new(("model", &m.name)), on, 0.18, ease);
                    let q = ui.painter();
                    q.rect_filled(b, 0.0, gray(8.0 + 22.0 * h).gamma_multiply(p));
                    q.hline(b.x_range(), b.top(), Stroke::new(1.0_f32, LINE.gamma_multiply(p)));
                    q.rect_filled(Rect::from_min_size(b.min, vec2(2.0, ROW * h)), 0.0, TEXT.gamma_multiply(p));
                    if i < NUMS.len() {
                        q.text(pos2(b.left() + 24.0, b.center().y), Align2::LEFT_CENTER, i + 1, FontId::new(13.0, display()), FAINT.gamma_multiply(p));
                    }
                    let current = ollama::same(&m.name, &self.model);
                    if current {
                        icon(q, icons::CHECK, pos2(b.right() - 32.0, b.center().y), 20.0, 1.0, TEXT.gamma_multiply(p));
                    }
                    let width = b.width() - 54.0 - 60.0;
                    q.galley(pos2(b.left() + 54.0, b.top() + 12.0), line(ui, m.name.clone(), 16.0, FontFamily::Proportional, width), TEXT.gamma_multiply(p));
                    q.galley(pos2(b.left() + 54.0, b.top() + 35.0), line(ui, about(m), 12.5, FontFamily::Proportional, width), SOFT.gamma_multiply(p));
                    if res.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                        aimed = Some(i);
                    }
                    if res.clicked() {
                        picked = Some(m.name.clone());
                    }
                    res.on_hover_cursor(CursorIcon::PointingHand);
                }
            });
            if !hidden.is_empty() {
                let names: Vec<_> = hidden.iter().map(|m| m.name.as_str()).collect();
                let f = Rect::from_min_max(pos2(r.left(), r.bottom() - foot), r.max);
                ui.painter().hline(f.x_range(), f.top(), Stroke::new(1.0_f32, LINE.gamma_multiply(p)));
                let g = line(ui, format!("Can't read pictures: {}", names.join(", ")), 12.5, FontFamily::Proportional, f.width() - 48.0);
                ui.painter().galley(pos2(f.left() + 24.0, f.center().y - g.size().y / 2.0), g, FAINT.gamma_multiply(p));
            }
            ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0_f32, gray(74.0).gamma_multiply(p)), StrokeKind::Inside);
            if back.clicked() && back.interact_pointer_pos().is_some_and(|c| !r.contains(c)) {
                self.menu = None;
            }
        });
        // The mouse and the keyboard move the same highlight.
        if let (Some(m), Some(i)) = (&mut self.menu, aimed) {
            m.row = i;
        }
        if let Some(n) = picked {
            self.pick_model(ctx, n);
        }
    }

    fn act(&mut self, ctx: &Context, k: Key) {
        match k {
            Key::Escape => self.menu = None,
            Key::Enter => self.send(Cmd::Now),
            Key::D => self.send(Cmd::Deep),
            Key::A => {
                self.send(Cmd::AddPage);
                self.say(ctx, "Page added. Scroll on and it will be read together.");
            }
            Key::X => {
                self.send(Cmd::ClearPages);
                self.say(ctx, "Pages cleared");
            }
            Key::C => {
                if let Some(a) = self.history.get(self.at).filter(|_| self.live.is_none() && matches!(self.stage, Stage::Show)) {
                    let l: String = a.letters.iter().map(|c| format!("{c} ")).collect();
                    ctx.copy_text(if a.code.is_empty() { format!("{l}{}", a.answer) } else { a.code.clone() });
                    self.copied = ctx.input(|i| i.time);
                    self.say(ctx, "Copied");
                }
            }
            Key::P | Key::Space => {
                self.paused = !self.paused;
                self.send(Cmd::Pause(self.paused));
                self.say(ctx, if self.paused { "Paused" } else { "Watching again" });
            }
            Key::S => {
                self.seen.remove(&hash("prompt"));
                self.editor = Some(Editor { text: self.prompt.clone(), new: true, sure: false });
            }
            Key::M => {
                self.open_models(ctx, true);
            }
            Key::T => {
                self.gap = (self.gap + 1) % GAPS.len();
                self.send(Cmd::Gap(Duration::from_secs(GAPS[self.gap].0)));
                self.store.set("pace", Some(&GAPS[self.gap].0.to_string()));
                self.say(ctx, format!("Pace: {}", GAPS[self.gap].1));
            }
            Key::W => self.send(Cmd::Share),
            Key::ArrowLeft | Key::ArrowRight if self.live.is_some() => {}
            Key::ArrowLeft if !self.history.is_empty() => {
                // From any other view, the first press shows the newest answer.
                if matches!(self.stage, Stage::Show) {
                    self.at = self.at.saturating_sub(1);
                }
                self.stage = Stage::Show;
            }
            Key::ArrowRight if !self.history.is_empty() => {
                self.at = (self.at + 1).min(self.history.len() - 1);
                self.stage = Stage::Show;
            }
            Key::F => {
                let f = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!f));
            }
            Key::Q => ctx.send_viewport_cmd(ViewportCommand::Close),
            _ => {}
        }
    }

    /// The window has no frame of its own, so its edges resize it.
    fn edges(&self, ctx: &Context, w: Rect) {
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) {
            return;
        }
        let Some(p) = ctx.pointer_hover_pos() else { return };
        let m = 6.0;
        let (l, r, t, b) = (p.x < w.left() + m, p.x > w.right() - m, p.y < w.top() + m, p.y > w.bottom() - m);
        use viewport::ResizeDirection as D;
        let (d, c) = match (l, r, t, b) {
            (true, _, true, _) => (D::NorthWest, CursorIcon::ResizeNorthWest),
            (_, true, true, _) => (D::NorthEast, CursorIcon::ResizeNorthEast),
            (true, _, _, true) => (D::SouthWest, CursorIcon::ResizeSouthWest),
            (_, true, _, true) => (D::SouthEast, CursorIcon::ResizeSouthEast),
            (true, ..) => (D::West, CursorIcon::ResizeWest),
            (_, true, ..) => (D::East, CursorIcon::ResizeEast),
            (_, _, true, _) => (D::North, CursorIcon::ResizeNorth),
            (.., true) => (D::South, CursorIcon::ResizeSouth),
            _ => return,
        };
        ctx.set_cursor_icon(c);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
}

fn highlight(s: &str, size: f32, a: f32) -> text::LayoutJob {
    const WORDS: &str = " and as async auto await bool break case catch char class const continue def do double elif else enum except extends false False final finally float fn for from func function if impl import in include int interface is lambda let long loop match mut namespace new None not null nullptr or pass private protected pub public raise return self Self SELECT FROM WHERE static string String struct super switch template this throw true True try type typedef unsigned use using var vector void where while with yield ";
    let mut j = text::LayoutJob::default();
    let mut put = |t: &str, c: Color32| {
        j.append(t, 0.0, TextFormat { font_id: FontId::monospace(size), color: c.gamma_multiply(a), line_height: Some(size * 1.36), ..Default::default() })
    };
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let st = i;
        let two = |k: char| c[i] == k && c.get(i + 1) == Some(&k);
        let col = if c[i] == '#' || two('/') {
            while i < c.len() && c[i] != '\n' { i += 1 }
            gray(84.0)
        } else if c[i] == '"' || c[i] == '\'' {
            i += 1;
            while i < c.len() && c[i] != c[st] && c[i] != '\n' { i += if c[i] == '\\' { 2 } else { 1 } }
            i = (i + 1).min(c.len());
            gray(178.0)
        } else if c[i].is_alphabetic() || c[i] == '_' {
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { i += 1 }
            let w: String = c[st..i].iter().collect();
            if WORDS.contains(&format!(" {w} ")) { gray(128.0) } else if c.get(i) == Some(&'(') { Color32::WHITE } else { gray(214.0) }
        } else if c[i].is_ascii_digit() {
            while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '.') { i += 1 }
            TEXT
        } else {
            i += 1;
            gray(140.0)
        };
        put(&c[st..i].iter().collect::<String>(), col);
    }
    j
}

impl eframe::App for App {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }

    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.receive();
        let now = ctx.input(|i| i.time);
        self.moving = false;
        self.refresh_models(ctx, now);
        let open = self.menu.as_ref().is_some_and(|m| m.shown);
        let editing = self.editor.is_some();
        if open {
            for e in ctx.input(|i| i.events.clone()) {
                if let egui::Event::Key { key, pressed: true, .. } = e {
                    self.menu_key(ctx, key);
                }
            }
        } else if self.editor.is_some() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.editor = None;
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
                self.save_prompt(ctx);
            }
        }
        let open = open || editing;
        for k in [Key::Enter, Key::D, Key::A, Key::X, Key::C, Key::P, Key::Space, Key::M, Key::S, Key::T, Key::W, Key::ArrowLeft, Key::ArrowRight, Key::F, Key::Q] {
            if !open && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key, pressed: true, repeat: false, .. } if *key == k))) {
                self.act(ctx, k);
            }
        }
        if !open && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            self.act(ctx, Key::C);
        }
        CentralPanel::default().frame(Frame::NONE.fill(Color32::BLACK)).show(ctx, |ui| {
            let w = ui.max_rect();
            let top = Rect::from_min_size(w.min, vec2(w.width(), TOP));
            let dock = Rect::from_min_max(pos2(w.left(), w.bottom() - DOCK), w.max);
            let body = Rect::from_min_max(top.left_bottom(), dock.right_top());

            // Light follows the pointer with a little lag.
            let ptr = ctx.pointer_hover_pos();
            let spot = ctx.animate_bool_with_time(Id::new("spot"), ptr.is_some_and(|p| body.contains(p)), 0.4);
            if let Some(p) = ptr {
                if self.mouse.x < -900.0 {
                    self.mouse = p;
                }
                let dt = ctx.input(|i| i.stable_dt).min(0.05);
                self.mouse = self.mouse.lerp(p, 1.0 - (-dt * 11.0).exp());
                self.moving |= spot > 0.0 && self.mouse.distance(p) > 0.5;
            }
            let on = ctx.animate_bool_with_time(Id::new("scan"), self.busy != Busy::No, 0.5);
            let y = body.top() + (body.height() + 200.0) * smooth((now / 1.9).fract() as f32);
            grid(ui.painter(), body, self.mouse, spot, (on > 0.0).then_some((y, on)));
            let coding = matches!(self.stage, Stage::Show) && self.live.as_ref().or(self.history.get(self.at)).is_some_and(|a| !a.code.is_empty());
            if !coding && !matches!(self.stage, Stage::Choose(_)) {
                self.ghost(ui, now, body);
            }
            if on > 0.0 && y < body.bottom() {
                let mut m = Mesh::default();
                for (x, a) in [(body.left(), 0.0), (body.center().x, 0.8 * on), (body.right(), 0.0)] {
                    m.colored_vertex(pos2(x, y - 0.8), TEXT.gamma_multiply(a));
                    m.colored_vertex(pos2(x, y + 0.8), TEXT.gamma_multiply(a));
                }
                for i in [0, 2] {
                    m.add_triangle(i, i + 1, i + 2);
                    m.add_triangle(i + 1, i + 2, i + 3);
                }
                ui.painter().add(m);
            }

            // The answer steps back when paused. It stays bright while the screen is read again.
            let fade = 1.0 - 0.45 * ctx.animate_bool_with_time(Id::new("rest"), self.paused, 0.4);
            match &self.stage {
                Stage::Picking => self.hero(ui, now, "Start", "Choose", "a screen", "Pick the monitor to watch in your desktop's share dialog.", body, fade),
                Stage::Choose(v) => {
                    let v = v.clone();
                    self.choose(ui, now, &v, body)
                }
                Stage::Waiting => self.hero(ui, now, "Live", "Looking", "closely", "The first answer will appear here.", body, 1.0),
                Stage::NoQuestion => self.hero(ui, now, "Live", "Nothing", "to answer", "No question on the shared screen. Still watching.", body, fade),
                Stage::Error(e) => {
                    let e = e.clone();
                    self.hero(ui, now, "Problem", "Hit a", "snag", &e, body, 1.0)
                }
                Stage::Show => {
                    if let Some(a) = self.live.clone().or_else(|| self.history.get(self.at).cloned()) {
                        self.answer(ui, now, &a, body, fade);
                    }
                }
            }
            self.top(ui, now, top);
            self.dock(ui, now, dock);
            if let Some((t, at)) = self.toast.clone() {
                let age = (now - at) as f32;
                if age > 1.9 {
                    self.toast = None;
                } else {
                    let a = ease(age * 3.5).min(((1.9 - age) * 4.0).clamp(0.0, 1.0));
                    let g = label(ui.painter(), &t, 11.0, 2.0);
                    let r = Rect::from_center_size(pos2(w.center().x, top.bottom() + 12.0 + 18.0 * a), g.size() + vec2(34.0, 20.0));
                    ui.painter().rect_filled(r, 0.0, TEXT.gamma_multiply(a));
                    ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::BLACK.gamma_multiply(a));
                    self.moving = true;
                }
            }
            self.prompt_editor(ctx, now, w);
            self.models(ctx, now, w);
            self.tooltip(ui, now, w);
            ui.painter().rect_stroke(w, 0.0, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
            if !cfg!(target_os = "macos") {
                self.edges(ctx, w); // macOS resizes the window itself
            }
        });
        // Draw at full rate only while something moves. Otherwise wake just to blink the dot.
        if self.moving || self.busy != Busy::No {
            ctx.request_repaint();
        } else if !self.paused {
            ctx.request_repaint_after(Duration::from_secs_f64(0.8 - now % 0.8 + 0.01));
        }
    }
}
