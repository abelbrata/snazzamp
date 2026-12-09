//! Paints the three windows.
use crate::gfx::{rgb, Canvas, Fonts, Rect};
use crate::skin::*;
use crate::state::{fmt_time, Hit, Play, State, NB};

pub const MAIN: usize = 0;
pub const EQ: usize = 1;
pub const PL: usize = 2;

const GREEN: u32 = rgb(0, 228, 0);
const LABEL: u32 = rgb(196, 198, 226);

/// Slider maths: `t` 0..1 to a handle centre between lo..hi, and back.
pub fn slider_pos(lo: i32, hi: i32, half: i32, t: f32) -> i32 {
    let (a, b) = (lo + half, hi - half);
    a + ((b - a) as f32 * t.clamp(0.0, 1.0)).round() as i32
}
pub fn slider_val(lo: i32, hi: i32, half: i32, p: i32) -> f32 {
    let (a, b) = (lo + half, hi - half);
    ((p - a) as f32 / (b - a).max(1) as f32).clamp(0.0, 1.0)
}

pub struct PlGeo {
    /// the black list area
    pub list: Rect,
    pub row_h: i32,
    pub rows: usize,
    pub pad: i32,
    /// where the scrollbar handle travels
    pub track: Rect,
    /// how far the bottom parts moved down compared with the layout picture
    pub off: i32,
}

pub fn pl_geo(skin: &Skin, h: i32) -> PlGeo {
    let off = h - skin.pl.h;
    let list = Rect::ltrb(
        skin.s(P_LIST_X0),
        skin.s(P_LIST_TOP),
        skin.s(P_LIST_X1),
        skin.s(P_LIST_BOTTOM) + off,
    );
    let row_h = skin.s(P_ROW).max(8);
    let pad = skin.s(6);
    let rows = ((list.h - pad) / row_h).max(1) as usize;
    let track = Rect::ltrb(skin.s(936), list.y + skin.s(3), skin.s(960), list.bottom() - skin.s(3));
    PlGeo {
        list,
        row_h,
        rows,
        pad,
        track,
        off,
    }
}

/// Smallest and largest playlist window height, in screen pixels.
pub fn pl_limits(skin: &Skin) -> (i32, i32) {
    let fixed = skin.pl.h - (skin.s(P_LIST_BOTTOM) - skin.s(P_LIST_TOP));
    (fixed + skin.s(P_ROW) * 2 + skin.s(8), fixed + skin.s(P_ROW) * 60)
}

