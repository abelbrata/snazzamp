//! Paints the three windows.
use crate::gfx::{rgb, Canvas, Fonts, Image, Rect};
use crate::skin::*;
use crate::state::{fmt_time, Hit, Play, State};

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
            (Hit::TimeDisp, r(M_TIME)),
            (Hit::Vis, r(M_SPEC)),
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
            | Hit::Vis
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
    draw_vis(
        c,
        skin.r(M_SPECAREA),
        st.vis_style,
        &st.bars,
        &st.peaks,
        &st.wave,
        s(3).max(1),
    );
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

// ------------------------------------------------------------- visualizer

pub const VIS_STYLES: [&str; 5] = ["Spectrum bars", "Fine spectrum", "Oscilloscope", "Mirror bars", "Off"];

/// Green at the bottom, yellow in the middle, red at the top.
fn vis_color(t: f32) -> u32 {
    if t < 0.55 {
        lerp_color((20.0, 200.0, 20.0), (220.0, 230.0, 30.0), t / 0.55)
    } else {
        lerp_color((220.0, 230.0, 30.0), (240.0, 60.0, 30.0), (t - 0.55) / 0.45)
    }
}

/// Draws one visualizer style into `area`.  `u` is the line thickness, so the
/// same code serves the small display and the full screen.
pub fn draw_vis(c: &mut Canvas, area: Rect, style: u8, bars: &[f32], peaks: &[f32], wave: &[f32], u: i32) {
    let n = bars.len().min(peaks.len());
    if n == 0 || area.w <= 0 || area.h <= 0 {
        return;
    }
    let h = area.h;
    let u = u.max(1);
    let cap = rgb(214, 220, 236);
    let mirror = style == 3;
    // colour of every row: by height above the floor, or by distance from the middle
    let lut: Vec<u32> = (0..h)
        .map(|row| {
            let t = if mirror {
                (row - h / 2).abs() as f32 / (h as f32 / 2.0)
            } else {
                1.0 - row as f32 / h as f32
            };
            vis_color(t)
        })
        .collect();
    match style {
        0 | 3 => {
            let pitch = (area.w / n as i32).max(2);
            let bw = (pitch * 3 / 4).max(1);
            let x0 = area.x + (area.w - pitch * n as i32 + (pitch - bw)) / 2;
            for i in 0..n {
                let x = x0 + i as i32 * pitch;
                if mirror {
                    let mid = area.y + h / 2;
                    let half = (bars[i] * h as f32 / 2.0) as i32;
                    c.strip(x, bw, mid - half, mid + half.max(1), &lut, area.y);
                    let ph = (peaks[i] * h as f32 / 2.0) as i32;
                    if ph > u {
                        c.fill(Rect::new(x, mid - ph - u, bw, u), cap);
                        c.fill(Rect::new(x, mid + ph, bw, u), cap);
                    }
                } else {
                    let bh = (bars[i] * h as f32) as i32;
                    c.strip(x, bw, area.bottom() - bh, area.bottom(), &lut, area.y);
                    let ph = (peaks[i] * h as f32) as i32;
                    if ph > 1 {
                        c.fill(Rect::new(x, area.bottom() - ph - u, bw, u), cap);
                    }
                }
            }
        }
        1 => {
            // a smooth filled curve through the bar levels, with a bright edge
            let mut x = area.x;
            while x < area.right() {
                let t = (x - area.x) as f32 / area.w as f32 * (n - 1) as f32;
                let i = (t as usize).min(n - 1);
                let f = t - i as f32;
                let f = f * f * (3.0 - 2.0 * f);
                let level = bars[i] + (bars[(i + 1).min(n - 1)] - bars[i]) * f;
                let bh = (level * h as f32) as i32;
                c.strip(x, u, area.bottom() - bh, area.bottom(), &lut, area.y);
                if bh > 0 {
                    c.fill(Rect::new(x, area.bottom() - bh - u, u, u), cap);
                }
                x += u;
            }
        }
        2 => {
            if wave.is_empty() {
                return;
            }
            let mid = area.y + h / 2;
            let amp = h as f32 * 0.5;
            let mut last: Option<i32> = None;
            for x in area.x..area.right() {
                let k = ((x - area.x) as usize * wave.len() / area.w as usize).min(wave.len() - 1);
                let y = mid - ((wave[k] * 1.4).clamp(-1.0, 1.0) * amp) as i32;
                let (a, b) = last.map_or((y, y), |l| (l.min(y), l.max(y)));
                c.fill(Rect::new(x, a - u / 2, 1, b - a + u), GREEN);
                last = Some(y);
            }
        }
        _ => {}
    }
}

