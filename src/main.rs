// Exécuter : une barre en bas à gauche de l'écran, comme l'« Exécuter » de Windows.
// On y colle ou tape un dossier, un fichier, un lien ou une commande, et Entrée l'ouvre :
// un dossier dans Dolphin, un fichier avec son appli, une commande en fond.
// Ctrl+Entrée : dans Konsole. Maj+Entrée : avec sudo, ou le mode administrateur de KDE pour
// un dossier ou un fichier. ↑ ↓ : les lignes d'avant. Échap ou un clic ailleurs : on ferme.
// Le processus ne vit que le temps de la barre : rien ne tourne entre deux Meta+R, et le
// curseur ne clignote pas pour ne pas réveiller le processeur pendant qu'on lit.
use std::fs::{self, File};
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_data_device, wl_data_device_manager, wl_data_offer, wl_keyboard,
    wl_pointer, wl_region, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, event_created_child, Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::{wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1};
use wayland_protocols::wp::fractional_scale::v1::client::{wp_fractional_scale_manager_v1, wp_fractional_scale_v1};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::activation::v1::client::{xdg_activation_token_v1, xdg_activation_v1};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use executer::calc;
use executer::field::{Field, Move};
use executer::history::History;
use executer::journal;
use executer::look::{Painter, Scene, Tone, BAR_H, BAR_W, LEFT, RISE, SHAKE, SURFACE_H, SURFACE_W};
use executer::paint::Canvas;
use executer::suggest::{self, Programs, Take};
use executer::target::{self, Target, Way};
use executer::words::Words;
use executer::xkb::{self, Keys};

// KWin answers in a few milliseconds; past this, launch without the token
const TOKEN_WAIT: Duration = Duration::from_millis(300);
const APPEAR: Duration = Duration::from_millis(180);
const VANISH: Duration = Duration::from_millis(120);
const SHAKING: Duration = Duration::from_millis(320);
// the bar's own edges sit this far from the left and the bottom of the screen
const GAP: f32 = 24.0;
const BTN_LEFT: u32 = 0x110;

const K_BACKSPACE: u32 = 0xff08;
const K_TAB: u32 = 0xff09;
const K_RETURN: u32 = 0xff0d;
const K_ESCAPE: u32 = 0xff1b;
const K_HOME: u32 = 0xff50;
const K_LEFT: u32 = 0xff51;
const K_UP: u32 = 0xff52;
const K_RIGHT: u32 = 0xff53;
const K_DOWN: u32 = 0xff54;
const K_END: u32 = 0xff57;
const K_INSERT: u32 = 0xff63;
const K_KP_ENTER: u32 = 0xff8d;
const K_KP_HOME: u32 = 0xff95;
const K_KP_LEFT: u32 = 0xff96;
const K_KP_UP: u32 = 0xff97;
const K_KP_RIGHT: u32 = 0xff98;
const K_KP_DOWN: u32 = 0xff99;
const K_KP_END: u32 = 0xff9c;
const K_KP_INSERT: u32 = 0xff9e;
const K_KP_DELETE: u32 = 0xff9f;
const K_DELETE: u32 = 0xffff;

const TEXT_TYPES: [&str; 6] = ["text/uri-list", "text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "TEXT", "STRING"];

fn fail(msg: &str) -> ! {
    eprintln!("executer : {msg}");
    std::process::exit(1);
}

struct Shared {
    _fd: OwnedFd,
    map: *mut u8,
    size: usize,
    pool: wl_shm_pool::WlShmPool,
}

fn shared(shm: &wl_shm::WlShm, size: usize, qh: &QueueHandle<App>) -> Shared {
    let fd = unsafe {
        let raw = libc::memfd_create(c"executer".as_ptr(), libc::MFD_CLOEXEC);
        if raw < 0 || libc::ftruncate(raw, size as libc::off_t) != 0 {
            fail("mémoire partagée impossible");
        }
        OwnedFd::from_raw_fd(raw)
    };
    let map = unsafe {
        libc::mmap(std::ptr::null_mut(), size, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd.as_raw_fd(), 0)
    };
    if map == libc::MAP_FAILED {
        fail("mémoire partagée impossible");
    }
    let pool = shm.create_pool(fd.as_fd(), size as i32, qh, ());
    Shared { _fd: fd, map: map.cast(), size, pool }
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.pool.destroy();
        unsafe { libc::munmap(self.map.cast(), self.size) };
    }
}

struct Frame {
    buffer: wl_buffer::WlBuffer,
    offset: usize,
    busy: bool,
}

/// Test settings, never used from the shortcut.
#[derive(Default)]
struct Trial {
    show_for: Option<Duration>,
    text: Option<String>,
    sudo: bool,
    wrong: bool,
}