/// Clickable parts of a window, in screen pixels.  First match wins.
pub fn controls(win: usize, skin: &Skin, h: i32) -> Vec<(Hit, Rect)> {
    let r = |x: Rect| skin.r(x);
    match win {
        MAIN => vec![
            (Hit::Menu, r(M_MENU)),
            (Hit::Min, r(M_MIN)),
            (Hit::Shade, r(M_SHADE)),
            (Hit::Close, r(M_CLOSE)),
            (Hit::TimeDisp, r(M_VIS)),
            (Hit::EqBtn, r(M_EQBTN)),
            (Hit::PlBtn, r(M_PLBTN)),
            (
                Hit::Volume,
                r(Rect::ltrb(
                    M_VOL.x - 4,
                    M_VOL.y - 14,
                    M_VOL.right() + 6,
                    M_VOL.bottom() + 14,
                )),
            ),
            (
                Hit::Balance,
                r(Rect::ltrb(
                    M_BAL.x - 6,
                    M_BAL.y - 14,
                    M_BAL.right() + 4,
                    M_BAL.bottom() + 14,
                )),
            ),
            (
                Hit::Seek,
                r(Rect::ltrb(
                    M_SEEK.x - 2,
                    M_SEEK.y - 4,
                    M_SEEK.right() + 2,
                    M_SEEK.bottom() + 4,
                )),
            ),
            (Hit::Prev, r(M_PREV)),
            (Hit::Play, r(M_PLAY)),
            (Hit::Pause, r(M_PAUSE)),
            (Hit::Stop, r(M_STOP)),
            (Hit::Next, r(M_NEXT)),
            (Hit::Eject, r(M_EJECT)),
            (Hit::Shuffle, r(M_SHUFFLE)),
            (Hit::Repeat, r(M_REPEAT)),
            (Hit::Logo, r(M_LOGO)),
        ],
        EQ => {
            let mut v = vec![
                (Hit::Shade, r(E_SHADE)),
                (Hit::Close, r(E_CLOSE)),
                (Hit::EqOn, r(E_ON)),
                (Hit::EqAuto, r(E_AUTO)),
                (Hit::Presets, r(E_PRESETS)),
            ];
            for (i, &x) in E_SLIDER_X.iter().enumerate() {
                let x = x as i32;
                v.push((
                    Hit::Band(i),
                    r(Rect::ltrb(x - 26, E_SLIDER_TOP - 4, x + 26, E_SLIDER_BOTTOM + 4)),
                ));
            }
            v
        }
        _ => {
            let g = pl_geo(skin, h);
            let b = |x: Rect| skin.r(x).offset(0, g.off);
            let mut v = vec![
                (Hit::Shade, r(P_SHADE)),
                (Hit::Close, r(P_CLOSE)),
                (Hit::Grip, b(P_GRIP)),
                (
                    Hit::Scroll,
                    Rect::ltrb(g.track.x - skin.s(4), g.list.y, g.list.right(), g.list.bottom()),
                ),
                (Hit::List, g.list),
                (Hit::Add, b(P_ADD)),
                (Hit::Rem, b(P_REM)),
                (Hit::Sel, b(P_SEL)),
                (Hit::Misc, b(P_MISC)),
                (Hit::Opts, b(P_OPTS)),
            ];
            let mini = [Hit::Prev, Hit::Play, Hit::Pause, Hit::Stop, Hit::Next, Hit::Eject];
            for (hit, rc) in mini.iter().zip(P_MINI) {
                v.push((*hit, b(rc)));
            }
            v
        }
    }
}

/// Buttons that look pressed while the mouse holds them.
fn is_push_button(hit: Hit) -> bool {
    !matches!(
        hit,
        Hit::Drag
            | Hit::Volume
            | Hit::Balance
            | Hit::Seek
            | Hit::TimeDisp
            | Hit::Band(_)
            | Hit::Grip
            | Hit::List
            | Hit::Scroll
            | Hit::Logo
    )
}

fn draw_pressed(c: &mut Canvas, win: usize, skin: &Skin, pressed: Option<Hit>) {
    let Some(hit) = pressed else { return };
    if !is_push_button(hit) {
        return;
    }
    if let Some((_, rect)) = controls(win, skin, c.h).into_iter().find(|(h, _)| *h == hit) {
        c.press(rect, skin.s(3).max(1));
    }
}

