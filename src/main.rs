#![windows_subsystem = "windows"]
#![allow(clippy::too_many_arguments)]
//! SnazzAMP: three skinned windows (player, equalizer, playlist) that stick
//! to each other like magnets.

mod audio;
mod draw;
mod gfx;
mod midi;
mod skin;
mod state;
mod win;

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::platform::windows::WindowAttributesExtWindows;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{CursorIcon, Fullscreen, Icon, Window, WindowAttributes, WindowId, WindowLevel};

use draw::{controls, pl_geo, pl_limits, slider_val, EQ, MAIN, PL};
use gfx::{Canvas, Fonts, Rect};
use skin::Skin;
use state::{Config, Hit, Play, State};
use win::MenuItem;

/// How close (screen pixels) an edge must come before it snaps.
const SNAP: i32 = 14;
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
}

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
    let hwnd = match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    };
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
    pos0: [(i32, i32); 3],
    group: Vec<usize>,
    h0: i32,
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
    cursor: [(i32, i32); 3],
    press: Option<Press>,
    mods: ModifiersState,
    last_click: Option<(Instant, usize)>,
    next_tick: Instant,
    started: Instant,
    pl_h: i32,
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
}

impl App {
    fn sizes(&self) -> [(i32, i32); 3] {
        let w = self.skin.s(skin::W);
        [
            (w, self.skin.s(skin::MAIN_H)),
            (w, self.skin.s(skin::EQ_H)),
            (w, self.pl_h),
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
        for i in 0..3 {
            self.mark(i);
        }
    }

    fn create_windows(&mut self, el: &ActiveEventLoop) {
        let sizes = self.sizes();
        let (cx, cy) = win::cursor_pos();
        let work = win::work_area(cx, cy);
        let mut pos = [(0, 0); 3];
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
            let total = sizes[0].1 + sizes[1].1 + sizes[2].1;
            let x = work.x + (work.w / 12).max(20);
            let y = work.y + ((work.h - total) / 2).max(0);
            pos = [(x, y), (x, y + sizes[0].1), (x, y + sizes[0].1 + sizes[1].1)];
        }
        let icon = {
            let (rgba, w, h) = skin::icon_rgba();
            Icon::from_rgba(rgba, w, h).ok()
        };
        let titles = ["SnazzAMP", "SnazzAMP Equalizer", "SnazzAMP Playlist"];
        let mut owner = 0isize;
        for i in 0..3 {
            let mut attrs = Window::default_attributes()
                .with_title(titles[i])
                .with_decorations(false)
                .with_resizable(false)
                .with_visible(false)
                .with_inner_size(PhysicalSize::new(sizes[i].0 as u32, sizes[i].1 as u32))
                .with_position(PhysicalPosition::new(pos[i].0, pos[i].1))
                .with_window_icon(icon.clone())
                .with_undecorated_shadow(false);
            if i != MAIN {
                // owned windows stay with the player and have no taskbar button
                attrs = attrs.with_skip_taskbar(true).with_owner_window(owner);
            }
            let window = Rc::new(el.create_window(attrs).expect("cannot create window"));
            let hwnd = match window.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
                _ => 0,
            };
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
                visible: i == MAIN || self.cfg.visible[i],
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
        let vis = [self.wins[0].visible, self.wins[1].visible, self.wins[2].visible];
        let App {
            wins,
            st,
            skin,
            fonts,
            press,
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
            _ => {
                st.rows = pl_geo(skin, ch).rows;
                st.clamp_scroll();
                draw::draw_pl(&mut w.canvas, st, skin, fonts, pressed);
            }
        }
        present(w);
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
            .with_position(PhysicalPosition::new(pos.0, pos.1))
            .with_skip_taskbar(true)
            .with_owner_window(self.wins[MAIN].hwnd);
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
                    let _ = std::process::Command::new("explorer").arg(draw::ABOUT_URL).spawn();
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
        let App {
            full,
            st,
            fonts,
            full_opened,
            ..
        } = self;
        let Some(w) = full else { return };
        if fit_canvas(w) {
            draw::draw_full(&mut w.canvas, st, fonts, full_opened.elapsed() < Duration::from_secs(5));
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
                    self.st.vis_style = (self.st.vis_style + 1) % 4;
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
        self.wins[i].window.set_visible(on);
        self.mark_all();
    }

    /// Windows that hang on the player, directly or through another window.
    fn docked_group(&self) -> Vec<usize> {
        let mut group = vec![MAIN];
        let mut grew = true;
        while grew {
            grew = false;
            for i in 0..3 {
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
        let fixed: Vec<Rect> = (0..3)
            .filter(|i| !group.contains(i) && self.wins[*i].visible)
            .map(|i| self.wins[i].rect())
            .collect();
        let (ax, ay) = snap_delta(&moving, &fixed, win::work_area(cx, cy), SNAP);
        for g in group {
            self.move_to(g, (pos0[g].0 + dx + ax, pos0[g].1 + dy + ay));
        }
    }

    fn resize_playlist(&mut self) {
        let Some(p) = &self.press else { return };
        let (cx, cy) = self.cursor_screen();
        let (lo, hi) = pl_limits(&self.skin);
        let mut h = (p.h0 + cy - p.cursor0.1).clamp(lo, hi);
        // the bottom edge is magnetic too
        let me = self.wins[PL].rect();
        let bottom = me.y + h;
        let mut best = SNAP + 1;
        let mut edges = vec![win::work_area(cx, cy).bottom()];
        for i in [MAIN, EQ] {
            if self.wins[i].visible {
                edges.push(self.wins[i].rect().bottom());
                edges.push(self.wins[i].rect().y);
            }
        }
        for e in edges {
            let d = e - bottom;
            if d.abs() < best && (lo..=hi).contains(&(h + d)) {
                best = d.abs();
                h = (p.h0 + cy - p.cursor0.1).clamp(lo, hi) + d;
            }
        }
        if h != self.pl_h {
            self.pl_h = h;
            self.wins[PL].size.1 = h;
            let _ = self.wins[PL]
                .window
                .request_inner_size(PhysicalSize::new(me.w as u32, h as u32));
            self.mark(PL);
        }
    }

    fn set_scale(&mut self, scale: f32) {
        let old = self.skin.scale;
        if (old - scale).abs() < 0.001 {
            return;
        }
        self.about = None;
        // remember which window hangs under which
        let mut below = [None; 3];
        for i in [EQ, PL] {
            for j in 0..3 {
                let (a, b) = (self.wins[i].rect(), self.wins[j].rect());
                if i != j && self.wins[i].visible && self.wins[j].visible && a.y == b.bottom() && a.x == b.x {
                    below[i] = Some(j);
                }
            }
        }
        let design_h = self.pl_h as f32 / old;
        self.skin = Skin::new(scale);
        let (lo, hi) = pl_limits(&self.skin);
        self.pl_h = ((design_h * scale).round() as i32).clamp(lo, hi);
        let sizes = self.sizes();
        let main = self.wins[MAIN].pos;
        let mut pos = [main; 3];
        for i in [EQ, PL] {
            let p = self.wins[i].pos;
            let k = scale / old;
            pos[i] = (
                main.0 + ((p.0 - main.0) as f32 * k).round() as i32,
                main.1 + ((p.1 - main.1) as f32 * k).round() as i32,
            );
        }
        for _ in 0..2 {
            for i in [EQ, PL] {
                if let Some(j) = below[i] {
                    pos[i] = (pos[j].0, pos[j].1 + sizes[j].1);
                }
            }
        }
        for i in 0..3 {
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
            pos0: [self.wins[0].pos, self.wins[1].pos, self.wins[2].pos],
            group,
            h0: self.wins[PL].size.1,
            inside: true,
        });
        match hit {
            Hit::List => self.list_click(y),
            Hit::Volume | Hit::Balance | Hit::Seek | Hit::Band(_) | Hit::Scroll => self.on_drag(),
            _ => {}
        }
        self.mark(i);
    }

    fn list_click(&mut self, y: i32) {
        let g = pl_geo(&self.skin, self.wins[PL].size.1);
        let row = self.st.scroll + ((y - g.list.y - g.pad).max(0) / g.row_h) as usize;
        let n = self.st.list.len();
        let ctrl = self.mods.control_key();
        self.list_drag = None;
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
            Hit::Grip => return self.resize_playlist(),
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
            Hit::Drag | Hit::Grip | Hit::Volume | Hit::Balance | Hit::Band(_) | Hit::Scroll => {}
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
            Hit::Close if i == MAIN => self.quit(el),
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
                    self.st.vis_style = (self.st.vis_style + 4) % 5;
                    self.last_vis_click = None;
                    self.toggle_full(el);
                } else {
                    self.st.vis_style = (self.st.vis_style + 1) % 5;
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
                    3 => self.st.retain(|e| e.path.exists()),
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
        let labels: Vec<String> = SCALES
            .iter()
            .map(|s| format!("Size {}%", (s * 200.0).round()))
            .collect();
        let mut items = vec![
            MenuItem::Item(1, "Open file(s)..."),
            MenuItem::Item(2, "Open folder..."),
            MenuItem::Sep,
            MenuItem::Check(3, "Equalizer", self.wins[EQ].visible),
            MenuItem::Check(4, "Playlist", self.wins[PL].visible),
            MenuItem::Sep,
        ];
        for (k, l) in labels.iter().enumerate() {
            items.push(MenuItem::Check(
                20 + k as u32,
                l,
                (SCALES[k] - self.skin.scale).abs() < 0.01,
            ));
        }
        items.push(MenuItem::Sep);
        let styles: Vec<String> = draw::VIS_STYLES.iter().map(|n| format!("Visualizer: {n}")).collect();
        for (k, l) in styles.iter().enumerate() {
            items.push(MenuItem::Check(30 + k as u32, l, self.st.vis_style as usize == k));
        }
        items.extend([
            MenuItem::Item(7, "Visualizer full screen\tF11"),
            MenuItem::Sep,
            MenuItem::Check(5, "Always on top", self.st.on_top),
            MenuItem::Check(6, "Show time remaining", self.st.show_remaining),
            MenuItem::Sep,
            MenuItem::Item(8, "About SnazzAMP..."),
            MenuItem::Item(9, "Exit"),
        ]);
        match self.menu(i, &items) {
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
            k if (30..35).contains(&k) => self.st.vis_style = (k - 30) as u8,
            k if k >= 20 && (k as usize - 20) < SCALES.len() => self.set_scale(SCALES[k as usize - 20]),
            _ => {}
        }
        self.mark_all();
    }

    fn on_key(&mut self, el: &ActiveEventLoop, key: &Key) {
        let ctrl = self.mods.control_key();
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
            self.st.to_config(&mut cfg);
            cfg.save();
        }
        self.about = None;
        self.full = None;
        self.st.stop();
        el.exit();
    }

    fn tick(&mut self, el: &ActiveEventLoop) {
        if self.st.tick() {
            self.mark(PL);
            self.mark(MAIN);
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
                    "start: stacked",
                    e.y == m.bottom() && p.y == e.bottom() && e.x == m.x && p.x == m.x,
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
        self.redraw_full();
        if let Some(w) = &self.full {
            log += &format!(
                "full: {}x{} saved {}\n",
                w.canvas.w,
                w.canvas.h,
                save_png(&w.canvas, &dir.join("full.png"))
            );
        }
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
        if !self.opts.paths.is_empty() {
            let paths = self.opts.paths.clone();
            self.replace_and_play(&paths);
        } else if !self.cfg.playlist.is_empty() {
            let paths: Vec<PathBuf> = self.cfg.playlist.iter().map(PathBuf::from).collect();
            self.st.add_paths(&paths);
            self.st.current = self.cfg.current.filter(|c| *c < self.st.list.len());
        }
        if self.opts.demo {
            self.st.eq.gains = [5.0, 4.0, 2.0, -2.0, -3.0, 1.0, 4.0, 6.0, 6.0, 6.0];
            self.st.eq_changed();
            if let Some(e) = self.st.list.get_mut(1) {
                e.sel = true;
            }
        }
        if let Some(v) = self.opts.vis {
            self.st.vis_style = v.min(4);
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
        let Some(i) = self.wins.iter().position(|w| w.window.id() == id) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested if i == MAIN => self.quit(el),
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
                        let grip = i == PL && self.hit_test(i, self.cursor[i].0, self.cursor[i].1) == Hit::Grip;
                        self.wins[i].window.set_cursor(if grip {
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
                } else {
                    self.st.set_volume(self.st.volume + lines * 0.04);
                }
                self.mark_all();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.on_key(el, &event.logical_key);
            }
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
            "--vis" => o.vis = args.next().and_then(|v| v.parse().ok()),
            _ => o.paths.push(PathBuf::from(a)),
        }
    }
    o
}

fn main() {
    let opts = parse_args();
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
    if !(0.3..=2.0).contains(&cfg.scale) {
        // first start: the biggest size that leaves room for all three windows
        let (cx, cy) = win::cursor_pos();
        let work = win::work_area(cx, cy);
        let total = (skin::MAIN_H + skin::EQ_H + skin::PL_H) as f32;
        cfg.scale = *SCALES
            .iter()
            .rev()
            .find(|s| total * **s <= work.h as f32 * 0.94)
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
    let skin = Skin::new(cfg.scale);
    let (lo, hi) = pl_limits(&skin);
    let pl_h = skin.s(cfg.pl_h).clamp(lo, hi);
    let st = State::new(&cfg);
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = App {
        opts,
        cfg,
        wins: Vec::new(),
        st,
        skin,
        fonts,
        cursor: [(0, 0); 3],
        press: None,
        mods: ModifiersState::empty(),
        last_click: None,
        next_tick: Instant::now(),
        started: Instant::now(),
        pl_h,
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
    };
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