struct App {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    viewporter: Option<wp_viewporter::WpViewporter>,
    scales: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    cursor_shapes: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
    data_devices: Option<wl_data_device_manager::WlDataDeviceManager>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    data_device: Option<wl_data_device::WlDataDevice>,
    surface: Option<wl_surface::WlSurface>,
    layer: Option<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1>,
    view: Option<wp_viewport::WpViewport>,
    memory: Option<Shared>,
    frames: Vec<Frame>,
    canvas: Canvas,
    painter: Painter,
    configured: bool,

    field: Field,
    history: History,
    keys: Keys,
    home: PathBuf,
    path: String,
    offers: Vec<(wl_data_offer::WlDataOffer, Vec<String>)>,
    clipboard: Option<(wl_data_offer::WlDataOffer, Vec<String>)>,
    prefilled: bool,
    words: Words,
    suggestion: Option<String>,
    calc: bool,
    /// What the line is worth, when it is a sum: shown after it, and Enter copies it.
    answer: Option<String>,
    programs: Programs,

    sudo: bool,
    wrong: bool,
    repeat: Option<(u32, Instant)>,
    rate: i32,
    delay: Duration,
    dragging: bool,
    pointer_x: f32,

    shown: Option<Instant>,
    shake: Option<Instant>,
    closing: Option<Instant>,
    was_moving: bool,
    dirty: bool,
    frame_asked: Option<Instant>,
    done: bool,
    trial: Trial,
    trace: bool,
    activation: Option<xdg_activation_v1::XdgActivationV1>,
    serial: u32,
    pending: Option<Pending>,
    qh: QueueHandle<App>,
    born: Instant,
}

/// Enter was pressed: waiting for KWin's token before launching.
struct Pending {
    found: Target,
    way: Way,
    typed: String,
    asked: Instant,
}

fn millis(since: Instant) -> journal::V {
    (since.elapsed().as_secs_f64() * 1000.0).into()
}

// kept apart so that it stays vectorised whatever surrounds it
#[inline(never)]
fn fade(from: &[u32], to: &mut [u32], factor: u32) {
    if factor >= 256 {
        return to.copy_from_slice(from);
    }
    for (t, &p) in to.iter_mut().zip(from) {
        *t = ((p >> 8 & 0x00ff_00ff) * factor & 0xff00_ff00) | ((p & 0x00ff_00ff) * factor >> 8 & 0x00ff_00ff);
    }
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn share(from: Instant, now: Instant, length: Duration) -> f32 {
    (now.saturating_duration_since(from).as_secs_f32() / length.as_secs_f32()).min(1.0)
}

/// Reads one clipboard offer; gives up after 300 ms rather than hang the bar.
fn receive(offer: &wl_data_offer::WlDataOffer, mime: &str, conn: &Connection) -> Option<String> {
    let mut fds = [0; 2];
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return None;
    }
    let (read, write) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    offer.receive(mime.to_string(), write.as_fd());
    conn.flush().ok()?;
    drop(write);
    let deadline = Instant::now() + Duration::from_millis(300);
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let left = deadline.saturating_duration_since(Instant::now()).as_millis() as i32;
        let mut pfd = libc::pollfd { fd: read.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        if left == 0 || unsafe { libc::poll(&mut pfd, 1, left) } <= 0 {
            return None;
        }
        let n = unsafe { libc::read(read.as_raw_fd(), chunk.as_mut_ptr().cast(), chunk.len()) };
        if n < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return None;
        }
        if n == 0 || out.len() > 1 << 16 {
            break;
        }
        out.extend_from_slice(&chunk[..n as usize]);
    }
    String::from_utf8(out).ok()
}

fn to_clipboard(text: &str) -> std::io::Result<()> {
    Command::new("wl-copy").arg("--").arg(text).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop)
}

// a file or a program with the same name comes first
fn worth(line: &str, home: &Path, path: &str) -> Option<String> {
    calc::answer(line).filter(|_| target::understand(line, home, path).is_none())
}

impl App {
    fn say(&self, what: &str) {
        if self.trace {
            eprintln!("executer : {what}");
        }
    }

    fn open(&mut self, qh: &QueueHandle<App>) {
        let compositor = self.compositor.as_ref().unwrap_or_else(|| fail("le compositeur n'offre pas wl_compositor"));
        let layer_shell = self.layer_shell.as_ref().unwrap_or_else(|| fail("le compositeur n'offre pas layer-shell"));
        let viewporter = self.viewporter.as_ref().unwrap_or_else(|| fail("le compositeur n'offre pas wp_viewporter"));
        let surface = compositor.create_surface(qh, ());
        let layer = layer_shell.get_layer_surface(&surface, None, zwlr_layer_shell_v1::Layer::Overlay, "executer".into(), qh, ());
        layer.set_size(SURFACE_W as u32, SURFACE_H as u32);
        layer.set_anchor(zwlr_layer_surface_v1::Anchor::Bottom | zwlr_layer_surface_v1::Anchor::Left);
        layer.set_margin(0, 0, (GAP - (SURFACE_H - BAR_H)) as i32, (GAP - LEFT) as i32);
        layer.set_exclusive_zone(0);
        // on demand: a click on another window takes the keyboard away, and that closes the bar
        layer.set_keyboard_interactivity(if self.trial.show_for.is_some() {
            zwlr_layer_surface_v1::KeyboardInteractivity::None
        } else if layer_shell.version() >= 4 {
            zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand
        } else {
            zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive
        });
        let view = viewporter.get_viewport(&surface, qh, ());
        view.set_destination(SURFACE_W as i32, SURFACE_H as i32);
        if let Some(scales) = &self.scales {
            scales.get_fractional_scale(&surface, qh, ());
        }
        let region = compositor.create_region(qh, ());
        if self.trial.show_for.is_none() {
            region.add(LEFT as i32, 0, BAR_W as i32, BAR_H as i32);
        }
        surface.set_input_region(Some(&region));
        region.destroy();
        surface.commit();
        self.surface = Some(surface);
        self.layer = Some(layer);
        self.view = Some(view);
    }

