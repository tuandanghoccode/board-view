use anyhow::{ensure, Result};
use geo::{BoundingRect, Contains, Intersects, LineString, Polygon};
use rstar::{
    primitives::{GeomWithData, Rectangle},
    RTree, RTreeObject,
};
use std::{
    collections::{BTreeMap, VecDeque},
    f64::consts::{PI, TAU},
};
pub type Pt = [f64; 2];
pub fn add(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn rot([x, y]: Pt, a: f64) -> Pt {
    let (s, c) = a.sin_cos();
    [x * c - y * s, x * s + y * c]
}
pub fn len([x, y]: Pt) -> f64 {
    x.hypot(y)
}
pub fn arc(c: Pt, a: Pt, b: Pt, positive: bool) -> Vec<Pt> {
    let start = sub(a, c);
    let end = sub(b, c);
    let mut d = (end[1].atan2(end[0]) - start[1].atan2(start[0])).rem_euclid(TAU);
    if !positive {
        d -= TAU
    } else if d < 1e-10 {
        d = TAU
    }
    let count = (d.abs() * (len(start) * 50.).sqrt())
        .ceil()
        .clamp(4., 1024.) as usize;
    (0..=count)
        .map(|i| {
            if i == count {
                b
            } else {
                add(c, rot(start, d * i as f64 / count as f64))
            }
        })
        .collect()
}
pub fn round_rect(pos: Pt, size: Pt, r: f64, angle: f64) -> Vec<Pt> {
    let [w, h] = [size[0].abs() / 2., size[1].abs() / 2.];
    let r = r.min(w).min(h).max(0.);
    let mut v = vec![];
    for (i, (x, y)) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)]
        .into_iter()
        .enumerate()
    {
        for j in 0..if r == 0. { 1 } else { 7 } {
            let a = PI / 2. * (i as f64 + j as f64 / 6.);
            v.push(add(
                pos,
                rot(
                    [x * (w - r) + r * a.cos(), y * (h - r) + r * a.sin()],
                    angle,
                ),
            ));
        }
    }
    v
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Kind {
    Pad,
    Via,
    Trace,
    Zone,
    Hole,
}
pub struct Item {
    pub kind: Kind,
    pub net: String,
    pub label: String,
    pub detail: String,
    pub pos: Pt,
    pub lo: usize,
    pub hi: usize,
    pub drill: f64,
    pub poly: Polygon,
    pub points: Vec<Pt>,
    pub triangles: Vec<u32>,
    pub width: f64,
    pub seg: Option<(Pt, Pt)>,
}
impl Item {
    pub fn new(kind: Kind, net: &str, lo: usize, points: Vec<Pt>) -> Self {
        let poly = Polygon::new(LineString::from(points.clone()), vec![]);
        let pos = poly
            .bounding_rect()
            .map(|r| r.center().into())
            .unwrap_or([0.; 2]);
        Self {
            kind,
            net: net.to_owned(),
            label: String::new(),
            detail: String::new(),
            pos,
            lo,
            hi: lo,
            drill: 0.,
            poly,
            points,
            triangles: vec![],
            width: 0.,
            seg: None,
        }
    }
    pub fn trace(n: &str, l: usize, a: Pt, b: Pt, w: f64) -> Self {
        let v = sub(b, a);
        let mut f = Self::new(
            Kind::Trace,
            n,
            l,
            round_rect(
                [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.],
                [len(v) + w, w],
                w / 2.,
                v[1].atan2(v[0]),
            ),
        );
        f.seg = Some((a, b));
        f.width = w;
        f
    }
    pub fn physical(&self) -> bool {
        matches!(self.kind, Kind::Pad | Kind::Via)
    }
    pub fn title(&self) -> &str {
        if !self.label.is_empty() {
            &self.label
        } else {
            match self.kind {
                Kind::Pad => "Pad",
                Kind::Via => "Via",
                Kind::Trace => "Đường đồng",
                Kind::Zone => "Vùng đồng",
                Kind::Hole => "Lỗ cơ khí",
            }
        }
    }
    pub fn hit(&self, p: Pt, slop: f64) -> bool {
        let pt = geo::Point::new(p[0], p[1]);
        if self.kind == Kind::Zone {
            return self.poly.contains(&pt);
        }
        if self.physical() && len(sub(p, self.pos)) < slop {
            return true;
        }
        if self.poly.contains(&pt) {
            return true;
        }
        if let Some((a, b)) = self.seg {
            let u = sub(b, a);
            let v = sub(p, a);
            let t = ((u[0] * v[0] + u[1] * v[1]) / len(u).powi(2).max(1e-10)).clamp(0., 1.);
            return len(sub(v, [u[0] * t, u[1] * t])) < slop + self.width / 2.;
        }
        false
    }
}
type Tree = RTree<GeomWithData<Rectangle<Pt>, usize>>;
#[derive(Default)]
pub struct Board {
    pub name: String,
    pub source: String,
    pub layers: Vec<String>,
    pub z: Vec<f64>,
    pub items: Vec<Item>,
    pub outline: Vec<Vec<Pt>>,
    pub nets: BTreeMap<String, Vec<usize>>,
    pub links: Vec<Vec<(usize, usize)>>,
    pub warnings: Vec<String>,
    pub bounds: [Pt; 2],
    pub trees: Vec<Tree>,
    pub components: Vec<usize>,
    pub digest: String,
}
pub fn bound(pts: impl IntoIterator<Item = Pt>) -> [Pt; 2] {
    let (mut a, mut b) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in pts {
        for i in 0..2 {
            a[i] = a[i].min(p[i]);
            b[i] = b[i].max(p[i]);
        }
    }
    [a, b]
}
impl Board {
    pub fn warn(&mut self, s: &str) {
        if self.warnings.len() < 24 && !self.warnings.iter().any(|w| w == s) {
            self.warnings.push(s.to_string())
        }
    }
    pub fn span(&self, f: &Item) -> String {
        if f.lo == f.hi {
            self.layers[f.lo].clone()
        } else {
            format!("{} ↔ {}", self.layers[f.lo], self.layers[f.hi])
        }
    }
    pub fn contact(&self, id: usize, l: usize) -> bool {
        self.links[id].iter().any(|&(_, a)| a == l)
    }
    pub fn route(&self, from: usize, to: usize) -> Vec<usize> {
        let mut q = VecDeque::from([from]);
        let mut prev = vec![usize::MAX; self.items.len()];
        prev[from] = from;
        while let Some(i) = q.pop_front() {
            if i == to {
                let mut out = vec![i];
                let mut p = i;
                while p != from {
                    p = prev[p];
                    out.push(p)
                }
                out.reverse();
                return out;
            }
            for &(j, _) in &self.links[i] {
                if prev[j] == usize::MAX {
                    prev[j] = i;
                    q.push_back(j)
                }
            }
        }
        vec![]
    }
    pub fn finish(&mut self) -> Result<()> {
        ensure!(
            !self.items.is_empty() && !self.layers.is_empty() && self.layers.len() <= 64,
            "Không có dữ liệu đồng đọc được"
        );
        if self.z.len() != self.layers.len() {
            self.z = (0..self.layers.len()).map(|i| i as f64).collect()
        }
        self.bounds = bound(self.outline.iter().flatten().copied());
        if self.outline.is_empty()
            || self.bounds[0][0] >= self.bounds[1][0]
            || self.bounds[0][1] >= self.bounds[1][1]
        {
            self.bounds = bound(self.items.iter().flat_map(|f| f.points.iter().copied()))
        }
        ensure!(
            self.bounds.iter().flatten().all(|x| x.is_finite()),
            "Biên bo không hợp lệ"
        );
        let mut via = 0;
        let mut arrays = vec![vec![]; self.layers.len()];
        let mut failed = false;
        for (id, f) in self.items.iter_mut().enumerate() {
            ensure!(
                f.lo <= f.hi && f.hi < arrays.len(),
                "Phạm vi lớp không hợp lệ"
            );
            if f.kind == Kind::Via {
                via += 1;
                f.label = format!("Via {via}")
            }
            if f.kind != Kind::Trace {
                let raw: Vec<_> = f.points.iter().flatten().copied().collect();
                f.triangles = earcutr::earcut(&raw, &[], 2)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|i| i as u32)
                    .collect();
                if f.triangles.is_empty() {
                    failed = true
                }
            }
            if f.kind == Kind::Hole {
                continue;
            }
            let [a, b] = bound(f.points.iter().copied());
            ensure!(
                a.into_iter().chain(b).all(|x| x.abs() < 1e7),
                "Giá trị tọa độ không hợp lệ"
            );
            for arr in &mut arrays[f.lo..=f.hi] {
                arr.push(GeomWithData::new(Rectangle::from_corners(a, b), id))
            }
        }
        if failed {
            self.warn("Một số hình đồng chỉ hiển thị viền")
        }
        self.trees = arrays.into_iter().map(RTree::bulk_load).collect();
        self.links = vec![vec![]; self.items.len()];
        for (l, tree) in self.trees.iter().enumerate() {
            for a in tree.iter() {
                let i = a.data;
                let f = &self.items[i];
                for b in tree.locate_in_envelope_intersecting(&a.envelope()) {
                    let j = b.data;
                    if i >= j {
                        continue;
                    }
                    let g = &self.items[j];
                    if !f.net.is_empty() && !g.net.is_empty() && f.net != g.net {
                        continue;
                    }
                    let (simple, other) = if f.points.len() > g.points.len() {
                        (g, f)
                    } else {
                        (f, g)
                    };
                    if (other.kind == Kind::Zone
                        && other.poly.contains(&geo::Point::from(simple.pos))
                        && simple.kind != Kind::Zone)
                        || simple.poly.intersects(&other.poly)
                    {
                        self.links[i].push((j, l));
                        self.links[j].push((i, l))
                    }
                }
            }
        }
        // Walk geometric islands first. Keep explicit CAD nets separate from inferred IDs.
        let mut seen = vec![false; self.items.len()];
        self.components = vec![usize::MAX; self.items.len()];
        let mut groups = 0;
        let mut conflict = false;
        for start in 0..seen.len() {
            if seen[start] || self.items[start].kind == Kind::Hole {
                continue;
            }
            let mut todo = vec![start];
            seen[start] = true;
            let mut island = vec![];
            let mut names = std::collections::BTreeSet::new();
            while let Some(i) = todo.pop() {
                island.push(i);
                let f = &self.items[i];
                if !f.net.is_empty() {
                    names.insert(f.net.clone());
                }
                for &(j, _) in &self.links[i] {
                    if !seen[j] {
                        todo.push(j);
                        seen[j] = true
                    }
                }
            }
            let name = if names.len() == 1 {
                names.pop_first().unwrap()
            } else {
                if names.len() > 1 {
                    conflict = true
                }
                groups += 1;
                format!("CU-{groups:04}")
            };
            for i in island {
                let f = &mut self.items[i];
                self.components[i] = start;
                if f.net.is_empty() {
                    f.net = name.clone()
                }
                self.nets.entry(f.net.clone()).or_default().push(i)
            }
        }
        if conflict {
            self.warn("Đồng thiếu nhãn chạm nhiều net. Đã tách kết nối chưa rõ.")
        }
        for (i, links) in self.links.iter_mut().enumerate() {
            links.retain(|(j, _)| self.items[*j].net == self.items[i].net)
        }
        if groups > 0 {
            self.warn("CU-xxxx là nhóm suy từ hình học, cần đối chiếu thực tế")
        }
        Ok(())
    }
}