/// The full-screen visualizer.
pub fn draw_full(c: &mut Canvas, st: &State, fonts: &mut Fonts, hint: bool) {
    c.reset_clip();
    let (w, h) = (c.w, c.h);
    c.fill(Rect::new(0, 0, w, h), rgb(4, 5, 10));
    let area = Rect::ltrb(w / 16, h / 9, w - w / 16, h - h / 4);
    let u = (h / 300).max(2);
    c.set_clip(area);
    draw_vis(c, area, st.vis_style, &st.fbars, &st.fpeaks, &st.wave, u);
    c.reset_clip();

    let px = (h as f32 / 24.0).max(14.0);
    let base = h - h / 8;
    let title = match st.current.and_then(|i| st.list.get(i)) {
        Some(e) => e.title.clone(),
        None => "SnazzAMP".to_string(),
    };
    let pos = st.engine.position();
    let clock = match (st.play, st.duration()) {
        (Play::Stopped, _) => String::new(),
        (_, Some(d)) => format!("{} / {}", fmt_time(pos), fmt_time(d)),
        _ => fmt_time(pos),
    };
    let cw = fonts.width(true, &clock, px * 0.8);
    c.set_clip(Rect::ltrb(area.x, 0, area.right() - cw as i32 - (px as i32), h));
    fonts.draw(c, true, &title, px, area.x as f32, base, rgb(232, 234, 246));
    c.reset_clip();
    fonts.draw(c, true, &clock, px * 0.8, area.right() as f32 - cw, base, GREEN);
    // progress line
    let line = Rect::new(area.x, base + (px * 0.55) as i32, area.w, u);
    c.fill(line, rgb(40, 42, 66));
    if let (true, Some(d)) = (st.play != Play::Stopped, st.duration()) {
        if d > 0.0 {
            c.fill(
                Rect::new(line.x, line.y, (line.w as f64 * (pos / d).clamp(0.0, 1.0)) as i32, u),
                GREEN,
            );
        }
    }
    if hint {
        let name = VIS_STYLES[(st.vis_style as usize).min(VIS_STYLES.len() - 1)];
        let text = format!("{name}   -   click: next style   -   Esc: close");
        let hp = px * 0.5;
        let tw = fonts.width(false, &text, hp);
        fonts.draw(c, false, &text, hp, (w as f32 - tw) / 2.0, h / 16, LABEL);
    }
}

// ------------------------------------------------------------------ about

pub const ABOUT_URL: &str = "https://github.com/abelbrata/snazzamp";

pub struct AboutGeo {
    pub size: (i32, i32),
    pub link: Rect,
    pub ok: Rect,
    pub close: Rect,
}

pub fn about_geo(skin: &Skin) -> AboutGeo {
    AboutGeo {
        size: (skin.s(780), skin.s(500)),
        link: skin.r(Rect::ltrb(246, 278, 740, 314)),
        ok: skin.r(Rect::ltrb(320, 412, 460, 466)),
        close: skin.r(Rect::ltrb(722, 8, 772, 50)),
    }
}