    fn allocate(&mut self, qh: &QueueHandle<App>) {
        for f in self.frames.drain(..) {
            f.buffer.destroy();
        }
        let (width, height) = self.painter.pixels();
        let bytes = width * height * 4;
        let shm = self.shm.as_ref().unwrap_or_else(|| fail("le compositeur n'offre pas wl_shm"));
        let memory = shared(shm, bytes * 2, qh);
        for i in 0..2 {
            let buffer = memory.pool.create_buffer(
                (i * bytes) as i32,
                width as i32,
                height as i32,
                (width * 4) as i32,
                wl_shm::Format::Argb8888,
                qh,
                i,
            );
            self.frames.push(Frame { buffer, offset: i * bytes, busy: false });
        }
        self.memory = Some(memory);
        self.canvas = Canvas::new(width, height);
        self.dirty = true;
    }

    fn tone(&self) -> Tone {
        if self.sudo || self.trial.sudo {
            Tone::Sudo
        } else if self.wrong {
            Tone::Wrong
        } else {
            Tone::Calm
        }
    }

    fn moving(&self, now: Instant) -> bool {
        self.shown.is_none_or(|s| now - s < APPEAR)
            || self.closing.is_some()
            || self.shake.is_some_and(|s| now - s < SHAKING)
    }

    // (dx, dy, opacity)
    fn motion(&self, now: Instant) -> (f32, f32, f32) {
        let appear = ease(self.shown.map_or(0.0, |s| share(s, now, APPEAR)));
        let mut opacity = appear;
        if let Some(since) = self.closing {
            let left = 1.0 - share(since, now, VANISH);
            opacity *= left * left;
        }
        let dx = self.shake.map_or(0.0, |s| {
            let t = share(s, now, SHAKING);
            SHAKE * (t * 3.0 * std::f32::consts::TAU).sin() * (1.0 - t)
        });
        (dx, RISE * (1.0 - appear), opacity)
    }

    fn draw(&mut self, qh: &QueueHandle<App>) {
        if !self.configured || self.done {
            return;
        }
        let now = Instant::now();
        if self.closing.is_some_and(|since| now - since >= VANISH) {
            self.done = true;
            return;
        }
        // a frame callback that never comes (screen off) must not freeze the bar
        if self.frame_asked.is_some_and(|t| now - t < Duration::from_millis(100)) {
            return;
        }
        let moving = self.moving(now);
        if !(self.dirty || moving || self.was_moving) {
            return;
        }
        let Some(free) = self.frames.iter().position(|f| !f.busy) else { return };
        let (dx, dy, opacity) = self.motion(now);
        let tone = self.tone();
        let ghost = match &self.answer {
            Some(a) if self.field.text.trim_end().ends_with('=') => format!(" {a}"),
            Some(a) => format!(" = {a}"),
            None => self.ghost().to_string(),
        };
        let scene = Scene {
            text: &self.field.text,
            cursor: self.field.cursor,
            selection: self.field.selection(),
            ghost: &ghost,
            tone,
            dx,
            dy,
        };
        self.painter.paint(&scene, &mut self.canvas);

        let factor = (opacity * 256.0) as u32;
        let memory = self.memory.as_ref().expect("memory");
        let pixels = &self.canvas.pixels;
        let target = unsafe { std::slice::from_raw_parts_mut(memory.map.add(self.frames[free].offset).cast::<u32>(), pixels.len()) };
        fade(pixels, target, factor);
        let surface = self.surface.as_ref().expect("surface");
        surface.attach(Some(&self.frames[free].buffer), 0, 0);
        surface.damage_buffer(0, 0, self.canvas.width as i32, self.canvas.height as i32);
        if moving {
            surface.frame(qh, ());
            self.frame_asked = Some(now);
        }
        surface.commit();
        self.frames[free].busy = true;
        if self.shown.is_none() {
            self.shown = Some(now);
            journal::noter("ouverture", &[("ms", millis(self.born)), ("prerempli", (!self.field.text.is_empty()).into())]);
        }
        self.was_moving = moving;
        self.dirty = false;
    }

