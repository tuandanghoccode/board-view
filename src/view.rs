use crate::model::*;
use eframe::egui::{Color32 as C, *};
use std::collections::HashSet;
pub const TEAL: C = C::from_rgb(75, 239, 203);
pub const GOLD: C = C::from_rgb(255, 201, 104);
pub const INK: C = C::from_rgb(10, 19, 29);
pub const MUTED: C = C::from_rgb(157, 181, 202);
pub fn color(i: usize, last: usize) -> C {
    if i == 0 {
        TEAL
    } else if i == last {
        C::from_rgb(255, 143, 104)
    } else {
        [
            C::from_rgb(111, 177, 255),
            C::from_rgb(190, 151, 255),
            C::from_rgb(243, 191, 113),
            C::from_rgb(216, 123, 179),
        ][(i - 1) % 4]
    }
}
#[derive(Clone)]
struct Camera {
    angle: f32,
    tilt: f32,
    zoom: f32,
    pan: Vec2,
    focus: Option<[Pt; 2]>,
}
impl Camera {
    fn new(explode: bool) -> Self {
        Self {
            angle: if explode { 0.52 } else { 0. },
            tilt: if explode {
                0.34
            } else {
                std::f32::consts::FRAC_PI_2
            },
            zoom: 1.,
            pan: Vec2::ZERO,
            focus: None,
        }
    }
}
pub struct View {
    cams: [Camera; 2],
    pub exploded: bool,
    pub flipped: bool,
    pub spread: f32,
    pub visible: Vec<bool>,
    pub solo: bool,
    pub zones: bool,
    pub labels: bool,
    pub move_mode: bool,
    pub id: Option<usize>,
    pub route: HashSet<usize>,
    pub history: Vec<usize>,
    pub cursor: Option<Pt>,
    pub front: usize,
}
impl View {
    pub fn new(n: usize) -> Self {
        Self {
            cams: [Camera::new(false), Camera::new(true)],
            exploded: false,
            flipped: false,
            spread: 12.,
            visible: vec![true; n],
            solo: false,
            zones: true,
            labels: true,
            move_mode: false,
            id: None,
            route: HashSet::new(),
            history: vec![],
            cursor: None,
            front: 0,
        }
    }
    fn cam(&self) -> &Camera {
        &self.cams[self.exploded as usize]
    }
    fn cam_mut(&mut self) -> &mut Camera {
        &mut self.cams[self.exploded as usize]
    }
    pub fn zoom(&self) -> f32 {
        self.cam().zoom
    }
    pub fn scale(&mut self, factor: f32, anchor: Vec2) {
        let c = self.cam_mut();
        let k = (c.zoom * factor).clamp(0.25, 90.) / c.zoom;
        c.zoom *= k;
        c.pan = anchor + (c.pan - anchor) * k
    }
    pub fn reset(&mut self) {
        let e = self.exploded;
        *self.cam_mut() = Camera::new(e);
        if !e {
            self.flipped = false;
            self.front = 0
        }
    }
    pub fn flip(&mut self) {
        self.flipped = !self.flipped;
        self.front = if self.flipped {
            self.visible.len().saturating_sub(1)
        } else {
            0
        };
        self.cam_mut().pan.x *= -1.;
        self.cam_mut().angle *= -1.
    }
    pub fn rotate(&mut self, dx: f32, dy: f32) {
        let e = self.exploded;
        let c = self.cam_mut();
        c.angle += dx;
        if e {
            c.tilt = (c.tilt + dy).clamp(-1.5707964, 1.5707964)
        }
    }
    pub fn angle(&mut self, side: bool) {
        let c = self.cam_mut();
        c.tilt = if side { 0.015 } else { 1.5707964 };
        c.angle = 0.;
        c.pan = Vec2::ZERO;
        c.zoom = 1.
    }
    pub fn select(&mut self, id: Option<usize>) {
        if self.id == id {
            return;
        }
        if let Some(i) = self.id {
            self.history.push(i)
        }
        self.id = id;
        self.route.clear();
        if id.is_none() {
            self.solo = false
        }
    }
    pub fn fit(&mut self, b: &Board, single: bool) {
        let Some(id) = self.id else {
            self.reset();
            return;
        };
        let f = &b.items[id];
        let mut rect = if single {
            [f.pos; 2]
        } else {
            bound(
                b.nets[&f.net]
                    .iter()
                    .flat_map(|&i| b.items[i].points.iter().copied()),
            )
        };
        let pad = if single { 3.5 } else { 2. };
        rect[0] = sub(rect[0], [pad; 2]);
        rect[1] = add(rect[1], [pad; 2]);
        let c = self.cam_mut();
        c.pan = Vec2::ZERO;
        c.zoom = 1.;
        c.focus = Some(rect);
    }
    pub fn toggle(&mut self, b: &Board) {
        self.exploded = !self.exploded;
        if self.exploded && self.id.is_some() {
            self.fit(b, false)
        }
    }
    pub fn canvas(&mut self, ui: &mut Ui, b: &Board) {
        let (r, res) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let paint = ui.painter_at(r);
        paint.rect_filled(r, 0., INK);
        self.cursor = None;
        if b.layers.is_empty() {
            return;
        }
        let pointer = res.hover_pos();
        let drag = res.drag_delta();
        if drag != Vec2::ZERO {
            if self.exploded
                && !self.move_mode
                && res.dragged_by(PointerButton::Primary)
                && !ui.input(|i| i.modifiers.shift)
            {
                self.rotate(drag.x * 0.009, drag.y * 0.008)
            } else {
                self.cam_mut().pan += drag
            }
        }
        if let Some(p) = pointer {
            let delta = ui.input(|i| i.smooth_scroll_delta.y);
            if delta != 0. {
                self.scale((delta * 0.005).exp(), p - r.center())
            }
            if let Some(t) = ui.input(|i| i.multi_touch()) {
                self.scale(t.zoom_delta, t.center_pos - r.center());
                self.cam_mut().pan += t.translation_delta
            }
        }
        let pr = Projection::new(self, b, r);
        let last = b.layers.len() - 1;
        let mut order: Vec<usize> = (0..=last).filter(|&i| self.visible[i]).collect();
        if self.exploded {
            if pr.sin > 0. {
                order.reverse()
            }
        } else {
            order.sort_by_key(|&i| std::cmp::Reverse(i.abs_diff(self.front)))
        }
        let selected = self.id.map(|i| b.items[i].net.as_str());
        let mut candidate = None;
        if let Some(pos) = pointer {
            let mut best = f64::MAX;
            for (z, &l) in order.iter().rev().enumerate() {
                let p = pr.inverse(pos, l);
                if self.exploded && !inside(p, pr.region(l)) {
                    continue;
                }
                if z == 0 {
                    self.cursor = Some(p)
                }
                let pad = 5. / pr.scale as f64;
                let env = rstar::AABB::from_corners(sub(p, [pad; 2]), add(p, [pad; 2]));
                for obj in b.trees[l].locate_in_envelope_intersecting(&env) {
                    let i = obj.data;
                    let f = &b.items[i];
                    if (!self.zones && f.kind == Kind::Zone)
                        || (self.solo && Some(f.net.as_str()) != selected)
                    {
                        continue;
                    }
                    if f.hit(p, pad) {
                        let cost = match f.kind {
                            Kind::Zone => 5000.,
                            Kind::Trace => 200.,
                            _ => len(sub(p, f.pos)).min(20.),
                        } + z as f64 * 30.;
                        if cost < best {
                            best = cost;
                            candidate = Some(i)
                        }
                    }
                }
            }
            if self.exploded {
                if let Some(sel) = selected {
                    for &i in &b.nets[sel] {
                        let f = &b.items[i];
                        if f.hi == f.lo {
                            continue;
                        }
                        let a = pr.at(f.pos, f.lo);
                        let d = pr.at(f.pos, f.hi);
                        if (a.x - pos.x).abs() < 6.
                            && (a.y.min(d.y)..=a.y.max(d.y)).contains(&pos.y)
                        {
                            candidate = Some(i)
                        }
                    }
                }
            }
            if res.clicked() || res.double_clicked() {
                self.select(candidate);
                if res.double_clicked() {
                    self.fit(b, true)
                }
            }
        }
        let selected = self.id.map(|i| b.items[i].net.as_str());
        let mut labels = vec![];
        let mut refs = std::collections::BTreeMap::<&str, (Pt, usize)>::new();
        if self.labels && !self.exploded && self.visible[self.front] && !self.solo {
            for f in &b.items {
                if f.kind != Kind::Pad || self.front < f.lo || self.front > f.hi {
                    continue;
                }
                if let Some((name, _)) = f.label.split_once('.') {
                    let e = refs.entry(name).or_default();
                    e.0 = add(e.0, f.pos);
                    e.1 += 1
                }
            }
        }
        for &l in &order {
            let tone = color(l, last);
            let top = l == self.front || self.exploded;
            let region = pr.region(l);
            if !self.solo {
                let corners = rect_pts(region).map(|p| pr.at(p, l));
                paint.add(Shape::convex_polygon(
                    corners.to_vec(),
                    tone.gamma_multiply(if self.exploded {
                        0.058
                    } else if top {
                        0.066
                    } else {
                        0.012
                    }),
                    Stroke::new(0.9_f32, tone.gamma_multiply(0.41)),
                ));
                if region == b.bounds {
                    for v in &b.outline {
                        paint.add(Shape::line(
                            v.iter().map(|&p| pr.at(p, l)).collect(),
                            Stroke::new(1.4_f32, tone.gamma_multiply(0.65)),
                        ));
                    }
                }
            }
            let mut mesh = Mesh::default();
            for pass in 0..3 {
                for (i, f) in b.items.iter().enumerate() {
                    if l < f.lo || l > f.hi || (!self.zones && f.kind == Kind::Zone) {
                        continue;
                    }
                    let active = selected == Some(f.net.as_str());
                    if self.solo && !active {
                        continue;
                    }
                    if (if f.kind == Kind::Zone {
                        0
                    } else if f.kind == Kind::Trace {
                        1
                    } else {
                        2
                    }) != pass
                    {
                        continue;
                    }
                    if self.exploded
                        && self.cam().focus.is_some()
                        && f.kind != Kind::Zone
                        && !inside(f.pos, region)
                    {
                        continue;
                    }
                    let focus = active && (self.route.is_empty() || self.route.contains(&i));
                    let contrast = if focus {
                        1.
                    } else if active {
                        0.52
                    } else if selected.is_some() {
                        0.235
                    } else {
                        0.62
                    };
                    let strength = contrast * if top || active { 1. } else { 0.37 };
                    let mut col = tone.gamma_multiply(strength);
                    if f.kind == Kind::Zone {
                        col = tone.gamma_multiply(strength * if active { 0.32 } else { 0.19 })
                    }
                    if f.kind == Kind::Pad && !active {
                        col = C::from_rgb(210, 218, 199).gamma_multiply(strength.max(if top {
                            0.38
                        } else {
                            0.1
                        }))
                    }
                    if f.kind == Kind::Via {
                        col = if active {
                            GOLD
                        } else {
                            C::from_rgb(160, 166, 143).gamma_multiply(strength.max(0.4))
                        }
                    }
                    if f.kind == Kind::Hole {
                        col = INK
                    }
                    if let Some((a, d)) = f.seg {
                        if !active {
                            paint.line_segment(
                                [pr.at(a, l), pr.at(d, l)],
                                Stroke::new((f.width as f32 * pr.scale).max(0.85), col),
                            );
                        }
                    } else {
                        if region != b.bounds && f.kind == Kind::Zone {
                            for ids in f.triangles.as_chunks::<3>().0 {
                                let tri = [
                                    f.points[ids[0] as usize],
                                    f.points[ids[1] as usize],
                                    f.points[ids[2] as usize],
                                ];
                                let [low, high] = bound(tri);
                                if low[0] > region[1][0]
                                    || high[0] < region[0][0]
                                    || low[1] > region[1][1]
                                    || high[1] < region[0][1]
                                {
                                    continue;
                                }
                                let clipped = clip(&tri, region);
                                let offset = mesh.vertices.len() as u32;
                                for &v in &clipped {
                                    mesh.colored_vertex(pr.at(v, l), col)
                                }
                                for k in 2..clipped.len() as u32 {
                                    mesh.indices.extend([offset, offset + k - 1, offset + k])
                                }
                            }
                            continue;
                        }
                        let base = mesh.vertices.len() as u32;
                        for &pt in &f.points {
                            mesh.colored_vertex(pr.at(pt, l), col)
                        }
                        mesh.indices.extend(f.triangles.iter().map(|t| t + base));
                        if f.triangles.is_empty() {
                            paint.add(Shape::closed_line(
                                f.points.iter().map(|&p| pr.at(p, l)).collect(),
                                Stroke::new(1.0_f32, col),
                            ));
                        }
                    }
                }
            }
            paint.add(Shape::mesh(mesh));
            for f in &b.items {
                if f.drill > 0.
                    && l >= f.lo
                    && l <= f.hi
                    && (!self.solo || selected == Some(f.net.as_str()))
                    && inside(f.pos, region)
                {
                    let pos = pr.at(f.pos, l);
                    paint.circle_filled(pos, (f.drill as f32 * pr.scale / 2.).max(1.1), INK);
                    if f.kind == Kind::Hole {
                        paint.circle_stroke(
                            pos,
                            f.drill as f32 * pr.scale / 2.,
                            Stroke::new(1.0_f32, MUTED),
                        );
                    }
                }
            }
        }
        let mut placed = vec![];
        for (name, (sum, cnt)) in refs {
            if name.is_empty() || cnt < 3 && pr.scale < 28. || selected.is_some() && pr.scale < 38.
            {
                continue;
            }
            let pt = pr.at([sum[0] / cnt as f64, sum[1] / cnt as f64], self.front);
            let area = Rect::from_center_size(pt, vec2(42., 19.));
            if r.contains_rect(area) && !placed.iter().any(|a| area.intersects(*a)) {
                paint.rect_filled(area, 4., C::from_black_alpha(130));
                paint.text(
                    pt,
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional(12.),
                    C::WHITE,
                );
                placed.push(area)
            }
        }
        if let Some(n) = selected {
            for &i in &b.nets[n] {
                let f = &b.items[i];
                if let Some((a, d)) = f.seg {
                    if self.visible[f.lo] {
                        let col = color(f.lo, last);
                        let size = (pr.scale * f.width as f32).max(3.3);
                        if !inside(f.pos, pr.region(f.lo)) {
                            continue;
                        }
                        let pts = [pr.at(a, f.lo), pr.at(d, f.lo)];
                        if self.route.is_empty() || self.route.contains(&i) {
                            paint.line_segment(
                                pts,
                                Stroke::new(size + 3., col.gamma_multiply(0.19)),
                            );
                            paint.line_segment(pts, Stroke::new(size, col));
                        }
                    }
                }
            }
            for &i in &b.nets[n] {
                let f = &b.items[i];
                if !f.physical() || !inside(f.pos, pr.region(f.lo)) {
                    continue;
                }
                if !self.route.is_empty() && !self.route.contains(&i) {
                    continue;
                }
                let chosen = self.id == Some(i);
                let visible = (f.lo..=f.hi).any(|l| self.visible[l]);
                if !visible {
                    continue;
                }
                if f.hi > f.lo && self.exploded {
                    let a = pr.at(f.pos, f.lo);
                    let d = pr.at(f.pos, f.hi);
                    let size = (pr.scale * f.drill as f32).clamp(2.2, 28.);
                    paint.line_segment(
                        [a, d],
                        Stroke::new(size + 2., if chosen { C::WHITE } else { INK }),
                    );
                    paint.line_segment([a, d], Stroke::new(size, GOLD));
                    for &l in &order {
                        if (f.lo..=f.hi).contains(&l) {
                            let pt = pr.at(f.pos, l);
                            let rad = (f.width as f32 * pr.scale / 2.).clamp(3., 18.);
                            paint.circle_filled(pt, rad + 1., INK);
                            paint.circle_stroke(
                                pt,
                                rad,
                                Stroke::new(
                                    if b.contact(i, l) { 3.0_f32 } else { 0.85_f32 },
                                    color(l, last),
                                ),
                            );
                            paint.circle_filled(pt, rad * 0.45, GOLD);
                        }
                    }
                }
                let l = (f.lo..=f.hi).find(|&l| self.visible[l]).unwrap_or(f.hi);
                let pos = pr.at(f.pos, l);
                if f.kind == Kind::Via && !self.exploded {
                    paint.circle_stroke(
                        pos,
                        (pr.scale * f.width as f32 * 0.43).max(3.),
                        Stroke::new(1.8_f32, GOLD),
                    );
                }
                if f.kind == Kind::Pad && f.lo == f.hi {
                    paint.add(Shape::convex_polygon(
                        f.points.iter().map(|&p| pr.at(p, l)).collect(),
                        color(l, last),
                        Stroke::new(0.8_f32, C::WHITE),
                    ));
                }
                if chosen {
                    paint.circle_stroke(pos, 11., Stroke::new(1.8_f32, C::WHITE));
                }
                if self.labels && (chosen || b.nets[n].len() < 60) {
                    let anchor = if f.kind == Kind::Via && self.exploded {
                        pos.lerp(pr.at(f.pos, f.hi), 0.5)
                    } else {
                        pos
                    };
                    labels.push((
                        anchor,
                        f.title(),
                        if f.kind == Kind::Via { GOLD } else { TEAL },
                        chosen,
                    ))
                }
            }
        }
        if self.exploded && !self.solo {
            for &l in &order {
                let p = pos2(r.left() + 36., pr.at(pr.center, l).y);
                badge(&paint, p, &b.layers[l], color(l, last));
            }
        }
        if let Some(i) = candidate {
            let f = &b.items[i];
            if let Some(p) = pointer {
                let text = format!("{}    {}    {}", f.title(), f.net, b.span(f));
                let loc = pos2(
                    (p.x + 85.).min(r.right() - 112.),
                    (p.y + 26.).min(r.bottom() - 14.),
                );
                badge(&paint, loc, &text, C::WHITE);
            }
        }
        let mut occupied = vec![];
        labels.sort_by_key(|a| !a.3);
        for (p, t, col, _) in labels {
            if !r.contains(p) {
                continue;
            }
            for offset in [
                vec2(42., -24.),
                vec2(-42., -24.),
                vec2(42., 24.),
                vec2(-42., 24.),
            ] {
                let loc = p + offset;
                let e = Rect::from_center_size(loc, vec2(t.len() as f32 * 8. + 19., 25.));
                if r.contains_rect(e) && !occupied.iter().any(|a| e.intersects(*a)) {
                    paint.line_segment([p, loc], Stroke::new(1.0_f32, col.gamma_multiply(0.68)));
                    badge(&paint, loc, t, col);
                    occupied.push(e);
                    break;
                }
            }
        }
        if order.is_empty() {
            badge(&paint, r.center(), "Đã ẩn mọi lớp", MUTED)
        }
    }
}
fn inside(p: Pt, [a, b]: [Pt; 2]) -> bool {
    p[0] >= a[0] && p[0] <= b[0] && p[1] >= a[1] && p[1] <= b[1]
}
fn rect_pts([a, b]: [Pt; 2]) -> [Pt; 4] {
    [a, [b[0], a[1]], b, [a[0], b[1]]]
}
fn badge(p: &Painter, pos: Pos2, text: &str, col: C) {
    let gal = p.layout_no_wrap(text.into(), FontId::proportional(13.), col);
    let rect = Rect::from_center_size(pos, gal.size());
    p.rect(
        rect.expand2(vec2(6., 3.)),
        5.,
        C::from_rgb(15, 32, 45),
        Stroke::new(1.0_f32, col.gamma_multiply(0.5)),
        StrokeKind::Outside,
    );
    p.galley(rect.min, gal, col)
}
struct Projection {
    center: Pt,
    origin: Pos2,
    scale: f32,
    x: Vec2,
    y: Vec2,
    offsets: Vec<f32>,
    sin: f32,
    region: [Pt; 2],
}
impl Projection {
    fn new(view: &View, b: &Board, r: Rect) -> Self {
        let cam = view.cam();
        let (sn, cs) = cam.angle.sin_cos();
        let (sin, cos) = cam.tilt.sin_cos();
        let flip = if view.flipped && !view.exploded {
            -1.
        } else {
            1.
        };
        let [a, d] = cam.focus.unwrap_or(b.bounds);
        let z: Vec<_> = if b.z.windows(2).all(|a| a[0] < a[1])
            && !b.z.iter().enumerate().all(|(i, &z)| z == i as f64)
        {
            b.z.clone()
        } else {
            (0..b.layers.len()).map(|i| i as f64 * 0.515).collect()
        };
        let gap = if view.exploded { view.spread * cos } else { 0. };
        let span = (z[z.len() - 1] - z[0]) as f32 * gap;
        let w = (d[0] - a[0]) as f32;
        let h = (d[1] - a[1]) as f32;
        let width = w * cs.abs() + h * sn.abs();
        let height = (h * cs.abs() + w * sn.abs()) * sin.abs() + span;
        let scale = (r.width() / width.max(1.)).min(r.height() / height.max(1.)) * 0.86 * cam.zoom;
        let center = [(d[0] + a[0]) / 2., (d[1] + a[1]) / 2.];
        let offsets = z
            .iter()
            .map(|h| ((h - z[0]) as f32 * gap - span / 2.) * scale)
            .collect();
        Self {
            center,
            origin: r.center() + cam.pan,
            scale,
            x: vec2(cs, sn * sin) * scale * flip,
            y: vec2(-sn, cs * sin) * scale,
            offsets,
            sin,
            region: if view.exploded {
                cam.focus.unwrap_or(b.bounds)
            } else {
                b.bounds
            },
        }
    }
    fn region(&self, _l: usize) -> [Pt; 2] {
        self.region
    }
    fn at(&self, p: Pt, l: usize) -> Pos2 {
        let [x, y] = sub(p, self.center);
        self.origin + self.x * x as f32 + self.y * y as f32 + vec2(0., self.offsets[l])
    }
    fn inverse(&self, p: Pos2, l: usize) -> Pt {
        let d = p - self.origin - vec2(0., self.offsets[l]);
        let det = self.x.x * self.y.y - self.x.y * self.y.x;
        if det.abs() < 1e-8 {
            return self.center;
        }
        add(
            self.center,
            [
                ((d.x * self.y.y - d.y * self.y.x) / det) as f64,
                ((d.y * self.x.x - d.x * self.x.y) / det) as f64,
            ],
        )
    }
}
// Clip each filled triangle in board coordinates, before projecting the layer.
fn clip(tri: &[Pt], region: [Pt; 2]) -> Vec<Pt> {
    let mut pts = tri.to_vec();
    for axis in 0..2 {
        for (k, side) in region.iter().enumerate() {
            let Some(mut prev) = pts.last().copied() else {
                return pts;
            };
            let mut result = Vec::with_capacity(7);
            let keep = |p: Pt| {
                if k == 0 {
                    p[axis] >= side[axis]
                } else {
                    p[axis] <= side[axis]
                }
            };
            for &p in &pts {
                if keep(prev) != keep(p) {
                    let t = (side[axis] - prev[axis]) / (p[axis] - prev[axis]);
                    result.push([
                        prev[0] + t * (p[0] - prev[0]),
                        prev[1] + t * (p[1] - prev[1]),
                    ])
                }
                if keep(p) {
                    result.push(p)
                }
                prev = p
            }
            pts = result;
        }
    }
    pts
}