/// Turns the green corner lamp of a toggle button off.
fn led_off(c: &mut Canvas, r: Rect) {
    c.map(r, |p| {
        let (rr, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
        if g > rr + 36 && g > b + 36 {
            let v = 62 + g / 9;
            rgb(v as u8, (v + 6) as u8, (v + 4) as u8)
        } else {
            p
        }
    });
}

/// "mono"/"stereo" words: grey when off, green when on.
fn word_light(c: &mut Canvas, r: Rect, on: bool) {
    c.map(r, |p| {
        let (rr, g, b) = (((p >> 16) & 255) as i32, ((p >> 8) & 255) as i32, (p & 255) as i32);
        let green = g > rr + 30 && g > b + 30;
        if on && !green {
            let lum = (rr + g + b) / 3;
            let t = ((lum - 78) as f32 / 70.0).clamp(0.0, 1.0);
            let mixc = |from: i32, to: f32| (from as f32 + (to - from as f32) * t) as u8;
            rgb(mixc(rr, 0.0), mixc(g, (lum as f32 * 1.5).min(245.0)), mixc(b, 0.0))
        } else if !on && green {
            let v = (g as f32 * 0.72) as i32;
            rgb((v * 9 / 10) as u8, (v * 9 / 10) as u8, v.min(255) as u8)
        } else {
            p
        }
    });
}

/// One seven-segment digit.
fn seg_digit(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, t: i32, d: u8, color: u32) {
    //  aaa
    // f   b
    //  ggg
    // e   c
    //  ddd
    const MASK: [u8; 10] = [
        0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111, 0b1111111, 0b1101111,
    ];
    let m = MASK[(d % 10) as usize];
    let g = (t / 3).max(1);
    let mid = y + (h - t) / 2;
    let half = (h - t) / 2;
    let segs = [
        Rect::new(x + g, y, w - 2 * g, t),                  // a
        Rect::new(x + w - t, y + g, t, half + t - 2 * g),   // b
        Rect::new(x + w - t, mid + g, t, half + t - 2 * g), // c
        Rect::new(x + g, y + h - t, w - 2 * g, t),          // d
        Rect::new(x, mid + g, t, half + t - 2 * g),         // e
        Rect::new(x, y + g, t, half + t - 2 * g),           // f
        Rect::new(x + g, mid, w - 2 * g, t),                // g
    ];
    for (i, s) in segs.iter().enumerate() {
        if m & (1 << i) != 0 {
            c.fill(*s, color);
        }
    }
}

fn text_mid(fonts: &mut Fonts, c: &mut Canvas, bold: bool, text: &str, px: f32, x: f32, cy: i32, color: u32) -> f32 {
    let base = cy + (px * 0.36).round() as i32;
    fonts.draw(c, bold, text, px, x, base, color)
}

fn lerp_color(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> u32 {
    let m = |x: f32, y: f32| (x + (y - x) * t.clamp(0.0, 1.0)) as u8;
    rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

pub fn draw_main(c: &mut Canvas, st: &State, skin: &Skin, fonts: &mut Fonts, vis: [bool; 3], pressed: Option<Hit>) {
    c.reset_clip();
    c.blit(&skin.main, 0, 0);
    let sc = skin.scale;
    let s = |v: i32| skin.s(v);

    if !st.shuffle {
        led_off(c, skin.r(M_SHUFLED));
    }
    if !st.repeat {
        led_off(c, skin.r(M_REPLED));
    }
    if !vis[EQ] {
        led_off(c, skin.r(M_EQLED));
    }
    if !vis[PL] {
        led_off(c, skin.r(M_PLLED));
    }
    let loaded = st.play != Play::Stopped && st.info.is_some();
    let channels = if loaded {
        st.info.as_ref().map(|i| i.channels)
    } else {
        None
    };
    word_light(c, skin.r(M_STEREO), matches!(channels, Some(n) if n >= 2));
    word_light(c, skin.r(M_MONO), channels == Some(1));

    // ---- time and spectrum
    let v = skin.r(M_VIS);
    c.set_clip(v);
    let pos = st.engine.position();
    let dur = st.duration();
    let (ix, iy, isz) = (s(58), s(101), s(30));
    match st.play {
        Play::Playing => {
            for row in 0..isz {
                let half = (isz / 2 - (row - isz / 2).abs()).max(0);
                c.fill(Rect::new(ix, iy + row, half * 2 * 9 / 10 + 1, 1), GREEN);
            }
        }
        Play::Paused => {
            c.fill(Rect::new(ix, iy, isz / 3, isz), GREEN);
            c.fill(Rect::new(ix + isz * 5 / 9, iy, isz / 3, isz), GREEN);
        }
        Play::Stopped => c.fill(Rect::new(ix, iy + s(3), isz - s(6), isz - s(6)), rgb(0, 120, 0)),
    }
    if loaded {
        let blink_off = st.play == Play::Paused
            && std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .is_ok_and(|d| d.subsec_millis() < 500);
        if !blink_off {
            let shown = match (st.show_remaining, dur) {
                (true, Some(d)) => (d - pos).max(0.0),
                _ => pos,
            } as u64;
            let (m, sec) = ((shown / 60).min(999), shown % 60);
            let (dw, dh, dt, gap) = (s(31), s(50), s(7).max(2), s(9));
            let y = s(91);
            let mut x = s(if m >= 100 { 106 } else { 134 });
            if st.show_remaining && dur.is_some() {
                c.fill(Rect::new(x - dw + s(4), y + (dh - dt) / 2, dw - s(10), dt), GREEN);
            }
            let mut digits = vec![(m / 10 % 10) as u8, (m % 10) as u8];
            if m >= 100 {
                digits.insert(0, (m / 100) as u8);
            }
            for d in digits {
                seg_digit(c, x, y, dw, dh, dt, d, GREEN);
                x += dw + gap;
            }
            c.fill(Rect::new(x, y + dh / 4, dt, dt), GREEN);
            c.fill(Rect::new(x, y + dh * 3 / 4 - dt, dt, dt), GREEN);
            x += dt + gap;
            for d in [(sec / 10) as u8, (sec % 10) as u8] {
                seg_digit(c, x, y, dw, dh, dt, d, GREEN);
                x += dw + gap;
            }
        }
    }
    let (bx, by, bh) = (s(54), s(224), s(66));
    let (pitch, bw) = (s(16).max(3), s(12).max(2));
    for i in 0..NB {
        let x = bx + i as i32 * pitch;
        let h = (st.bars[i] * bh as f32) as i32;
        for row in 0..h {
            let t = row as f32 / bh as f32;
            let col = if t < 0.55 {
                lerp_color((20.0, 200.0, 20.0), (220.0, 230.0, 30.0), t / 0.55)
            } else {
                lerp_color((220.0, 230.0, 30.0), (240.0, 60.0, 30.0), (t - 0.55) / 0.45)
            };
            c.fill(Rect::new(x, by - row - 1, bw, 1), col);
        }
        let ph = (st.peaks[i] * bh as f32) as i32;
        if ph > 1 {
            c.fill(Rect::new(x, by - ph - s(3).max(1), bw, s(3).max(1)), rgb(214, 220, 236));
        }
    }
    c.reset_clip();

    // ---- title
    let tb = skin.r(M_TITLE);
    c.set_clip(tb);
    let px = 33.0 * sc;
    let text = match (&st.message, st.current.and_then(|i| st.list.get(i).map(|e| (i, e)))) {
        (Some(m), _) => m.clone(),
        (None, Some((i, e))) => match e.dur {
            Some(d) => format!("{}. {} ({})", i + 1, e.title, fmt_time(d)),
            None => format!("{}. {}", i + 1, e.title),
        },
        (None, None) => "SnazzAMP".to_string(),
    };
    let x0 = (tb.x + s(8)) as f32;
    let width = fonts.width(false, &text, px);
    if width <= (tb.w - s(16)) as f32 {
        text_mid(fonts, c, false, &text, px, x0, tb.cy(), GREEN);
    } else {
        let long = format!("{text}   ***   ");
        let lw = fonts.width(false, &long, px);
        let shift = st.marquee % lw;
        let end = text_mid(fonts, c, false, &long, px, x0 - shift, tb.cy(), GREEN);
        text_mid(fonts, c, false, &long, px, end, tb.cy(), GREEN);
    }
    c.reset_clip();

    // ---- bitrate, sample rate
    let small = 27.0 * sc;
    if let (true, Some(info)) = (loaded, &st.info) {
        for (rect, value) in [(M_KBPS, info.kbps), (M_KHZ, info.rate / 1000)] {
            let r = skin.r(rect);
            if value > 0 {
                let t = value.min(9999).to_string();
                let w = fonts.width(true, &t, small);
                c.set_clip(r);
                text_mid(
                    fonts,
                    c,
                    true,
                    &t,
                    small,
                    r.right() as f32 - w - s(5) as f32,
                    r.cy(),
                    GREEN,
                );
                c.reset_clip();
            }
        }
    }
    let ly = skin.r(M_KBPS).cy();
    text_mid(fonts, c, true, "kbps", small, s(468) as f32, ly, LABEL);
    text_mid(fonts, c, true, "kHz", small, s(617) as f32, ly, LABEL);

    // ---- volume and balance
    let (vr, br) = (skin.r(M_VOL), skin.r(M_BAL));
    let panel = c.pixel(s(640), s(246));
    c.fill(
        skin.r(Rect::ltrb(
            M_VOL.right() + 3,
            M_VOL.y - 5,
            M_BAL.x - 3,
            M_VOL.bottom() + 5,
        )),
        panel,
    );
    c.fill(
        vr,
        lerp_color((40.0, 200.0, 40.0), (255.0, 136.0, 16.0), st.volume * 1.15),
    );
    c.fill(
        br,
        lerp_color((40.0, 200.0, 40.0), (255.0, 136.0, 16.0), st.balance.abs()),
    );
    let hx = slider_pos(vr.x, vr.right(), skin.vol.w / 2, st.volume);
    c.sprite(&skin.vol, hx - skin.vol.w / 2, vr.cy() - skin.vol.h / 2);
    let hx = slider_pos(br.x, br.right(), skin.vol.w / 2, (st.balance + 1.0) / 2.0);
    c.sprite(&skin.vol, hx - skin.vol.w / 2, br.cy() - skin.vol.h / 2);

    // ---- position
    if loaded {
        let t = match (st.seek_drag, dur) {
            (Some(t), _) => t,
            (None, Some(d)) if d > 0.0 => (pos / d) as f32,
            _ => 0.0,
        };
        let sr = skin.r(M_SEEK);
        let hx = slider_pos(sr.x, sr.right(), skin.seek.w / 2, t);
        c.sprite(&skin.seek, hx - skin.seek.w / 2, sr.cy() - skin.seek.h / 2);
    }
    draw_pressed(c, MAIN, skin, pressed);
}

/// Gain (dB) of the response curve at a fraction 0..1 across the ten bands.
fn curve_at(g: &[f32; 10], t: f32) -> f32 {
    let p = t.clamp(0.0, 1.0) * 9.0;
    let i = (p.floor() as usize).min(8);
    let f = p - i as f32;
    let at = |k: i32| g[k.clamp(0, 9) as usize];
    let (p0, p1, p2, p3) = (at(i as i32 - 1), at(i as i32), at(i as i32 + 1), at(i as i32 + 2));
    // Catmull-Rom
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * f
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * f * f
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * f * f * f)
}

pub fn draw_eq(c: &mut Canvas, st: &State, skin: &Skin, pressed: Option<Hit>) {
    c.reset_clip();
    c.blit(&skin.eq, 0, 0);
    if !st.eq.on {
        led_off(c, skin.r(E_ONLED));
    }
    if !st.eq_auto {
        led_off(c, skin.r(E_AUTOLED));
    }
    // response curve
    let g = skin.r(E_GRAPH);
    c.set_clip(g);
    let (x0, x1) = (skin.s(320), skin.s(711));
    let mid = skin.s(96) as f32;
    let amp = (g.h as f32 / 2.0) - skin.s(4) as f32;
    let th = skin.s(4).max(2);
    let mut last: Option<i32> = None;
    for x in x0..=x1 {
        let db = curve_at(&st.eq.gains, (x - x0) as f32 / (x1 - x0).max(1) as f32).clamp(-12.0, 12.0);
        let y = (mid - db / 12.0 * amp).round() as i32;
        let (a, b) = match last {
            Some(l) => (l.min(y), l.max(y)),
            None => (y, y),
        };
        let col = lerp_color((60.0, 230.0, 70.0), (255.0, 90.0, 40.0), db.abs() / 12.0);
        c.fill(
            Rect::new(x, a - th / 2, 1, b - a + th),
            if st.eq.on { col } else { rgb(120, 124, 150) },
        );
        last = Some(y);
    }
    c.reset_clip();
    // sliders
    let (top, bottom) = (skin.s(E_SLIDER_TOP), skin.s(E_SLIDER_BOTTOM));
    for (i, &x) in E_SLIDER_X.iter().enumerate() {
        let db = if i == 0 { st.eq.preamp } else { st.eq.gains[i - 1] };
        let y = slider_pos(top, bottom, skin.eqh.h / 2, 0.5 - db / 24.0);
        let cx = (x * skin.scale).round() as i32;
        c.sprite(&skin.eqh, cx - skin.eqh.w / 2, y - skin.eqh.h / 2);
    }
    draw_pressed(c, EQ, skin, pressed);
}

pub fn draw_pl(c: &mut Canvas, st: &State, skin: &Skin, fonts: &mut Fonts, pressed: Option<Hit>) {
    c.reset_clip();
    let sc = skin.scale;
    let s = |v: i32| skin.s(v);
    let img = &skin.pl;
    let (top, b0) = (s(P_SLICE_TOP), s(P_SLICE_BOTTOM));
    let bh = img.h - b0;
    c.blit_part(img, Rect::new(0, 0, img.w, top), 0, 0);
    let mid = Rect::new(0, s(P_SLICE_MID), img.w, 1);
    for y in top..(c.h - bh).max(top) {
        c.blit_part(img, mid, 0, y);
    }
    c.blit_part(img, Rect::new(0, b0, img.w, bh), 0, c.h - bh);

    let g = pl_geo(skin, c.h);
    c.set_clip(g.list);
    let px = 39.0 * sc;
    let text_right = g.track.x - s(10);
    for row in 0..=g.rows {
        let i = st.scroll + row;
        let Some(e) = st.list.get(i) else { break };
        let y = g.list.y + g.pad + row as i32 * g.row_h;
        if y + g.row_h > g.list.bottom() {
            break;
        }
        let line = Rect::new(g.list.x, y, text_right + s(4) - g.list.x, g.row_h);
        if e.sel {
            c.fill(line, rgb(18, 34, 150));
        }
        let color = if st.current == Some(i) {
            rgb(255, 255, 255)
        } else {
            GREEN
        };
        let dur = e.dur.map(fmt_time).unwrap_or_default();
        let dw = fonts.width(false, &dur, px);
        let dx = text_right as f32 - dw;
        c.set_clip(Rect::ltrb(g.list.x, y, dx as i32 - s(14), y + g.row_h).intersect(&g.list));
        text_mid(
            fonts,
            c,
            false,
            &format!("{}. {}", i + 1, e.title),
            px,
            (g.list.x + s(8)) as f32,
            y + g.row_h / 2,
            color,
        );
        c.set_clip(g.list);
        text_mid(fonts, c, false, &dur, px, dx, y + g.row_h / 2, color);
    }
    // scrollbar
    c.fill(
        Rect::new(g.track.cx() - s(2).max(1), g.track.y, s(4).max(2), g.track.h),
        rgb(34, 36, 58),
    );
    let max = st.list.len().saturating_sub(g.rows);
    let t = if max == 0 {
        0.0
    } else {
        st.scroll.min(max) as f32 / max as f32
    };
    let hy = slider_pos(g.track.y, g.track.bottom(), skin.scroll.h / 2, t);
    c.sprite(&skin.scroll, g.track.cx() - skin.scroll.w / 2, hy - skin.scroll.h / 2);
    c.reset_clip();

    // totals and clock
    let info = skin.r(P_INFO).offset(0, g.off);
    let sel = st.total_time(true);
    let total = st.total_time(false);
    c.set_clip(info);
    let text = format!("{}/{}", fmt_time(sel), fmt_time(total));
    text_mid(
        fonts,
        c,
        true,
        &text,
        28.0 * sc,
        (info.x + s(8)) as f32,
        info.cy(),
        GREEN,
    );
    let clock = skin.r(P_TIME).offset(0, g.off);
    c.set_clip(clock);
    if st.play != Play::Stopped {
        let p = st.engine.position() as u64;
        let t = format!("{:02}:{:02}", p / 60, p % 60);
        let w = fonts.width(true, &t, 25.0 * sc);
        text_mid(
            fonts,
            c,
            true,
            &t,
            25.0 * sc,
            clock.right() as f32 - w - s(6) as f32,
            clock.cy(),
            GREEN,
        );
    }
    c.reset_clip();
    draw_pressed(c, PL, skin, pressed);
}