    /// How long the loop may sleep: forever, unless a key repeats or something moves.
    fn wait(&self) -> i32 {
        let now = Instant::now();
        // rounded up: waking a hair early would only spin until the deadline
        let until = |at: Instant| at.saturating_duration_since(now).as_micros().div_ceil(1000) as i32;
        let mut ms = -1;
        let mut sooner = |m: i32| ms = if ms < 0 { m } else { ms.min(m) };
        if let Some((_, at)) = self.repeat {
            sooner(until(at));
        }
        if self.moving(now) || self.was_moving {
            sooner(50);
        }
        if let Some(p) = &self.pending {
            sooner(until(p.asked + TOKEN_WAIT));
        }
        if let (Some(pause), Some(shown), None) = (self.trial.show_for, self.shown, self.closing) {
            sooner(until(shown + pause));
        }
        ms
    }

    fn close(&mut self) {
        if self.closing.is_none() {
            self.closing = Some(Instant::now());
            self.repeat = None;
            journal::noter("fermeture", &[("ms", millis(self.born)), ("texte", (!self.field.text.is_empty()).into())]);
            self.say(&format!("ferme « {} » {:?}", self.field.text, self.suggestion));
        }
    }

    fn refuse(&mut self) {
        self.say(&format!("introuvable « {} »", self.field.text));
        self.wrong = true;
        self.shake = Some(Instant::now());
        self.dirty = true;
    }

    fn run(&mut self, way: Way) {
        let typed = self.field.text.trim().to_string();
        if typed.is_empty() || self.closing.is_some() {
            return;
        }
        if typed.eq_ignore_ascii_case("exit") {
            return self.close();
        }
        if let Some(answer) = &self.answer {
            if let Err(e) = to_clipboard(answer) {
                journal::erreur("copie_ratee", &[]);
                self.say(&e.to_string());
                return self.refuse();
            }
            journal::noter("calcul", &[]);
            self.say(&format!("copie « {answer} »"));
            self.history.remember(&typed);
            return self.close();
        }
        let typed = target::tidy(&typed, &self.home, &self.path).to_string();
        let line = self.words.expand(&typed).or_else(|| self.words.expand(target::cut_ends(&typed))).unwrap_or_else(|| typed.clone());
        let Some((found, way)) = target::decide(&line, way, &self.home, &self.path) else {
            journal::noter("rien_trouve", &[("longueur", typed.chars().count().into())]);
            return self.refuse();
        };
        // the window that opens may only come to the front with a token that KWin gives to
        // whoever has the keyboard: the bar, right now
        match (&self.activation, &self.surface, &self.seat) {
            (Some(activation), Some(surface), Some(seat)) => {
                let token = activation.get_activation_token(&self.qh, ());
                token.set_serial(self.serial, seat);
                token.set_surface(surface);
                token.commit();
                self.pending = Some(Pending { found, way, typed, asked: Instant::now() });
            }
            _ => self.start(found, way, &typed, None),
        }
    }

    fn start(&mut self, found: Target, way: Way, typed: &str, token: Option<&str>) {
        self.say(&format!("ouvre {found:?} {way:?}{}", if token.is_some() { " avec jeton" } else { " sans jeton" }));
        // the kind of thing opened, never what was typed
        let kind = match &found {
            Target::Folder(_) => "dossier",
            Target::File(_) => "fichier",
            Target::Program(_) => "programme",
            Target::Link(_) => "lien",
            Target::Command(_) => "commande",
        };
        let how = match way {
            Way::Plain => "simple",
            Way::Terminal => "konsole",
            Way::Admin => "admin",
        };
        let asked = Instant::now();
        let launched = target::launch(&found, way, &self.home, token);
        let details = [("genre", kind.into()), ("facon", how.into()), ("jeton", token.is_some().into()), ("ms", millis(asked))];
        if let Err(e) = launched {
            journal::erreur("lancement_rate", &details);
            self.say(&e.to_string());
            return self.refuse();
        }
        journal::noter("lancement", &details);
        self.history.remember(typed);
        self.close();
    }

    fn give_up_token(&mut self) {
        if self.pending.as_ref().is_some_and(|p| p.asked.elapsed() >= TOKEN_WAIT) {
            let p = self.pending.take().expect("pending");
            self.start(p.found, p.way, &p.typed, None);
        }
    }

    fn read_clipboard(&self, conn: &Connection) -> Option<(String, bool)> {
        let (offer, types) = self.clipboard.as_ref()?;
        let mime = TEXT_TYPES.iter().find(|m| types.iter().any(|t| t == *m))?;
        Some((receive(offer, mime, conn)?, *mime == "text/uri-list"))
    }

    fn paste(&mut self, conn: &Connection) {
        if let Some((raw, uri)) = self.read_clipboard(conn) {
            let line = target::from_clipboard(&raw, uri);
            if !line.is_empty() {
                self.field.insert(target::tidy(&line, &self.home, &self.path));
            }
        }
    }

