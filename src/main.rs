#![windows_subsystem = "windows"]
#![allow(clippy::too_many_arguments)]
//! SnazzAMP: skinned windows (player, equalizer, playlist, radio) that stick
//! to each other like magnets.

mod audio;
mod draw;
mod gfx;
mod midi;
mod net;
#[cfg(windows)]
mod shell;
mod skin;
#[cfg(windows)]
mod smtc;
mod state;
mod tags;
#[cfg(windows)]
mod win;

#[cfg(not(windows))]
#[path = "desktop.rs"]
mod win;

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
#[cfg(windows)]
use winit::platform::windows::WindowAttributesExtWindows;
#[cfg(windows)]
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{CursorIcon, Fullscreen, Icon, Window, WindowAttributes, WindowId, WindowLevel};

use draw::{controls, pl_geo, pl_limits, rd_geo, rd_limits, slider_val, EQ, MAIN, PL, RD};
use gfx::{Canvas, Fonts, Rect};
use skin::Skin;
use state::{Config, Hit, Play, State};
use win::MenuItem;

fn native_handle(window: &Window) -> isize {
    #[cfg(windows)]
    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) {
        return handle.hwnd.get();
    }
    let _ = window;
    0
}

fn owned_window(attrs: WindowAttributes, owner: isize) -> WindowAttributes {
    #[cfg(windows)]
    {
        attrs.with_skip_taskbar(true).with_owner_window(owner)
    }
    #[cfg(not(windows))]
    {
        let _ = owner;
        attrs
    }
}

fn open_external(path: impl AsRef<std::ffi::OsStr>) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(path).spawn();
}

/// How close (screen pixels) an edge must come before it snaps.
const SNAP: i32 = 14;
/// Number of skinned windows.
const NW: usize = 4;
const SCALES: [f32; 5] = [0.4, 0.5, 0.625, 0.75, 1.0];

struct Opts {
    paths: Vec<PathBuf>,
    /// test mode: play a few seconds, save pictures of the windows here, quit
    snapshot: Option<PathBuf>,
    wait: f32,
    volume: Option<f32>,
    scale: Option<f32>,
    demo: bool,
    /// test mode: drags and resizes the windows by itself and checks the result
    selftest: bool,
    /// test mode: jump to this second shortly after the start
    seek: Option<f64>,
    /// test mode: open the About window / the full-screen visualizer at the start
    about: bool,
    full: bool,
    vis: Option<u8>,
    /// test mode: jump to the last seconds of every track, to run through a whole list
    ends: bool,
    /// test mode: reconnect the sound output after this many seconds
    reopen: Option<f32>,
    /// test mode: open the radio window and search for this
    radio: Option<String>,
    /// test mode: play the first station found
    radio_play: bool,
    /// test mode: seconds of crossfade
    xfade: Option<u32>,
    /// test mode: start in mini mode / with the track info window
    mini: bool,
    info: bool,
    /// test mode: record the station into this folder
    record: Option<PathBuf>,
    /// add the files to the list instead of replacing it
    enqueue: bool,
    /// test mode: use the snapshot folder for the "only one SnazzAMP" notes
    single: bool,
    /// test mode: a skin folder, and a folder to write the skin template to
    skin: Option<PathBuf>,
    template: Option<PathBuf>,
    /// test mode: look for an update as if this were the given version
    update_test: Option<String>,
    /// test mode: fetch and check the update into this folder, run nothing
    update_fetch: Option<PathBuf>,
    /// test mode: make the tray icon and taskbar buttons, hide to the tray and come back
    shell_test: bool,
    /// test mode: change the tags of the file in the info window and save them
    tag_test: bool,
}

/// The tag editor of the info window while it is open.
struct TagEdit {
    fields: [String; 6],
    focus: usize,
    cover: tags::Cover,
    note: String,
}

const TAG_HINT: &str = "Tab: next field    Enter: save    Esc: cancel";

struct Win {
    window: Rc<Window>,
    _ctx: softbuffer::Context<Rc<Window>>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    canvas: Canvas,
    pos: (i32, i32),
    size: (i32, i32),
    visible: bool,
    hwnd: isize,
}

impl Win {
    fn rect(&self) -> Rect {
        Rect::new(self.pos.0, self.pos.1, self.size.0, self.size.1)
    }
}

/// A row being dragged in the playlist.
struct ListDrag {
    row: usize,
    moved: bool,
    /// a click on an already selected row selects only that row, but not
    /// before the button is released: until then it may be a drag of them all
    pending_single: Option<usize>,
}

/// Slider magnet: within `th` pixels of the middle the value becomes exactly
/// the middle.  `travel` is the length of the slider's way in pixels.
fn magnet(v: f32, travel: i32, th: i32, off: bool) -> f32 {
    let th = th.min(travel / 8);
    if !off && ((v - 0.5) * travel as f32).abs() <= th as f32 {
        0.5
    } else {
        v
    }
}

fn new_win(el: &ActiveEventLoop, attrs: WindowAttributes, pos: (i32, i32), size: (i32, i32)) -> Win {
    let window = Rc::new(el.create_window(attrs).expect("cannot create window"));
    let hwnd = native_handle(&window);
    let ctx = softbuffer::Context::new(window.clone()).expect("softbuffer context");
    let surface = softbuffer::Surface::new(&ctx, window.clone()).expect("softbuffer surface");
    Win {
        window,
        _ctx: ctx,
        surface,
        canvas: Canvas::new(size.0, size.1),
        pos,
        size,
        visible: true,
        hwnd,
    }
}

/// Makes the canvas as big as the window; false while the window has no area.
fn fit_canvas(w: &mut Win) -> bool {
    let size = w.window.inner_size();
    let (cw, ch) = (size.width as i32, size.height as i32);
    if cw <= 0 || ch <= 0 {
        return false;
    }
    if w.canvas.w != cw || w.canvas.h != ch {
        w.canvas = Canvas::new(cw, ch);
    }
    true
}

/// Shows the canvas in its window.
fn present(w: &mut Win) {
    let (Some(nw), Some(nh)) = (NonZeroU32::new(w.canvas.w as u32), NonZeroU32::new(w.canvas.h as u32)) else {
        return;
    };
    if w.surface.resize(nw, nh).is_ok() {
        if let Ok(mut buf) = w.surface.buffer_mut() {
            if buf.len() == w.canvas.px.len() {
                buf.copy_from_slice(&w.canvas.px);
            }
            let _ = buf.present();
        }
    }
}

fn save_png(c: &Canvas, file: &std::path::Path) -> bool {
    let bytes: Vec<u8> =
        c.px.iter()
            .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
            .collect();
    image::save_buffer(file, &bytes, c.w as u32, c.h as u32, image::ExtendedColorType::Rgb8).is_ok()
}

struct Press {
    win: usize,
    hit: Hit,
    cursor0: (i32, i32),
    pos0: [(i32, i32); NW],
    group: Vec<usize>,
    h0: i32,
    scale0: f32,
    width0: i32,
    inside: bool,
}

/// Two rectangles share a piece of an edge.
fn touching(a: Rect, b: Rect) -> bool {
    let h = a.x < b.right() && b.x < a.right();
    let v = a.y < b.bottom() && b.y < a.bottom();
    ((a.bottom() == b.y || b.bottom() == a.y) && h) || ((a.right() == b.x || b.right() == a.x) && v)
}

/// The magnet: how far to nudge the moving rectangles so an edge meets an
/// edge of a fixed rectangle or of the screen.
fn snap_delta(moving: &[Rect], fixed: &[Rect], work: Rect, th: i32) -> (i32, i32) {
    let (mut bx, mut by) = ((0, th + 1), (0, th + 1));
    let mut tx = |d: i32| {
        if d.abs() < bx.1 {
            bx = (d, d.abs());
        }
    };
    let mut ty = |d: i32| {
        if d.abs() < by.1 {
            by = (d, d.abs());
        }
    };
    for m in moving {
        tx(work.x - m.x);
        tx(work.right() - m.right());
        ty(work.y - m.y);
        ty(work.bottom() - m.bottom());
        for f in fixed {
            if m.y < f.bottom() + th && m.bottom() > f.y - th {
                tx(f.right() - m.x);
                tx(f.x - m.right());
                tx(f.x - m.x);
                tx(f.right() - m.right());
            }
            if m.x < f.right() + th && m.right() > f.x - th {
                ty(f.bottom() - m.y);
                ty(f.y - m.bottom());
                ty(f.y - m.y);
                ty(f.bottom() - m.bottom());
            }
        }
    }
    (bx.0, by.0)
}

struct App {
    opts: Opts,
    cfg: Config,
    wins: Vec<Win>,
    st: State,
    skin: Skin,
    fonts: Fonts,
    cursor: [(i32, i32); NW],
    press: Option<Press>,
    mods: ModifiersState,
    last_click: Option<(Instant, usize)>,
    next_tick: Instant,
    started: Instant,
    pl_h: i32,
    rd_h: i32,
    radio: net::Radio,
    radio_click: Option<(Instant, usize)>,
    ticks: u64,
    last_sec: u64,
    snapshot_done: bool,
    /// self test: stands in for the real mouse position
    fake_cursor: Option<(i32, i32)>,
    test_step: u32,
    test_log: String,
    test_ids: Vec<u64>,
    about: Option<Win>,
    about_cursor: (i32, i32),
    about_ok_down: bool,
    /// the full-screen visualizer
    full: Option<Win>,
    full_opened: Instant,
    last_vis_click: Option<Instant>,
    list_drag: Option<ListDrag>,
    ends_at: Option<u64>,
    /// the player shows only its title bar
    mini: bool,
    last_title_click: Option<Instant>,
    /// the track info window, what it shows, and the cover scaled for it
    info_win: Option<Win>,
    info_rows: Vec<(String, String)>,
    info_cover: Option<gfx::Image>,
    info_cursor: (i32, i32),
    /// the file the info window is about
    info_path: PathBuf,
    tag_edit: Option<TagEdit>,
    /// cover of the playing track for the full-screen visualizer: (file, picture)
    full_cover: Option<(PathBuf, Option<gfx::Image>)>,
    #[cfg(windows)]
    smtc: Option<smtc::Smtc>,
    /// tray icon and taskbar buttons
    #[cfg(windows)]
    shell: Option<shell::Shell>,
    tray: bool,
    close_to_tray: bool,
    /// all windows are hidden; the player lives in the tray
    in_tray: bool,
    record_done: bool,
    /// set while this is the one running SnazzAMP: other starts leave notes here
    instance: Option<Instance>,
    last_open: Option<Instant>,
    skin_name: String,
    skin_dir: Option<PathBuf>,
    check_updates: bool,
    update_rx: Option<std::sync::mpsc::Receiver<net::Update>>,
    /// the installer of the update on its way here
    fetch_rx: Option<std::sync::mpsc::Receiver<net::Fetch>>,
    /// test mode: how the fetch ended
    fetch_log: Option<String>,
    /// a newer version that GitHub offers
    update: Option<net::Update>,
}

/// Only one SnazzAMP runs.  A second start writes what it was asked to open
/// into the inbox folder and leaves; the running one picks the note up.
struct Instance {
    _lock: std::fs::File,
    inbox: PathBuf,
}

enum Claim {
    Mine(Instance),
    /// another SnazzAMP runs and has been told
    Other,
    /// the folder cannot be used: run without this
    None,
}

fn claim_instance(dir: &std::path::Path, opts: &Opts) -> Claim {
    let inbox = dir.join("inbox");
    if std::fs::create_dir_all(&inbox).is_err() {
        return Claim::None;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    let lock = options.open(dir.join("instance.lock"));
    #[cfg(not(windows))]
    let lock = lock.and_then(|file| match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err(std::io::ErrorKind::WouldBlock.into()),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    });
    match lock {
        Ok(f) => {
            // notes nobody read are old
            if let Ok(rd) = std::fs::read_dir(&inbox) {
                for e in rd.flatten() {
                    let _ = std::fs::remove_file(e.path());
                }
            }
            Claim::Mine(Instance { _lock: f, inbox })
        }
        // 32 = "the file is used by another program"
        Err(e)
            if (cfg!(windows) && e.raw_os_error() == Some(32))
                || (!cfg!(windows) && e.kind() == std::io::ErrorKind::WouldBlock) =>
        {
            let verb = match (opts.paths.is_empty(), opts.enqueue) {
                (true, _) => "show",
                (false, true) => "enqueue",
                (false, false) => "open",
            };
            let mut note = verb.to_string();
            for p in &opts.paths {
                let full = if net::is_url(p) {
                    p.clone()
                } else {
                    std::path::absolute(p).unwrap_or_else(|_| p.clone())
                };
                note += &format!("\n{}", full.to_string_lossy());
            }
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let name = format!("{stamp:032}-{}", std::process::id());
            let tmp = inbox.join(format!("{name}.tmp"));
            // written under another name first, so that a half note is never read
            if std::fs::write(&tmp, note).is_ok() && std::fs::rename(&tmp, inbox.join(format!("{name}.txt"))).is_ok() {
                Claim::Other
            } else {
                Claim::None
            }
        }
        Err(_) => Claim::None,
    }
}

impl App {
    fn sizes(&self) -> [(i32, i32); NW] {
        let w = self.skin.s(skin::W);
        let main_h = if self.mini { skin::MINI_H } else { skin::MAIN_H };
        [
            (w, self.skin.s(main_h)),
            (w, self.skin.s(skin::EQ_H)),
            (w, self.pl_h),
            (w, self.rd_h),
        ]
    }

    fn cursor_screen(&self) -> (i32, i32) {
        self.fake_cursor.unwrap_or_else(win::cursor_pos)
    }

    fn mark(&self, i: usize) {
        if let Some(w) = self.wins.get(i) {
            if w.visible {
                w.window.request_redraw();
            }
        }
    }
    fn mark_all(&self) {
        for i in 0..NW {
            self.mark(i);
        }
    }

