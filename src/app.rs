use crate::{load, model::*, view::*};
use eframe::egui::{Color32 as C, *};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{channel, Receiver, Sender},
    time::Duration,
};
type Msg = std::result::Result<EventMsg, String>;
enum EventMsg {
    Loaded(Box<Board>, PathBuf),
    Update(String),
    Installed,
    Cancel,
}
#[derive(Default, Serialize, Deserialize)]
struct State {
    recent: Vec<PathBuf>,
}
fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share/board-view")
}
fn save_json(path: &Path, value: &impl Serialize) -> anyhow::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&file, value)?;
    file.persist(path)?;
    Ok(())
}
fn load_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    fs::read(path)
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default()
}
fn load_now(path: PathBuf) -> Msg {
    load::load(&path)
        .map(|b| EventMsg::Loaded(Box::new(b), path))
        .map_err(|e| format!("{e:#}"))
}
fn choose(folder: bool) -> Msg {
    let mut cmd = Command::new("zenity");
    cmd.args([
        "--file-selection",
        "--title=Boardview · Mở KiCad hoặc Gerber",
    ]);
    if folder {
        cmd.arg("--directory");
    }
    let o = cmd
        .output()
        .map_err(|_| "Cần zenity để mở hộp thoại. Có thể kéo file vào cửa sổ.")?;
    if !o.status.success() {
        return Ok(EventMsg::Cancel);
    }
    load_now(PathBuf::from(String::from_utf8_lossy(&o.stdout).trim_end()))
}
fn update(action: &str, rev: &str) -> Msg {
    let cmd = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("update.sh");
    let out = Command::new(cmd)
        .args([action, rev])
        .output()
        .map_err(|_| "Hãy chạy bản đã cài đặt để cập nhật.")?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr)
            .chars()
            .rev()
            .take(400)
            .collect::<String>()
            .chars()
            .rev()
            .collect());
    }
    if action == "check" {
        Ok(EventMsg::Update(
            String::from_utf8_lossy(&out.stdout).trim().into(),
        ))
    } else {
        Ok(EventMsg::Installed)
    }
}
fn title(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).size(12.).strong().color(MUTED));
}
fn primary(ui: &mut Ui, s: &str) -> Response {
    ui.add(
        Button::new(RichText::new(s).color(INK).strong())
            .fill(TEAL)
            .min_size(vec2(0., 30.)),
    )
}
fn text(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).color(MUTED).size(13.));
}
fn style(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    if let Ok(data) = fs::read("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf")
        .or_else(|_| fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"))
    {
        fonts
            .font_data
            .insert("vn".into(), FontData::from_owned(data).into());
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "vn".into());
        ctx.set_fonts(fonts)
    }
    let mut v = Visuals::dark();
    v.override_text_color = Some(C::from_rgb(228, 239, 245));
    v.panel_fill = C::from_rgb(17, 30, 43);
    v.window_fill = v.panel_fill;
    v.faint_bg_color = INK;
    v.extreme_bg_color = INK;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, C::from_rgb(38, 57, 73));
    v.widgets.inactive.weak_bg_fill = C::from_rgb(34, 52, 69);
    v.widgets.hovered.weak_bg_fill = C::from_rgb(39, 75, 87);
    v.selection.bg_fill = C::from_rgb(24, 85, 85);
    v.selection.stroke = Stroke::new(1.0_f32, TEAL);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8., 7.);
        s.spacing.button_padding = vec2(10., 6.);
        s.spacing.interact_size.y = 27.;
        for kind in [TextStyle::Button, TextStyle::Body] {
            s.text_styles.insert(kind, FontId::proportional(14.5));
        }
    });
}
pub struct App {
    b: Board,
    v: View,
    rx: Receiver<Msg>,
    tx: Sender<Msg>,
    state: State,
    busy: String,
    status: String,
    error: String,
    path: Option<PathBuf>,
    query: String,
    search: bool,
    modal: bool,
    revision: String,
    remote: String,
    about: bool,
    info: bool,
    show_panel: bool,
    pin: Option<usize>,
    route_status: String,
    notes: String,
    serial: String,
    record: bool,
    help: bool,
    logo: TextureHandle,
    start_net: String,
    shot: Option<String>,
    frames: u32,
}
impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        path: Option<PathBuf>,
        net: String,
        explode: bool,
        shot: Option<String>,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        style(ctx);
        let (tx, rx) = channel();
        let state: State = load_json(&home().join("settings.json"));
        let revision = std::env::current_exe()
            .ok()
            .and_then(|p| fs::read_to_string(p.with_file_name("REVISION")).ok())
            .unwrap_or_default()
            .trim()
            .to_string();
        let logo = image::load_from_memory(include_bytes!("../packaging/board-view.png"))
            .unwrap()
            .to_rgba8();
        let logo = ctx.load_texture(
            "board-view",
            ColorImage::from_rgba_unmultiplied([256, 256], logo.as_raw()),
            Default::default(),
        );
        let mut me = Self {
            b: Default::default(),
            v: View::new(0),
            rx,
            tx,
            state,
            busy: String::new(),
            status: "".into(),
            error: String::new(),
            path: None,
            query: String::new(),
            search: false,
            modal: false,
            revision,
            remote: String::new(),
            about: false,
            info: false,
            show_panel: true,
            pin: None,
            route_status: String::new(),
            notes: String::new(),
            serial: "".into(),
            record: false,
            help: false,
            logo,
            start_net: net,
            shot,
            frames: 0,
        };
        me.v.exploded = explode;
        if let Some(p) = path.or_else(|| me.state.recent.iter().find(|p| p.exists()).cloned()) {
            me.task(ctx, "Đang đọc bo…", move || load_now(p))
        }
        me
    }
    fn task(&mut self, ctx: &Context, name: &str, f: impl FnOnce() -> Msg + Send + 'static) {
        if !self.busy.is_empty() {
            return;
        }
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.busy = name.into();
        self.error.clear();
        std::thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
                .unwrap_or_else(|_| Err("Không xử lý được file này.".into()));
            let _ = tx.send(res);
            ctx.request_repaint()
        });
    }
    fn receive(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            self.busy.clear();
            match msg {
                Ok(EventMsg::Loaded(b, p)) => {
                    self.status = format!("{}   ·   {} net", b.source, b.nets.len());
                    let exploded = self.v.exploded;
                    self.v = View::new(b.layers.len());
                    self.b = *b;
                    self.pin = None;
                    self.route_status.clear();
                    self.query.clear();
                    self.record = false;
                    if let Some(ids) = self.b.nets.get(&self.start_net) {
                        self.v.select(
                            ids.iter()
                                .copied()
                                .find(|&i| self.b.items[i].kind == Kind::Pad)
                                .or(ids.first().copied()),
                        );
                    }
                    self.start_net.clear();
                    if exploded {
                        self.v.toggle(&self.b)
                    }
                    self.path = Some(p.clone());
                    self.state.recent.retain(|item| item != &p);
                    self.state.recent.insert(0, p);
                    self.state.recent.truncate(8);
                    if self.shot.is_none() {
                        let _ = save_json(&home().join("settings.json"), &self.state);
                    }
                    self.info = !self.b.warnings.is_empty();
                    self.search = false;
                    self.show_panel = true;
                }
                Ok(EventMsg::Update(rev)) => {
                    self.remote = rev;
                    self.about = true
                }
                Ok(EventMsg::Installed) => {
                    self.status = "Đã cập nhật. Mở lại Boardview để dùng bản mới.".into();
                    self.about = false;
                    self.remote.clear()
                }
                Ok(EventMsg::Cancel) => (),
                Err(e) => {
                    self.error = e;
                    self.about = false
                }
            }
        }
    }
    fn go(&mut self, id: usize, close: bool) {
        self.v.select(Some(id));
        self.route_status.clear();
        let f = &self.b.items[id];
        for i in f.lo..=f.hi {
            self.v.visible[i] = true
        }
        if !self.v.exploded && f.lo == f.hi {
            self.v.front = f.lo
        }
        self.v.fit(&self.b, close);
        self.show_panel = true;
        self.search = false;
        self.query.clear()
    }
    fn chrome(&mut self, ctx: &Context) {
        TopBottomPanel::top("header")
            .frame(
                Frame::new()
                    .fill(C::from_rgb(15, 26, 39))
                    .inner_margin(Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(Image::new((self.logo.id(), vec2(32., 32.))));
                    ui.label(RichText::new("Boardview").strong().size(21.));
                    ui.add_space(10.);
                    if primary(ui, "Mở file")
                        .on_hover_text("Ctrl+O · PCB KiCad, dự án hoặc ZIP Gerber")
                        .clicked()
                    {
                        self.task(ctx, "Chọn file…", || choose(false))
                    }
                    if ui
                        .button("Thư mục")
                        .on_hover_text("Thư mục Gerber và file khoan")
                        .clicked()
                    {
                        self.task(ctx, "Chọn thư mục…", || choose(true))
                    }
                    ui.menu_button("Gần đây", |ui| {
                        if self.state.recent.is_empty() {
                            text(ui, "Chưa có dự án")
                        }
                        for p in self.state.recent.clone() {
                            if ui.button(p.to_string_lossy()).clicked() {
                                self.task(ctx, "Đang mở…", move || load_now(p));
                                ui.close_menu()
                            }
                        }
                    });
                    if !self.b.items.is_empty() {
                        let t = ui.add_sized(
                            [(ui.available_width() - 238.).clamp(150., 360.), 31.],
                            TextEdit::singleline(&mut self.query)
                                .hint_text("Tìm net, U1.29, PB10…     Ctrl+K")
                                .id(Id::new("search")),
                        );
                        if self.search {
                            t.request_focus();
                            self.search = false
                        }
                        if t.changed() {
                            self.modal = !self.query.is_empty()
                        }
                        if t.gained_focus() && !self.query.is_empty() {
                            self.modal = true
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Cập nhật").clicked() {
                            self.about = true
                        }
                        if ui.button("Phím tắt").clicked() {
                            self.help = true
                        }
                        if !self.busy.is_empty() {
                            ui.spinner();
                            text(ui, &self.busy)
                        }
                    });
                });
                if self.modal && !self.query.is_empty() {
                    let key = self.query.trim().to_uppercase();
                    let mut hits = vec![];
                    for (n, ids) in &self.b.nets {
                        let nn = n.to_uppercase();
                        if nn.contains(&key) {
                            hits.push((
                                if nn.trim_start_matches('/') == key || nn == key {
                                    0
                                } else {
                                    3
                                },
                                format!("Net    {n}"),
                                ids[0],
                                false,
                            ))
                        }
                        for &id in ids {
                            let f = &self.b.items[id];
                            if !f.physical() {
                                continue;
                            }
                            let l = f.label.to_uppercase();
                            let detail = f.detail.to_uppercase();
                            if l.contains(&key) || detail.contains(&key) {
                                hits.push((
                                    if l == key || detail.starts_with(&key) {
                                        1
                                    } else {
                                        2
                                    },
                                    format!("{}    ·    {}    ·    {}", f.title(), n, f.detail),
                                    id,
                                    true,
                                ))
                            }
                        }
                    }
                    hits.sort();
                    let mut picked = None;
                    if hits.is_empty() {
                        text(ui, "Không tìm thấy kết quả")
                    }
                    ScrollArea::vertical()
                        .max_height(208.)
                        .id_salt("hits")
                        .show(ui, |ui| {
                            for (rank, (_, name, id, close)) in hits.iter().enumerate() {
                                if ui.selectable_label(rank == 0, name).clicked()
                                    || rank == 0 && ctx.input(|i| i.key_pressed(Key::Enter))
                                {
                                    picked = Some((*id, *close))
                                }
                            }
                        });
                    if let Some((i, close)) = picked {
                        self.go(i, close);
                        self.modal = false
                    }
                }
            });
        TopBottomPanel::bottom("status")
            .frame(
                Frame::new()
                    .fill(C::from_rgb(13, 25, 36))
                    .inner_margin(Margin::symmetric(14, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if !self.b.warnings.is_empty()
                        && ui
                            .button(
                                RichText::new(format!("{} lưu ý", self.b.warnings.len()))
                                    .color(GOLD),
                            )
                            .clicked()
                    {
                        self.info = true
                    }
                    text(ui, &self.status);
                    if !self.b.items.is_empty() {
                        ui.separator();
                        text(ui, format!("{} lớp", self.b.layers.len()));
                        text(ui, format!("{:.2}×", self.v.zoom()));
                        if let Some([x, y]) = self.v.cursor {
                            text(ui, format!("X {x:.3}    Y {y:.3} mm"))
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            text(
                                ui,
                                if self.v.exploded {
                                    "Kéo xoay   ·   Shift + kéo để di chuyển   ·   Cuộn để zoom"
                                } else {
                                    "Kéo để di chuyển   ·   Cuộn để zoom   ·   F lật mặt"
                                },
                            )
                        });
                    }
                });
            });
    }
    fn toolbar(&mut self, ctx: &Context) {
        let b = &self.b;
        let v = &mut self.v;
        TopBottomPanel::top("tools")
            .frame(
                Frame::new()
                    .fill(C::from_rgb(23, 39, 54))
                    .inner_margin(Margin::symmetric(14, 7)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.selectable_label(!v.exploded, "2D").clicked() && v.exploded {
                        v.toggle(b)
                    }
                    if ui.selectable_label(v.exploded, "3D tách lớp").clicked() && !v.exploded {
                        v.toggle(b)
                    }
                    ui.separator();
                    if v.exploded {
                        ui.label("Giãn Z");
                        ui.add(
                            Slider::new(&mut v.spread, 1.0..=36.)
                                .suffix("×")
                                .fixed_decimals(1),
                        );
                        if ui.button("Trên").clicked() {
                            v.angle(false)
                        }
                        if ui.button("Cạnh").clicked() {
                            v.angle(true)
                        }
                        ui.toggle_value(&mut v.move_mode, "Kéo");
                    } else {
                        if ui.selectable_label(!v.flipped, "Mặt trước").clicked() {
                            if v.flipped {
                                v.flip()
                            }
                            v.front = 0;
                            v.visible[0] = true
                        }
                        if ui.selectable_label(v.flipped, "Mặt sau").clicked() {
                            if !v.flipped {
                                v.flip()
                            }
                            v.front = v.visible.len() - 1;
                            v.visible[v.front] = true
                        }
                        if ui.button("Xoay 90°").clicked() {
                            v.rotate(std::f32::consts::FRAC_PI_2, 0.)
                        }
                    }
                    ui.separator();
                    if ui.button("−").clicked() {
                        v.scale(0.8, Vec2::ZERO)
                    }
                    if ui.button("+").clicked() {
                        v.scale(1.25, Vec2::ZERO)
                    }
                    if ui.button("Cả bo").clicked() {
                        v.reset()
                    }
                    if ui
                        .add_enabled(v.id.is_some(), Button::new("Vừa net"))
                        .clicked()
                    {
                        v.fit(b, false)
                    }
                    if ui
                        .add_enabled(v.id.is_some(), Button::new("Cô lập").selected(v.solo))
                        .clicked()
                    {
                        v.solo = !v.solo
                    }
                    if ui
                        .button(if self.show_panel {
                            "Ẩn bảng"
                        } else {
                            "Chi tiết"
                        })
                        .clicked()
                    {
                        self.show_panel = !self.show_panel
                    }
                });
            });
    }
    fn panel(&mut self, ctx: &Context) {
        let b = &self.b;
        let v = &mut self.v;
        let mut jump = None;
        SidePanel::right("inspector")
            .default_width(292.)
            .width_range(246.0..=420.)
            .show(ctx, |ui| {
                ScrollArea::vertical().id_salt("panel").show(ui, |ui| {
                    ui.add_space(7.);
                    ui.heading(&b.name);
                    text(
                        ui,
                        format!(
                            "{}   ·   {:.1} × {:.1} mm",
                            b.source,
                            b.bounds[1][0] - b.bounds[0][0],
                            b.bounds[1][1] - b.bounds[0][1]
                        ),
                    );
                    ui.separator();
                    if let Some(id) = v.id {
                        let f = &b.items[id];
                        let ids = &b.nets[&f.net];
                        let pad = ids
                            .iter()
                            .filter(|&&i| b.items[i].kind == Kind::Pad)
                            .count();
                        let via = ids
                            .iter()
                            .filter(|&&i| b.items[i].kind == Kind::Via)
                            .count();
                        ui.label(RichText::new(&f.net).color(TEAL).size(21.).strong());
                        text(
                            ui,
                            format!(
                                "{pad} pad   ·   {via} via   ·   {} đoạn",
                                ids.iter().filter(|&&i| b.items[i].seg.is_some()).count()
                            ),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(f.title());
                            text(ui, &f.detail);
                        });
                        text(
                            ui,
                            format!("{}   ·   X {:.3}   Y {:.3}", b.span(f), f.pos[0], f.pos[1]),
                        );
                        if f.drill > 0. {
                            text(ui, format!("Khoan Ø {:.3} mm", f.drill));
                        }
                        if f.seg.is_some() {
                            text(ui, format!("Rộng {:.3} mm", f.width))
                        }
                        if ids.iter().any(|&j| b.components[j] != b.components[id]) {
                            ui.colored_label(GOLD, "Cùng tên net, có nhóm đồng tách rời.");
                        }
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Soi điểm").clicked() {
                                v.fit(b, true)
                            }
                            if ui.button("Ghim A").clicked() {
                                self.pin = Some(id);
                                v.route.clear();
                                self.route_status.clear()
                            }
                            if let Some(a) = self.pin {
                                if ui
                                    .button("Tới B")
                                    .on_hover_text("Lần đường đồng từ A tới điểm đang chọn")
                                    .clicked()
                                {
                                    let path = b.route(a, id);
                                    self.route_status = if path.is_empty() {
                                        "Chưa tìm thấy đường đồng A–B".into()
                                    } else {
                                        format!(
                                            "A → B   ·   {} via   ·   {} đối tượng",
                                            path.iter()
                                                .filter(|&&i| b.items[i].kind == Kind::Via)
                                                .count(),
                                            path.len()
                                        )
                                    };
                                    v.route = path.into_iter().collect();
                                    v.fit(b, false)
                                }
                            }
                        });
                        if let Some(a) = self.pin {
                            ui.horizontal_wrapped(|ui| {
                                text(
                                    ui,
                                    format!("A   {}  {}", b.items[a].title(), b.items[a].net),
                                );
                                if ui.small_button("Bỏ ghim").clicked() {
                                    self.pin = None;
                                    v.route.clear();
                                    self.route_status.clear()
                                }
                            });
                        }
                        if !self.route_status.is_empty() {
                            ui.colored_label(GOLD, &self.route_status);
                        }
                        ui.separator();
                        title(ui, "ĐIỂM CÙNG NET");
                        ScrollArea::vertical()
                            .id_salt("members")
                            .max_height(195.)
                            .show(ui, |ui| {
                                let mut list: Vec<_> = ids
                                    .iter()
                                    .copied()
                                    .filter(|&i| b.items[i].physical())
                                    .collect();
                                list.sort_by_key(|&i| {
                                    let a = &b.items[i];
                                    (
                                        if a.label.starts_with("TP") {
                                            0
                                        } else if a.label.starts_with('J') {
                                            1
                                        } else if a.kind == Kind::Via {
                                            3
                                        } else {
                                            2
                                        },
                                        (len(sub(a.pos, f.pos)) * 1e3) as u64,
                                    )
                                });
                                for i in list {
                                    let a = &b.items[i];
                                    let txt = if a.kind == Kind::Via {
                                        format!(
                                            "{}   ·   {:.2}, {:.2}",
                                            a.title(),
                                            a.pos[0],
                                            a.pos[1]
                                        )
                                    } else {
                                        format!("{}    {}", a.title(), a.detail)
                                    };
                                    if ui
                                        .selectable_label(
                                            id == i,
                                            RichText::new(txt).color(if a.kind == Kind::Via {
                                                GOLD
                                            } else {
                                                TEAL
                                            }),
                                        )
                                        .on_hover_text(b.span(a))
                                        .clicked()
                                    {
                                        jump = Some(i)
                                    }
                                }
                            });
                    } else {
                        title(ui, "CHỌN NET");
                        text(ui, "Bấm pad, via, đường mạch hoặc chọn net bên dưới.");
                        ScrollArea::vertical()
                            .max_height(240.)
                            .id_salt("nets")
                            .show(ui, |ui| {
                                for (n, ids) in &b.nets {
                                    if ui.selectable_label(false, n).clicked() {
                                        jump = Some(ids[0])
                                    }
                                }
                            });
                    }
                    ui.separator();
                    title(ui, "LỚP ĐỒNG");
                    for (i, l) in b.layers.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut v.visible[i], "");
                            if ui
                                .selectable_label(
                                    !v.exploded && i == v.front,
                                    RichText::new(l)
                                        .color(color(i, b.layers.len() - 1))
                                        .strong(),
                                )
                                .clicked()
                            {
                                v.front = i;
                                v.visible[i] = true
                            }
                            if let Some(id) = v.id {
                                let f = &b.items[id];
                                if f.hi > f.lo && i >= f.lo && i <= f.hi {
                                    text(
                                        ui,
                                        if b.contact(id, i) {
                                            "Có tiếp xúc"
                                        } else {
                                            "Không thấy nối"
                                        },
                                    )
                                } else if b.nets[&f.net]
                                    .iter()
                                    .any(|&j| b.items[j].lo == i && b.items[j].hi == i)
                                {
                                    text(ui, "Có đồng")
                                }
                            }
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut v.zones, "Vùng đổ");
                        ui.checkbox(&mut v.labels, "Nhãn");
                    });
                    if v.exploded {
                        text(
                            ui,
                            if b.z.iter().enumerate().all(|(i, &z)| z == i as f64) {
                                "Khoảng cách lớp minh họa"
                            } else {
                                "Z theo stackup của file"
                            },
                        )
                    }
                    ui.separator();
                    if ui.button("Ghi chú đo…").clicked() {
                        self.record = true;
                        self.notes = load_json(&notes_path(b, &self.serial))
                    }
                });
            });
        if let Some(i) = jump {
            self.go(i, false)
        }
    }
    fn windows(&mut self, ctx: &Context) {
        if !self.error.is_empty() {
            Window::new("Không thể hoàn tất")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(&self.error);
                    if ui.button("Đóng").clicked() {
                        self.error.clear()
                    }
                });
        }
        Window::new("Lưu ý khi đọc file")
            .open(&mut self.info)
            .show(ctx, |ui| {
                for w in &self.b.warnings {
                    ui.label(w);
                }
            });
        Window::new("Phím tắt")
            .open(&mut self.help)
            .show(ctx, |ui| {
                for row in [
                    "Ctrl + O    Mở file",
                    "Ctrl + K    Tìm kiếm",
                    "F    Lật mặt 2D",
                    "R    Xoay 90°",
                    "3    Chuyển 2D / 3D",
                    "Home    Vừa bo",
                    "N    Vừa net",
                    "I    Cô lập net",
                    "Esc    Bỏ chọn",
                    "Alt + ←    Điểm trước",
                    "Kéo để xoay 3D, Shift + kéo để di chuyển",
                    "Cuộn để zoom quanh con trỏ, nhấp đúp để soi điểm",
                ] {
                    ui.label(row);
                }
            });
        Window::new("Ghi chú đo")
            .open(&mut self.record)
            .default_width(400.)
            .show(ctx, |ui| {
                ui.label("Mã bo vật lý (lưu riêng theo nội dung file)");
                if ui.text_edit_singleline(&mut self.serial).changed() {
                    self.notes = load_json(&notes_path(&self.b, &self.serial))
                }
                if let Some(i) = self.v.id {
                    let f = &self.b.items[i];
                    if ui.button("Thêm điểm đang chọn").clicked() {
                        self.notes.push_str(&format!(
                            "{} · {} · {:.3}, {:.3} mm   ",
                            f.net,
                            f.title(),
                            f.pos[0],
                            f.pos[1]
                        ))
                    }
                }
                ui.add(
                    TextEdit::multiline(&mut self.notes)
                        .desired_rows(10)
                        .desired_width(f32::INFINITY),
                );
                if primary(ui, "Lưu trên máy").clicked() {
                    match save_json(&notes_path(&self.b, &self.serial), &self.notes) {
                        Ok(_) => self.status = "Đã lưu ghi chú".into(),
                        Err(e) => self.error = e.to_string(),
                    }
                }
            });
        if self.about {
            let mut open = true;
            Window::new("Cập nhật Boardview")
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Boardview {}   ·   {}",
                        env!("CARGO_PKG_VERSION"),
                        self.revision.get(..10).unwrap_or("dev")
                    ));
                    ui.label("GitHub   tuandanghoccode/board-view · main");
                    text(
                        ui,
                        "Dùng Git SSH và Cargo trên máy. Cập nhật sẽ biên dịch mã từ repo này.",
                    );
                    if self.remote == self.revision && !self.remote.is_empty() {
                        ui.colored_label(TEAL, "Đang dùng commit mới nhất.");
                    } else if !self.remote.is_empty() {
                        ui.label(format!("Commit mới   {}", self.remote));
                        if primary(ui, "Biên dịch và cài bản mới").clicked() {
                            let rev = self.remote.clone();
                            self.task(ctx, "Đang cập nhật…", move || update("apply", &rev))
                        }
                    }
                    if ui.button("Kiểm tra GitHub").clicked() {
                        self.task(ctx, "Đang kiểm tra…", || update("check", ""))
                    }
                });
            self.about = open
        }
    }
    fn shortcuts(&mut self, ctx: &Context) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.modal = false;
            self.query.clear();
            self.v.select(None);
            self.route_status.clear();
            ctx.memory_mut(|m| m.surrender_focus(Id::new("search")));
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::O)) {
            self.task(ctx, "Chọn file…", || choose(false))
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::K)) {
            self.search = true
        }
        if ctx.wants_keyboard_input() || self.b.layers.is_empty() {
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(Key::F) && !self.v.exploded {
                self.v.flip()
            }
            if i.key_pressed(Key::R) {
                self.v.rotate(std::f32::consts::FRAC_PI_2, 0.)
            }
            if i.key_pressed(Key::Num3) {
                self.v.toggle(&self.b)
            }
            if i.key_pressed(Key::Home) {
                self.v.reset()
            }
            if i.key_pressed(Key::N) {
                self.v.fit(&self.b, false)
            }
            if i.key_pressed(Key::I) && self.v.id.is_some() {
                self.v.solo = !self.v.solo
            }
            if i.modifiers.alt && i.key_pressed(Key::ArrowLeft) {
                if let Some(old) = self.v.history.pop() {
                    self.v.id = Some(old);
                    self.v.route.clear();
                    self.v.fit(&self.b, false)
                }
            }
            if i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals) {
                self.v.scale(1.25, Vec2::ZERO)
            }
            if i.key_pressed(Key::Minus) {
                self.v.scale(0.8, Vec2::ZERO)
            }
            if self.v.exploded && !i.modifiers.alt {
                for (k, x, y) in [
                    (Key::ArrowLeft, -0.12, 0.),
                    (Key::ArrowRight, 0.12, 0.),
                    (Key::ArrowUp, 0., 0.1),
                    (Key::ArrowDown, 0., -0.1),
                ] {
                    if i.key_pressed(k) {
                        self.v.rotate(x, y)
                    }
                }
            }
        });
    }
}
fn notes_path(b: &Board, serial: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    home()
        .join("notes")
        .join(format!("{}-{:x}.json", b.digest, Sha256::digest(serial)))
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.receive();
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone())) {
            self.task(ctx, "Đang mở…", move || load_now(p))
        }
        self.shortcuts(ctx);
        self.chrome(ctx);
        if !self.b.items.is_empty() {
            self.toolbar(ctx);
            if self.show_panel {
                self.panel(ctx)
            }
        }
        CentralPanel::default()
            .frame(Frame::new().fill(INK))
            .show(ctx, |ui| {
                if self.b.items.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.24);
                        ui.add(Image::new((self.logo.id(), vec2(86., 86.))));
                        ui.label(RichText::new("Boardview").size(32.).strong());
                        text(ui, "Kéo thả PCB KiCad, ZIP hoặc thư mục Gerber vào đây");
                        ui.add_space(12.);
                        if primary(ui, "Mở bo mạch…").clicked() {
                            self.task(ctx, "Chọn file…", || choose(false))
                        }
                        if !self.busy.is_empty() {
                            ui.spinner();
                            text(ui, &self.busy)
                        }
                    });
                } else {
                    let prev = self.v.id;
                    self.v.canvas(ui, &self.b);
                    if prev != self.v.id {
                        self.route_status.clear();
                        self.modal = false
                    }
                }
            });
        self.windows(ctx);
        if let Some(path) = &self.shot {
            ctx.request_repaint_after(Duration::from_millis(75));
            if !self.b.items.is_empty() || !self.error.is_empty() {
                self.frames += 1;
                if self.frames == 4 {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()))
                }
            }
            if let Some(image) = ctx.input(|i| {
                i.events.iter().find_map(|event| {
                    if let Event::Screenshot { image, .. } = event {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            }) {
                let pixels: Vec<_> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                image::save_buffer(
                    path,
                    &pixels,
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                ctx.send_viewport_cmd(ViewportCommand::Close)
            }
        }
    }
}