    // 7a: a path or a link already copied is in the line, selected, when the bar opens
    fn prefill(&mut self, conn: &Connection) {
        if !self.field.text.is_empty() {
            return;
        }
        let Some((raw, uri)) = self.read_clipboard(conn) else { return };
        if !uri && raw.trim().contains('\n') {
            return;
        }
        let line = target::from_clipboard(&raw, uri);
        let line = target::tidy(&line, &self.home, &self.path);
        if target::worth_offering(line) {
            self.say(&format!("presse-papiers {line}"));
            self.field.set(&line, true);
            self.refresh_suggestion();
            self.dirty = true;
        }
    }

    fn copy(&self) {
        if let Some(s) = self.field.selected() {
            let _ = to_clipboard(s);
        }
    }

    fn refresh_suggestion(&mut self) {
        self.answer = if self.calc { worth(&self.field.text, &self.home, &self.path) } else { None };
        if self.answer.is_some() {
            self.suggestion = None;
            return;
        }
        self.suggestion = suggest::suggest(&self.field.text, self.history.lines(), &self.words, &self.home, &self.path, &mut self.programs);
    }

    /// Only shown with the cursor at the end and nothing selected, as in fish.
    fn ghost(&self) -> &str {
        match &self.suggestion {
            Some(full) if self.field.selection().is_none() && self.field.cursor == self.field.text.len() => {
                let typed = self.field.text.chars().count();
                full.char_indices().nth(typed).map_or("", |(i, _)| &full[i..])
            }
            _ => "",
        }
    }

    fn accept(&mut self, take: Take) -> bool {
        if self.ghost().is_empty() {
            return false;
        }
        let Some(full) = &self.suggestion else { return false };
        let line = suggest::accepted(&self.field.text, full, take);
        self.say(&format!("suggestion prise « {line} »"));
        self.field.set(&line, false);
        true
    }

    /// Returns whether holding the key should repeat it.
    fn key(&mut self, key: u32, conn: &Connection) -> bool {
        let press = self.keys.press(key);
        let ctrl = self.keys.held(xkb::CTRL);
        let shift = self.keys.held(xkb::SHIFT);
        let before = self.field.text.clone();
        let mut repeats = true;
        let mut browsing = false;
        match press.sym {
            K_ESCAPE => {
                self.close();
                repeats = false;
            }
            K_RETURN | K_KP_ENTER => {
                self.run(if shift {
                    Way::Admin
                } else if ctrl {
                    Way::Terminal
                } else {
                    Way::Plain
                });
                repeats = false;
            }
            K_BACKSPACE => self.field.backspace(ctrl),
            K_DELETE | K_KP_DELETE => self.field.delete(ctrl),
            K_LEFT | K_KP_LEFT => self.field.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            // at the end of the line, → writes the next word of the grey suggestion: the
            // command, then each argument (Ctrl+→ smaller pieces)
            K_RIGHT | K_KP_RIGHT => {
                if shift || !self.accept(if ctrl { Take::Word } else { Take::Arg }) {
                    self.field.go(if ctrl { Move::WordRight } else { Move::Right }, shift);
                }
            }
            K_TAB => {
                self.accept(Take::All);
                repeats = false;
            }
            K_HOME | K_KP_HOME => self.field.go(Move::Home, shift),
            K_END | K_KP_END => {
                if shift || !self.accept(Take::All) {
                    self.field.go(Move::End, shift);
                }
            }
            K_UP | K_KP_UP => {
                browsing = true;
                if let Some(line) = self.history.older(&self.field.text).map(str::to_string) {
                    self.field.set(&line, false);
                }
            }
            K_DOWN | K_KP_DOWN => {
                browsing = true;
                if let Some(line) = self.history.newer().map(str::to_string) {
                    self.field.set(&line, false);
                }
            }
            K_INSERT | K_KP_INSERT if shift => {
                self.paste(conn);
                repeats = false;
            }
            K_INSERT | K_KP_INSERT if ctrl => {
                self.copy();
                repeats = false;
            }
            sym if ctrl => {
                repeats = false;
                match xkb::lower(sym) {
                    0x61 => self.field.select_all(),
                    0x63 => self.copy(),
                    0x78 => {
                        self.copy();
                        self.field.take_selection();
                    }
                    0x76 => self.paste(conn),
                    _ => {}
                }
            }
            _ => {
                let text: String = press.text.chars().filter(|c| !c.is_control()).collect();
                if text.is_empty() {
                    repeats = false;
                } else {
                    self.field.insert(&text);
                }
            }
        }
        if self.field.text != before {
            self.wrong = false;
            if !browsing {
                self.history.forget_place();
            }
            self.refresh_suggestion();
        }
        self.dirty = true;
        repeats
    }

    fn tick(&mut self, conn: &Connection) {
        let Some((key, at)) = self.repeat else { return };
        let now = Instant::now();
        if now < at || self.rate <= 0 {
            return;
        }
        let step = Duration::from_millis(1000 / self.rate.max(1) as u64);
        self.repeat = Some((key, at.max(now - step) + step));
        self.key(key, conn);
    }

