// X2/X3 copper subset. Reject geometry-changing directives we cannot represent.
use crate::model::*;
use anyhow::{bail, ensure, Context, Result};
use std::collections::{BTreeMap, HashMap};
#[derive(Clone, Copy, Default)]
struct Drill {
    d: f64,
    via: bool,
    plated: bool,
    from: usize,
    to: usize,
}
type XY = (i64, i64);
fn key(p: Pt) -> XY {
    (
        (p[0] * 10000.).round() as i64,
        (p[1] * 10000.).round() as i64,
    )
}
fn field(s: &str, k: char) -> Option<&str> {
    let r = s.split_once(k)?.1;
    Some(
        &r[..r
            .find(|c: char| !c.is_ascii_digit() && !matches!(c, '-' | '+' | '.'))
            .unwrap_or(r.len())],
    )
}
fn drills(name: &str, s: &str, last: usize, holes: &mut HashMap<XY, Drill>) -> Result<()> {
    let mut tools = HashMap::new();
    let mut tool = "";
    let mut unit = 1.;
    let mut p = [0.; 2];
    let mut spec = Drill {
        to: last,
        plated: name.contains("-pth"),
        ..Default::default()
    };
    for line in s.lines().map(str::trim) {
        if line.contains("TF.FileFunction,") {
            let a: Vec<_> = line.split(',').collect();
            spec.plated = a.get(1) == Some(&"Plated");
            if let (Some(l), Some(h)) = (
                a.get(2).and_then(|a| a.parse::<usize>().ok()),
                a.get(3).and_then(|a| a.parse::<usize>().ok()),
            ) {
                ensure!(
                    l > 0 && h >= l && h <= last + 1,
                    "Phạm vi khoan không khớp bộ lớp"
                );
                spec.from = l - 1;
                spec.to = h - 1
            }
        } else if line.contains("TA.AperFunction,") {
            spec.plated = line.contains(",Plated,");
            spec.via = line.contains("ViaDrill")
        } else if line.starts_with("INCH") || line == "M72" {
            unit = 25.4
        } else if line.starts_with("METRIC") || line == "M71" {
            unit = 1.
        } else if line.starts_with('T') {
            if let Some((t, d)) = line.split_once('C') {
                spec.d = d.split(['F', 'S']).next().unwrap().parse::<f64>()? * unit;
                tools.insert(t, spec);
            } else {
                tool = line
            }
        } else if line.starts_with(['X', 'Y']) {
            let start = line.split("G85").next().unwrap();
            for (i, k) in ['X', 'Y'].iter().enumerate() {
                if let Some(v) = field(start, *k) {
                    ensure!(v.contains('.'), "File khoan thiếu định dạng thập phân");
                    p[i] = v.parse::<f64>()? * unit * if i == 0 { 1. } else { -1. }
                }
            }
            let mut center = p;
            if let Some((_, end)) = line.split_once("G85") {
                for (i, k) in ['X', 'Y'].iter().enumerate() {
                    if let Some(v) = field(end, *k) {
                        p[i] = v.parse::<f64>()? * unit * if i == 0 { 1. } else { -1. };
                        center[i] = (center[i] + p[i]) / 2.
                    }
                }
            }
            if let Some(&d) = tools.get(tool) {
                holes.insert(key(center), d);
            }
        } else if line == "G91" || line.starts_with("G00") {
            bail!("Khoan tương đối hoặc phay chưa hỗ trợ")
        }
    }
    Ok(())
}
#[derive(Clone, Default)]
struct Aperture {
    size: Pt,
    r: f64,
    via: bool,
    angle: f64,
}
impl Aperture {
    fn read(s: &str, unit: f64, via: bool) -> Result<Self> {
        let (kind, args) = s.split_once(',').context("Thiếu khẩu độ")?;
        let args = args
            .split('X')
            .map(|s| s.parse::<f64>().map(|x| x * unit))
            .collect::<Result<Vec<_>, _>>()?;
        let mut a = Self {
            via,
            ..Default::default()
        };
        match kind {
            "C" if args.len() == 1 => {
                a.size = [args[0]; 2];
                a.r = args[0] / 2.
            }
            "R" | "O" if args.len() == 2 => {
                a.size = [args[0], args[1]];
                if kind == "O" {
                    a.r = args[0].min(args[1]) / 2.
                }
            }
            "RoundRect" if args.len() >= 9 => {
                a.r = args[0];
                let axis = [args[3] - args[1], args[2] - args[4]];
                let other = [args[5] - args[3], args[4] - args[6]];
                a.size = [len(axis) + 2. * a.r, len(other) + 2. * a.r];
                a.angle =
                    axis[1].atan2(axis[0]) - args.get(9).copied().unwrap_or(0.).to_radians() / unit;
            }
            _ => bail!("Khẩu độ chưa hỗ trợ: {kind}"),
        }
        Ok(a)
    }
}
struct Load {
    b: Board,
    holes: HashMap<XY, Drill>,
    flashes: HashMap<XY, usize>,
}
impl Load {
    fn draw(&mut self, s: &str, l: usize, edge: bool) -> Result<()> {
        let mut unit = 1.;
        let mut scale = 1e6;
        let mut spec = false;
        let mut shapes = HashMap::new();
        let mut shape = Aperture::default();
        let (mut net, mut label) = (String::new(), String::new());
        let mut via = false;
        let mut p = [0., 0.];
        let mut mode = 1;
        let mut region = false;
        let mut polygon = vec![];
        let mut cmd = 2;
        for part in s.split('*') {
            let s = part.trim_matches(|c: char| c == '%' || c.is_whitespace());
            let mut s = s.strip_prefix("G04 #@! ").unwrap_or(s);
            if s.is_empty() || s.starts_with("G04") {
                continue;
            }
            if let Some(f) = s.strip_prefix("FSLAX") {
                let d = f.as_bytes();
                ensure!(
                    d.len() == 5 && d[2] == b'Y' && d[..2] == d[3..] && d[1].is_ascii_digit(),
                    "Định dạng tọa độ không hỗ trợ"
                );
                scale = 10f64.powi((d[1] - b'0') as i32);
                spec = true;
            } else if s == "MOIN" {
                unit = 25.4
            } else if s == "MOMM" {
                unit = 1.
            } else if s.starts_with("TA.AperFunction,") {
                via = s.contains("ViaPad")
            } else if let Some(n) = s.strip_prefix("TO.N,") {
                net = if n == "N/C" || n.contains(',') {
                    String::new()
                } else {
                    n.to_string()
                }
            } else if let Some(p) = s.strip_prefix("TO.P,") {
                label = p.split(',').take(2).collect::<Vec<_>>().join(".")
            } else if s.starts_with("TD") {
                if s == "TD" || s == "TD.P" {
                    label.clear()
                }
                if s == "TD" || s == "TD.N" {
                    net.clear()
                }
                if s == "TD" || s == "TD.AperFunction" {
                    via = false
                }
            } else if let Some(a) = s.strip_prefix("ADD") {
                let id = a
                    .find(|c: char| !c.is_ascii_digit())
                    .context("Thiếu mã khẩu độ")?;
                shapes.insert(
                    a[..id].parse::<usize>()?,
                    Aperture::read(&a[id..], unit, via)?,
                );
            } else if s == "G36" {
                region = true;
                polygon.clear()
            } else if s == "G37" {
                ensure!(region && polygon.len() >= 3, "Vùng Gerber lỗi");
                region = false;
                self.b
                    .items
                    .push(Item::new(Kind::Zone, &net, l, std::mem::take(&mut polygon)))
            } else if s.starts_with("LPC")
                || s.starts_with("SR")
                || s.starts_with("AB")
                || s.starts_with("LR")
                || s.starts_with("LM")
                || s.starts_with("LS")
                || s.starts_with("IPNEG")
                || s.starts_with("TF.FilePolarity,Negative")
                || s.starts_with("G74")
                || s.starts_with("G91")
                || s.starts_with("FS")
            {
                bail!("Lệnh chưa hỗ trợ: {s}")
            } else {
                for (k, i) in [("G01", 1), ("G02", 2), ("G03", 3)] {
                    if let Some(rest) = s.strip_prefix(k) {
                        mode = i;
                        s = rest;
                        break;
                    }
                }
                if s.starts_with("G54") {
                    s = &s[3..]
                }
                if !s.starts_with(['X', 'Y', 'D', 'I', 'J']) {
                    continue;
                }
                let newcmd = field(s, 'D').map(|v| v.parse::<usize>()).transpose()?;
                if let Some(d) = newcmd {
                    if d >= 10 {
                        shape = shapes.get(&d).context("Khẩu độ không tồn tại")?.clone();
                        continue;
                    }
                    cmd = d
                }
                ensure!(spec, "Thiếu định dạng tọa độ Gerber");
                let val = |k: char, def: f64| -> Result<f64> {
                    Ok(if let Some(v) = field(s, k) {
                        v.parse::<f64>()? * unit / scale
                            * if matches!(k, 'Y' | 'J') { -1. } else { 1. }
                    } else {
                        def
                    })
                };
                let q = [val('X', p[0])?, val('Y', p[1])?];
                match cmd {
                    1 => {
                        let points = if mode == 1 {
                            vec![p, q]
                        } else {
                            arc(add(p, [val('I', 0.)?, val('J', 0.)?]), p, q, mode == 2)
                        };
                        if region {
                            polygon.extend_from_slice(&points[1..])
                        } else if edge {
                            self.b.outline.push(points)
                        } else {
                            ensure!(
                                shape.size[0] > 0.
                                    && shape.size[0] == shape.size[1]
                                    && shape.r > 0.,
                                "Track không tròn chưa hỗ trợ"
                            );
                            for v in points.windows(2) {
                                self.b
                                    .items
                                    .push(Item::trace(&net, l, v[0], v[1], shape.size[0]))
                            }
                        }
                    }
                    2 if region => {
                        ensure!(polygon.is_empty(), "Vùng đa biên chưa hỗ trợ");
                        polygon.push(q)
                    }
                    3 if !edge => {
                        // KiCad exports drill centers rounded to 0.001 mm, copper to 0.000001 mm.
                        let k = key(q);
                        let matched = if self.holes.contains_key(&k) {
                            k
                        } else {
                            let mut candidates = (-5..=5)
                                .flat_map(|x| (-5..=5).map(move |y| (k.0 + x, k.1 + y)))
                                .filter(|xy| self.holes.contains_key(xy));
                            let candidate = candidates.next();
                            ensure!(candidates.next().is_none(), "Nhiều lỗ trùng sai số khoan");
                            candidate.unwrap_or(k)
                        };
                        // A via-in-pad has two distinct flashes at the same center. Only the
                        // via flash owns the plated barrel. Keep every named SMD land.
                        let hole = self.holes.get(&matched).copied().filter(|d| {
                            d.plated
                                && l >= d.from
                                && l <= d.to
                                && (!d.via || shape.via || label.is_empty())
                        });
                        let isvia = shape.via || hole.is_some_and(|h| h.via);
                        let mut f = Item::new(
                            if isvia { Kind::Via } else { Kind::Pad },
                            &net,
                            l,
                            round_rect(q, shape.size, shape.r, shape.angle),
                        );
                        f.width = shape.size[0].min(shape.size[1]);
                        f.label = label.clone();
                        if let Some(h) = hole {
                            f.drill = h.d;
                            f.lo = h.from;
                            f.hi = h.to;
                            if let Some(&i) = self.flashes.get(&matched) {
                                let prev = &mut self.b.items[i];
                                ensure!(
                                    prev.net.is_empty() || net.is_empty() || net == prev.net,
                                    "Lỗ mạ có nhiều net mâu thuẫn"
                                );
                                if prev.net.is_empty() {
                                    prev.net = net.clone()
                                }
                                if prev.label.is_empty() {
                                    prev.label = f.label
                                }
                                p = q;
                                continue;
                            }
                            self.flashes.insert(matched, self.b.items.len());
                        } else if isvia {
                            self.b.warn("Via thiếu xác nhận lỗ mạ. Giữ riêng từng lớp.")
                        }
                        self.b.items.push(f)
                    }
                    _ => (),
                }
                p = q
            }
        }
        ensure!(!region && s.contains("M02"), "Gerber bị cắt");
        Ok(())
    }
}
pub fn parse(files: &[(String, String)]) -> Result<Board> {
    let mut layers = BTreeMap::new();
    let mut outline = None;
    let mut jobs = vec![];
    for (name, s) in files {
        let filefunc = s
            .lines()
            .take(80)
            .find_map(|v| v.split_once("TF.FileFunction,").map(|(_, s)| s));
        let id = if let Some(c) = filefunc.and_then(|f| f.strip_prefix("Copper,L")) {
            Some(c.split(',').next().unwrap().parse::<usize>()?)
        } else if filefunc.is_some_and(|s| s.starts_with("Profile"))
            || name.ends_with(".gko")
            || name.ends_with(".gm1")
            || name.ends_with("edge_cuts.gbr")
        {
            outline = Some(s);
            None
        } else if name.ends_with(".gtl") || name.ends_with("f_cu.gbr") {
            Some(1)
        } else if name.ends_with(".gbl") || name.ends_with("b_cu.gbr") {
            Some(999)
        } else if name.ends_with(".gbrjob") {
            jobs.push(s);
            None
        } else {
            name.rsplit_once(".g")
                .and_then(|(_, e)| e.parse::<usize>().ok())
                .or_else(|| {
                    name.rsplit_once("in")
                        .and_then(|(_, s)| s.strip_suffix("_cu.gbr"))
                        .and_then(|s| s.parse::<usize>().ok())
                })
                .map(|x| x.saturating_add(1))
        };
        if let Some(id) = id {
            ensure!(
                layers.insert(id, (name, s)).is_none(),
                "Trùng lớp đồng. Chọn thư mục của một bo duy nhất."
            )
        }
    }
    ensure!(
        !layers.is_empty() && layers.len() <= 64,
        "Không nhận diện được lớp đồng trong bộ Gerber"
    );
    let last = layers.len() - 1;
    let mut b = Board {
        source: "Gerber".into(),
        ..Default::default()
    };
    for (l, &id) in layers.keys().enumerate() {
        ensure!(
            id == l + 1 || id == 999 || last == 0,
            "Bộ Gerber thiếu lớp trong"
        );
        b.layers.push(if id == 1 {
            "F.Cu".into()
        } else if l == last {
            "B.Cu".into()
        } else {
            format!("In{l}.Cu")
        })
    }
    if let [job] = jobs.as_slice() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(job) {
            let mut z = 0.;
            for a in v["MaterialStackup"].as_array().into_iter().flatten() {
                let h = a["Thickness"].as_f64().unwrap_or(0.);
                if a["Type"] == "Copper" {
                    b.z.push(z + h / 2.)
                }
                z += h
            }
        }
    }
    let mut holes = HashMap::new();
    for (name, s) in files {
        if name.ends_with(".drl") || name.ends_with(".xln") || s.starts_with("M48") {
            drills(name, s, last, &mut holes).with_context(|| name.clone())?
        }
    }
    if holes.is_empty() {
        b.warn("Thiếu khoan. Không suy nối giữa các lớp.")
    }
    let mut load = Load {
        b,
        holes,
        flashes: HashMap::new(),
    };
    for (l, (file, s)) in layers.values().enumerate() {
        load.draw(s, l, false).with_context(|| (*file).clone())?
    }
    if let Some(s) = outline {
        if load.draw(s, 0, true).is_err() {
            load.b.outline.clear();
            load.b.warn("Chưa đọc được biên bo")
        }
    }
    for (&(x, y), d) in &load.holes {
        if !d.plated || !load.flashes.contains_key(&(x, y)) {
            if d.plated {
                load.b
                    .warn("Lỗ mạ không trùng flash. Chưa xác minh kết nối.")
            }
            let mut f = Item::new(
                Kind::Hole,
                "",
                0,
                round_rect([x as f64 / 1e4, y as f64 / 1e4], [d.d; 2], d.d / 2., 0.),
            );
            f.hi = last;
            f.drill = d.d;
            load.b.items.push(f)
        }
    }
    Ok(load.b)
}
