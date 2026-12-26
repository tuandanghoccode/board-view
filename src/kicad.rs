use crate::model::*;
use anyhow::{bail, ensure, Context, Result};
use std::{collections::HashMap, path::Path, process::Command};
#[derive(Default)]
struct Node {
    args: Vec<String>,
    children: Vec<Node>,
}
impl Node {
    fn at(&self, i: usize) -> &str {
        self.args.get(i).map(String::as_str).unwrap_or("")
    }
    fn tag(&self) -> &str {
        self.at(0)
    }
    fn num(&self, i: usize) -> f64 {
        self.at(i).parse().unwrap_or(0.)
    }
    fn xy(&self) -> Pt {
        [self.num(1), self.num(2)]
    }
    fn get(&self, k: &str) -> &Node {
        static EMPTY: Node = Node {
            args: vec![],
            children: vec![],
        };
        self.children
            .iter()
            .find(|n| n.tag() == k)
            .unwrap_or(&EMPTY)
    }
    fn many<'a>(&'a self, k: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |n| n.tag() == k)
    }
    fn points(&self) -> Vec<Pt> {
        self.get("pts").many("xy").map(Node::xy).collect()
    }
    fn prop(&self, k: &str) -> &str {
        self.many("property")
            .chain(self.many("fp_text"))
            .find(|a| a.at(1).eq_ignore_ascii_case(k))
            .map(|a| a.at(2))
            .unwrap_or("")
    }
}
fn parse(s: &str) -> Result<Node> {
    let mut stack = vec![Node::default()];
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '(' => {
                ensure!(stack.len() < 128, "Cấu trúc quá sâu");
                stack.push(Node::default())
            }
            ')' => {
                ensure!(stack.len() > 1, "Dư dấu )");
                let a = stack.pop().unwrap();
                stack.last_mut().unwrap().children.push(a)
            }
            ';' => {
                for x in it.by_ref() {
                    if x == '\n' {
                        break;
                    }
                }
            }
            c if c.is_whitespace() => (),
            _ => {
                let mut text = String::new();
                if c == '"' {
                    loop {
                        match it.next() {
                            Some('"') => break,
                            Some('\\') => text.push(it.next().context("Chuỗi bị cắt")?),
                            Some(x) => text.push(x),
                            None => bail!("Thiếu dấu nháy"),
                        }
                    }
                } else {
                    text.push(c);
                    while let Some(x) = it.next_if(|x| !x.is_whitespace() && *x != '(' && *x != ')')
                    {
                        text.push(x)
                    }
                }
                stack.last_mut().unwrap().args.push(text)
            }
        }
    }
    ensure!(
        stack.len() == 1 && stack[0].children.len() == 1,
        "File KiCad không hoàn chỉnh"
    );
    Ok(stack.pop().unwrap().children.pop().unwrap())
}
fn curve(n: &Node) -> Vec<Pt> {
    let a = n.get("start").xy();
    let b = n.get("end").xy();
    let u = sub(n.get("mid").xy(), a);
    let v = sub(b, a);
    let det = 2. * (u[0] * v[1] - u[1] * v[0]);
    if det.abs() < 1e-12 {
        return vec![a, b];
    }
    let h = len(u).powi(2);
    let k = len(v).powi(2);
    let c = add(
        a,
        [(v[1] * h - u[1] * k) / det, (u[0] * k - v[0] * h) / det],
    );
    arc(c, a, b, det > 0.)
}
pub fn pcb(s: &str) -> Result<Board> {
    let root = parse(s)?;
    ensure!(root.tag() == "kicad_pcb", "Không phải PCB KiCad");
    let mut b = Board {
        source: "KiCad".into(),
        ..Default::default()
    };
    b.layers = root
        .get("layers")
        .children
        .iter()
        .filter(|n| {
            n.at(1).ends_with(".Cu") || matches!(n.at(2), "signal" | "power" | "mixed" | "jumper")
        })
        .map(|n| n.at(1).to_string())
        .collect();
    ensure!(!b.layers.is_empty(), "Không có lớp đồng");
    let layers = b.layers.clone();
    let last = layers.len() - 1;
    let layer = |k: &str| layers.iter().position(|l| l == k);
    let mut z = 0.;
    for l in root.get("setup").get("stackup").many("layer") {
        let t = l.get("thickness").num(1);
        if layer(l.at(1)).is_some() {
            b.z.push(z + t / 2.)
        }
        z += t
    }
    let nums: HashMap<_, _> = root.many("net").map(|n| (n.at(1), n.at(2))).collect();
    let net = |n: &Node| {
        let v = n.get("net");
        let k = v.at(1);
        if k == "0" && v.at(2).is_empty() {
            String::new()
        } else if !v.at(2).is_empty() {
            v.at(2).to_owned()
        } else {
            nums.get(k).copied().unwrap_or(k).to_owned()
        }
    };
    for n in &root.children {
        let l = layer(n.get("layer").at(1));
        match n.tag() {
            "segment" | "arc" => {
                let Some(l) = l else {
                    b.warn("Không xác định lớp track");
                    continue;
                };
                let pts = if n.tag() == "arc" {
                    curve(n)
                } else {
                    vec![n.get("start").xy(), n.get("end").xy()]
                };
                for p in pts.windows(2) {
                    b.items
                        .push(Item::trace(&net(n), l, p[0], p[1], n.get("width").num(1)))
                }
            }
            "via" => {
                let v = n.get("layers");
                let (Some(i), Some(j)) = (layer(v.at(1)), layer(v.at(2))) else {
                    b.warn("Bỏ qua via thiếu phạm vi lớp");
                    continue;
                };
                let d = n.get("size").num(1);
                let mut f = Item::new(
                    Kind::Via,
                    &net(n),
                    i.min(j),
                    round_rect(n.get("at").xy(), [d; 2], d / 2., 0.),
                );
                f.hi = i.max(j);
                f.width = d;
                f.drill = n.get("drill").num(1);
                b.items.push(f)
            }
            "footprint" | "module" => {
                let anchor = n.get("at");
                let r = n.prop("Reference");
                let value = n.prop("Value");
                for p in n.many("pad") {
                    let ls = p.get("layers");
                    let through = ls
                        .args
                        .iter()
                        .any(|k| matches!(k.as_str(), "*.Cu" | "F&B.Cu"));
                    let hole = p.at(2) == "np_thru_hole";
                    let Some(lo) = (if through || hole {
                        Some(0)
                    } else {
                        ls.args.iter().find_map(|k| layer(k))
                    }) else {
                        continue;
                    };
                    let at = p.get("at");
                    let pos = add(anchor.xy(), rot(at.xy(), -anchor.num(3).to_radians()));
                    let size = p.get("size").xy();
                    let min = size[0].min(size[1]);
                    let rad = match p.at(3) {
                        "circle" | "oval" => min / 2.,
                        "roundrect" => min * p.get("roundrect_rratio").num(1),
                        "rect" => 0.,
                        _ => {
                            b.warn("Pad đặc biệt chỉ hiển thị phần cơ sở");
                            0.
                        }
                    };
                    let mut f = Item::new(
                        if hole { Kind::Hole } else { Kind::Pad },
                        &net(p),
                        lo,
                        round_rect(pos, size, rad, -at.num(3).to_radians()),
                    );
                    if through || hole {
                        f.hi = last
                    }
                    f.drill = p
                        .get("drill")
                        .args
                        .iter()
                        .skip(1)
                        .find_map(|s| s.parse().ok())
                        .unwrap_or(0.);
                    f.label = format!("{}.{}", r, p.at(1));
                    f.detail = format!("{}  {}", p.get("pinfunction").at(1), value)
                        .trim()
                        .into();
                    f.width = min;
                    b.items.push(f)
                }
            }
            "zone" => {
                if n.get("filled_polygon").tag().is_empty() && n.get("keepout").tag().is_empty() {
                    b.warn("Có zone chưa đổ đồng. Hãy refill trong KiCad.")
                }
                for part in n.many("filled_polygon") {
                    if let Some(id) = layer(part.get("layer").at(1)).or(l) {
                        let pts = part.points();
                        if pts.len() >= 3 {
                            b.items.push(Item::new(Kind::Zone, &net(n), id, pts))
                        }
                    }
                }
            }
            k if k.starts_with("gr_") && n.get("layer").at(1) == "Edge.Cuts" => {
                let a = n.get("start").xy();
                let d = n.get("end").xy();
                let v = match k {
                    "gr_arc" => curve(n),
                    "gr_rect" => vec![a, [a[0], d[1]], d, [d[0], a[1]], a],
                    "gr_line" => vec![a, d],
                    "gr_circle" => arc(n.get("center").xy(), d, d, true),
                    "gr_poly" => n.points(),
                    _ => vec![],
                };
                if v.len() > 1 {
                    b.outline.push(v)
                }
            }
            _ => (),
        }
    }
    Ok(b)
}
pub fn supplement(b: &mut Board, path: &Path) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let out = tmp.path().join("pins.xml");
    let result = Command::new("kicad-cli")
        .args(["sch", "export", "netlist", "--format", "kicadxml", "-o"])
        .arg(&out)
        .arg(path)
        .output()?;
    ensure!(result.status.success(), "Không xuất được netlist");
    let xml = std::fs::read_to_string(out)?;
    let doc = roxmltree::Document::parse(&xml)?;
    let mut map = HashMap::new();
    for net in doc.descendants().filter(|n| n.has_tag_name("net")) {
        for p in net.children().filter(|n| n.has_tag_name("node")) {
            let key = format!(
                "{}.{}",
                p.attribute("ref").unwrap_or(""),
                p.attribute("pin").unwrap_or("")
            );
            map.insert(
                key,
                (
                    net.attribute("name").unwrap_or(""),
                    p.attribute("pinfunction").unwrap_or(""),
                ),
            );
        }
    }
    let mut mismatch = 0;
    for i in b.items.iter_mut().filter(|i| i.kind == Kind::Pad) {
        if let Some(&(net, pin)) = map.get(&i.label) {
            if net == i.net && !pin.is_empty() && !i.detail.contains(pin) {
                i.detail = format!("{}  {}", pin, i.detail)
            } else if net != i.net {
                mismatch += 1
            }
        }
    }
    if mismatch > 0 {
        b.warn(&format!(
            "{mismatch} pad khác net schematic, giữ dữ liệu PCB"
        ))
    }
    Ok(())
}