    fn shut(&mut self) {
        for f in self.frames.drain(..) {
            f.buffer.destroy();
        }
        if let Some(v) = self.view.take() {
            v.destroy();
        }
        if let Some(l) = self.layer.take() {
            l.destroy();
        }
        if let Some(s) = self.surface.take() {
            s.destroy();
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for App {
    fn event(app: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let wl_registry::Event::Global { name, interface, version } = event else { return };
        match interface.as_str() {
            "wl_compositor" => app.compositor = Some(registry.bind(name, version.min(4), qh, ())),
            "wl_shm" => app.shm = Some(registry.bind(name, 1, qh, ())),
            "zwlr_layer_shell_v1" => app.layer_shell = Some(registry.bind(name, version.min(4), qh, ())),
            "wp_viewporter" => app.viewporter = Some(registry.bind(name, 1, qh, ())),
            "wp_fractional_scale_manager_v1" => app.scales = Some(registry.bind(name, 1, qh, ())),
            "wp_cursor_shape_manager_v1" => app.cursor_shapes = Some(registry.bind(name, 1, qh, ())),
            "wl_data_device_manager" => app.data_devices = Some(registry.bind(name, version.min(3), qh, ())),
            "xdg_activation_v1" => app.activation = Some(registry.bind(name, 1, qh, ())),
            "wl_seat" if app.seat.is_none() => app.seat = Some(registry.bind(name, version.min(5), qh, ())),
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for App {
    fn event(app: &mut Self, seat: &wl_seat::WlSeat, event: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let wl_seat::Event::Capabilities { capabilities: WEnum::Value(caps) } = event else { return };
        if caps.contains(wl_seat::Capability::Pointer) && app.pointer.is_none() {
            app.pointer = Some(seat.get_pointer(qh, ()));
        }
        if caps.contains(wl_seat::Capability::Keyboard) && app.keyboard.is_none() {
            app.keyboard = Some(seat.get_keyboard(qh, ()));
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for App {
    fn event(app: &mut Self, _: &wl_keyboard::WlKeyboard, event: wl_keyboard::Event, _: &(), conn: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_keyboard::Event::Keymap { fd, size, .. } => app.keys.set_keymap(fd, size),
            wl_keyboard::Event::Enter { .. } => app.say("clavier"),
            wl_keyboard::Event::Leave { .. } => {
                app.say("clavier parti");
                app.close();
            }
            wl_keyboard::Event::Modifiers { mods_depressed, mods_latched, mods_locked, group, .. } => {
                app.keys.modifiers(mods_depressed, mods_latched, mods_locked, group);
                let sudo = app.keys.held(xkb::SHIFT);
                if sudo != app.sudo {
                    app.sudo = sudo;
                    app.dirty = true;
                }
            }
            wl_keyboard::Event::Key { serial, key, state: WEnum::Value(state), .. } => {
                if state == wl_keyboard::KeyState::Pressed {
                    app.serial = serial;
                    if app.closing.is_none() && app.pending.is_none() {
                        let again = app.key(key, conn) && app.keys.repeats(key);
                        app.repeat = again.then(|| (key, Instant::now() + app.delay));
                    }
                } else if app.repeat.is_some_and(|(k, _)| k == key) {
                    app.repeat = None;
                }
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                app.rate = rate;
                app.delay = Duration::from_millis(delay.max(0) as u64);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for App {
    fn event(app: &mut Self, pointer: &wl_pointer::WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        match event {
            wl_pointer::Event::Enter { serial, surface_x, .. } => {
                app.pointer_x = surface_x as f32;
                if let Some(shapes) = &app.cursor_shapes {
                    let device = shapes.get_pointer(pointer, qh, ());
                    device.set_shape(serial, wp_cursor_shape_device_v1::Shape::Text);
                    device.destroy();
                }
            }
            wl_pointer::Event::Motion { surface_x, .. } => {
                app.pointer_x = surface_x as f32;
                if app.dragging {
                    let at = app.painter.index_at(&app.field.text, app.pointer_x);
                    app.field.drag(at);
                    app.dirty = true;
                }
            }
            wl_pointer::Event::Button { button: BTN_LEFT, state: WEnum::Value(state), .. } => {
                app.dragging = state == wl_pointer::ButtonState::Pressed;
                if app.dragging {
                    let at = app.painter.index_at(&app.field.text, app.pointer_x);
                    app.field.press(at, app.keys.held(xkb::SHIFT));
                    app.dirty = true;
                }
            }
            wl_pointer::Event::Leave { .. } => app.dragging = false,
            _ => {}
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for App {
    fn event(app: &mut Self, _: &wl_data_device::WlDataDevice, event: wl_data_device::Event, _: &(), conn: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_data_device::Event::DataOffer { id } => app.offers.push((id, Vec::new())),
            wl_data_device::Event::Selection { id } => {
                if let Some((old, _)) = app.clipboard.take() {
                    old.destroy();
                }
                if let Some(id) = id {
                    if let Some(i) = app.offers.iter().position(|(o, _)| *o == id) {
                        app.clipboard = Some(app.offers.swap_remove(i));
                    }
                }
                for (o, _) in app.offers.drain(..) {
                    o.destroy();
                }
                if !app.prefilled {
                    app.prefilled = true;
                    app.prefill(conn);
                }
            }
            _ => {}
        }
    }

    event_created_child!(App, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for App {
    fn event(app: &mut Self, offer: &wl_data_offer::WlDataOffer, event: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            if let Some((_, types)) = app.offers.iter_mut().find(|(o, _)| o == offer) {
                types.push(mime_type);
            }
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for App {
    fn event(
        app: &mut Self,
        layer: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                layer.ack_configure(serial);
                if !app.configured {
                    app.configured = true;
                    app.allocate(qh);
                }
            }
            zwlr_layer_surface_v1::Event::Closed => app.done = true,
            _ => {}
        }
    }
}

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for App {
    fn event(
        app: &mut Self,
        _: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            let k = scale as f32 / 120.0;
            if (k - app.painter.scale()).abs() > 0.01 {
                app.painter.rescale(k);
                if let Some(file) = scale_file() {
                    let _ = fs::write(file, k.to_string());
                }
                if app.configured {
                    app.allocate(qh);
                }
            }
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, usize> for App {
    fn event(app: &mut Self, _: &wl_buffer::WlBuffer, event: wl_buffer::Event, index: &usize, _: &Connection, _: &QueueHandle<Self>) {
        if let (wl_buffer::Event::Release, Some(frame)) = (event, app.frames.get_mut(*index)) {
            frame.busy = false;
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for App {
    fn event(app: &mut Self, _: &wl_callback::WlCallback, event: wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_callback::Event::Done { .. } = event {
            app.frame_asked = None;
        }
    }
}

delegate_noop!(App: wl_compositor::WlCompositor);
delegate_noop!(App: wl_shm_pool::WlShmPool);
delegate_noop!(App: wl_region::WlRegion);
delegate_noop!(App: wp_viewporter::WpViewporter);
delegate_noop!(App: wp_viewport::WpViewport);
delegate_noop!(App: zwlr_layer_shell_v1::ZwlrLayerShellV1);
delegate_noop!(App: wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);
delegate_noop!(App: wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(App: wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);
delegate_noop!(App: wl_data_device_manager::WlDataDeviceManager);
delegate_noop!(App: xdg_activation_v1::XdgActivationV1);

impl Dispatch<xdg_activation_token_v1::XdgActivationTokenV1, ()> for App {
    fn event(
        app: &mut Self,
        token: &xdg_activation_token_v1::XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token: value } = event {
            token.destroy();
            if let Some(p) = app.pending.take() {
                app.start(p.found, p.way, &p.typed, Some(&value));
            }
        }
    }
}
delegate_noop!(App: ignore wl_shm::WlShm);
delegate_noop!(App: ignore wl_surface::WlSurface);

fn runtime_file(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join(name))
}

fn scale_file() -> Option<PathBuf> {
    runtime_file("executer.echelle")
}

// a second Meta+R while the bar is open does nothing
fn only_one() -> Option<File> {
    let lock = File::create(runtime_file("executer.verrou")?).ok()?;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        std::process::exit(0);
    }
    Some(lock)
}

fn history_file(home: &Path) -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".local/state"))
        .join("executer/historique")
}

fn config_file(home: &Path, name: &str) -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"))
        .join("executer")
        .join(name)
}

// sums are off until this file exists
fn switch(file: &Path, on: bool) {
    let done = if on {
        file.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(file, ""))
    } else {
        fs::remove_file(file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
    };
    done.unwrap_or_else(|e| fail(&e.to_string()));
    println!("calculs {}", if on { "allumés" } else { "éteints" });
}

fn usage() -> ! {
    fail("usage : executer [--essai ms [--texte t] [--maj] [--faux]] | [--quoi|--ouvrir ligne [--ctrl|--maj]] | [--calculs oui|non]")
}

fn main() {
    let born = Instant::now();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into()));
    // programs in ~/.local/bin must be found, even when KDE was started without it in PATH
    let mut path = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into());
    let local = home.join(".local/bin");
    if !path.split(':').any(|d| Path::new(d) == local) {
        path = format!("{}:{path}", local.display());
        std::env::set_var("PATH", &path);
    }
    let trace = std::env::var_os("EXECUTER_TRACE").is_some();
    std::env::remove_var("EXECUTER_TRACE");

    let calc_file = config_file(&home, "calculs");
    let mut trial = Trial::default();
    let mut args = std::env::args().skip(1);
    let mut only = None;
    let mut way = Way::Plain;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--essai" => trial.show_for = Some(Duration::from_millis(args.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| usage()))),
            "--texte" => trial.text = Some(args.next().unwrap_or_else(|| usage())),
            "--maj" => {
                trial.sudo = true;
                way = Way::Admin;
            }
            "--ctrl" => way = Way::Terminal,
            "--faux" => trial.wrong = true,
            "--quoi" | "--ouvrir" => only = Some((a == "--ouvrir", args.next().unwrap_or_else(|| usage()))),
            "--calculs" => {
                let on = match args.next().as_deref() {
                    Some("oui") => true,
                    Some("non") => false,
                    _ => usage(),
                };
                return switch(&calc_file, on);
            }
            _ => usage(),
        }
    }
    let calc = calc_file.exists();

    let words = Words::load(&config_file(&home, "mots"));
    // the same choices as Enter, without the bar: for tests and scripts
    if let Some((launch, line)) = only {
        if let Some(answer) = worth(&line, &home, &path).filter(|_| calc) {
            println!("Calcul({answer:?})");
            if launch {
                to_clipboard(&answer).unwrap_or_else(|e| fail(&e.to_string()));
            }
            return;
        }
        let line = words.expand(&line).or_else(|| words.expand(target::cut_ends(&line))).unwrap_or(line);
        let found = target::decide(&line, way, &home, &path);
        println!("{found:?}");
        match found {
            Some((t, way)) if launch => {
                if let Err(e) = target::launch(&t, way, &home, None) {
                    fail(&e.to_string());
                }
            }
            Some(_) => {}
            None => std::process::exit(1),
        }
        return;
    }

    let _lock = if trial.show_for.is_none() { only_one() } else { None };
    if trial.show_for.is_none() {
        journal::ouvrir("executer", env!("CARGO_PKG_VERSION"));
    }
    let k = scale_file().and_then(|f| fs::read_to_string(f).ok()).and_then(|s| s.trim().parse().ok()).unwrap_or(1.0);
    let painter = Painter::new(k).unwrap_or_else(|| fail("aucune police à chasse fixe lisible"));
    let keys = Keys::new().unwrap_or_else(|| fail("libxkbcommon ne démarre pas"));

    let conn = Connection::connect_to_env().unwrap_or_else(|e| fail(&format!("pas de session Wayland : {e}")));
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let mut field = Field::default();
    if let Some(t) = &trial.text {
        field.set(t, false);
    }
    let mut app = App {
        compositor: None,
        shm: None,
        layer_shell: None,
        viewporter: None,
        scales: None,
        cursor_shapes: None,
        data_devices: None,
        seat: None,
        pointer: None,
        keyboard: None,
        data_device: None,
        surface: None,
        layer: None,
        view: None,
        memory: None,
        frames: Vec::new(),
        canvas: Canvas::new(0, 0),
        painter,
        configured: false,
        field,
        history: History::load(Some(history_file(&home))),
        keys,
        home,
        path,
        offers: Vec::new(),
        clipboard: None,
        prefilled: false,
        words,
        suggestion: None,
        calc,
        answer: None,
        programs: Programs::default(),
        sudo: false,
        wrong: trial.wrong,
        repeat: None,
        rate: 25,
        delay: Duration::from_millis(600),
        dragging: false,
        pointer_x: 0.0,
        shown: None,
        shake: None,
        closing: None,
        was_moving: false,
        dirty: false,
        frame_asked: None,
        done: false,
        trial,
        trace,
        activation: None,
        serial: 0,
        pending: None,
        qh: qh.clone(),
        born,
    };

    app.refresh_suggestion();
    conn.display().get_registry(&qh, ());
    if queue.roundtrip(&mut app).is_err() {
        fail("le compositeur ne répond pas");
    }
    if let (Some(manager), Some(seat)) = (&app.data_devices, &app.seat) {
        app.data_device = Some(manager.get_data_device(seat, &qh, ()));
    }
    app.open(&qh);

    while !app.done {
        app.draw(&qh);
        if app.done {
            break;
        }
        if app.wrong && app.trial.wrong && app.shake.is_none() && app.shown.is_some() {
            app.shake = Some(Instant::now());
        }
        let _ = conn.flush();
        let Some(guard) = queue.prepare_read() else {
            if queue.dispatch_pending(&mut app).is_err() {
                fail("connexion au compositeur perdue");
            }
            continue;
        };
        let mut pfd = libc::pollfd { fd: guard.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
        if unsafe { libc::poll(&mut pfd, 1, app.wait()) } > 0 {
            if guard.read().is_err() {
                fail("connexion au compositeur perdue");
            }
        } else {
            drop(guard);
        }
        if queue.dispatch_pending(&mut app).is_err() {
            fail("connexion au compositeur perdue");
        }
        app.tick(&conn);
        app.give_up_token();
        if let (Some(pause), Some(shown)) = (app.trial.show_for, app.shown) {
            if shown.elapsed() >= pause {
                app.close();
            }
        }
    }
    app.shut();
    let _ = queue.roundtrip(&mut app);
}
