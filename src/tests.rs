use crate::{gerber, kicad, model::*, view::View};

const PCB: &str = r#"(kicad_pcb (version 20260206)
(layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal))
(footprint "chip" (at 10 10 90)(property "Reference" "U1")
(pad "7" smd rect (at 0 1 90)(size 0.5 1)(layers "F.Cu")(net "CLK")))
(segment (start 11 10.025)(end 13 10)(width 0.15)(layer "F.Cu")(net "CLK"))
(via (at 13 10)(size 0.6)(drill 0.3)(layers "F.Cu" "In2.Cu")(net "CLK"))
(segment (start 13 10)(end 15 10)(width 0.2)(layer "In2.Cu")(net "CLK"))
(segment (start 13 10)(end 11 10)(width 0.2)(layer "B.Cu")(net "CLK"))
(segment (start 11 11)(end 11 12)(width 0.2)(layer "F.Cu")(net "DATA")))"#;
#[test]
fn via_span_and_offset_pad() {
    let mut b = kicad::pcb(PCB).unwrap();
    b.finish().unwrap();
    assert_eq!(b.items[0].pos, [11., 10.]);
    assert_eq!(b.items[0].label, "U1.7");
    assert_eq!(b.route(0, 3), vec![0, 1, 2, 3]);
    assert!(b.route(0, 4).is_empty());
    assert!(b.route(0, 5).is_empty());
    assert!(b.contact(2, 2));
    assert!(!b.contact(2, 1));
}
#[test]
fn no_bridge_across_ports_or_clearance() {
    let mut b = Board {
        layers: vec!["F.Cu".into()],
        ..Default::default()
    };
    for (x, y) in [(0., 0.), (1., 0.), (2.101, 0.), (0., 1.)] {
        b.items.push(Item::trace("", 0, [x, y], [x + 1., y], 0.1))
    }
    b.finish().unwrap();
    assert_eq!(b.nets.len(), 3);
    assert_eq!(b.items[0].net, b.items[1].net);
    assert_ne!(b.items[1].net, b.items[2].net);
}
#[test]
fn malformed_input_is_rejected() {
    assert!(kicad::pcb("(kicad_pcb(").is_err());
    assert!(gerber::parse(&[("a.gtl".into(), "%LPC*%M02*".into())]).is_err());
}
fn cam(plated: bool) -> Board {
    let mut files = vec![];
    for ext in ["gtl", "gbl"] {
        let pad = if ext == "gtl" {
            "%TA.AperFunction,SMDPad*%%ADD10R,1X1*%%TO.P,U2,9*%%TO.N,CLK*%D10*X10000Y20000D03*%TD*%"
        } else {
            ""
        };
        files.push((format!("a.{ext}"),format!("%FSLAX44Y44*%%MOMM*%{pad}%TA.AperFunction,ViaPad*%%ADD11C,0.5*%%TO.N,CLK*%D11*X10000Y20000D03*M02*")))
    }
    if plated {
        files.push((
            "a-pth.drl".into(),
            "M48\n; #@! TA.AperFunction,Plated,PTH,ViaDrill\nT1C0.25\n%\nT1\nX1.0Y2.0\nM30".into(),
        ))
    }
    let mut b = gerber::parse(&files).unwrap();
    b.finish().unwrap();
    b
}
#[test]
fn via_in_pad_keeps_component_identity() {
    let b = cam(true);
    assert_eq!(b.items.len(), 2);
    assert_eq!(b.items[0].label, "U2.9");
    assert_eq!(b.items[1].hi, 1);
    assert_eq!(b.items[0].hi, 0);
    assert_eq!(b.items[1].kind, Kind::Via);
    assert!(b.contact(1, 0));
}
#[test]
fn missing_drill_is_not_a_barrel() {
    let b = cam(false);
    assert_eq!(b.items.len(), 3);
    assert!(b.route(0, 2).is_empty());
    assert!(!b.warnings.is_empty())
}
#[test]
fn view_transitions_preserve_selection() {
    let b = cam(true);
    let mut v = View::new(2);
    v.select(Some(0));
    v.scale(2., eframe::egui::Vec2::ZERO);
    v.toggle(&b);
    v.rotate(0.5, 0.2);
    v.toggle(&b);
    v.flip();
    assert_eq!(v.id, Some(0));
    assert_eq!(v.zoom(), 2.);
    assert_eq!(v.front, 1)
}
