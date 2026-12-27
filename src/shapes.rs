//! Vector lettering that can be traced, filled and outlined, plus small drawing helpers.
use crate::icons::Icon;
use eframe::egui::*;
use lyon_tessellation::{math::point, path::Path, BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers};
use std::collections::HashMap;

pub struct Glyph {
    lines: Vec<Vec<Pos2>>, // closed outlines, in em units, y down, baseline at 0
    fill: VertexBuffers<Pos2, u32>,
    pub advance: f32,
    pub ink: Rect,
}

pub struct Lettering {
    face: ttf_parser::Face<'static>,
    cache: HashMap<char, std::rc::Rc<Glyph>>,
    pub cap: f32,
}

struct Pen {
    k: f32,
    at: Pos2,
    lines: Vec<Vec<Pos2>>,
}

impl Pen {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        pos2(x * self.k, -y * self.k)
    }
    fn curve(&mut self, f: impl Fn(f32) -> Pos2) {
        let l = self.lines.last_mut().unwrap();
        l.extend((1..=10).map(|i| f(i as f32 / 10.0)));
        self.at = f(1.0);
    }
}

impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = self.p(x, y);
        self.lines.push(vec![self.at]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.at = self.p(x, y);
        self.lines.last_mut().unwrap().push(self.at);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        let (s, c, e) = (self.at, self.p(a, b), self.p(x, y));
        self.curve(|t| s.lerp(c, t).lerp(c.lerp(e, t), t));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let (s, p, q, e) = (self.at, self.p(a, b), self.p(c, d), self.p(x, y));
        self.curve(|t| {
            let (u, v, w) = (s.lerp(p, t), p.lerp(q, t), q.lerp(e, t));
            u.lerp(v, t).lerp(v.lerp(w, t), t)
        });
    }
    fn close(&mut self) {}
}

impl Lettering {
    pub fn new(data: &'static [u8]) -> Self {
        let face = ttf_parser::Face::parse(data, 0).expect("built-in font");
        let mut l = Lettering { face, cache: HashMap::new(), cap: 0.7 };
        l.cap = -l.glyph('H').ink.top();
        l
    }

    pub fn glyph(&mut self, c: char) -> std::rc::Rc<Glyph> {
        if let Some(g) = self.cache.get(&c) {
            return g.clone();
        }
        let k = 1.0 / self.face.units_per_em() as f32;
        let id = self.face.glyph_index(c).unwrap_or_default();
        let mut pen = Pen { k, at: Pos2::ZERO, lines: vec![] };
        self.face.outline_glyph(id, &mut pen);
        let mut path = Path::builder();
        let mut ink = Rect::NOTHING;
        for l in &mut pen.lines {
            l.dedup_by(|a, b| a.distance(*b) < 1e-4);
            if l.len() > 1 && l[0].distance(l[l.len() - 1]) < 1e-4 {
                l.pop();
            }
            for (i, p) in l.iter().enumerate() {
                ink.extend_with(*p);
                if i == 0 { path.begin(point(p.x, p.y)); } else { path.line_to(point(p.x, p.y)); }
            }
            path.end(true);
        }
        let mut fill = VertexBuffers::new();
        let o = FillOptions::default().with_fill_rule(FillRule::NonZero).with_tolerance(0.0005);
        let _ = FillTessellator::new().tessellate_path(&path.build(), &o, &mut BuffersBuilder::new(&mut fill, |v: FillVertex| pos2(v.position().x, v.position().y)));
        let advance = self.face.glyph_hor_advance(id).unwrap_or(0) as f32 * k;
        let g = std::rc::Rc::new(Glyph { lines: pen.lines, fill, advance, ink });
        self.cache.insert(c, g.clone());
        g
    }

    pub fn width(&mut self, s: &str) -> f32 {
        s.chars().map(|c| self.glyph(c).advance).sum()
    }
}

impl Glyph {
    pub fn paint_fill(&self, p: &Painter, at: Pos2, size: f32, col: Color32) {
        let mut m = Mesh::default();
        for v in &self.fill.vertices {
            m.colored_vertex(at + v.to_vec2() * size, col);
        }
        m.indices = self.fill.indices.clone();
        p.add(m);
    }

