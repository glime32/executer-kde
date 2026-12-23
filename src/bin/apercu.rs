// Draws the bar into a PNG over a dark desk, to look at it without opening it.
// executer-apercu sortie.png [ligne] [--echelle 1.6] [--maj] [--faux] [--tout] [--curseur n] [--gris suite]
use std::fs::File;
use std::io::BufWriter;

use executer::look::{Painter, Scene, Tone};
use executer::paint::Canvas;

const DESK: u32 = 0x0a0a0a;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().expect("usage : executer-apercu sortie.png [ligne] [options]");
    let (mut text, mut k, mut tone, mut all, mut cursor) = (String::new(), 1.6, Tone::Calm, false, None);
    let mut ghost = String::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--echelle" => k = args.next().and_then(|v| v.parse().ok()).expect("--echelle 1.6"),
            "--maj" => tone = Tone::Sudo,
            "--faux" => tone = Tone::Wrong,
            "--tout" => all = true,
            "--curseur" => cursor = args.next().and_then(|v| v.parse().ok()),
            "--gris" => ghost = args.next().unwrap_or_default(),
            _ => text = a,
        }
    }
    let mut painter = Painter::new(k).expect("aucune police à chasse fixe");
    let (w, h) = painter.pixels();
    let mut canvas = Canvas::new(w, h);
    let cursor = cursor.unwrap_or(text.len()).min(text.len());
    let selection = (all && !text.is_empty()).then_some((0, text.len()));
    painter.paint(&Scene { text: &text, cursor, selection, ghost: &ghost, tone, dx: 0.0, dy: 0.0 }, &mut canvas);

    let rgb: Vec<u8> = canvas
        .pixels
        .iter()
        .flat_map(|&p| {
            let keep = 255 - (p >> 24);
            let mix = |s: u32| (((p >> s) & 0xff) + (((DESK >> s) & 0xff) * keep + 127) / 255) as u8;
            [mix(16), mix(8), mix(0)]
        })
        .collect();
    let mut enc = png::Encoder::new(BufWriter::new(File::create(&out).expect("fichier de sortie")), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(&rgb)).expect("image");
}
