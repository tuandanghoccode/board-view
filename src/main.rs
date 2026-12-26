mod app;
mod gerber;
mod kicad;
mod load;
mod model;
#[cfg(test)]
mod tests;
mod view;
use model::*;
fn inspect(b: &Board, needle: &str) {
    println!(
        "{} {} · {:?} · {} nets · {} pads · {} vias · {} traces · {} zones · {:?}",
        b.source,
        b.name,
        b.layers,
        b.nets.len(),
        b.items.iter().filter(|i| i.kind == Kind::Pad).count(),
        b.items.iter().filter(|i| i.kind == Kind::Via).count(),
        b.items.iter().filter(|i| i.kind == Kind::Trace).count(),
        b.items.iter().filter(|i| i.kind == Kind::Zone).count(),
        b.warnings
    );
    if let Some(items) = b.nets.get(needle) {
        for &i in items.iter().take(30) {
            let f = &b.items[i];
            println!(
                "{} {} {} {:?} {:?} {:?}",
                f.title(),
                f.detail,
                b.span(f),
                f.pos,
                b.links[i],
                b.components[i]
            );
        }
        let pads: Vec<_> = items
            .iter()
            .filter(|&&i| b.items[i].kind == Kind::Pad)
            .collect();
        if pads.len() == 2 {
            println!("route {:?}", b.route(*pads[0], *pads[1]))
        }
    }
}
fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--inspect") {
        let start = std::time::Instant::now();
        let b = load::load(std::path::Path::new(
            args.get(2)
                .ok_or_else(|| anyhow::anyhow!("--inspect FILE [NET]"))?,
        ))?;
        inspect(&b, args.get(3).map(String::as_str).unwrap_or("/TX3"));
        println!("Elapsed {:?}", start.elapsed());
        return Ok(());
    }
    let val = |key: &str| {
        args.iter()
            .position(|a| a == key)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let path = args
        .get(1)
        .filter(|a| !a.starts_with("--"))
        .map(std::path::PathBuf::from);
    let net = val("--net").unwrap_or_default();
    let explode = args.iter().any(|s| s == "--3d");
    let shot = val("--screenshot");
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Boardview")
            .with_app_id("board-view")
            .with_inner_size([1280., 815.])
            .with_min_inner_size([740., 500.])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../packaging/board-view.png"))
                    .unwrap(),
            ),
        renderer: if args.iter().any(|a| a == "--gl") {
            eframe::Renderer::Glow
        } else {
            eframe::Renderer::Wgpu
        },
        ..Default::default()
    };
    eframe::run_native(
        "Boardview",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, path, net, explode, shot)))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
