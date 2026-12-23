// The bar: Stylus Magique's black box with a violet edge, its relief down and to the left,
// the star, then the line in a monospace font. Sizes in logical pixels.
use crate::paint::{Area, Canvas, Face};

pub const BAR_W: f32 = 480.0;
pub const BAR_H: f32 = 52.0;
pub const SHAKE: f32 = 7.0;
pub const RISE: f32 = 8.0;
const RELIEF: (f32, f32) = (-6.0, 8.0);
const BORDER: f32 = 2.0;
const RADIUS: f32 = 14.0;
const STAR_X: f32 = 18.0;
const STAR: f32 = 16.0;
const TEXT_X: f32 = 46.0;
const TEXT_END: f32 = BAR_W - 14.0;
const SIZE: f32 = 14.0;
const LINE: f32 = SIZE * 1.4;

// the surface leaves room for the relief and the shake on the left, the shake on the right
// and the rise below
pub const LEFT: f32 = -RELIEF.0 + SHAKE;
pub const SURFACE_W: f32 = LEFT + BAR_W + SHAKE;
pub const SURFACE_H: f32 = BAR_H + RELIEF.1 + RISE;

const INK: u32 = 0xededed;
const SHADE: u32 = 0x2e2e33;
const BRIGHT: u32 = 0xededed;
const EDGE: u32 = 0x4a4a4f;
const RED: u32 = 0xff3b3b;
const DARK_RED: u32 = 0x7a0000;
const PICKED: u32 = 0x4a4a4f;
// the grey fish gives its suggestions in Konsole
const GHOST: u32 = 0x686868;

const FONTS: [&str; 3] = [
    "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Calm,
    /// Shift is held: Enter will use sudo.
    Sudo,
    /// Enter found nothing to open.
    Wrong,
}

impl Tone {
    // edge, relief, star
    fn colours(self) -> (u32, u32, u32) {
        match self {
            Tone::Calm => (EDGE, SHADE, BRIGHT),
            Tone::Sudo => (RED, DARK_RED, RED),
            Tone::Wrong => (RED, SHADE, BRIGHT),
        }
    }
}

pub struct Scene<'a> {
    pub text: &'a str,
    pub cursor: usize,
    pub selection: Option<(usize, usize)>,
    /// The suggestion's end, in grey after the text.
    pub ghost: &'a str,
    pub tone: Tone,
    pub dx: f32,
    pub dy: f32,
}

#[derive(Clone, PartialEq)]
struct Drawn {
    text: String,
    cursor: usize,
    selection: Option<(usize, usize)>,
    ghost: String,
    tone: Tone,
}

pub struct Painter {
    mono: Face,
    k: f32,
    art: Option<(Tone, Canvas)>,
    // the whole bar as last drawn: moving or fading it does not draw it again
    bar: Option<(Drawn, Canvas)>,
    scroll: f32,
}

impl Painter {
    pub fn new(k: f32) -> Option<Painter> {
        Some(Painter { mono: Face::open(&FONTS)?, k, art: None, bar: None, scroll: 0.0 })
    }

    pub fn scale(&self) -> f32 {
        self.k
    }

    pub fn rescale(&mut self, k: f32) {
        self.k = k;
        self.art = None;
        self.bar = None;
    }

    pub fn pixels(&self) -> (usize, usize) {
        ((SURFACE_W * self.k).ceil() as usize, (SURFACE_H * self.k).ceil() as usize)
    }