pub fn draw_about(c: &mut Canvas, skin: &Skin, fonts: &mut Fonts, icon: &Image, hover_link: bool, ok_down: bool) {
    c.reset_clip();
    let sc = skin.scale;
    let s = |v: i32| skin.s(v);
    let (w, h) = (c.w, c.h);
    let g = about_geo(skin);
    // panel in the colours of the skin
    let lut: Vec<u32> = (0..h)
        .map(|y| lerp_color((56.0, 58.0, 92.0), (30.0, 31.0, 50.0), y as f32 / h as f32))
        .collect();
    c.strip(0, w, 0, h, &lut, 0);
    let (edge, line) = (rgb(8, 8, 14), rgb(150, 152, 204));
    let b = s(3).max(1);
    for (r, col) in [
        (Rect::new(0, 0, w, b), edge),
        (Rect::new(0, h - b, w, b), edge),
        (Rect::new(0, 0, b, h), edge),
        (Rect::new(w - b, 0, b, h), edge),
        (Rect::new(s(14), s(56), w - s(28), s(2).max(1)), line),
        (Rect::new(s(14), h - s(16), w - s(28), s(2).max(1)), line),
        (Rect::new(s(14), s(56), s(2).max(1), h - s(72)), line),
        (Rect::new(w - s(16), s(56), s(2).max(1), h - s(72)), line),
    ] {
        c.fill(r, col);
    }
    // title bar: gold lines left and right of the caption, like the other windows
    let caption = "ABOUT";
    let cp = 34.0 * sc;
    let cw = fonts.width(true, caption, cp);
    let cx = (w as f32 - cw) / 2.0;
    text_mid(fonts, c, true, caption, cp, cx, s(29), rgb(255, 255, 255));
    for (y, col) in [(22, rgb(250, 226, 150)), (32, rgb(222, 176, 84))] {
        c.fill(Rect::ltrb(s(24), s(y), cx as i32 - s(18), s(y + 6)), col);
        c.fill(
            Rect::ltrb((cx + cw) as i32 + s(18), s(y), g.close.x - s(8), s(y + 6)),
            col,
        );
    }
    let xp = 40.0 * sc;
    let xw = fonts.width(true, "x", xp);
    text_mid(
        fonts,
        c,
        true,
        "x",
        xp,
        g.close.cx() as f32 - xw / 2.0,
        g.close.cy() - s(4),
        rgb(255, 160, 30),
    );

    c.blit(icon, s(70), s(104));
    let x = s(246) as f32;
    text_mid(fonts, c, true, "SnazzAMP", 62.0 * sc, x, s(124), rgb(255, 255, 255));
    let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
    text_mid(fonts, c, true, version, 28.0 * sc, x, s(178), GREEN);
    text_mid(
        fonts,
        c,
        false,
        "Player, equalizer and playlist that",
        26.0 * sc,
        x,
        s(222),
        LABEL,
    );
    text_mid(
        fonts,
        c,
        false,
        "snap together like magnets.",
        26.0 * sc,
        x,
        s(252),
        LABEL,
    );
    let link = ABOUT_URL.trim_start_matches("https://");
    let col = if hover_link { rgb(160, 255, 160) } else { GREEN };
    let end = text_mid(fonts, c, false, link, 27.0 * sc, x, g.link.cy(), col);
    c.fill(
        Rect::new(x as i32, g.link.cy() + s(15), (end - x) as i32, s(2).max(1)),
        col,
    );
    text_mid(
        fonts,
        c,
        false,
        "Free and open source, MIT License.",
        24.0 * sc,
        x,
        s(342),
        LABEL,
    );
    text_mid(
        fonts,
        c,
        false,
        "Copyright (c) 2026 Abel Brata",
        24.0 * sc,
        x,
        s(372),
        LABEL,
    );

    // OK button
    c.fill(g.ok, rgb(186, 196, 208));
    let e = s(4).max(1);
    c.fill(Rect::new(g.ok.x, g.ok.y, g.ok.w, e), rgb(240, 246, 250));
    c.fill(Rect::new(g.ok.x, g.ok.y, e, g.ok.h), rgb(240, 246, 250));
    c.fill(Rect::new(g.ok.x, g.ok.bottom() - e, g.ok.w, e), rgb(84, 90, 108));
    c.fill(Rect::new(g.ok.right() - e, g.ok.y, e, g.ok.h), rgb(84, 90, 108));
    let ow = fonts.width(true, "OK", 30.0 * sc);
    text_mid(
        fonts,
        c,
        true,
        "OK",
        30.0 * sc,
        g.ok.cx() as f32 - ow / 2.0,
        g.ok.cy(),
        rgb(16, 18, 28),
    );
    if ok_down {
        c.press(g.ok, s(3).max(1));
    }
}