    fn create_windows(&mut self, el: &ActiveEventLoop) {
        let sizes = self.sizes();
        let (cx, cy) = win::cursor_pos();
        let work = win::work_area(cx, cy);
        let mut pos = [(0, 0); NW];
        let saved = self.cfg.pos[MAIN];
        let saved_ok = self.cfg.has_pos && {
            let w = win::work_area(saved[0], saved[1]);
            Rect::new(w.x - 200, w.y - 20, w.w, w.h).contains(saved[0], saved[1])
        };
        if saved_ok {
            for i in 0..3 {
                pos[i] = (self.cfg.pos[i][0], self.cfg.pos[i][1]);
            }
        } else {
            // player above equalizer, the playlist beside them
            let total = sizes[0].1 + sizes[1].1;
            let x = work.x + ((work.w - 2 * sizes[0].0) / 2).max(0);
            let y = work.y + ((work.h - total) / 2).max(0);
            pos = [(x, y), (x, y + sizes[0].1), (x + sizes[0].0, y), (0, 0)];
        }
        // the radio window starts under the playlist if there is room, else over it
        pos[RD] = if saved_ok && self.cfg.radio_has_pos {
            (self.cfg.radio_pos[0], self.cfg.radio_pos[1])
        } else {
            let p = Rect::new(pos[PL].0, pos[PL].1, sizes[PL].0, sizes[PL].1);
            if p.right() + sizes[RD].0 <= work.right() {
                (p.right(), p.y)
            } else {
                (p.x, p.y)
            }
        };
        let icon = {
            let (rgba, w, h) = skin::icon_rgba();
            Icon::from_rgba(rgba, w, h).ok()
        };
        let titles = ["SnazzAMP", "SnazzAMP Equalizer", "SnazzAMP Playlist", "SnazzAMP Radio"];
        let mut owner = 0isize;
        for i in 0..NW {
            let attrs = Window::default_attributes()
                .with_title(titles[i])
                .with_decorations(false)
                .with_resizable(false)
                .with_visible(false)
                .with_inner_size(PhysicalSize::new(sizes[i].0 as u32, sizes[i].1 as u32))
                .with_position(PhysicalPosition::new(pos[i].0, pos[i].1))
                .with_window_icon(icon.clone());
            #[cfg(windows)]
            let mut attrs = attrs.with_undecorated_shadow(false);
            #[cfg(target_os = "linux")]
            let mut attrs = {
                use winit::platform::x11::WindowAttributesExtX11;
                attrs.with_name("SnazzAMP", "snazzamp")
            };
            #[cfg(target_os = "macos")]
            let mut attrs = attrs;
            if i != MAIN {
                // owned windows stay with the player and have no taskbar button
                attrs = owned_window(attrs, owner);
            }
            let window = Rc::new(el.create_window(attrs).expect("cannot create window"));
            let hwnd = native_handle(&window);
            if i == MAIN {
                owner = hwnd;
            }
            win::square_corners(hwnd);
            let ctx = softbuffer::Context::new(window.clone()).expect("softbuffer context");
            let surface = softbuffer::Surface::new(&ctx, window.clone()).expect("softbuffer surface");
            window.set_outer_position(PhysicalPosition::new(pos[i].0, pos[i].1));
            self.wins.push(Win {
                window,
                _ctx: ctx,
                surface,
                canvas: Canvas::new(sizes[i].0, sizes[i].1),
                pos: pos[i],
                size: sizes[i],
                visible: match i {
                    MAIN => true,
                    RD => self.cfg.radio_visible,
                    _ => self.cfg.visible[i],
                },
                hwnd,
            });
        }
        for w in &self.wins {
            if self.st.on_top {
                w.window.set_window_level(WindowLevel::AlwaysOnTop);
            }
            w.window.set_visible(w.visible);
        }
        self.mark_all();
    }

    fn redraw(&mut self, i: usize) {
        let vis = [
            self.wins[0].visible,
            self.wins[1].visible,
            self.wins[2].visible,
            self.wins[3].visible,
        ];
        let caret = self.wins[RD].window.has_focus() && (self.ticks / 16).is_multiple_of(2);
        let App {
            wins,
            st,
            skin,
            fonts,
            press,
            radio,
            ..
        } = self;
        let w = &mut wins[i];
        if !fit_canvas(w) {
            return;
        }
        let ch = w.canvas.h;
        let pressed = press.as_ref().filter(|p| p.win == i && p.inside).map(|p| p.hit);
        match i {
            MAIN => draw::draw_main(&mut w.canvas, st, skin, fonts, vis, pressed),
            EQ => draw::draw_eq(&mut w.canvas, st, skin, pressed),
            RD => {
                radio.rows = rd_geo(skin, ch).rows;
                radio.clamp_scroll();
                draw::draw_radio(&mut w.canvas, radio, st, skin, fonts, pressed, caret);
            }
            _ => {
                st.rows = pl_geo(skin, ch).rows;
                st.clamp_scroll();
                draw::draw_pl(&mut w.canvas, st, skin, fonts, pressed);
            }
        }
        if i == MAIN {
            let (width, height) = (w.canvas.w, w.canvas.h);
            for step in 0..3 {
                let length = 3 + step * 4;
                w.canvas.fill(
                    Rect::new(width - length - 2, height - 3 - step * 4, length, 2),
                    0xffd0d0c0,
                );
            }
        }
        present(w);
    }