    // the box, its relief and the star only change with the tone: drawn once each
    fn art(&mut self, tone: Tone) -> &Canvas {
        if self.art.as_ref().map(|(t, _)| *t) != Some(tone) {
            let k = self.k;
            let mut c = Canvas::new(((BAR_W - RELIEF.0) * k).ceil() as usize + 1, ((BAR_H + RELIEF.1) * k).ceil() as usize + 1);
            let body = Area { x: -RELIEF.0, y: 0.0, w: BAR_W, h: BAR_H };
            let (edge, relief, star) = tone.colours();
            let line = (BORDER * k).round();
            let inside = body.snapped(k);
            c.relief(body.shifted(RELIEF.0, RELIEF.1).snapped(k), inside, RADIUS * k, relief, 1.0);
            c.rounded(inside, RADIUS * k, edge, 1.0);
            c.rounded(inside.inset(line), RADIUS * k - line, 0x000000, 1.0);
            c.star(inside.x + STAR_X * k, inside.y + (BAR_H - STAR) / 2.0 * k, STAR * k, star, 1.0);
            self.art = Some((tone, c));
        }
        &self.art.as_ref().expect("art").1
    }

    // keeps the cursor in sight, and no empty room at the end when the line is long
    fn follow(&mut self, text: &str, cursor: usize) {
        let room = TEXT_END - TEXT_X - 2.0;
        let at = self.mono.width(SIZE, &text[..cursor]);
        let all = self.mono.width(SIZE, text);
        if at - self.scroll > room {
            self.scroll = at - room;
        }
        if at < self.scroll {
            self.scroll = at;
        }
        if all - self.scroll < room {
            self.scroll = (all - room).max(0.0);
        }
    }

    fn compose(&mut self, s: &Scene) -> Canvas {
        let k = self.k;
        let art = self.art(s.tone);
        let mut c = Canvas::new(art.width, art.height);
        c.paste(art, 0, 0);
        self.follow(s.text, s.cursor);
        let x0 = (-RELIEF.0 * k).round();
        let size = SIZE * k;
        let start = x0 + (TEXT_X - self.scroll) * k;
        let top = (BAR_H - LINE) / 2.0 * k;
        let base = self.mono.baseline(size, top, LINE * k);
        c.clip(x0 + TEXT_X * k, x0 + TEXT_END * k);
        if let Some((a, b)) = s.selection {
            let from = start + self.mono.width(size, &s.text[..a]);
            let to = start + self.mono.width(size, &s.text[..b]);
            c.rounded(Area { x: from, y: top, w: to - from, h: LINE * k }, 2.0 * k, PICKED, 1.0);
        }
        let end = c.text(&self.mono, size, start, base, INK, s.text);
        c.text(&self.mono, size, end, base, GHOST, s.ghost);
        if s.selection.is_none() {
            let x = (start + self.mono.width(size, &s.text[..s.cursor])).round();
            let caret = Area { x, y: (base - 0.95 * size).round(), w: (2.0 * k).round().max(1.0), h: (1.15 * size).round() };
            c.rounded(caret, 0.0, BRIGHT, 1.0);
        }
        c.unclip();
        c
    }

    pub fn paint(&mut self, s: &Scene, canvas: &mut Canvas) {
        let now = Drawn {
            text: s.text.to_string(),
            cursor: s.cursor,
            selection: s.selection,
            ghost: s.ghost.to_string(),
            tone: s.tone,
        };
        if self.bar.as_ref().map(|(d, _)| d) != Some(&now) {
            let bar = self.compose(s);
            self.bar = Some((now, bar));
        }
        let bar = &self.bar.as_ref().expect("bar").1;
        canvas.clear();
        let x = ((LEFT + RELIEF.0 + s.dx) * self.k).round() as i32;
        canvas.paste(bar, x, (s.dy * self.k).round() as i32);
    }

    /// The place in `text` nearest to `x`, a surface coordinate in logical pixels.
    pub fn index_at(&self, text: &str, x: f32) -> usize {
        let want = x - LEFT - TEXT_X + self.scroll;
        let mut best = (0, f32::MAX);
        for i in text.char_indices().map(|(i, _)| i).chain([text.len()]) {
            let off = (self.mono.width(SIZE, &text[..i]) - want).abs();
            if off < best.1 {
                best = (i, off);
            }
        }
        best.0
    }
}