    /// Draws the first `t` of each outline.
    pub fn paint_line(&self, p: &Painter, at: Pos2, size: f32, t: f32, w: f32, col: Color32) {
        for l in &self.lines {
            let pts: Vec<Pos2> = l.iter().map(|q| at + q.to_vec2() * size).collect();
            if t >= 1.0 {
                p.add(Shape::closed_line(pts, Stroke::new(w, col)));
            } else {
                let mut c = pts.clone();
                c.push(pts[0]);
                trace(p, &c, t, w, col);
            }
        }
    }
}

pub fn trace(p: &Painter, pts: &[Pos2], t: f32, w: f32, col: Color32) {
    if t <= 0.0 {
        return;
    }
    let total: f32 = pts.windows(2).map(|s| s[0].distance(s[1])).sum();
    let mut left = total * t.min(1.0);
    let mut out = vec![pts[0]];
    for s in pts.windows(2) {
        let d = s[0].distance(s[1]);
        if d >= left {
            out.push(s[0].lerp(s[1], (left / d.max(1e-6)).min(1.0)));
            break;
        }
        left -= d;
        out.push(s[1]);
    }
    p.add(Shape::line(out, Stroke::new(w, col)));
}

pub fn icon(p: &Painter, i: Icon, c: Pos2, size: f32, t: f32, col: Color32) {
    let w = (size / 13.0).max(1.4);
    for l in i {
        let pts: Vec<Pos2> = l.iter().map(|q| c + vec2(q.0, q.1) * size).collect();
        trace(p, &pts, t, w, col);
        for e in [pts[0], pts[pts.len() - 1]] {
            if t >= 1.0 {
                p.circle_filled(e, w * 0.5, col); // round ends
            }
        }
    }
}

/// Pause bars that fold into a play triangle as `t` goes from 0 to 1.
pub fn pause_play(p: &Painter, c: Pos2, s: f32, t: f32, col: Color32) {
    let bars = [
        [(-0.34, -0.42), (-0.10, -0.42), (-0.10, 0.42), (-0.34, 0.42)],
        [(0.10, -0.42), (0.34, -0.42), (0.34, 0.42), (0.10, 0.42)],
    ];
    let play = [
        [(-0.30, -0.46), (0.081, -0.225), (0.081, 0.225), (-0.30, 0.46)],
        [(0.08, -0.226), (0.44, -0.012), (0.44, 0.012), (0.08, 0.226)],
    ];
    for (a, b) in bars.iter().zip(play) {
        let pts = a.iter().zip(b).map(|(u, v)| c + s * vec2(u.0 + (v.0 - u.0) * t, u.1 + (v.1 - u.1) * t)).collect();
        p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
    }
}

pub fn ease(p: f32) -> f32 {
    1.0 - (1.0 - p.clamp(0.0, 1.0)).powi(4)
}

pub fn smooth(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

pub fn gray(v: f32) -> Color32 {
    Color32::from_gray(v.clamp(0.0, 255.0) as u8)
}

/// The site's line grid. Lines brighten near the pointer and behind the scan line.
pub fn grid(p: &Painter, r: Rect, mouse: Pos2, spot: f32, scan: Option<(f32, f32)>) {
    let mut m = Mesh::default();
    let shade = |q: Pos2| {
        let d = q.distance(mouse) / 170.0;
        let mut v = 17.0 + 62.0 * spot * (-d * d).exp();
        if let Some((y, a)) = scan {
            if q.y <= y {
                v += 70.0 * a * (1.0 - (y - q.y) / 200.0).max(0.0).powi(2);
            }
        }
        gray(v)
    };
    let mut seg = |a: Pos2, b: Pos2, n: Vec2| {
        let i = m.vertices.len() as u32;
        for (q, o) in [(a, Vec2::ZERO), (a, n), (b, Vec2::ZERO), (b, n)] {
            m.colored_vertex(q + o, shade(q));
        }
        m.add_triangle(i, i + 1, i + 2);
        m.add_triangle(i + 1, i + 2, i + 3);
    };
    let (step, part) = (60.0, 30.0);
    let mut x = r.left() + step;
    while x < r.right() {
        let mut y = r.top();
        while y < r.bottom() {
            seg(pos2(x, y), pos2(x, (y + part).min(r.bottom())), vec2(1.0, 0.0));
            y += part;
        }
        x += step;
    }
    let mut y = r.top() + step;
    while y < r.bottom() {
        let mut x = r.left();
        while x < r.right() {
            seg(pos2(x, y), pos2((x + part).min(r.right()), y), vec2(0.0, 1.0));
            x += part;
        }
        y += step;
    }
    p.add(m);
}