    /// Notes from other starts of SnazzAMP: files to open or to add.
    fn tick_inbox(&mut self) {
        let Some(inst) = &self.instance else { return };
        let Ok(rd) = std::fs::read_dir(&inst.inbox) else { return };
        let mut notes: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "txt"))
            .collect();
        notes.sort();
        for note in notes {
            let Ok(text) = std::fs::read_to_string(&note) else {
                continue;
            };
            let _ = std::fs::remove_file(&note);
            let mut lines = text.lines();
            let verb = lines.next().unwrap_or("");
            let paths: Vec<PathBuf> = lines.filter(|l| !l.trim().is_empty()).map(PathBuf::from).collect();
            // Explorer starts the program once per chosen file: the ones that
            // follow the first within a moment belong to the same choice
            let follows = self.last_open.is_some_and(|t| t.elapsed() < Duration::from_secs(2));
            match verb {
                "open" if !follows => {
                    self.replace_and_play(&paths);
                    self.last_open = Some(Instant::now());
                }
                "open" => {
                    self.st.add_paths(&paths);
                    self.last_open = Some(Instant::now());
                }
                "enqueue" => {
                    let first = self.st.add_paths(&paths);
                    if let (Some(i), Play::Stopped, true) = (first, self.st.play, self.st.station.is_none()) {
                        if i == 0 {
                            self.st.play_index(0, 1);
                        }
                    }
                }
                _ => {
                    if self.in_tray {
                        self.set_in_tray(false);
                    }
                    let w = &self.wins[MAIN].window;
                    w.set_minimized(false);
                    w.focus_window();
                }
            }
            self.mark_all();
        }
    }

    // --------------------------------------------------------------- skins

    fn set_skin(&mut self, name: &str, dir: Option<PathBuf>) {
        self.skin_name = name.to_string();
        self.skin_dir = dir;
        self.skin = Skin::new(self.skin.scale, self.skin_dir.as_deref());
        skin::use_colors(self.skin_dir.as_deref());
        self.mark_all();
    }

    fn my_skins_dir() -> Option<PathBuf> {
        state::config_dir().map(|d| d.join("skins"))
    }

    /// Writes a skin to start from: every picture of the built-in skin, a
    /// "guide" picture per window with all buttons and areas marked, and a text
    /// that explains it.
    fn export_skin_template(&mut self, dir: &std::path::Path) -> bool {
        let guide = dir.join("guide");
        if std::fs::create_dir_all(&guide).is_err() {
            return false;
        }
        let mut ok = true;
        for (name, bytes) in skin::PIECES {
            ok &= std::fs::write(dir.join(format!("{name}.png")), bytes).is_ok();
        }
        let sk = Skin::new(1.0, None);
        let wins = [
            (MAIN, "main", skin::MAIN_H),
            (EQ, "eq", skin::EQ_H),
            (PL, "pl", skin::PL_H),
            (RD, "radio", skin::RD_H),
        ];
        for (win, name, h) in wins {
            let mut c = Canvas::new(skin::W, h);
            draw::draw_guide(&mut c, win, &sk, &mut self.fonts);
            ok &= save_png(&c, &guide.join(format!("{name}.png")));
        }
        ok &= std::fs::write(dir.join("README.txt"), SKIN_README).is_ok();
        ok &= std::fs::write(dir.join("colors.json"), skin::Colors::DEFAULT.to_json()).is_ok();
        ok
    }

    fn create_skin_template(&mut self) {
        let Some(root) = Self::my_skins_dir() else { return };
        let mut dir = root.join("My Skin");
        let mut n = 2;
        while dir.exists() {
            dir = root.join(format!("My Skin {n}"));
            n += 1;
        }
        if self.export_skin_template(&dir) {
            open_external(&dir);
            let name = dir.file_name().unwrap_or_default().to_string_lossy().to_string();
            self.st.message = Some(format!("Skin template \"{name}\" created - choose it in the Skin menu"));
        } else {
            self.st.message = Some("Could not write the skin template".into());
        }
    }

    /// Media keys, and what Windows' media panel shows.
    #[cfg(windows)]
    fn tick_media(&mut self) {
        let Some(m) = self.smtc.as_mut() else { return };
        let mut keys = Vec::new();
        while let Some(k) = m.poll() {
            keys.push(k);
        }
        let playing = self.st.play == Play::Playing;
        for k in keys {
            match k {
                #[cfg(windows)]
                smtc::MediaKey::Play if !playing => self.st.play(),
                #[cfg(windows)]
                smtc::MediaKey::Pause if playing => self.st.pause(),
                #[cfg(windows)]
                smtc::MediaKey::Play | smtc::MediaKey::Pause => {}
                #[cfg(windows)]
                smtc::MediaKey::Stop => self.st.stop(),
                #[cfg(windows)]
                smtc::MediaKey::Next => self.st.next(true),
                #[cfg(windows)]
                smtc::MediaKey::Prev => self.st.prev(),
            }
            self.mark_all();
        }
        // "Artist - Title" as two fields; for radio the station is the artist
        let name = self.st.now().map(|e| e.title.clone()).unwrap_or_default();
        let (title, artist) = match (&self.st.live, self.st.engine.net.is_some()) {
            (Some(song), true) => (song.clone(), name),
            _ => match name.split_once(" - ") {
                Some((a, t)) => (t.to_string(), a.to_string()),
                None => (name, String::new()),
            },
        };
        let state = match self.st.play {
            Play::Stopped => 0,
            Play::Playing => 1,
            Play::Paused => 2,
        };
        if let Some(m) = self.smtc.as_mut() {
            m.show(&title, &artist, state);
        }
    }

    fn recordings_dir() -> PathBuf {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_default();
        home.join("Music").join("SnazzAMP Recordings")
    }

    /// Starts or stops writing the radio station to files.
    fn toggle_record(&mut self) {
        match &self.st.engine.net {
            Some(net) if net.recording() => net.record(None),
            Some(net) => net.record(Some(self.opts.record.clone().unwrap_or_else(Self::recordings_dir))),
            None => self.st.message = Some("Recording works while a radio station plays".into()),
        }
    }

    /// Mini mode: the player shrinks to its title bar; what hangs under it follows.
    fn toggle_mini(&mut self) {
        let group = self.docked_group();
        let old = self.wins[MAIN].rect();
        self.mini = !self.mini;
        let new_h = self.sizes()[MAIN].1;
        let delta = new_h - old.h;
        for i in group.into_iter().filter(|i| *i != MAIN) {
            let p = self.wins[i].pos;
            if p.1 >= old.bottom() {
                self.move_to(i, (p.0, p.1 + delta));
            }
        }
        self.wins[MAIN].size.1 = new_h;
        let _ = self.wins[MAIN]
            .window
            .request_inner_size(PhysicalSize::new(old.w as u32, new_h as u32));
        self.mark_all();
    }

    // ---------------------------------------------------------- track info

    /// A cover picture at the size of its frame in the info window.
    fn cover_image(&self, img: &image::RgbaImage) -> gfx::Image {
        let side = self.skin.s(340);
        let k = side as f32 / img.width().max(img.height()).max(1) as f32;
        let (w, h) = ((img.width() as f32 * k) as i32, (img.height() as f32 * k) as i32);
        gfx::to_image(img, w.max(1), h.max(1))
    }

    /// Reads what the info window shows about a file.
    fn load_info(&mut self, path: &std::path::Path) {
        let d = audio::details(path);
        self.info_rows = d.rows;
        self.info_cover = d.cover.map(|img| self.cover_image(&img));
        self.info_path = path.to_path_buf();
        if let Some(w) = &self.info_win {
            w.window.request_redraw();
        }
    }

    fn begin_tag_edit(&mut self) {
        if !tags::can_edit(&self.info_path) {
            return;
        }
        match tags::read(&self.info_path) {
            Ok(fields) => {
                self.tag_edit = Some(TagEdit {
                    fields,
                    focus: 0,
                    cover: tags::Cover::Keep,
                    note: TAG_HINT.into(),
                })
            }
            Err(e) => self.st.message = Some(format!("Cannot read the tags: {e}")),
        }
        self.mark(MAIN);
    }

    fn cancel_tag_edit(&mut self) {
        if self.tag_edit.take().is_some() {
            // a picture that was chosen and not saved goes away again
            let path = self.info_path.clone();
            self.load_info(&path);
        }
    }

    fn save_tags(&mut self) {
        let Some(mut ed) = self.tag_edit.take() else { return };
        let path = self.info_path.clone();
        let (fields, cover) = (ed.fields.clone(), ed.cover.clone());
        match self.st.rewrite_file(&path, || tags::write(&path, &fields, &cover)) {
            Ok(()) => {
                self.st.message = Some("Tags saved".into());
                self.load_info(&path);
            }
            Err(e) => {
                ed.note = format!("Not saved: {e}");
                self.tag_edit = Some(ed);
            }
        }
        self.mark_all();
    }

    /// Lets the user choose a picture file as the new cover.
    fn pick_cover(&mut self) {
        let Some(file) = self
            .dialog("Cover picture")
            .add_filter("Pictures", &["jpg", "jpeg", "png"])
            .pick_file()
        else {
            return;
        };
        let note = match std::fs::metadata(&file).map(|m| m.len()) {
            Ok(n) if n > tags::MAX_COVER => "That picture is larger than 10 MB".to_string(),
            Ok(_) => match std::fs::read(&file) {
                Ok(bytes) => match image::load_from_memory(&bytes) {
                    Ok(img) => {
                        self.info_cover = Some(self.cover_image(&img.to_rgba8()));
                        if let Some(ed) = self.tag_edit.as_mut() {
                            ed.cover = tags::Cover::Set(bytes);
                        }
                        "New picture - saved with SAVE".to_string()
                    }
                    Err(_) => "That file is not a JPEG or PNG picture".to_string(),
                },
                Err(e) => e.to_string(),
            },
            Err(e) => e.to_string(),
        };
        if let Some(ed) = self.tag_edit.as_mut() {
            ed.note = note;
        }
    }

    fn tag_key(&mut self, event: &KeyEvent) {
        let ctrl = self.mods.control_key() || (cfg!(target_os = "macos") && self.mods.super_key());
        let shift = self.mods.shift_key();
        let Some(ed) = self.tag_edit.as_mut() else { return };
        let n = ed.fields.len();
        let push = |ed: &mut TagEdit, text: &str| {
            let f = ed.focus;
            for ch in text.chars() {
                let fits = ed.fields[f].chars().count() < if tags::digits_only(f) { 4 } else { tags::MAX_LEN };
                if fits && !ch.is_control() && (!tags::digits_only(f) || ch.is_ascii_digit()) {
                    ed.fields[f].push(ch);
                }
            }
        };
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.cancel_tag_edit(),
            Key::Named(NamedKey::Enter) => self.save_tags(),
            Key::Named(NamedKey::Tab) if shift => ed.focus = (ed.focus + n - 1) % n,
            Key::Named(NamedKey::ArrowUp) => ed.focus = (ed.focus + n - 1) % n,
            Key::Named(NamedKey::Tab | NamedKey::ArrowDown) => ed.focus = (ed.focus + 1) % n,
            Key::Named(NamedKey::Backspace) if ctrl => ed.fields[ed.focus].clear(),
            Key::Named(NamedKey::Backspace) => {
                ed.fields[ed.focus].pop();
            }
            Key::Character(ch) if ctrl && ch.eq_ignore_ascii_case("v") => {
                if let Some(text) = win::clipboard_text() {
                    push(ed, text.lines().next().unwrap_or(""));
                }
            }
            _ => {
                if let (Some(t), false) = (&event.text, ctrl) {
                    push(ed, t);
                }
            }
        }
    }

    fn open_info(&mut self, el: &ActiveEventLoop, path: &std::path::Path) {
        self.tag_edit = None;
        self.load_info(path);
        if let Some(w) = &self.info_win {
            w.window.request_redraw();
            w.window.focus_window();
            return;
        }
        let size = (self.skin.s(draw::INFO_SIZE.0), self.skin.s(draw::INFO_SIZE.1));
        let m = self.wins[MAIN].rect();
        let work = win::work_area(m.x, m.y);
        let pos = (
            (m.x + self.skin.s(40)).clamp(work.x, (work.right() - size.0).max(work.x)),
            (m.y + self.skin.s(70)).clamp(work.y, (work.bottom() - size.1).max(work.y)),
        );
        let attrs = Window::default_attributes()
            .with_title("SnazzAMP Track Info")
            .with_decorations(false)
            .with_resizable(false)
            .with_inner_size(PhysicalSize::new(size.0 as u32, size.1 as u32))
            .with_position(PhysicalPosition::new(pos.0, pos.1));
        let attrs = owned_window(attrs, self.wins[MAIN].hwnd);
        let w = new_win(el, attrs, pos, size);
        win::square_corners(w.hwnd);
        if self.st.on_top {
            w.window.set_window_level(WindowLevel::AlwaysOnTop);
        }
        w.window.request_redraw();
        self.info_win = Some(w);
    }

    /// Info about the selected playlist row, else about what plays.
    fn open_info_selected(&mut self, el: &ActiveEventLoop) {
        let path = self
            .st
            .list
            .iter()
            .find(|e| e.sel)
            .or_else(|| self.st.now())
            .map(|e| e.path.clone());
        if let Some(p) = path {
            self.open_info(el, &p);
        }
    }

    fn redraw_info(&mut self) {
        let App {
            info_win,
            skin,
            fonts,
            info_rows,
            info_cover,
            info_path,
            tag_edit,
            ..
        } = self;
        let Some(w) = info_win else { return };
        if fit_canvas(w) {
            let edit = tag_edit.as_ref().map(|e| draw::InfoEdit {
                fields: &e.fields,
                focus: e.focus,
                note: &e.note,
            });
            let can_edit = tags::can_edit(info_path);
            draw::draw_info(
                &mut w.canvas,
                skin,
                fonts,
                info_rows,
                info_cover.as_ref(),
                can_edit,
                edit,
            );
            present(w);
        }
    }

    fn info_event(&mut self, event: WindowEvent) {
        let close = self.skin.r(draw::INFO_CLOSE);
        let Some(w) = &self.info_win else { return };
        let (x, y) = self.info_cursor;
        match event {
            WindowEvent::CloseRequested => {
                self.tag_edit = None;
                self.info_win = None;
            }
            WindowEvent::RedrawRequested => self.redraw_info(),
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::CursorMoved { position, .. } => self.info_cursor = (position.x as i32, position.y as i32),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if close.contains(x, y) {
                    self.tag_edit = None;
                    self.info_win = None;
                    return;
                }
                if self.tag_edit.is_none() {
                    if tags::can_edit(&self.info_path) && self.skin.r(draw::INFO_EDIT).contains(x, y) {
                        self.begin_tag_edit();
                    } else {
                        let _ = w.window.drag_window();
                    }
                } else if let Some(k) = (0..6).find(|k| self.skin.r(draw::info_field(*k)).contains(x, y)) {
                    if let Some(ed) = self.tag_edit.as_mut() {
                        ed.focus = k;
                    }
                } else {
                    let hit = draw::INFO_BUTTONS
                        .iter()
                        .position(|(r, _)| self.skin.r(*r).contains(x, y));
                    match hit {
                        Some(0) => self.save_tags(),
                        Some(1) => self.cancel_tag_edit(),
                        Some(2) => self.pick_cover(),
                        Some(3) => {
                            self.info_cover = None;
                            if let Some(ed) = self.tag_edit.as_mut() {
                                ed.cover = tags::Cover::Remove;
                                ed.note = "Picture removed - saved with SAVE".into();
                            }
                        }
                        _ => {
                            let _ = w.window.drag_window();
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if self.tag_edit.is_some() {
                    self.tag_key(&event);
                } else if matches!(event.logical_key, Key::Named(NamedKey::Escape | NamedKey::Enter)) {
                    self.info_win = None;
                } else if matches!(event.logical_key, Key::Named(NamedKey::F2)) {
                    self.begin_tag_edit();
                }
            }
            _ => {}
        }
        if let Some(w) = &self.info_win {
            w.window.request_redraw();
        }
    }

    // ------------------------------------------------- about, full screen

    fn open_about(&mut self, el: &ActiveEventLoop) {
        if let Some(a) = &self.about {
            a.window.focus_window();
            return;
        }
        let g = draw::about_geo(&self.skin);
        let m = self.wins[MAIN].rect();
        let work = win::work_area(m.x, m.y);
        let pos = (
            (m.x + (m.w - g.size.0) / 2).clamp(work.x, (work.right() - g.size.0).max(work.x)),
            (m.y + self.skin.s(60)).clamp(work.y, (work.bottom() - g.size.1).max(work.y)),
        );
        let attrs = Window::default_attributes()
            .with_title("About SnazzAMP")
            .with_decorations(false)
            .with_resizable(false)
            .with_inner_size(PhysicalSize::new(g.size.0 as u32, g.size.1 as u32))
            .with_position(PhysicalPosition::new(pos.0, pos.1));
        let attrs = owned_window(attrs, self.wins[MAIN].hwnd);
        let w = new_win(el, attrs, pos, g.size);
        win::square_corners(w.hwnd);
        if self.st.on_top {
            w.window.set_window_level(WindowLevel::AlwaysOnTop);
        }
        w.window.request_redraw();
        self.about = Some(w);
        self.about_ok_down = false;
    }

    fn redraw_about(&mut self) {
        let App {
            about,
            skin,
            fonts,
            about_cursor,
            about_ok_down,
            ..
        } = self;
        let Some(w) = about else { return };
        if fit_canvas(w) {
            let hover = draw::about_geo(skin).link.contains(about_cursor.0, about_cursor.1);
            draw::draw_about(&mut w.canvas, skin, fonts, &skin.icon, hover, *about_ok_down);
            present(w);
        }
    }

    fn about_event(&mut self, event: WindowEvent) {
        let g = draw::about_geo(&self.skin);
        let (x, y) = self.about_cursor;
        let Some(w) = &self.about else { return };
        match event {
            WindowEvent::CloseRequested => self.about = None,
            WindowEvent::RedrawRequested => self.redraw_about(),
            WindowEvent::CursorMoved { position, .. } => {
                self.about_cursor = (position.x as i32, position.y as i32);
                let (x, y) = self.about_cursor;
                let hot = g.link.contains(x, y) || g.ok.contains(x, y) || g.close.contains(x, y);
                w.window
                    .set_cursor(if hot { CursorIcon::Pointer } else { CursorIcon::Default });
                w.window.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if g.link.contains(x, y) {
                    // Explorer hands the address to the default browser
                    open_external(draw::ABOUT_URL);
                } else if g.close.contains(x, y) {
                    self.about = None;
                } else if g.ok.contains(x, y) {
                    self.about_ok_down = true;
                    w.window.request_redraw();
                } else {
                    let _ = w.window.drag_window();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                if std::mem::take(&mut self.about_ok_down) {
                    if g.ok.contains(x, y) {
                        self.about = None;
                    } else {
                        w.window.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if matches!(event.logical_key, Key::Named(NamedKey::Escape | NamedKey::Enter)) {
                    self.about = None;
                }
            }
            _ => {}
        }
    }

    /// Opens or closes the full-screen visualizer.
    fn toggle_full(&mut self, el: &ActiveEventLoop) {
        if self.full.take().is_some() {
            self.st.full_open = false;
            self.wins[MAIN].window.focus_window();
            return;
        }
        let mon = self.wins[MAIN].window.current_monitor();
        let size = mon
            .as_ref()
            .map_or((1280, 720), |m| (m.size().width as i32, m.size().height as i32));
        let pos = mon.as_ref().map_or((0, 0), |m| (m.position().x, m.position().y));
        let attrs = Window::default_attributes()
            .with_title("SnazzAMP Visualizer")
            .with_decorations(false)
            .with_fullscreen(Some(Fullscreen::Borderless(mon)));
        let w = new_win(el, attrs, pos, size);
        w.window.set_cursor_visible(false);
        w.window.focus_window();
        if self.st.vis_style == 4 {
            // "Off" makes no sense on a whole screen
            self.st.vis_style = 0;
        }
        self.full = Some(w);
        self.full_opened = Instant::now();
        self.st.full_open = true;
    }

    fn redraw_full(&mut self) {
        // the cover of what plays, fetched once per track
        let now = self.st.now().map(|e| e.path.clone());
        if let (Some(w), Some(path)) = (&self.full, now) {
            if self.full_cover.as_ref().map(|c| &c.0) != Some(&path) {
                let side = (w.canvas.h / 7).max(16);
                let img = audio::details(&path).cover.map(|img| gfx::to_image(&img, side, side));
                self.full_cover = Some((path, img));
            }
        }
        let App {
            full,
            st,
            fonts,
            full_opened,
            full_cover,
            ..
        } = self;
        let Some(w) = full else { return };
        if fit_canvas(w) {
            let cover = full_cover.as_ref().and_then(|c| c.1.as_ref());
            let hint = full_opened.elapsed() < Duration::from_secs(5);
            draw::draw_full(&mut w.canvas, st, fonts, hint, cover);
            present(w);
        }
    }

    fn full_event(&mut self, el: &ActiveEventLoop, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.toggle_full(el),
            WindowEvent::RedrawRequested => self.redraw_full(),
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::MouseInput { state, button, .. } => match (button, state) {
                (MouseButton::Left, ElementState::Pressed) => {
                    self.st.vis_style = draw::vis_step(self.st.vis_style, 1, false);
                    self.full_opened = Instant::now();
                }
                (MouseButton::Right, ElementState::Released) => self.toggle_full(el),
                _ => {}
            },
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.on_key(el, &event.logical_key);
            }
            _ => {}
        }
    }

    fn set_visible(&mut self, i: usize, on: bool) {
        self.wins[i].visible = on;
        self.wins[i].window.set_visible(on && !self.in_tray);
        self.mark_all();
    }

    /// Windows that hang on the player, directly or through another window.
    fn docked_group(&self) -> Vec<usize> {
        let mut group = vec![MAIN];
        let mut grew = true;
        while grew {
            grew = false;
            for i in 0..NW {
                if group.contains(&i) || !self.wins[i].visible {
                    continue;
                }
                if group
                    .iter()
                    .any(|&g| touching(self.wins[g].rect(), self.wins[i].rect()))
                {
                    group.push(i);
                    grew = true;
                }
            }
        }
        group
    }

    fn move_to(&mut self, i: usize, pos: (i32, i32)) {
        if self.wins[i].pos != pos {
            self.wins[i].pos = pos;
            self.wins[i]
                .window
                .set_outer_position(PhysicalPosition::new(pos.0, pos.1));
        }
    }

    fn drag_windows(&mut self) {
        let Some(p) = &self.press else { return };
        let (cx, cy) = self.cursor_screen();
        let (dx, dy) = (cx - p.cursor0.0, cy - p.cursor0.1);
        let group = p.group.clone();
        let pos0 = p.pos0;
        let moving: Vec<Rect> = group
            .iter()
            .map(|&g| Rect::new(pos0[g].0 + dx, pos0[g].1 + dy, self.wins[g].size.0, self.wins[g].size.1))
            .collect();
        let fixed: Vec<Rect> = (0..NW)
            .filter(|i| !group.contains(i) && self.wins[*i].visible)
            .map(|i| self.wins[i].rect())
            .collect();
        let (ax, ay) = snap_delta(&moving, &fixed, win::work_area(cx, cy), SNAP);
        for g in group {
            self.move_to(g, (pos0[g].0 + dx + ax, pos0[g].1 + dy + ay));
        }
    }

    /// Pulls the bottom edge of the playlist or the radio window.
    fn resize_window(&mut self) {
        let Some(p) = &self.press else { return };
        let i = p.win;
        let (cx, cy) = self.cursor_screen();
        let (lo, hi) = if i == RD {
            rd_limits(&self.skin)
        } else {
            pl_limits(&self.skin)
        };
        let wanted = (p.h0 + cy - p.cursor0.1).clamp(lo, hi);
        let mut h = wanted;
        // the bottom edge is magnetic too
        let me = self.wins[i].rect();
        let bottom = me.y + h;
        let mut best = SNAP + 1;
        let mut edges = vec![win::work_area(cx, cy).bottom()];
        for j in (0..NW).filter(|j| *j != i) {
            if self.wins[j].visible {
                edges.push(self.wins[j].rect().bottom());
                edges.push(self.wins[j].rect().y);
            }
        }
        for e in edges {
            let d = e - bottom;
            if d.abs() < best && (lo..=hi).contains(&(wanted + d)) {
                best = d.abs();
                h = wanted + d;
            }
        }
        if h != self.wins[i].size.1 {
            if i == RD {
                self.rd_h = h;
            } else {
                self.pl_h = h;
            }
            self.wins[i].size.1 = h;
            let _ = self.wins[i]
                .window
                .request_inner_size(PhysicalSize::new(me.w as u32, h as u32));
            self.mark(i);
        }
    }

    fn set_scale(&mut self, scale: f32) {
        let old = self.skin.scale;
        if (old - scale).abs() < 0.001 {
            return;
        }
        self.about = None;
        self.info_win = None;
        // remember which window hangs under which
        let mut below = [None; NW];
        for i in [EQ, PL, RD] {
            for j in 0..NW {
                let (a, b) = (self.wins[i].rect(), self.wins[j].rect());
                if i != j && self.wins[i].visible && self.wins[j].visible && a.y == b.bottom() && a.x == b.x {
                    below[i] = Some(j);
                }
            }
        }
        let design_h = self.pl_h as f32 / old;
        self.skin = Skin::new(scale, self.skin_dir.as_deref());
        let (lo, hi) = pl_limits(&self.skin);
        self.pl_h = ((design_h * scale).round() as i32).clamp(lo, hi);
        let (lo, hi) = rd_limits(&self.skin);
        self.rd_h = ((self.rd_h as f32 / old * scale).round() as i32).clamp(lo, hi);
        let sizes = self.sizes();
        let main = self.wins[MAIN].pos;
        let mut pos = [main; NW];
        for i in [EQ, PL, RD] {
            let p = self.wins[i].pos;
            let k = scale / old;
            pos[i] = (
                main.0 + ((p.0 - main.0) as f32 * k).round() as i32,
                main.1 + ((p.1 - main.1) as f32 * k).round() as i32,
            );
        }
        for _ in 0..3 {
            for i in [EQ, PL, RD] {
                if let Some(j) = below[i] {
                    pos[i] = (pos[j].0, pos[j].1 + sizes[j].1);
                }
            }
        }
        for i in 0..NW {
            self.wins[i].size = sizes[i];
            let _ = self.wins[i]
                .window
                .request_inner_size(PhysicalSize::new(sizes[i].0 as u32, sizes[i].1 as u32));
            self.move_to(i, pos[i]);
        }
        self.mark_all();
    }

    // ------------------------------------------------------------- mouse

    fn hit_test(&self, i: usize, x: i32, y: i32) -> Hit {
        if i == MAIN && x >= self.wins[i].size.0 - 18 && y >= self.wins[i].size.1 - 18 {
            return Hit::ScaleGrip;
        }
        controls(i, &self.skin, self.wins[i].size.1)
            .into_iter()
            .find(|(_, r)| r.contains(x, y))
            .map_or(Hit::Drag, |(h, _)| h)
    }

    fn on_press(&mut self, i: usize) {
        let (x, y) = self.cursor[i];
        let hit = self.hit_test(i, x, y);
        let group = if i == MAIN { self.docked_group() } else { vec![i] };
        self.press = Some(Press {
            win: i,
            hit,
            cursor0: self.cursor_screen(),
            pos0: [self.wins[0].pos, self.wins[1].pos, self.wins[2].pos, self.wins[3].pos],
            group,
            h0: self.wins[i].size.1,
            scale0: self.skin.scale,
            width0: self.wins[i].size.0,
            inside: true,
        });
        // a double click on the player's title bar switches mini mode
        if hit == Hit::Drag && i == MAIN && y < self.skin.s(52) {
            let now = Instant::now();
            if self
                .last_title_click
                .is_some_and(|t| now.duration_since(t) < Duration::from_millis(450))
            {
                self.last_title_click = None;
                self.press = None;
                return self.toggle_mini();
            }
            self.last_title_click = Some(now);
        }
        match hit {
            Hit::List => self.list_click(y),
            Hit::RdList => self.radio_click(y),
            Hit::Volume | Hit::Balance | Hit::Seek | Hit::Band(_) | Hit::Scroll | Hit::RdScroll => self.on_drag(),
            _ => {}
        }
        self.mark(i);
    }

    fn list_click(&mut self, y: i32) {
        let g = pl_geo(&self.skin, self.wins[PL].size.1);
        let row = self.st.scroll + ((y - g.list.y - g.pad).max(0) / g.row_h) as usize;
        let n = self.st.list.len();
        let ctrl = self.mods.control_key() || (cfg!(target_os = "macos") && self.mods.super_key());
        self.list_drag = None;
        if self.st.find.is_some() {
            // a click on a match plays it
            let m = self.st.find_matches();
            let shown = ((y - g.list.y - g.pad).max(0) / g.row_h) as usize;
            if let Some(i) = draw::find_row(&m, self.st.find_sel, g.rows, shown) {
                self.st.find = None;
                self.st.play_index(i, 0);
            }
            return;
        }
        if row >= n {
            if !ctrl {
                self.st.list.iter_mut().for_each(|e| e.sel = false);
            }
            return;
        }
        let now = Instant::now();
        let double =
            matches!(self.last_click, Some((t, r)) if r == row && now.duration_since(t) < Duration::from_millis(450));
        self.last_click = Some((now, row));
        if double {
            self.last_click = None;
            self.st.play_index(row, 0);
            self.mark_all();
            return;
        }
        let mut pending = None;
        if ctrl {
            self.st.list[row].sel = !self.st.list[row].sel;
            self.st.anchor = Some(row);
        } else if self.mods.shift_key() {
            let a = self.st.anchor.unwrap_or(row).min(n - 1);
            let (lo, hi) = (a.min(row), a.max(row));
            for (k, e) in self.st.list.iter_mut().enumerate() {
                e.sel = k >= lo && k <= hi;
            }
        } else {
            if self.st.list[row].sel {
                pending = Some(row);
            } else {
                for (k, e) in self.st.list.iter_mut().enumerate() {
                    e.sel = k == row;
                }
            }
            self.st.anchor = Some(row);
        }
        if self.st.list[row].sel {
            self.list_drag = Some(ListDrag {
                row,
                moved: false,
                pending_single: pending,
            });
        }
    }

    fn radio_row_at(&self, y: i32) -> Option<usize> {
        let g = rd_geo(&self.skin, self.wins[RD].size.1);
        let row = self.radio.scroll + ((y - g.list.y - g.pad).max(0) / g.row_h) as usize;
        (row < self.radio.shown().len()).then_some(row)
    }

    fn radio_click(&mut self, y: i32) {
        let row = self.radio_row_at(y);
        self.radio.sel = row;
        let Some(row) = row else { return };
        let now = Instant::now();
        let double =
            matches!(self.radio_click, Some((t, r)) if r == row && now.duration_since(t) < Duration::from_millis(450));
        self.radio_click = if double { None } else { Some((now, row)) };
        if double {
            self.play_selected_station();
        }
    }

    /// Plays a station straight away; it only goes into the playlist with ADD.
    fn play_station(&mut self, name: &str, url: &str) {
        self.st.play_url(name, url);
        self.mark_all();
    }

    fn play_selected_station(&mut self) {
        if let Some(s) = self.radio.selected().cloned() {
            self.play_station(&s.name, &s.url);
        }
    }

    fn toggle_radio(&mut self) {
        let on = !self.wins[RD].visible;
        self.set_visible(RD, on);
        if on {
            self.wins[RD].window.focus_window();
            // the first look shows the most popular stations
            if self.radio.results.is_empty() && !self.radio.busy() && !self.radio.fav_view {
                self.radio.search();
            }
        }
    }

    /// SEARCH button or Enter: an address is played, anything else is looked up.
    fn radio_go(&mut self) {
        let q = self.radio.query.trim().to_string();
        if net::is_url_str(&q) {
            self.play_station("", &q);
        } else {
            self.radio.search();
        }
    }

    fn radio_key(&mut self, el: &ActiveEventLoop, event: &KeyEvent) {
        let ctrl = self.mods.control_key() || (cfg!(target_os = "macos") && self.mods.super_key());
        let n = self.radio.shown().len();
        match &event.logical_key {
            Key::Named(NamedKey::Enter) => self.radio_go(),
            Key::Named(NamedKey::Backspace) => {
                self.radio.query.pop();
            }
            Key::Named(NamedKey::Escape) => self.radio.query.clear(),
            Key::Named(NamedKey::ArrowDown) | Key::Named(NamedKey::ArrowUp) if n > 0 => {
                let down = event.logical_key == Key::Named(NamedKey::ArrowDown);
                let i = match (self.radio.sel, down) {
                    (None, _) => 0,
                    (Some(i), true) => (i + 1).min(n - 1),
                    (Some(i), false) => i.saturating_sub(1),
                };
                self.radio.sel = Some(i);
                if i < self.radio.scroll {
                    self.radio.scroll = i;
                } else if i >= self.radio.scroll + self.radio.rows {
                    self.radio.scroll = i + 1 - self.radio.rows;
                }
            }
            Key::Character(s) if ctrl && s.eq_ignore_ascii_case("v") => {
                if let Some(t) = win::clipboard_text() {
                    let line = t.lines().next().unwrap_or("").trim().to_string();
                    self.radio
                        .query
                        .extend(line.chars().filter(|c| !c.is_control()).take(400));
                }
            }
            key if ctrl || matches!(key, Key::Named(NamedKey::F11)) => return self.on_key(el, key),
            _ => {
                if let Some(t) = &event.text {
                    if self.radio.query.chars().count() < 400 {
                        self.radio.query.extend(t.chars().filter(|c| !c.is_control()));
                    }
                }
            }
        }
        self.mark(RD);
    }

    /// Right click on a playlist row.
    fn playlist_menu(&mut self, el: &ActiveEventLoop, y: i32) {
        let g = pl_geo(&self.skin, self.wins[PL].size.1);
        let row = self.st.scroll + ((y - g.list.y - g.pad).max(0) / g.row_h) as usize;
        if row >= self.st.list.len() {
            return self.main_menu(el, PL);
        }
        if !self.st.list[row].sel {
            for (k, e) in self.st.list.iter_mut().enumerate() {
                e.sel = k == row;
            }
        }
        let queued = self.st.queue_pos(self.st.list[row].id).is_some();
        let items = [
            MenuItem::Item(1, "Play"),
            MenuItem::Item(
                2,
                if queued {
                    "Remove from queue"
                } else {
                    "Play next (queue)"
                },
            ),
            MenuItem::Sep,
            MenuItem::Item(3, "Find in playlist...\tJ"),
            MenuItem::Item(4, "Remove from list\tDel"),
            MenuItem::Sep,
            MenuItem::Item(5, "Track info...\tI"),
        ];
        match self.menu(PL, &items) {
            1 => self.st.play_index(row, 0),
            2 => self.st.toggle_queue(),
            3 => self.start_find(),
            4 => self.st.retain(|e| !e.sel),
            5 => self.open_info_selected(el),
            _ => {}
        }
    }

    fn start_find(&mut self) {
        if !self.wins[PL].visible {
            self.set_visible(PL, true);
        }
        self.st.find = Some(String::new());
        self.st.find_sel = 0;
        self.wins[PL].window.focus_window();
    }

    /// Keys while "find in the playlist" is open.
    fn find_key(&mut self, event: &KeyEvent) {
        let n = self.st.find_matches().len();
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.st.find = None,
            Key::Named(NamedKey::Enter) => {
                let pick = self.st.find_matches().get(self.st.find_sel).copied();
                self.st.find = None;
                if let Some(i) = pick {
                    self.st.play_index(i, 0);
                }
            }
            Key::Named(NamedKey::ArrowDown) => self.st.find_sel = (self.st.find_sel + 1).min(n.saturating_sub(1)),
            Key::Named(NamedKey::ArrowUp) => self.st.find_sel = self.st.find_sel.saturating_sub(1),
            Key::Named(NamedKey::Backspace) => {
                if let Some(f) = self.st.find.as_mut() {
                    f.pop();
                }
                self.st.find_sel = 0;
            }
            _ => {
                if let (Some(t), Some(f)) = (&event.text, self.st.find.as_mut()) {
                    if f.chars().count() < 80 && !self.mods.control_key() {
                        f.extend(t.chars().filter(|c| !c.is_control()));
                        self.st.find_sel = 0;
                    }
                }
            }
        }
        self.mark_all();
    }

    fn radio_menu(&mut self) {
        let Some(s) = self.radio.selected().cloned() else {
            return;
        };
        let fav = if self.radio.is_fav(&s) {
            "Remove from favorites"
        } else {
            "Add to favorites"
        };
        let items = [
            MenuItem::Item(1, "Play"),
            MenuItem::Item(2, "Add to playlist"),
            MenuItem::Sep,
            MenuItem::Item(3, fav),
        ];
        match self.menu(RD, &items) {
            1 => self.play_station(&s.name, &s.url),
            2 => {
                self.st.add_station(&s.name, &s.url);
            }
            3 => self.radio.toggle_fav(&s),
            _ => {}
        }
    }

    /// Mouse moved while a button is held.
    fn on_drag(&mut self) {
        let Some(p) = &self.press else { return };
        let (i, hit) = (p.win, p.hit);
        let (x, y) = self.cursor[i];
        let sk = &self.skin;
        // Shift switches the slider magnet off
        let free = self.mods.shift_key();
        let th = sk.s(11).max(4);
        match hit {
            Hit::Drag => return self.drag_windows(),
            Hit::Grip => return self.resize_window(),
            Hit::ScaleGrip => {
                let (cx, _) = self.cursor_screen();
                let width = (p.width0 + cx - p.cursor0.0).max(1);
                let scale = (p.scale0 * width as f32 / p.width0 as f32).clamp(0.2, 1.0);
                self.set_scale(scale);
                return;
            }
            Hit::Volume => {
                let r = sk.r(skin::M_VOL);
                let v = slider_val(r.x, r.right(), sk.vol.w / 2, x);
                self.st.set_volume(magnet(v, r.w - sk.vol.w, th, free));
            }
            Hit::Balance => {
                let r = sk.r(skin::M_BAL);
                let v = magnet(slider_val(r.x, r.right(), sk.vol.w / 2, x), r.w - sk.vol.w, th, free);
                self.st.set_balance(v * 2.0 - 1.0);
            }
            Hit::Seek => {
                if self.st.play != Play::Stopped && self.st.duration().is_some() {
                    let r = sk.r(skin::M_SEEK);
                    self.st.seek_drag = Some(slider_val(r.x, r.right(), sk.seek.w / 2, x));
                }
            }
            Hit::Band(k) => {
                let (top, bottom) = (sk.s(skin::E_SLIDER_TOP), sk.s(skin::E_SLIDER_BOTTOM));
                let v = magnet(
                    slider_val(top, bottom, sk.eqh.h / 2, y),
                    bottom - top - sk.eqh.h,
                    th,
                    free,
                );
                let db = (0.5 - v) * 24.0;
                if k == 0 {
                    self.st.eq.preamp = db;
                } else {
                    self.st.eq.gains[k - 1] = db;
                }
                self.st.eq_changed();
            }
            Hit::Scroll => {
                let g = pl_geo(sk, self.wins[PL].size.1);
                let max = self.st.list.len().saturating_sub(g.rows);
                let v = slider_val(g.track.y, g.track.bottom(), sk.scroll.h / 2, y);
                self.st.scroll = (v * max as f32).round() as usize;
            }
            Hit::RdScroll => {
                let g = rd_geo(sk, self.wins[RD].size.1);
                let max = self.radio.shown().len().saturating_sub(g.rows);
                let v = slider_val(g.track.y, g.track.bottom(), sk.scroll.h / 2, y);
                self.radio.scroll = (v * max as f32).round() as usize;
            }
            Hit::RdList | Hit::RdField => return,
            Hit::List => {
                // drag the selected rows to a new place
                let g = pl_geo(sk, self.wins[PL].size.1);
                let n = self.st.list.len();
                let Some(d) = self.list_drag.as_mut() else { return };
                if n == 0 {
                    return;
                }
                let max = n.saturating_sub(g.rows);
                if y < g.list.y && self.st.scroll > 0 {
                    self.st.scroll -= 1;
                } else if y >= g.list.bottom() && self.st.scroll < max {
                    self.st.scroll += 1;
                }
                let shown = ((y - g.list.y - g.pad).max(0) / g.row_h).min(g.rows as i32 - 1) as usize;
                let row = (self.st.scroll + shown).min(n - 1);
                let moved = self.st.drag_selected(row as i64 - d.row as i64);
                if moved != 0 {
                    d.moved = true;
                    d.row = (d.row as i64 + moved) as usize;
                }
            }
            _ => {
                let inside = self.hit_test(i, x, y) == hit;
                let p = self.press.as_mut().unwrap();
                if p.inside == inside {
                    return;
                }
                p.inside = inside;
            }
        }
        self.mark(i);
    }

    fn on_release(&mut self, el: &ActiveEventLoop) {
        let Some(p) = self.press.take() else { return };
        match p.hit {
            Hit::Seek => {
                if let (Some(t), Some(d)) = (self.st.seek_drag.take(), self.st.duration()) {
                    self.st.seek_to(t as f64 * d);
                }
            }
            Hit::List => {
                if let Some(d) = self.list_drag.take() {
                    if let (false, Some(row)) = (d.moved, d.pending_single) {
                        for (k, e) in self.st.list.iter_mut().enumerate() {
                            e.sel = k == row;
                        }
                    }
                }
            }
            Hit::Drag | Hit::Grip | Hit::ScaleGrip | Hit::Volume | Hit::Balance | Hit::Band(_) | Hit::Scroll => {}
            Hit::RdList | Hit::RdScroll | Hit::RdField => {}
            hit if p.inside => self.action(el, p.win, hit),
            _ => {}
        }
        self.mark_all();
    }

    fn on_right_click(&mut self, el: &ActiveEventLoop, i: usize) {
        let (x, y) = self.cursor[i];
        match self.hit_test(i, x, y) {
            Hit::Band(k) => {
                // right click puts a slider back to the middle
                if k == 0 {
                    self.st.eq.preamp = 0.0;
                } else {
                    self.st.eq.gains[k - 1] = 0.0;
                }
                self.st.eq_changed();
            }
            Hit::Balance => self.st.set_balance(0.0),
            Hit::RdList => {
                self.radio.sel = self.radio_row_at(y);
                self.radio_menu();
            }
            Hit::List if self.st.find.is_none() => self.playlist_menu(el, y),
            _ => self.main_menu(el, i),
        }
        self.mark_all();
    }

    // ----------------------------------------------------------- actions

    fn action(&mut self, el: &ActiveEventLoop, i: usize, hit: Hit) {
        match hit {
            Hit::Menu => self.main_menu(el, i),
            Hit::Logo => self.open_about(el),
            Hit::Min => self.wins[MAIN].window.set_minimized(true),
            Hit::Shade => {
                let cur = SCALES
                    .iter()
                    .position(|s| (s - self.skin.scale).abs() < 0.01)
                    .unwrap_or(0);
                self.set_scale(SCALES[(cur + 1) % SCALES.len()]);
            }
            Hit::Close if i == MAIN => self.close_player(el),
            Hit::Close => self.set_visible(i, false),
            Hit::Prev => self.st.prev(),
            Hit::Play => {
                if self.st.play == Play::Playing {
                    self.st.seek_to(0.0);
                } else {
                    self.st.play();
                }
            }
            Hit::Pause => self.st.pause(),
            Hit::Stop => self.st.stop(),
            Hit::Next => self.st.next(true),
            Hit::Eject => self.open_files(),
            Hit::Shuffle => self.st.shuffle = !self.st.shuffle,
            Hit::Repeat => self.st.repeat = !self.st.repeat,
            Hit::RadioBtn => self.toggle_radio(),
            Hit::RdSearch => self.radio_go(),
            Hit::RdCountry => {
                let items: Vec<MenuItem> = net::COUNTRIES
                    .iter()
                    .enumerate()
                    .map(|(k, (name, _))| MenuItem::Check(k as u32 + 1, name, k == self.radio.country))
                    .collect();
                let pick = self.menu(RD, &items);
                if pick >= 1 {
                    self.radio.country = pick as usize - 1;
                    self.radio.search();
                }
            }
            Hit::RdGenre => {
                let items: Vec<MenuItem> = net::GENRES
                    .iter()
                    .enumerate()
                    .map(|(k, name)| MenuItem::Check(k as u32 + 1, name, k == self.radio.genre))
                    .collect();
                let pick = self.menu(RD, &items);
                if pick >= 1 {
                    self.radio.genre = pick as usize - 1;
                    self.radio.search();
                }
            }
            Hit::RdFav => {
                let on = !self.radio.fav_view;
                self.radio.show_favs(on);
            }
            Hit::RdPlay => self.play_selected_station(),
            Hit::RdAdd => {
                if let Some(s) = self.radio.selected().cloned() {
                    self.st.add_station(&s.name, &s.url);
                }
            }
            Hit::RdAddAll => {
                for s in self.radio.shown().to_vec() {
                    self.st.add_station(&s.name, &s.url);
                }
            }
            Hit::EqBtn => self.set_visible(EQ, !self.wins[EQ].visible),
            Hit::PlBtn => self.set_visible(PL, !self.wins[PL].visible),
            Hit::TimeDisp => self.st.show_remaining = !self.st.show_remaining,
            Hit::Vis => {
                let now = Instant::now();
                let double = self
                    .last_vis_click
                    .is_some_and(|t| now.duration_since(t) < Duration::from_millis(450));
                if double {
                    // the first click of the pair already went to the next style: take that back
                    self.st.vis_style = draw::vis_step(self.st.vis_style, -1, true);
                    self.last_vis_click = None;
                    self.toggle_full(el);
                } else {
                    self.st.vis_style = draw::vis_step(self.st.vis_style, 1, true);
                    self.last_vis_click = Some(now);
                }
            }
            Hit::EqOn => {
                self.st.eq.on = !self.st.eq.on;
                self.st.engine.set_eq(self.st.eq);
            }
            Hit::EqAuto => self.st.eq_auto = !self.st.eq_auto,
            Hit::Presets => self.presets_menu(),
            Hit::Add => match self.menu(
                i,
                &[MenuItem::Item(1, "Add file(s)..."), MenuItem::Item(2, "Add folder...")],
            ) {
                1 => {
                    if let Some(f) = self.pick_files("Add music") {
                        self.st.add_paths(&f);
                    }
                }
                2 => {
                    if let Some(d) = self.dialog("Add folder").pick_folder() {
                        self.st.add_paths(&[d]);
                    }
                }
                _ => {}
            },
            Hit::Rem => {
                let items = [
                    MenuItem::Item(1, "Remove selected"),
                    MenuItem::Item(2, "Keep only selected"),
                    MenuItem::Item(3, "Remove missing files"),
                    MenuItem::Sep,
                    MenuItem::Item(4, "Remove all"),
                ];
                match self.menu(i, &items) {
                    1 => self.st.retain(|e| !e.sel),
                    2 => self.st.retain(|e| e.sel),
                    3 => self.st.retain(|e| net::is_url(&e.path) || e.path.exists()),
                    4 => self.st.retain(|_| false),
                    _ => {}
                }
            }
            Hit::Sel => {
                let items = [
                    MenuItem::Item(1, "Select all"),
                    MenuItem::Item(2, "Select none"),
                    MenuItem::Item(3, "Invert selection"),
                ];
                let pick = self.menu(i, &items);
                for e in self.st.list.iter_mut() {
                    match pick {
                        1 => e.sel = true,
                        2 => e.sel = false,
                        3 => e.sel = !e.sel,
                        _ => {}
                    }
                }
            }
            Hit::Misc => {
                let items = [
                    MenuItem::Item(1, "Sort by title"),
                    MenuItem::Item(2, "Sort by file name"),
                    MenuItem::Item(3, "Sort by folder and file name"),
                    MenuItem::Item(4, "Sort by length"),
                    MenuItem::Sep,
                    MenuItem::Item(5, "Reverse list"),
                    MenuItem::Item(6, "Randomize list"),
                ];
                let id = self.st.current_id();
                let key = |p: &std::path::Path| p.file_name().map(|s| s.to_string_lossy().to_lowercase());
                match self.menu(i, &items) {
                    1 => self.st.list.sort_by_key(|e| e.title.to_lowercase()),
                    2 => self.st.list.sort_by_key(|e| key(&e.path)),
                    3 => self.st.list.sort_by_key(|e| e.path.to_string_lossy().to_lowercase()),
                    4 => self
                        .st
                        .list
                        .sort_by(|a, b| a.dur.unwrap_or(0.0).total_cmp(&b.dur.unwrap_or(0.0))),
                    5 => self.st.list.reverse(),
                    6 => self.st.shuffle_list(),
                    _ => {}
                }
                self.st.after_reorder(id);
            }
            Hit::Opts => {
                let items = [
                    MenuItem::Item(1, "New list"),
                    MenuItem::Item(2, "Open playlist..."),
                    MenuItem::Item(3, "Save playlist..."),
                ];
                match self.menu(i, &items) {
                    1 => self.st.retain(|_| false),
                    2 => {
                        let d = self
                            .dialog("Open playlist")
                            .add_filter("Playlist", &["m3u", "m3u8", "pls"]);
                        if let Some(f) = d.pick_file() {
                            self.st.retain(|_| false);
                            self.st.add_paths(&[f]);
                        }
                    }
                    3 => {
                        let d = self
                            .dialog("Save playlist")
                            .add_filter("M3U8 playlist (UTF-8)", &["m3u8"])
                            .add_filter("M3U playlist", &["m3u"])
                            .add_filter("PLS playlist", &["pls"])
                            .set_file_name("playlist.m3u8");
                        if let Some(f) = d.save_file() {
                            if let Err(e) = self.st.save_playlist(&f) {
                                self.st.message = Some(format!("Cannot save playlist: {e}"));
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        self.mark_all();
    }

    fn menu(&self, i: usize, items: &[MenuItem]) -> u32 {
        win::popup_menu(self.wins[i].hwnd, items)
    }

    fn dialog(&self, title: &str) -> rfd::FileDialog {
        rfd::FileDialog::new()
            .set_title(title)
            .set_parent(&*self.wins[MAIN].window)
    }

    fn pick_files(&self, title: &str) -> Option<Vec<PathBuf>> {
        let mut exts: Vec<&str> = audio::AUDIO_EXTS.to_vec();
        exts.extend(["m3u", "m3u8", "pls"]);
        self.dialog(title)
            .add_filter("Music", &exts)
            .add_filter("All files", &["*"])
            .pick_files()
    }

    /// Eject button: choose files, they replace the list and start playing.
    fn open_files(&mut self) {
        if let Some(files) = self.pick_files("Open music") {
            self.replace_and_play(&files);
        }
    }

    fn replace_and_play(&mut self, paths: &[PathBuf]) {
        self.st.retain(|_| false);
        if self.st.add_paths(paths).is_some() {
            self.st.play_index(0, 1);
        }
    }

    fn presets_menu(&mut self) {
        const PRESETS: [(&str, [f32; 10]); 10] = [
            ("Flat", [0.0; 10]),
            ("Rock", [5.0, 4.0, 2.0, -2.0, -3.0, 1.0, 4.0, 6.0, 6.0, 6.0]),
            ("Pop", [-1.5, 1.0, 3.5, 4.5, 4.0, 1.0, -1.0, -1.5, -1.5, -1.5]),
            ("Jazz", [3.0, 2.0, 1.0, 2.0, -1.5, 1.5, 2.5, 3.0, 3.5, 3.5]),
            ("Classical", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -3.0, -5.0, -5.0, -6.0]),
            ("Dance", [7.0, 5.5, 2.0, 0.0, 0.0, -3.0, -4.0, -4.0, 0.0, 0.0]),
            ("Bass boost", [8.0, 6.5, 4.0, 1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            ("Treble boost", [0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 4.5, 7.0, 8.0, 8.0]),
            ("Vocal", [-3.0, -2.0, 0.0, 3.0, 4.5, 4.5, 2.5, 0.0, -1.0, -2.0]),
            ("Loudness", [6.0, 4.0, 0.0, 0.0, -2.0, 0.0, 0.0, 3.0, 6.0, 5.0]),
        ];
        let items: Vec<MenuItem> = PRESETS
            .iter()
            .enumerate()
            .map(|(k, (name, _))| MenuItem::Item(k as u32 + 1, name))
            .collect();
        let pick = self.menu(EQ, &items);
        if pick >= 1 {
            self.st.eq.gains = PRESETS[pick as usize - 1].1;
            self.st.eq.preamp = 0.0;
            self.st.eq_changed();
        }
    }

    fn main_menu(&mut self, el: &ActiveEventLoop, i: usize) {
        let sizes: Vec<String> = SCALES.iter().map(|s| format!("{}%", (s * 200.0).round())).collect();
        let size_items = sizes
            .iter()
            .enumerate()
            .map(|(k, l)| MenuItem::Check(20 + k as u32, l, (SCALES[k] - self.skin.scale).abs() < 0.01))
            .collect();
        let mut vis_items: Vec<MenuItem> = draw::VIS_ORDER
            .iter()
            .map(|k| MenuItem::Check(30 + *k as u32, draw::VIS_STYLES[*k as usize], self.st.vis_style == *k))
            .collect();
        vis_items.extend([MenuItem::Sep, MenuItem::Item(7, "Full screen\tF11")]);
        let left = self
            .st
            .sleep_at
            .map(|t| t.saturating_duration_since(Instant::now()).as_secs() / 60 + 1);
        let sleep_label = match (left, self.st.sleep_eot) {
            (Some(m), _) => format!("Sleep timer ({m} min left)"),
            (None, true) => "Sleep timer (end of track)".to_string(),
            _ => "Sleep timer".to_string(),
        };
        let sleep_items = vec![
            MenuItem::Check(40, "Off", left.is_none() && !self.st.sleep_eot),
            MenuItem::Item(41, "15 minutes"),
            MenuItem::Item(42, "30 minutes"),
            MenuItem::Item(43, "60 minutes"),
            MenuItem::Item(44, "90 minutes"),
            MenuItem::Check(45, "At the end of this track", self.st.sleep_eot),
        ];
        const FADES: [u32; 5] = [0, 2, 4, 6, 8];
        let fade_labels: Vec<String> = FADES
            .iter()
            .map(|s| {
                if *s == 0 {
                    "Off".to_string()
                } else {
                    format!("{s} seconds")
                }
            })
            .collect();
        let fade_items = fade_labels
            .iter()
            .enumerate()
            .map(|(k, l)| MenuItem::Check(50 + k as u32, l, self.st.crossfade == FADES[k]))
            .collect();
        let recording = self.st.engine.net.as_ref().is_some_and(|n| n.recording());
        let skins = skin::list();
        let mut skin_items = vec![MenuItem::Check(60, "Built-in", self.skin_name.is_empty())];
        for (k, (name, _)) in skins.iter().enumerate().take(39) {
            skin_items.push(MenuItem::Check(61 + k as u32, name, *name == self.skin_name));
        }
        skin_items.extend([
            MenuItem::Sep,
            MenuItem::Item(58, "Create skin template..."),
            MenuItem::Item(59, "Open skins folder"),
        ]);
        let update_label = self.update.as_ref().map(|u| {
            if self.fetch_rx.is_some() {
                format!("Fetching SnazzAMP {}...", u.version)
            } else if self.can_self_update() {
                format!("Update to SnazzAMP {} now", u.version)
            } else {
                format!("Download SnazzAMP {} (new version)...", u.version)
            }
        });
        let mut items = Vec::new();
        if let Some(l) = &update_label {
            items.extend([MenuItem::Item(17, l), MenuItem::Sep]);
        }
        items.extend([
            MenuItem::Item(1, "Open file(s)..."),
            MenuItem::Item(2, "Open folder..."),
            MenuItem::Item(11, "Open location...\tCtrl+L"),
            MenuItem::Item(12, "Find in playlist...\tJ"),
            MenuItem::Sep,
            MenuItem::Check(3, "Equalizer", self.wins[EQ].visible),
            MenuItem::Check(4, "Playlist", self.wins[PL].visible),
            MenuItem::Check(10, "Radio\tCtrl+R", self.wins[RD].visible),
            MenuItem::Check(13, "Mini mode\tCtrl+M", self.mini),
            MenuItem::Item(14, "Track info...\tI"),
            MenuItem::Sep,
            MenuItem::Sub("Size", size_items),
            MenuItem::Sub("Skin", skin_items),
            MenuItem::Sub("Visualizer", vis_items),
            MenuItem::Sub("Crossfade", fade_items),
            MenuItem::Sub(&sleep_label, sleep_items),
            MenuItem::Sep,
            MenuItem::Check(15, "Record radio", recording),
            MenuItem::Item(16, "Open recordings folder"),
            MenuItem::Sep,
            MenuItem::Check(5, "Always on top", self.st.on_top),
            MenuItem::Check(6, "Show time remaining", self.st.show_remaining),
            MenuItem::Sep,
            #[cfg(windows)]
            MenuItem::Check(100, "Tray icon", self.tray),
            #[cfg(windows)]
            MenuItem::Check(101, "Close button hides to tray", self.close_to_tray),
            #[cfg(windows)]
            MenuItem::Check(18, "Check for updates at start", self.check_updates),
            MenuItem::Item(8, "About SnazzAMP..."),
            MenuItem::Item(9, "Exit"),
        ]);
        let pick = self.menu(i, &items);
        match pick {
            1 => self.open_files(),
            2 => {
                if let Some(d) = self.dialog("Open folder").pick_folder() {
                    self.replace_and_play(&[d]);
                }
            }
            3 => self.set_visible(EQ, !self.wins[EQ].visible),
            4 => self.set_visible(PL, !self.wins[PL].visible),
            5 => {
                self.st.on_top = !self.st.on_top;
                let level = if self.st.on_top {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                };
                for w in &self.wins {
                    w.window.set_window_level(level);
                }
            }
            6 => self.st.show_remaining = !self.st.show_remaining,
            7 => self.toggle_full(el),
            8 => self.open_about(el),
            9 => self.quit(el),
            10 => self.toggle_radio(),
            11 => self.open_location(),
            12 => self.start_find(),
            13 => self.toggle_mini(),
            14 => self.open_info_selected(el),
            17 => self.start_update(),
            18 => self.check_updates = !self.check_updates,
            #[cfg(windows)]
            100 => {
                self.tray = !self.tray;
                if let Some(sh) = self.shell.as_mut() {
                    sh.set_tray(self.tray);
                }
            }
            #[cfg(windows)]
            101 => self.close_to_tray = !self.close_to_tray,
            58 => self.create_skin_template(),
            59 => {
                if let Some(dir) = Self::my_skins_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    open_external(dir);
                }
            }
            60 => self.set_skin("", None),
            61..=99 => {
                if let Some((name, dir)) = skins.get(pick as usize - 61).cloned() {
                    self.set_skin(&name, Some(dir));
                }
            }
            15 => self.toggle_record(),
            16 => {
                let dir = Self::recordings_dir();
                let _ = std::fs::create_dir_all(&dir);
                open_external(dir);
            }
            40..=45 => {
                self.st.sleep_at = None;
                self.st.sleep_eot = false;
                let minutes = [0, 15, 30, 60, 90];
                match pick {
                    41..=44 => {
                        let secs = minutes[pick as usize - 40] * 60;
                        self.st.sleep_at = Some(Instant::now() + Duration::from_secs(secs));
                    }
                    45 => self.st.sleep_eot = true,
                    _ => {}
                }
            }
            50..=54 => self.st.crossfade = FADES[pick as usize - 50],
            k if (30..36).contains(&k) => self.st.vis_style = (k - 30) as u8,
            k if k >= 20 && (k as usize - 20) < SCALES.len() => self.set_scale(SCALES[k as usize - 20]),
            _ => {}
        }
        self.mark_all();
    }

    /// "Open location": the radio window's field takes a stream address.
    fn open_location(&mut self) {
        if !self.wins[RD].visible {
            self.toggle_radio();
        }
        self.radio.query.clear();
        self.wins[RD].window.focus_window();
    }

    fn on_key(&mut self, el: &ActiveEventLoop, key: &Key) {
        let ctrl = self.mods.control_key() || (cfg!(target_os = "macos") && self.mods.super_key());
        match key {
            Key::Named(NamedKey::Escape) => {
                if self.full.is_some() {
                    self.toggle_full(el);
                }
            }
            Key::Named(NamedKey::F11) => self.toggle_full(el),
            Key::Named(NamedKey::Space) => {
                if self.st.play == Play::Stopped {
                    self.st.play()
                } else {
                    self.st.pause()
                }
            }
            Key::Named(NamedKey::ArrowLeft) => self.st.seek_to(self.st.engine.position() - 5.0),
            Key::Named(NamedKey::ArrowRight) => self.st.seek_to(self.st.engine.position() + 5.0),
            Key::Named(NamedKey::ArrowUp) => self.st.set_volume(self.st.volume + 0.04),
            Key::Named(NamedKey::ArrowDown) => self.st.set_volume(self.st.volume - 0.04),
            Key::Named(NamedKey::Delete) => self.st.retain(|e| !e.sel),
            Key::Named(NamedKey::Enter) => {
                if let Some(i) = self.st.list.iter().position(|e| e.sel) {
                    self.st.play_index(i, 0);
                }
            }
            Key::Character(s) => match (s.to_lowercase().as_str(), ctrl) {
                ("a", true) => self.st.list.iter_mut().for_each(|e| e.sel = true),
                ("o", true) | ("l", false) => self.open_files(),
                ("q", true) => self.quit(el),
                ("l", true) => self.open_location(),
                ("j", false) | ("f", true) => self.start_find(),
                ("m", true) => self.toggle_mini(),
                ("i", false) => self.open_info_selected(el),
                ("r", true) => self.toggle_radio(),
                ("z", false) => self.st.prev(),
                ("x", false) => {
                    if self.st.play == Play::Playing {
                        self.st.seek_to(0.0)
                    } else {
                        self.st.play()
                    }
                }
                ("c", false) => self.st.pause(),
                ("v", false) => self.st.stop(),
                ("b", false) => self.st.next(true),
                ("s", false) => self.st.shuffle = !self.st.shuffle,
                ("r", false) => self.st.repeat = !self.st.repeat,
                ("f", false) => self.toggle_full(el),
                _ => return,
            },
            _ => return,
        }
        self.mark_all();
    }

    /// An installed copy can fetch and run the new installer itself; a
    /// portable copy, or a release without a checked installer, gets the page.
    fn can_self_update(&self) -> bool {
        let installed = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.to_path_buf()))
            .is_some_and(|d| d.join("uninstall.exe").exists() && !d.join("portable.txt").exists());
        installed && self.update.as_ref().is_some_and(|u| u.setup.is_some())
    }

    fn start_update(&mut self) {
        if self.fetch_rx.is_some() {
            return;
        }
        let Some(u) = self.update.clone() else { return };
        if !self.can_self_update() {
            open_external(net::RELEASES_URL);
            return;
        }
        let dir = std::env::temp_dir().join("SnazzAMP-update");
        self.st.message = Some(format!("Fetching SnazzAMP {}...", u.version));
        self.fetch_rx = Some(net::fetch_update(&u, dir));
        self.mark(MAIN);
    }

    /// Follows the installer on its way here; when it has arrived and its
    /// checksum is right, it is started and this player closes to make room.
    fn tick_fetch(&mut self, el: &ActiveEventLoop) {
        let mut last = None;
        while let Some(f) = self.fetch_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            last = Some(f);
        }
        let version = self.update.as_ref().map(|u| u.version.clone()).unwrap_or_default();
        match last {
            None => {}
            Some(net::Fetch::Progress(p)) => {
                self.st.message = Some(format!("Fetching SnazzAMP {version}: {p} %"));
                self.mark(MAIN);
            }
            Some(net::Fetch::Failed(e)) => {
                self.fetch_rx = None;
                self.fetch_log = Some(format!("failed: {e}"));
                self.st.message = Some(format!("Update failed: {e}"));
                self.mark(MAIN);
            }
            Some(net::Fetch::Done(path)) => {
                self.fetch_rx = None;
                if self.opts.update_fetch.is_some() {
                    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    self.fetch_log = Some(format!("checked: {} ({size} bytes)", path.display()));
                    return;
                }
                match std::process::Command::new(&path).arg("--update").spawn() {
                    Ok(_) => self.quit(el),
                    Err(e) => {
                        self.st.message = Some(format!("Update failed: {e}"));
                        self.mark(MAIN);
                    }
                }
            }
        }
    }

    /// The close button: ends the player, or hides it into the tray.
    fn close_player(&mut self, el: &ActiveEventLoop) {
        #[cfg(windows)]
        if self.close_to_tray && self.tray && self.shell.is_some() {
            self.set_in_tray(true);
            return;
        }
        self.quit(el);
    }

    /// Hides every window (the music goes on), or brings them back.
    fn set_in_tray(&mut self, hide: bool) {
        self.in_tray = hide;
        if hide {
            self.about = None;
            self.info_win = None;
        }
        for w in &self.wins {
            w.window.set_visible(!hide && w.visible);
        }
        if !hide {
            let w = &self.wins[MAIN].window;
            w.set_minimized(false);
            w.focus_window();
            self.mark_all();
        }
    }

    /// Clicks on the tray icon and on the taskbar buttons.
    #[cfg(windows)]
    fn tick_shell(&mut self, el: &ActiveEventLoop) {
        let Some(sh) = self.shell.as_mut() else { return };
        let events = sh.poll();
        let tray_hwnd = sh.hwnd;
        sh.set_tip(&draw::title_plain(&self.st));
        sh.show_buttons(self.st.play == Play::Playing);
        for e in events {
            match e {
                #[cfg(windows)]
                shell::ShellEvent::TrayClick => {
                    let hide = !self.in_tray;
                    self.set_in_tray(hide);
                }
                #[cfg(windows)]
                shell::ShellEvent::TrayMenu => self.tray_menu(el, tray_hwnd),
                #[cfg(windows)]
                shell::ShellEvent::Prev => self.st.prev(),
                #[cfg(windows)]
                shell::ShellEvent::Next => self.st.next(true),
                #[cfg(windows)]
                shell::ShellEvent::PlayPause => self.play_pause(),
                #[cfg(windows)]
                shell::ShellEvent::Renew => {
                    if let Some(sh) = self.shell.as_mut() {
                        sh.renew();
                    }
                }
            }
            self.mark_all();
        }
    }

    #[cfg(windows)]
    fn play_pause(&mut self) {
        if self.st.play == Play::Playing {
            self.st.pause();
        } else {
            self.st.play();
        }
    }

    #[cfg(windows)]
    fn tray_menu(&mut self, el: &ActiveEventLoop, hwnd: isize) {
        let playing = self.st.play == Play::Playing;
        let items = [
            MenuItem::Item(1, if self.in_tray { "Show SnazzAMP" } else { "Hide SnazzAMP" }),
            MenuItem::Sep,
            MenuItem::Item(2, "Previous"),
            MenuItem::Item(3, if playing { "Pause" } else { "Play" }),
            MenuItem::Item(4, "Next"),
            MenuItem::Item(5, "Stop"),
            MenuItem::Sep,
            MenuItem::Item(9, "Exit"),
        ];
        match win::popup_menu(hwnd, &items) {
            1 => {
                let hide = !self.in_tray;
                self.set_in_tray(hide);
            }
            2 => self.st.prev(),
            3 => self.play_pause(),
            4 => self.st.next(true),
            5 => self.st.stop(),
            9 => self.quit(el),
            _ => {}
        }
    }

    fn quit(&mut self, el: &ActiveEventLoop) {
        if self.opts.snapshot.is_none() {
            let mut cfg = self.cfg.clone();
            cfg.scale = self.skin.scale;
            cfg.has_pos = true;
            for i in 0..3 {
                cfg.pos[i] = [self.wins[i].pos.0, self.wins[i].pos.1];
                cfg.visible[i] = self.wins[i].visible;
            }
            cfg.pl_h = (self.pl_h as f32 / self.skin.scale).round() as i32;
            cfg.radio_h = (self.rd_h as f32 / self.skin.scale).round() as i32;
            cfg.radio_visible = self.wins[RD].visible;
            cfg.radio_has_pos = true;
            cfg.radio_pos = [self.wins[RD].pos.0, self.wins[RD].pos.1];
            cfg.radio_favs = self.radio.favs.clone();
            cfg.mini = self.mini;
            cfg.skin = self.skin_name.clone();
            cfg.check_updates = self.check_updates;
            cfg.tray = self.tray;
            cfg.close_to_tray = self.close_to_tray;
            self.st.to_config(&mut cfg);
            cfg.save();
        }
        self.about = None;
        self.info_win = None;
        self.full = None;
        #[cfg(windows)]
        {
            self.shell = None;
        }
        self.st.stop();
        el.exit();
    }

    fn tick(&mut self, el: &ActiveEventLoop) {
        self.ticks += 1;
        if self.ticks == 1 {
            if self.opts.enqueue {
                let paths = self.opts.paths.clone();
                self.st.add_paths(&paths);
            }
            if let Some(dir) = self.opts.template.clone() {
                self.export_skin_template(&dir);
            }
        }
        if self.ticks.is_multiple_of(6) {
            self.tick_inbox();
        }
        if let Some(u) = self.update_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.update_rx = None;
            self.st.message = Some(format!("SnazzAMP {} is available - right-click to update", u.version));
            self.update = Some(u);
            self.mark(MAIN);
            if let Some(dir) = self.opts.update_fetch.clone() {
                self.fetch_rx = self.update.as_ref().map(|u| net::fetch_update(u, dir));
            }
        }
        self.tick_fetch(el);
        #[cfg(windows)]
        self.tick_media();
        if self.tag_edit.is_some() && self.ticks.is_multiple_of(7) {
            if let Some(w) = &self.info_win {
                w.window.request_redraw();
            }
        }
        #[cfg(windows)]
        self.tick_shell(el);
        if self.opts.record.is_some()
            && !self.record_done
            && self.st.live.is_some()
            && self.started.elapsed().as_secs_f32() > 6.0
        {
            self.record_done = true;
            self.toggle_record();
        }
        if self.st.tick() {
            self.mark(PL);
            self.mark(MAIN);
            self.mark(RD);
        }
        if self.radio.poll() || (self.ticks.is_multiple_of(16) && self.wins[RD].window.has_focus()) {
            self.mark(RD);
        }
        if self.st.find.is_some() && self.ticks.is_multiple_of(8) {
            self.mark(PL);
        }
        if self.opts.radio_play && self.st.play == Play::Stopped && !self.radio.results.is_empty() {
            self.opts.radio_play = false;
            self.radio.sel = Some(0);
            self.play_selected_station();
        }
        let moving = self.st.bars.iter().any(|b| *b > 0.0) || self.st.peaks.iter().any(|b| *b > 0.0);
        if self.st.play != Play::Stopped || moving {
            if self.st.play == Play::Playing {
                self.st.marquee += 1.8 * self.skin.scale * 2.0;
            }
            self.mark(MAIN);
            let sec = self.st.engine.position() as u64;
            if sec != self.last_sec {
                self.last_sec = sec;
                self.mark(PL);
            }
        }
        if let Some(f) = &self.full {
            f.window.request_redraw();
        }
        // a row dragged past the top or bottom of the list keeps it scrolling
        if self.press.as_ref().is_some_and(|p| p.hit == Hit::List) && self.list_drag.is_some() {
            let g = pl_geo(&self.skin, self.wins[PL].size.1);
            let y = self.cursor[PL].1;
            if y < g.list.y || y >= g.list.bottom() {
                self.on_drag();
            }
        }
        if self.opts.selftest {
            self.selftest(el);
        }
        let t = self.started.elapsed().as_secs_f32();
        if self.opts.reopen.is_some_and(|at| t > at) {
            self.opts.reopen = None;
            let before = self.st.engine.position();
            self.st.recover_output();
            self.test_log += &format!("{t:.1}s output reconnected at {before:.1}s\n");
        } else if self.opts.reopen.is_none() && self.opts.snapshot.is_some() && t + 0.1 > self.opts.wait {
            let pos = self.st.engine.position();
            self.test_log += &format!(
                "{t:.1}s position {pos:.1}s, playing {}\n",
                self.st.play == Play::Playing
            );
        }
        if self.opts.ends {
            let id = self.st.current_id();
            let pos = self.st.engine.position();
            if self.st.play == Play::Playing && id != self.ends_at && pos > 0.3 {
                self.ends_at = id;
                let d = self.st.duration().unwrap_or(0.0);
                self.test_log += &format!(
                    "{:6.1}s track {:?} of {} len {d:.0}s\n",
                    self.started.elapsed().as_secs_f32(),
                    self.st.current.map(|c| c + 1),
                    self.st.list.len()
                );
                if d > 8.0 {
                    self.st.seek_to(d - 3.0);
                }
            }
        }
        if self.started.elapsed().as_secs_f32() > 1.0 {
            if let Some(t) = self.opts.seek.take() {
                self.st.seek_to(t);
            }
        }
        if let Some(dir) = self.opts.snapshot.clone() {
            if !self.snapshot_done && self.started.elapsed().as_secs_f32() >= self.opts.wait {
                self.snapshot_done = true;
                self.save_snapshot(&dir);
                self.quit(el);
            }
        }
    }

    fn fake_press(&mut self, i: usize, local: (i32, i32)) {
        self.cursor[i] = local;
        self.fake_cursor = Some((self.wins[i].pos.0 + local.0, self.wins[i].pos.1 + local.1));
        self.on_press(i);
    }

    fn fake_move(&mut self, d: (i32, i32)) {
        if let Some(c) = self.fake_cursor.as_mut() {
            *c = (c.0 + d.0, c.1 + d.1);
        }
        if let Some(w) = self.press.as_ref().map(|p| p.win) {
            self.cursor[w] = (self.cursor[w].0 + d.0, self.cursor[w].1 + d.1);
        }
        self.on_drag();
    }

    fn real_rect(&self, i: usize) -> Rect {
        let w = &self.wins[i].window;
        let p = w.outer_position().map(|p| (p.x, p.y)).unwrap_or((0, 0));
        let s = w.inner_size();
        Rect::new(p.0, p.1, s.width as i32, s.height as i32)
    }

    /// Drives the windows the way a mouse would and writes down what the
    /// system reports afterwards (run with --snapshot DIR --selftest).
    fn selftest(&mut self, el: &ActiveEventLoop) {
        let t = self.started.elapsed().as_secs_f32();
        let title = (self.skin.s(300), self.skin.s(24));
        let (m, e, p) = (self.real_rect(MAIN), self.real_rect(EQ), self.real_rect(PL));
        let mut check = |name: &str, ok: bool| {
            self.test_log += &format!(
                "{} {name}: main {m:?} eq {e:?} pl {p:?}\n",
                if ok { "PASS" } else { "FAIL" }
            );
        };
        match self.test_step {
            0 if t > 1.0 => {
                check(
                    "start: equalizer under the player, playlist beside both",
                    e.y == m.bottom() && e.x == m.x && p.x == m.right() && p.y == m.y && p.bottom() == e.bottom(),
                );
                // drop the playlist a few pixels away from the player's right side
                self.fake_press(PL, title);
                self.fake_move((m.right() + 9 - p.x, m.y - 8 - p.y));
                self.on_release(el);
            }
            1 if t > 1.4 => {
                check(
                    "playlist snapped to the right of the player",
                    p.x == m.right() && p.y == m.y,
                );
                // pull the resize corner down; the bottom edge should catch the equalizer's
                let grip = controls(PL, &self.skin, p.h)
                    .into_iter()
                    .find(|c| c.0 == Hit::Grip)
                    .unwrap()
                    .1;
                self.fake_press(PL, (grip.cx(), grip.cy()));
                self.fake_move((0, e.bottom() - p.bottom() - 6));
                self.on_release(el);
            }
            2 if t > 1.8 => {
                check(
                    "playlist resized, bottom snapped to the equalizer's",
                    p.bottom() == e.bottom() && p.y == m.y,
                );
                self.fake_press(MAIN, title);
                self.fake_move((-47, 31));
                self.on_release(el);
            }
            3 if t > 2.2 => {
                check(
                    "dragging the player moved all docked windows",
                    e.y == m.bottom() && e.x == m.x && p.x == m.right() && p.y == m.y,
                );
                self.fake_press(EQ, title);
                self.fake_move((300, 160));
                self.on_release(el);
            }
            4 if t > 2.6 => {
                check("equalizer moved alone", e.x != m.x && p.x == m.right() && p.y == m.y);
                self.fake_press(EQ, title);
                self.fake_move((m.x - e.x + 5, m.bottom() - e.y - 5));
                self.on_release(el);
                self.fake_press(PL, title);
                self.fake_move((m.x - p.x - 4, m.bottom() + e.h - p.y + 7));
                self.on_release(el);
            }
            5 if t > 3.0 => {
                check(
                    "back to a stack by magnet",
                    e.y == m.bottom() && p.y == e.bottom() && e.x == m.x && p.x == m.x,
                );
                self.set_scale(0.625);
            }
            6 if t > 3.5 => {
                check(
                    "bigger size keeps the stack",
                    e.y == m.bottom() && p.y == e.bottom() && e.x == m.x && m.w == self.skin.s(skin::W),
                );
                // drag the first playlist row two places down
                self.test_ids = self.st.list.iter().take(3).map(|e| e.id).collect();
                let g = pl_geo(&self.skin, self.wins[PL].size.1);
                self.fake_press(PL, (g.list.x + 40, g.list.y + g.pad + g.row_h / 2));
                self.fake_move((0, 2 * g.row_h));
                self.on_release(el);
            }
            7 if t > 3.9 => {
                let now: Vec<u64> = self.st.list.iter().take(3).map(|e| e.id).collect();
                let want = self.test_ids.clone();
                let ok = want.len() == 3 && now == [want[1], want[2], want[0]];
                // slider magnet: a press just off the middle lands on 0 dB, one far away does not
                let sk = &self.skin;
                let mid = (sk.s(skin::E_SLIDER_TOP) + sk.s(skin::E_SLIDER_BOTTOM)) / 2;
                let (x3, x4) = (sk.s(skin::E_SLIDER_X[3] as i32), sk.s(skin::E_SLIDER_X[4] as i32));
                let far = sk.s(50);
                self.fake_press(EQ, (x3, mid + 3));
                self.on_release(el);
                self.fake_press(EQ, (x4, mid - far));
                self.on_release(el);
                let (near_db, far_db) = (self.st.eq.gains[2], self.st.eq.gains[3]);
                let pf = |ok: bool| if ok { "PASS" } else { "FAIL" };
                self.test_log += &format!(
                    "{} playlist row dragged two places down: {now:?} from {want:?}\n",
                    pf(ok)
                );
                self.test_log += &format!(
                    "{} slider magnet: near the middle {near_db} dB, far from it {far_db:.1} dB\n",
                    pf(near_db == 0.0 && far_db > 2.0)
                );
            }
            8 if t > 4.3 => {
                let (width, height) = self.wins[MAIN].size;
                let old_scale = self.skin.scale;
                self.fake_press(MAIN, (width - 5, height - 5));
                self.fake_move((-width / 3, 0));
                self.on_release(el);
                let ok = self.skin.scale < old_scale * 0.8 && self.wins[MAIN].size.0 < width;
                self.test_log += &format!(
                    "{} corner resize changed scale from {old_scale:.3} to {:.3}\n",
                    if ok { "PASS" } else { "FAIL" },
                    self.skin.scale
                );
            }
            _ => return,
        }
        self.fake_cursor = None;
        self.test_step += 1;
    }

    fn save_snapshot(&mut self, dir: &std::path::Path) {
        let _ = std::fs::create_dir_all(dir);
        let mut log = String::new();
        for (i, name) in ["main", "eq", "playlist"].iter().enumerate() {
            self.redraw(i);
            let w = &self.wins[i];
            let r = save_png(&w.canvas, &dir.join(format!("{name}.png")));
            let real = w.window.outer_position().map(|p| (p.x, p.y)).unwrap_or((0, 0));
            let size = w.window.inner_size();
            log += &format!(
                "{name}: pos {:?} real {:?} size {:?} real {}x{} visible {} saved {:?}\n",
                w.pos, real, w.size, size.width, size.height, w.visible, r
            );
        }
        self.redraw_about();
        if let Some(w) = &self.about {
            log += &format!(
                "about: {}x{} saved {}\n",
                w.canvas.w,
                w.canvas.h,
                save_png(&w.canvas, &dir.join("about.png"))
            );
        }
        if self.opts.tag_test && self.info_win.is_some() {
            let before = self.st.engine.position();
            self.begin_tag_edit();
            if let Some(ed) = self.tag_edit.as_mut() {
                ed.fields[0] = "Edited Title".into();
                ed.fields[3] = "1999".into();
                if let Some((_, png)) = skin::PIECES.iter().find(|p| p.0 == "icon") {
                    ed.cover = tags::Cover::Set(png.to_vec());
                }
            }
            self.save_tags();
            log += &format!(
                "tags: {:?} edit still open {} cover {} play {:?} position {before:.1} -> {:.1}\n",
                self.st.message,
                self.tag_edit.is_some(),
                self.info_cover.is_some(),
                self.st.play,
                self.st.engine.position()
            );
            self.begin_tag_edit();
        }
        self.redraw_info();
        if let Some(w) = &self.info_win {
            let ok = save_png(&w.canvas, &dir.join("info.png"));
            log += &format!("info: saved {ok} rows {:?}\n", self.info_rows);
        }
        self.redraw_full();
        if let Some(w) = &self.full {
            log += &format!(
                "full: {}x{} saved {}\n",
                w.canvas.w,
                w.canvas.h,
                save_png(&w.canvas, &dir.join("full.png"))
            );
        }
        if self.wins[RD].visible {
            self.redraw(RD);
            let ok = save_png(&self.wins[RD].canvas, &dir.join("radio.png"));
            log += &format!(
                "radio: saved {ok} status {:?} results {} first {:?}\nlive {:?} net {:?}\n",
                self.radio.status,
                self.radio.results.len(),
                self.radio.results.first().map(|s| (&s.name, &s.codec, s.bitrate)),
                self.st.live,
                self.st.engine.net.as_ref().map(|n| n.state.lock().unwrap().clone()),
            );
        }
        #[cfg(windows)]
        {
            log += &format!("media controls: {}\n", self.smtc.is_some());
        }
        #[cfg(windows)]
        if self.opts.shell_test {
            self.set_in_tray(true);
            let hidden = self.wins.iter().all(|w| w.window.is_visible() == Some(false));
            self.set_in_tray(false);
            let back = self.wins.iter().all(|w| w.window.is_visible() == Some(w.visible));
            log += &format!(
                "shell: {} hidden in tray {hidden}, back {back}\n",
                self.shell.as_ref().map(|s| s.report.clone()).unwrap_or_default()
            );
        }
        log += &format!("update: {:?}\n", self.update);
        log += &format!("update fetch: {:?}\n", self.fetch_log);
        log += &format!(
            "play {:?} current {:?} position {:.2} duration {:?} info {:?}\nlist {} message {:?}\nbars {:?}\n",
            self.st.play,
            self.st.current,
            self.st.engine.position(),
            self.st.duration(),
            self.st.info,
            self.st.list.len(),
            self.st.message,
            self.st.bars
        );
        log += &self.test_log;
        let _ = std::fs::write(dir.join("info.txt"), log);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if !self.wins.is_empty() {
            return;
        }
        self.create_windows(el);
        #[cfg(windows)]
        {
            self.smtc = smtc::Smtc::new(self.wins[MAIN].hwnd);
        }
        // not in test runs, unless a test asks for it
        #[cfg(windows)]
        if self.opts.snapshot.is_none() || self.opts.shell_test {
            let mut sh = shell::Shell::new(self.wins[MAIN].hwnd);
            sh.set_tip("SnazzAMP");
            sh.set_tray(self.tray);
            sh.show_buttons(false);
            self.shell = Some(sh);
        }
        if !self.opts.paths.is_empty() && !self.opts.enqueue {
            let paths = self.opts.paths.clone();
            self.replace_and_play(&paths);
        } else if !self.cfg.playlist.is_empty() {
            let paths: Vec<PathBuf> = self.cfg.playlist.iter().map(PathBuf::from).collect();
            self.st.add_paths(&paths);
            self.st.name_stations(&self.cfg.stations);
            self.st.current = self.cfg.current.filter(|c| *c < self.st.list.len());
        }
        if let Some(q) = self.opts.radio.clone() {
            self.radio.query = q;
            self.set_visible(RD, true);
            self.radio_go();
        } else if self.wins[RD].visible {
            self.radio.search();
        }
        if self.opts.demo {
            self.st.eq.gains = [5.0, 4.0, 2.0, -2.0, -3.0, 1.0, 4.0, 6.0, 6.0, 6.0];
            self.st.eq_changed();
            if let Some(e) = self.st.list.get_mut(1) {
                e.sel = true;
            }
        }
        if self.opts.mini && !self.mini {
            self.toggle_mini();
        }
        if self.opts.info {
            self.open_info_selected(el);
        }
        if let Some(x) = self.opts.xfade {
            self.st.crossfade = x;
        }
        if let Some(v) = self.opts.vis {
            self.st.vis_style = v.min(5);
        }
        if self.opts.about {
            self.open_about(el);
        }
        if self.opts.full {
            self.toggle_full(el);
        }
        self.started = Instant::now();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.about.as_ref().is_some_and(|w| w.window.id() == id) {
            return self.about_event(event);
        }
        if self.full.as_ref().is_some_and(|w| w.window.id() == id) {
            return self.full_event(el, event);
        }
        if self.info_win.as_ref().is_some_and(|w| w.window.id() == id) {
            return self.info_event(event);
        }
        let Some(i) = self.wins.iter().position(|w| w.window.id() == id) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested if i == MAIN => self.close_player(el),
            WindowEvent::CloseRequested => self.set_visible(i, false),
            WindowEvent::RedrawRequested => self.redraw(i),
            WindowEvent::Moved(p) => {
                // minimised windows report a far-away position; ignore that
                if p.x > -30000 && p.y > -30000 {
                    self.wins[i].pos = (p.x, p.y);
                }
            }
            WindowEvent::Resized(_) => self.mark(i),
            WindowEvent::ScaleFactorChanged {
                mut inner_size_writer, ..
            } => {
                // the skin has its own size setting; do not let the system resize us
                let (w, h) = self.wins[i].size;
                let _ = inner_size_writer.request_inner_size(PhysicalSize::new(w as u32, h as u32));
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor[i] = (position.x as i32, position.y as i32);
                match &self.press {
                    Some(p) if p.win == i => self.on_drag(),
                    Some(_) => {}
                    None => {
                        let hit = self.hit_test(i, self.cursor[i].0, self.cursor[i].1);
                        let grip = (i == PL || i == RD) && hit == Hit::Grip;
                        if i == RD && hit == Hit::RdField {
                            self.wins[i].window.set_cursor(CursorIcon::Text);
                            return;
                        }
                        self.wins[i].window.set_cursor(if hit == Hit::ScaleGrip {
                            CursorIcon::NwseResize
                        } else if grip {
                            CursorIcon::NsResize
                        } else {
                            CursorIcon::Default
                        });
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => match (button, state) {
                (MouseButton::Left, ElementState::Pressed) => self.on_press(i),
                (MouseButton::Left, ElementState::Released) => self.on_release(el),
                (MouseButton::Right, ElementState::Released) => self.on_right_click(el, i),
                _ => {}
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if i == PL {
                    let max = self.st.list.len().saturating_sub(self.st.rows) as f32;
                    self.st.scroll = (self.st.scroll as f32 - lines * 3.0).clamp(0.0, max) as usize;
                } else if i == RD {
                    let max = self.radio.shown().len().saturating_sub(self.radio.rows) as f32;
                    self.radio.scroll = (self.radio.scroll as f32 - lines * 3.0).clamp(0.0, max) as usize;
                } else {
                    self.st.set_volume(self.st.volume + lines * 0.04);
                }
                self.mark_all();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if i == RD {
                    self.radio_key(el, &event);
                } else if self.st.find.is_some() {
                    self.find_key(&event);
                } else {
                    self.on_key(el, &event.logical_key);
                }
            }
            WindowEvent::Focused(_) if i == RD => self.mark(RD),
            WindowEvent::DroppedFile(path) => {
                let was_empty = self.st.list.is_empty();
                if let Some(first) = self.st.add_paths(&[path]) {
                    if was_empty || self.st.play == Play::Stopped {
                        self.st.play_index(first, 1);
                    }
                }
                self.mark_all();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.next_tick {
            self.next_tick = now + Duration::from_millis(33);
            if !self.wins.is_empty() {
                self.tick(el);
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(self.next_tick));
    }
}

fn parse_args() -> Opts {
    let mut o = Opts {
        paths: Vec::new(),
        snapshot: None,
        wait: 3.0,
        volume: None,
        scale: None,
        demo: false,
        selftest: false,
        seek: None,
        about: false,
        full: false,
        vis: None,
        ends: false,
        reopen: None,
        radio: None,
        radio_play: false,
        xfade: None,
        mini: false,
        info: false,
        record: None,
        enqueue: false,
        single: false,
        skin: None,
        template: None,
        update_test: None,
        update_fetch: None,
        shell_test: false,
        tag_test: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--snapshot" => o.snapshot = args.next().map(PathBuf::from),
            "--wait" => o.wait = args.next().and_then(|v| v.parse().ok()).unwrap_or(3.0),
            "--volume" => o.volume = args.next().and_then(|v| v.parse().ok()),
            "--scale" => o.scale = args.next().and_then(|v| v.parse().ok()),
            "--demo" => o.demo = true,
            "--selftest" => o.selftest = true,
            "--seek" => o.seek = args.next().and_then(|v| v.parse().ok()),
            "--about" => o.about = true,
            "--full" => o.full = true,
            "--ends" => o.ends = true,
            "--radio" => o.radio = args.next(),
            "--radio-play" => o.radio_play = true,
            "--mini" => o.mini = true,
            "--enqueue" => o.enqueue = true,
            "--shell-test" => o.shell_test = true,
            "--tag-test" => o.tag_test = true,
            "--update-test" => o.update_test = args.next(),
            "--update-fetch" => o.update_fetch = args.next().map(PathBuf::from),
            "--single" => o.single = true,
            "--skin" => o.skin = args.next().map(PathBuf::from),
            "--template" => o.template = args.next().map(PathBuf::from),
            "--record" => o.record = args.next().map(PathBuf::from),
            "--info" => o.info = true,
            "--xfade" => o.xfade = args.next().and_then(|v| v.parse().ok()),
            "--reopen" => o.reopen = args.next().and_then(|v| v.parse().ok()),
            "--vis" => o.vis = args.next().and_then(|v| v.parse().ok()),
            _ => o.paths.push(PathBuf::from(a)),
        }
    }
    o
}

const SKIN_README: &str = "SnazzAMP skin template
======================

This folder is a complete skin: a copy of the built-in one.  Change the
pictures, keep the file names, then choose the folder's name in the menu
under Skin.  Rename the folder to name your skin.  A picture you delete is
taken from the built-in skin, so a skin may hold only a few files.

The guide folder
----------------
guide/main.png, eq.png, pl.png and radio.png are maps of the four windows.
Draw on top of them, or keep them beside your picture as a reference.
  pink boxes  buttons and sliders.  They are clicked at exactly these places,
              so the parts you draw must stay inside their boxes.
  blue boxes  areas the program draws into (text, clock, visualizer, lists,
              lamps).  Leave them empty: a plain dark background.
Positions are fixed; a skin changes how things look, not where they are.

Pictures
--------
Any resolution works: a picture is scaled to its size below, so keep the
proportions.  PNG only.
  main.png    998 x 421   player
  eq.png      998 x 421   equalizer
  pl.png      998 x 735   playlist
  radio.png   998 x 734   radio
  handle_seek.png 112 x 34, handle_vol.png 46 x 27 (also balance),
  handle_eq.png 31 x 42, handle_scroll.png 22 x 70: slider handles, with a
              transparent background.
  icon.png    the logo shown in the About window.
  rb_*.png    the buttons of the radio window and the RADIO button of the
              player (off and on), with a transparent background.

Colours
-------
colors.json holds the colours of everything the program draws itself, as
#rrggbb in quotes.  Delete a line (or the file) to keep the built-in colour.
  text      clock, title, list rows       label     kbps, kHz, small labels
  current   the row that plays            selected  background of a marked row
  frame     frame of clock and title in mini mode
  vis_low, vis_mid, vis_high, vis_peak    visualizer: floor, middle, top, caps
  eq_low, eq_high                         equalizer curve: at 0 dB, at +-12 dB

What the program does itself
----------------------------
- A pressed button is your picture pushed in a little; no second picture.
- The lamps of EQ, PL, SHUFFLE, REPEAT, ON and AUTO are drawn lit in the
  picture; the program darkens a lamp that is off.  Draw lamps green.
- Playlist and radio can be made taller: the rows between the top part and
  the bottom part of the picture are repeated.  Keep the left and right
  frame beside the list plain, without ornaments.
- Sliders: draw the grooves empty; handles are separate pictures.
- Text colours are fixed (green on dark), so keep the display areas dark.
";

/// `--check OUT.txt FILES...`: decodes every file to its end and writes what happened.
fn check_files(out: &str, paths: &[std::path::PathBuf]) {
    let mut log = String::new();
    for p in paths {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        log += &match audio::check(p) {
            Ok((got, Some(want))) if (got - want).abs() > 3.0 => format!("SHORT {got:.0}s of {want:.0}s  {name}\n"),
            Ok((got, _)) => format!("ok    {got:.0}s  {name}\n"),
            Err(e) => format!("ERROR {e}  {name}\n"),
        };
    }
    let _ = std::fs::write(out, log);
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.first().map(String::as_str) == Some("--check") && raw.len() >= 2 {
        let mut files = Vec::new();
        for p in raw[2..].iter().map(std::path::PathBuf::from) {
            if state::is_playlist_file(&p) {
                files.extend(state::read_playlist(&p).into_iter().map(|i| i.path));
            } else {
                files.push(p);
            }
        }
        return check_files(&raw[1], &files);
    }
    let opts = parse_args();
    let note_dir = match &opts.snapshot {
        Some(d) => opts.single.then(|| d.clone()),
        None => state::config_dir(),
    };
    let instance = match note_dir.map(|d| claim_instance(&d, &opts)) {
        Some(Claim::Other) => return,
        Some(Claim::Mine(i)) => Some(i),
        _ => None,
    };
    let mut cfg = if opts.snapshot.is_some() {
        Config::default()
    } else {
        Config::load()
    };
    if let Some(v) = opts.volume {
        cfg.volume = v.clamp(0.0, 1.0);
    }
    if let Some(s) = opts.scale {
        cfg.scale = s;
    }
    if !(0.2..=2.0).contains(&cfg.scale) {
        // first start: up to 100%, leaving room for the player and
        // the equalizer with the playlist beside them
        let (cx, cy) = win::cursor_pos();
        let work = win::work_area(cx, cy);
        let (w, h) = ((2 * skin::W) as f32, (skin::MAIN_H + skin::EQ_H) as f32);
        cfg.scale = *SCALES
            .iter()
            .rev()
            .find(|s| **s <= 0.5 && h * **s <= work.h as f32 * 0.94 && w * **s <= work.w as f32 * 0.94)
            .unwrap_or(&SCALES[0]);
    }
    let fonts = match Fonts::load() {
        Ok(f) => f,
        Err(e) => {
            rfd::MessageDialog::new()
                .set_title("SnazzAMP")
                .set_description(e)
                .show();
            return;
        }
    };
    let check_updates = cfg.check_updates;
    let (tray, close_to_tray) = (cfg.tray, cfg.close_to_tray);
    // never in test runs, unless a test asks for it
    let update_rx = match (&opts.update_test, opts.snapshot.is_some()) {
        (Some(v), _) => Some(net::check_update(v.clone())),
        (None, false) if cfg!(windows) && check_updates => {
            Some(net::check_update(env!("CARGO_PKG_VERSION").to_string()))
        }
        _ => None,
    };
    let (skin_name, skin_dir) = match &opts.skin {
        Some(d) => ("test".to_string(), Some(d.clone())),
        None => match skin::list().into_iter().find(|s| s.0 == cfg.skin) {
            Some((name, dir)) => (name, Some(dir)),
            None => (String::new(), None),
        },
    };
    let skin = Skin::new(cfg.scale, skin_dir.as_deref());
    skin::use_colors(skin_dir.as_deref());
    let (lo, hi) = pl_limits(&skin);
    if cfg.pl_h == skin::PL_H {
        // the default of older versions
        cfg.pl_h = skin::MAIN_H + skin::EQ_H;
    }
    let pl_h = skin.s(cfg.pl_h).clamp(lo, hi);
    let (lo, hi) = rd_limits(&skin);
    let rd_h = skin.s(cfg.radio_h).clamp(lo, hi);
    let radio = net::Radio::new(cfg.radio_favs.clone());
    let st = State::new(&cfg);
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "linux")]
    {
        use winit::platform::x11::EventLoopBuilderExtX11;
        builder.with_x11();
    }
    let event_loop = builder.build().expect("event loop");
    let mut app = App {
        opts,
        cfg,
        wins: Vec::new(),
        st,
        skin,
        fonts,
        cursor: [(0, 0); NW],
        press: None,
        mods: ModifiersState::empty(),
        last_click: None,
        next_tick: Instant::now(),
        started: Instant::now(),
        pl_h,
        rd_h,
        radio,
        radio_click: None,
        ticks: 0,
        last_sec: u64::MAX,
        snapshot_done: false,
        fake_cursor: None,
        test_step: 0,
        test_log: String::new(),
        test_ids: Vec::new(),
        about: None,
        about_cursor: (0, 0),
        about_ok_down: false,
        full: None,
        full_opened: Instant::now(),
        last_vis_click: None,
        list_drag: None,
        ends_at: None,
        mini: false,
        last_title_click: None,
        info_win: None,
        info_rows: Vec::new(),
        info_cover: None,
        info_cursor: (0, 0),
        info_path: PathBuf::new(),
        tag_edit: None,
        full_cover: None,
        #[cfg(windows)]
        smtc: None,
        #[cfg(windows)]
        shell: None,
        tray,
        close_to_tray,
        in_tray: false,
        record_done: false,
        instance,
        last_open: None,
        skin_name,
        skin_dir,
        check_updates,
        update_rx,
        update: None,
        fetch_rx: None,
        fetch_log: None,
    };
    app.mini = app.cfg.mini;
    let _ = event_loop.run_app(&mut app);
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect::new(0, 0, 1920, 1040);

    #[test]
    fn snaps_under_another_window() {
        let fixed = [Rect::new(100, 100, 499, 210)];
        // dragged window a few pixels below and to the side of the fixed one
        let moving = [Rect::new(106, 318, 499, 210)];
        assert_eq!(snap_delta(&moving, &fixed, WORK, SNAP), (-6, -8));
    }

    #[test]
    fn snaps_beside_another_window() {
        let fixed = [Rect::new(100, 100, 499, 210)];
        let moving = [Rect::new(605, 109, 499, 210)];
        assert_eq!(snap_delta(&moving, &fixed, WORK, SNAP), (-6, -9));
    }

    #[test]
    fn far_windows_do_not_snap() {
        let fixed = [Rect::new(100, 100, 499, 210)];
        let moving = [Rect::new(700, 500, 499, 210)];
        assert_eq!(snap_delta(&moving, &fixed, WORK, SNAP), (0, 0));
    }

    #[test]
    fn snaps_to_screen_edges() {
        let moving = [Rect::new(5, 1040 - 210 - 9, 499, 210)];
        assert_eq!(snap_delta(&moving, &[], WORK, SNAP), (-5, 9));
    }

    #[test]
    fn touching_needs_a_shared_edge() {
        let a = Rect::new(100, 100, 499, 210);
        assert!(touching(a, Rect::new(100, 310, 499, 210)));
        assert!(touching(a, Rect::new(599, 150, 499, 210)));
        assert!(!touching(a, Rect::new(100, 311, 499, 210)));
        assert!(!touching(a, Rect::new(599, 310, 499, 210))); // only a corner
    }

    #[test]
    fn slider_round_trip() {
        for t in [0.0f32, 0.25, 0.5, 1.0] {
            let p = draw::slider_pos(100, 300, 12, t);
            assert!((slider_val(100, 300, 12, p) - t).abs() < 0.01);
        }
    }
}
