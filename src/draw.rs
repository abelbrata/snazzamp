//! Paints the windows.
use crate::gfx::{rgb, Canvas, Fonts, Image, Rect};
use crate::net::{self, Radio};
use crate::skin::*;
use crate::state::{fmt_time, Hit, Play, State};

pub const MAIN: usize = 0;
pub const EQ: usize = 1;
pub const PL: usize = 2;
pub const RD: usize = 3;

/// The colours of the skin in use.
fn pal() -> Colors {
    colors()
}

fn parts(c: u32) -> (f32, f32, f32) {
    (((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32)
}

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

/// The radio window's list, like `pl_geo`.
pub fn rd_geo(skin: &Skin, h: i32) -> PlGeo {
    let off = h - skin.radio.h;
    let list = Rect::ltrb(
        skin.s(R_LIST_X0),
        skin.s(R_LIST_TOP),
        skin.s(R_LIST_X1),
        skin.s(R_LIST_BOTTOM) + off,
    );
    let row_h = skin.s(R_ROW).max(8);
    let pad = skin.s(5);
    let rows = ((list.h - pad) / row_h).max(1) as usize;
    let track = Rect::ltrb(skin.s(960), list.y + skin.s(6), skin.s(982), list.bottom() - skin.s(6));
    PlGeo {
        list,
        row_h,
        rows,
        pad,
        track,
        off,
    }
}

pub fn rd_limits(skin: &Skin) -> (i32, i32) {
    let fixed = skin.radio.h - (skin.s(R_LIST_BOTTOM) - skin.s(R_LIST_TOP));
    (fixed + skin.s(R_ROW) * 2 + skin.s(8), fixed + skin.s(R_ROW) * 60)
}

/// The player window in mini mode is only as high as its title bar.
pub fn is_mini(skin: &Skin, h: i32) -> bool {
    h < skin.s(200)
}

/// What the title display says.
fn title_text(st: &State) -> String {
    let rec = st.engine.net.as_ref().is_some_and(|n| n.recording());
    if rec && st.message.is_none() {
        return format!("[REC] {}", title_plain(st));
    }
    title_plain(st)
}

pub fn title_plain(st: &State) -> String {
    if let Some(m) = &st.message {
        m.clone()
    } else if let Some(e) = &st.station {
        match &st.live {
            Some(live) if st.play != Play::Stopped => format!("{} - {}", e.title, live),
            _ => e.title.clone(),
        }
    } else {
        match st.current.and_then(|i| st.list.get(i).map(|e| (i, e))) {
            Some((i, e)) => match (e.dur, &st.live) {
                (_, Some(live)) if st.play != Play::Stopped => format!("{}. {} - {}", i + 1, e.title, live),
                (Some(d), _) => format!("{}. {} ({})", i + 1, e.title, fmt_time(d)),
                _ => format!("{}. {}", i + 1, e.title),
            },
            None => "SnazzAMP".to_string(),
        }
    }
}

/// Text that slides when it does not fit.
fn marquee(c: &mut Canvas, fonts: &mut Fonts, text: &str, px: f32, x0: f32, room: f32, cy: i32, shift: f32) {
    let width = fonts.width(false, text, px);
    if width <= room {
        text_mid(fonts, c, false, text, px, x0, cy, pal().text);
    } else {
        let long = format!("{text}   ***   ");
        let lw = fonts.width(false, &long, px);
        let end = text_mid(fonts, c, false, &long, px, x0 - shift % lw, cy, pal().text);
        text_mid(fonts, c, false, &long, px, end, cy, pal().text);
    }
}

fn draw_mini(c: &mut Canvas, st: &State, skin: &Skin, fonts: &mut Fonts, pressed: Option<Hit>) {
    let sc = skin.scale;
    let s = |v: i32| skin.s(v);
    let img = &skin.main;
    // the title bar, closed with the bottom edge of the window
    let top = s(50).min(c.h);
    c.blit_part(img, Rect::new(0, 0, img.w, top), 0, 0);
    let bh = c.h - top;
    c.blit_part(img, Rect::new(0, img.h - bh, img.w, bh), 0, top);
    let plain = Rect::new(s(390), 0, 1, top);
    for x in s(58)..s(888) {
        c.blit_part(img, plain, x, 0);
    }
    let b = s(2).max(1);
    for r in [skin.r(MINI_CLOCK), skin.r(MINI_TITLE)] {
        c.fill(Rect::new(r.x - b, r.y - b, r.w + 2 * b, r.h + 2 * b), pal().frame);
        c.fill(Rect::new(r.x - b, r.y - b, r.w + b, r.h + b), rgb(10, 10, 18));
        c.fill(r, rgb(0, 0, 0));
    }
    c.blit_part(&skin.pl, skin.r(MINI_SRC), s(MINI_AT.0), s(MINI_AT.1));

    let clock = skin.r(MINI_CLOCK);
    if st.play != Play::Stopped {
        let pos = st.engine.position();
        let shown = match (st.show_remaining, st.duration()) {
            (true, Some(d)) => (d - pos).max(0.0),
            _ => pos,
        } as u64;
        let sign = if st.show_remaining && st.duration().is_some() {
            "-"
        } else {
            ""
        };
        let t = format!("{sign}{:02}:{:02}", (shown / 60).min(999), shown % 60);
        let px = 27.0 * sc;
        let w = fonts.width(true, &t, px);
        c.set_clip(clock);
        text_mid(
            fonts,
            c,
            true,
            &t,
            px,
            clock.right() as f32 - w - s(6) as f32,
            clock.cy(),
            pal().text,
        );
    }
    let tb = skin.r(MINI_TITLE);
    c.set_clip(tb);
    let x0 = (tb.x + s(8)) as f32;
    marquee(
        c,
        fonts,
        &title_text(st),
        26.0 * sc,
        x0,
        (tb.w - s(16)) as f32,
        tb.cy(),
        st.marquee,
    );
    c.reset_clip();
    draw_pressed(c, MAIN, skin, pressed);
}

/// "Find" mode: the list entry shown in window row `row` (row 0 is the text line).
pub fn find_row(matches: &[usize], sel: usize, rows: usize, row: usize) -> Option<usize> {
    let shown = rows.saturating_sub(1).max(1);
    let off = (sel + 1).saturating_sub(shown);
    matches.get(off + row.checked_sub(1)?).copied()
}

/// Half a second on, half a second off: the text cursor.
fn blink_on() -> bool {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .is_ok_and(|d| d.subsec_millis() < 500)
}

/// Clickable parts of a window, in screen pixels.  First match wins.
pub fn controls(win: usize, skin: &Skin, h: i32) -> Vec<(Hit, Rect)> {
    let r = |x: Rect| skin.r(x);
    match win {
        MAIN if is_mini(skin, h) => {
            let mut v = vec![
                (Hit::Menu, r(M_MENU)),
                (Hit::Min, r(M_MIN)),
                (Hit::Shade, r(M_SHADE)),
                (Hit::Close, r(M_CLOSE)),
                (Hit::TimeDisp, r(MINI_CLOCK)),
            ];
            let mini = [Hit::Prev, Hit::Play, Hit::Pause, Hit::Stop, Hit::Next, Hit::Eject];
            for (hit, rc) in mini.iter().zip(P_MINI) {
                v.push((*hit, r(rc.offset(MINI_AT.0 - MINI_SRC.x, MINI_AT.1 - MINI_SRC.y))));
            }
            v
        }
        MAIN => vec![
            (Hit::Menu, r(M_MENU)),
            (Hit::Min, r(M_MIN)),
            (Hit::Shade, r(M_SHADE)),
            (Hit::Close, r(M_CLOSE)),
            (Hit::TimeDisp, r(M_TIME)),
            (Hit::Vis, r(M_SPEC)),
            (Hit::RadioBtn, r(M_RADIO)),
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
        RD => {
            let g = rd_geo(skin, h);
            let b = |x: Rect| skin.r(x).offset(0, g.off);
            vec![
                (Hit::Menu, r(R_MENU)),
                (Hit::Close, r(R_CLOSE)),
                (Hit::RdField, r(R_FIELD)),
                (Hit::RdSearch, r(R_SEARCH)),
                (Hit::RdCountry, r(R_COUNTRY)),
                (Hit::RdGenre, r(R_GENRE)),
                (Hit::RdFav, r(R_FAV)),
                (Hit::Grip, b(R_GRIP)),
                (
                    Hit::RdScroll,
                    Rect::ltrb(g.list.right(), g.list.y, skin.s(990), g.list.bottom()),
                ),
                (Hit::RdList, g.list),
                (Hit::RdPlay, b(R_PLAY)),
                (Hit::RdAdd, b(R_ADD)),
                (Hit::RdAddAll, b(R_ADDALL)),
            ]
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
            | Hit::RdField
            | Hit::RdList
            | Hit::RdScroll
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
    let (tr, tg, tb) = parts(pal().text);
    c.map(r, |p| {
        let (rr, g, b) = (((p >> 16) & 255) as i32, ((p >> 8) & 255) as i32, (p & 255) as i32);
        let green = g > rr + 30 && g > b + 30;
        if on && !green {
            let lum = (rr + g + b) / 3;
            let t = ((lum - 78) as f32 / 70.0).clamp(0.0, 1.0);
            let mixc = |from: i32, to: f32| (from as f32 + (to - from as f32) * t).clamp(0.0, 255.0) as u8;
            let k = (lum as f32 * 1.5).min(245.0) / 228.0;
            rgb(mixc(rr, tr * k), mixc(g, tg * k), mixc(b, tb * k))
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

pub fn draw_main(c: &mut Canvas, st: &State, skin: &Skin, fonts: &mut Fonts, vis: [bool; 4], pressed: Option<Hit>) {
    c.reset_clip();
    if is_mini(skin, c.h) {
        return draw_mini(c, st, skin, fonts, pressed);
    }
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
    let rb = skin.r(M_RADIO);
    c.sprite(if vis[RD] { &skin.radio_on } else { &skin.radio_off }, rb.x, rb.y);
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
                c.fill(Rect::new(ix, iy + row, half * 2 * 9 / 10 + 1, 1), pal().text);
            }
        }
        Play::Paused => {
            c.fill(Rect::new(ix, iy, isz / 3, isz), pal().text);
            c.fill(Rect::new(ix + isz * 5 / 9, iy, isz / 3, isz), pal().text);
        }
        Play::Stopped => c.fill(
            Rect::new(ix, iy + s(3), isz - s(6), isz - s(6)),
            Colors::dim(pal().text, 0.53),
        ),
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
                c.fill(Rect::new(x - dw + s(4), y + (dh - dt) / 2, dw - s(10), dt), pal().text);
            }
            let mut digits = vec![(m / 10 % 10) as u8, (m % 10) as u8];
            if m >= 100 {
                digits.insert(0, (m / 100) as u8);
            }
            for d in digits {
                seg_digit(c, x, y, dw, dh, dt, d, pal().text);
                x += dw + gap;
            }
            c.fill(Rect::new(x, y + dh / 4, dt, dt), pal().text);
            c.fill(Rect::new(x, y + dh * 3 / 4 - dt, dt, dt), pal().text);
            x += dt + gap;
            for d in [(sec / 10) as u8, (sec % 10) as u8] {
                seg_digit(c, x, y, dw, dh, dt, d, pal().text);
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
        &st.fire,
        s(3).max(1),
    );
    c.reset_clip();

    // ---- title
    let tb = skin.r(M_TITLE);
    c.set_clip(tb);
    let px = 33.0 * sc;
    let x0 = (tb.x + s(8)) as f32;
    marquee(
        c,
        fonts,
        &title_text(st),
        px,
        x0,
        (tb.w - s(16)) as f32,
        tb.cy(),
        st.marquee,
    );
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
                    pal().text,
                );
                c.reset_clip();
            }
        }
    }
    let ly = skin.r(M_KBPS).cy();
    text_mid(fonts, c, true, "kbps", small, s(468) as f32, ly, pal().label);
    text_mid(fonts, c, true, "kHz", small, s(617) as f32, ly, pal().label);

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
        let col = lerp_color(parts(pal().eq_low), parts(pal().eq_high), db.abs() / 12.0);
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
    // "find" takes the first row and shows only the matches
    let matches = st.find.as_ref().map(|_| st.find_matches());
    let head = matches.is_some() as usize;
    if let Some(text) = &st.find {
        let y = g.list.y + g.pad;
        c.fill(
            Rect::new(g.list.x, y, text_right + s(4) - g.list.x, g.row_h),
            rgb(44, 46, 74),
        );
        let caret = if blink_on() { "|" } else { "" };
        let line = format!("Find: {text}{caret}");
        text_mid(
            fonts,
            c,
            true,
            &line,
            px,
            (g.list.x + s(8)) as f32,
            y + g.row_h / 2,
            rgb(255, 255, 255),
        );
    }
    for row in head..=g.rows {
        let i = match &matches {
            Some(m) => match find_row(m, st.find_sel, g.rows, row) {
                Some(i) => i,
                None => break,
            },
            None => st.scroll + row,
        };
        let Some(e) = st.list.get(i) else { break };
        let y = g.list.y + g.pad + row as i32 * g.row_h;
        if y + g.row_h > g.list.bottom() {
            break;
        }
        let line = Rect::new(g.list.x, y, text_right + s(4) - g.list.x, g.row_h);
        let marked = match &matches {
            Some(m) => m.get(st.find_sel) == Some(&i),
            None => e.sel,
        };
        if marked {
            c.fill(line, pal().selected);
        }
        let color = if st.current == Some(i) && st.station.is_none() {
            pal().current
        } else {
            pal().text
        };
        let mut dur = if net::is_url(&e.path) {
            "RADIO".to_string()
        } else {
            e.dur.map(fmt_time).unwrap_or_default()
        };
        if let Some(q) = st.queue_pos(e.id) {
            dur = format!("[{}]  {dur}", q + 1);
        }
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
        pal().text,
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
            pal().text,
        );
    }
    c.reset_clip();
    draw_pressed(c, PL, skin, pressed);
}

// ------------------------------------------------------------------ radio

pub fn draw_radio(
    c: &mut Canvas,
    rd: &Radio,
    st: &State,
    skin: &Skin,
    fonts: &mut Fonts,
    pressed: Option<Hit>,
    caret: bool,
) {
    c.reset_clip();
    let sc = skin.scale;
    let s = |v: i32| skin.s(v);
    let img = &skin.radio;
    let (top, b0) = (s(R_SLICE_TOP), s(R_SLICE_BOTTOM));
    let bh = img.h - b0;
    c.blit_part(img, Rect::new(0, 0, img.w, top), 0, 0);
    let mid = Rect::new(0, s(R_SLICE_MID), img.w, 1);
    for y in top..(c.h - bh).max(top) {
        c.blit_part(img, mid, 0, y);
    }
    c.blit_part(img, Rect::new(0, b0, img.w, bh), 0, c.h - bh);

    // title bar: the gold lines make room for the two buttons
    let plain = Rect::new(s(356), 0, 1, s(41));
    for x in (s(9)..s(58)).chain(s(940)..c.w - s(9)) {
        c.blit_part(img, plain, x, 0);
    }
    let g = rd_geo(skin, c.h);
    let low = |r: Rect| skin.r(r).offset(0, g.off);
    for (sp, r) in [(&skin.tb_menu, skin.r(R_MENU)), (&skin.tb_close, skin.r(R_CLOSE))] {
        c.sprite(sp, r.x, r.y);
    }
    let places = [
        skin.r(R_SEARCH),
        skin.r(R_COUNTRY),
        skin.r(R_GENRE),
        skin.r(R_FAV),
        low(R_PLAY),
        low(R_ADD),
        low(R_ADDALL),
    ];
    for (k, (sp, r)) in skin.rb.iter().zip(places).enumerate() {
        let sp = if k == 3 && rd.fav_view { &skin.rb_fav_on } else { sp };
        c.sprite(sp, r.x, r.y);
    }

    // search field
    let field = skin.r(R_FIELD);
    c.set_clip(field);
    let px = 29.0 * sc;
    let x0 = (field.x + s(10)) as f32;
    if rd.query.is_empty() && !caret {
        let hint = "Station name, or a stream address (http...)";
        text_mid(fonts, c, false, hint, px, x0, field.cy(), Colors::dim(pal().text, 0.48));
    }
    let width = fonts.width(false, &rd.query, px);
    let room = (field.w - s(26)) as f32;
    let end = text_mid(
        fonts,
        c,
        false,
        &rd.query,
        px,
        x0 - (width - room).max(0.0),
        field.cy(),
        pal().text,
    );
    if caret {
        c.fill(
            Rect::new(end as i32 + s(2), field.y + s(7), s(3).max(1), field.h - s(14)),
            pal().text,
        );
    }
    c.reset_clip();

    // the filters in words
    let fy = skin.r(R_COUNTRY).cy();
    let words = format!(
        "{}   -   {}",
        net::COUNTRIES[rd.country.min(net::COUNTRIES.len() - 1)].0,
        if rd.genre == 0 {
            "Any genre"
        } else {
            net::GENRES[rd.genre.min(net::GENRES.len() - 1)]
        }
    );
    c.set_clip(Rect::ltrb(s(400), s(122), s(984), s(180)));
    text_mid(fonts, c, true, &words, 26.0 * sc, s(408) as f32, fy, pal().label);

    // stations
    c.set_clip(g.list);
    let shown = rd.shown();
    let px = 31.0 * sc;
    let small = 25.0 * sc;
    let playing = st.now().map(|e| e.path.to_string_lossy().to_string());
    for row in 0..=g.rows {
        let i = rd.scroll + row;
        let Some(stn) = shown.get(i) else { break };
        let y = g.list.y + g.pad + row as i32 * g.row_h;
        if y + g.row_h > g.list.bottom() {
            break;
        }
        if rd.sel == Some(i) {
            c.fill(Rect::new(g.list.x, y, g.list.w, g.row_h), pal().selected);
        }
        let on_air = playing.as_deref() == Some(stn.url.as_str()) && st.play != Play::Stopped;
        let color = if on_air { pal().current } else { pal().text };
        let mut note = stn.country.clone();
        if !stn.codec.is_empty() {
            note += &format!("  {}", stn.codec);
        }
        if stn.bitrate > 0 {
            note += &format!(" {}", stn.bitrate);
        }
        let nw = fonts.width(false, &note, small);
        let nx = (g.list.right() - s(12)) as f32 - nw;
        c.set_clip(Rect::ltrb(g.list.x, y, nx as i32 - s(16), y + g.row_h).intersect(&g.list));
        let name = if rd.is_fav(stn) && !rd.fav_view {
            format!("* {}", stn.name)
        } else {
            stn.name.clone()
        };
        text_mid(
            fonts,
            c,
            false,
            &name,
            px,
            (g.list.x + s(10)) as f32,
            y + g.row_h / 2,
            color,
        );
        c.set_clip(g.list);
        text_mid(
            fonts,
            c,
            false,
            &note,
            small,
            nx,
            y + g.row_h / 2,
            Colors::dim(pal().text, 0.66),
        );
    }
    c.reset_clip();
    let max = shown.len().saturating_sub(g.rows);
    let t = if max == 0 {
        0.0
    } else {
        rd.scroll.min(max) as f32 / max as f32
    };
    let hy = slider_pos(g.track.y, g.track.bottom(), skin.scroll.h / 2, t);
    c.sprite(&skin.scroll, g.track.cx() - skin.scroll.w / 2, hy - skin.scroll.h / 2);

    // status
    let status = low(R_STATUS);
    c.set_clip(status);
    text_mid(
        fonts,
        c,
        true,
        &rd.status,
        24.0 * sc,
        (status.x + s(10)) as f32,
        status.cy(),
        pal().text,
    );
    c.reset_clip();
    draw_pressed(c, RD, skin, pressed);
}

// ------------------------------------------------------------- visualizer

pub const VIS_STYLES: [&str; 6] = [
    "Spectrum bars",
    "Fine spectrum",
    "Oscilloscope",
    "Mirror bars",
    "Off",
    "Fire",
];
/// The order in which a click goes through the styles ("Off" keeps its old number).
pub const VIS_ORDER: [u8; 6] = [0, 1, 2, 3, 5, 4];

/// The style `step` places after `style`; without `off` the "Off" style is left out.
pub fn vis_step(style: u8, step: i32, off: bool) -> u8 {
    let order: Vec<u8> = VIS_ORDER.iter().copied().filter(|s| off || *s != 4).collect();
    let at = order.iter().position(|s| *s == style).unwrap_or(0) as i32;
    order[(at + step).rem_euclid(order.len() as i32) as usize]
}

/// From black through red and orange to nearly white.
fn fire_color(v: u8) -> u32 {
    const STOPS: [(f32, (f32, f32, f32)); 6] = [
        (0.0, (0.0, 0.0, 0.0)),
        (0.18, (70.0, 0.0, 0.0)),
        (0.42, (226.0, 36.0, 0.0)),
        (0.68, (255.0, 150.0, 0.0)),
        (0.88, (255.0, 232.0, 96.0)),
        (1.0, (255.0, 255.0, 236.0)),
    ];
    let t = v as f32 / 255.0;
    for k in 1..STOPS.len() {
        if t <= STOPS[k].0 {
            let (a, b) = (STOPS[k - 1], STOPS[k]);
            return lerp_color(a.1, b.1, (t - a.0) / (b.0 - a.0));
        }
    }
    rgb(255, 255, 236)
}

/// The fire: the small grid of heat, enlarged smoothly into `area`.
fn draw_fire(c: &mut Canvas, area: Rect, fire: &[u8]) {
    use crate::state::{FH, FW};
    if fire.len() < FW * FH {
        return;
    }
    let lut: Vec<u32> = (0..=255u8).map(fire_color).collect();
    let (x0, x1) = (area.x.max(0), area.right().min(c.w));
    let (y0, y1) = (area.y.max(0), area.bottom().min(c.h));
    // 8 bits after the point
    let step_x = ((FW - 1) << 8) as i32 / area.w.max(1);
    let step_y = ((FH - 1) << 8) as i32 / area.h.max(1);
    for py in y0..y1 {
        let fy = (py - area.y) * step_y;
        let (gy, wy) = ((fy >> 8) as usize, (fy & 255) as u32);
        let (r0, r1) = (gy.min(FH - 1) * FW, (gy + 1).min(FH - 1) * FW);
        let row = (py * c.w) as usize;
        for px in x0..x1 {
            let fx = (px - area.x) * step_x;
            let (gx, wx) = ((fx >> 8) as usize, (fx & 255) as u32);
            let (a, b) = (gx.min(FW - 1), (gx + 1).min(FW - 1));
            let top = fire[r0 + a] as u32 * (256 - wx) + fire[r0 + b] as u32 * wx;
            let bot = fire[r1 + a] as u32 * (256 - wx) + fire[r1 + b] as u32 * wx;
            let v = (top * (256 - wy) + bot * wy) >> 16;
            if v > 4 {
                c.px[row + px as usize] = lut[v.min(255) as usize];
            }
        }
    }
}

/// Green at the bottom, yellow in the middle, red at the top.
fn vis_color(t: f32) -> u32 {
    let p = pal();
    if t < 0.55 {
        lerp_color(parts(p.vis_low), parts(p.vis_mid), t / 0.55)
    } else {
        lerp_color(parts(p.vis_mid), parts(p.vis_high), (t - 0.55) / 0.45)
    }
}

/// Draws one visualizer style into `area`.  `u` is the line thickness, so the
/// same code serves the small display and the full screen.
#[allow(clippy::too_many_arguments)]
pub fn draw_vis(c: &mut Canvas, area: Rect, style: u8, bars: &[f32], peaks: &[f32], wave: &[f32], fire: &[u8], u: i32) {
    if style == 5 {
        return draw_fire(c, area, fire);
    }
    let n = bars.len().min(peaks.len());
    if n == 0 || area.w <= 0 || area.h <= 0 {
        return;
    }
    let h = area.h;
    let u = u.max(1);
    let cap = pal().vis_peak;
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
                c.fill(Rect::new(x, a - u / 2, 1, b - a + u), pal().text);
                last = Some(y);
            }
        }
        _ => {}
    }
}

/// The full-screen visualizer.
pub fn draw_full(c: &mut Canvas, st: &State, fonts: &mut Fonts, hint: bool, cover: Option<&Image>) {
    c.reset_clip();
    let (w, h) = (c.w, c.h);
    c.fill(Rect::new(0, 0, w, h), rgb(4, 5, 10));
    let area = Rect::ltrb(w / 16, h / 9, w - w / 16, h - h / 4);
    let u = (h / 300).max(2);
    c.set_clip(area);
    draw_vis(c, area, st.vis_style, &st.fbars, &st.fpeaks, &st.wave, &st.fire, u);
    c.reset_clip();

    let px = (h as f32 / 24.0).max(14.0);
    let base = h - h / 8;
    let title = match (st.now(), &st.live) {
        (Some(e), Some(live)) => format!("{} - {}", e.title, live),
        (Some(e), None) => e.title.clone(),
        (None, _) => "SnazzAMP".to_string(),
    };
    let pos = st.engine.position();
    let clock = match (st.play, st.duration()) {
        (Play::Stopped, _) => String::new(),
        (_, Some(d)) => format!("{} / {}", fmt_time(pos), fmt_time(d)),
        _ => fmt_time(pos),
    };
    let cw = fonts.width(true, &clock, px * 0.8);
    // the album cover stands left of the title
    let mut tx = area.x;
    if let Some(img) = cover {
        c.blit(img, area.x, base + (px * 0.3) as i32 - img.h);
        tx += img.w + (px * 0.6) as i32;
    }
    c.set_clip(Rect::ltrb(tx, 0, area.right() - cw as i32 - (px as i32), h));
    fonts.draw(c, true, &title, px, tx as f32, base, rgb(232, 234, 246));
    c.reset_clip();
    fonts.draw(c, true, &clock, px * 0.8, area.right() as f32 - cw, base, pal().text);
    // progress line
    let line = Rect::new(area.x, base + (px * 0.55) as i32, area.w, u);
    c.fill(line, rgb(40, 42, 66));
    if let (true, Some(d)) = (st.play != Play::Stopped, st.duration()) {
        if d > 0.0 {
            c.fill(
                Rect::new(line.x, line.y, (line.w as f64 * (pos / d).clamp(0.0, 1.0)) as i32, u),
                pal().text,
            );
        }
    }
    if hint {
        let name = VIS_STYLES[(st.vis_style as usize).min(VIS_STYLES.len() - 1)];
        let text = format!("{name}   -   click: next style   -   Esc: close");
        let hp = px * 0.5;
        let tw = fonts.width(false, &text, hp);
        fonts.draw(c, false, &text, hp, (w as f32 - tw) / 2.0, h / 16, pal().label);
    }
}

// ------------------------------------------------------------ skin guide

/// The "map" of a window for people who draw a skin: the built-in picture
/// with every button and every area the program draws into marked and named.
pub fn draw_guide(c: &mut Canvas, win: usize, skin: &Skin, fonts: &mut Fonts) {
    c.reset_clip();
    let img = [&skin.main, &skin.eq, &skin.pl, &skin.radio][win];
    c.blit(img, 0, 0);
    let mut boxes: Vec<(String, Rect, u32)> = Vec::new();
    // areas the program fills: keep them empty in the picture
    let areas: Vec<(&str, Rect)> = match win {
        MAIN => vec![
            ("clock", M_TIME),
            ("visualizer", M_SPEC),
            ("title text", M_TITLE),
            ("kbps", M_KBPS),
            ("kHz", M_KHZ),
            ("mono", M_MONO),
            ("stereo", M_STEREO),
            ("lamp", M_EQLED),
            ("lamp", M_PLLED),
            ("lamp", M_SHUFLED),
            ("lamp", M_REPLED),
        ],
        EQ => vec![("curve", E_GRAPH), ("lamp", E_ONLED), ("lamp", E_AUTOLED)],
        PL => vec![
            ("list", pl_geo(skin, c.h).list),
            ("info text", P_INFO),
            ("time", P_TIME),
        ],
        _ => vec![
            ("list", Rect::ltrb(R_LIST_X0, R_LIST_TOP, R_LIST_X1, R_LIST_BOTTOM)),
            ("typed text", R_FIELD),
            ("status text", R_STATUS),
        ],
    };
    for (name, r) in areas {
        boxes.push((name.to_string(), r, rgb(0, 230, 255)));
    }
    for (hit, r) in controls(win, skin, c.h) {
        if hit != Hit::Drag {
            boxes.push((format!("{hit:?}"), r, rgb(255, 60, 220)));
        }
    }
    for (name, r, color) in boxes {
        let t = 2;
        c.fill(Rect::new(r.x, r.y, r.w, t), color);
        c.fill(Rect::new(r.x, r.bottom() - t, r.w, t), color);
        c.fill(Rect::new(r.x, r.y, t, r.h), color);
        c.fill(Rect::new(r.right() - t, r.y, t, r.h), color);
        if name == "lamp" {
            continue;
        }
        let px = 13.0;
        let w = fonts.width(true, &name, px) as i32;
        c.fill(Rect::new(r.x, r.y, w + 6, 15), rgb(0, 0, 0));
        text_mid(fonts, c, true, &name, px, (r.x + 3) as f32, r.y + 7, color);
    }
}

// ------------------------------------------------------------- track info

pub const INFO_SIZE: (i32, i32) = (980, 470);
pub const INFO_CLOSE: Rect = Rect::ltrb(922, 8, 972, 50);

/// The EDIT button in the title bar of the info window.
pub const INFO_EDIT: Rect = Rect::ltrb(22, 10, 124, 48);
/// SAVE, CANCEL, PICTURE..., NO PICTURE of the tag editor.
pub const INFO_BUTTONS: [(Rect, &str); 4] = [
    (Rect::ltrb(410, 370, 516, 410), "SAVE"),
    (Rect::ltrb(526, 370, 654, 410), "CANCEL"),
    (Rect::ltrb(664, 370, 804, 410), "PICTURE..."),
    (Rect::ltrb(814, 370, 944, 410), "NO PICTURE"),
];

/// Where field `k` of the tag editor is typed.
pub fn info_field(k: usize) -> Rect {
    let y = 76 + k as i32 * 47;
    Rect::ltrb(540, y, 944, y + 36)
}

/// The tag editor as it is shown.
pub struct InfoEdit<'a> {
    pub fields: &'a [String; 6],
    pub focus: usize,
    pub note: &'a str,
}

/// A grey push button with its word.
fn word_button(c: &mut Canvas, fonts: &mut Fonts, r: Rect, word: &str, px: f32, e: i32) {
    c.fill(r, rgb(186, 196, 208));
    c.fill(Rect::new(r.x, r.y, r.w, e), rgb(240, 246, 250));
    c.fill(Rect::new(r.x, r.y, e, r.h), rgb(240, 246, 250));
    c.fill(Rect::new(r.x, r.bottom() - e, r.w, e), rgb(84, 90, 108));
    c.fill(Rect::new(r.right() - e, r.y, e, r.h), rgb(84, 90, 108));
    let w = fonts.width(true, word, px);
    text_mid(
        fonts,
        c,
        true,
        word,
        px,
        r.cx() as f32 - w / 2.0,
        r.cy(),
        rgb(16, 18, 28),
    );
}

pub fn draw_info(
    c: &mut Canvas,
    skin: &Skin,
    fonts: &mut Fonts,
    rows: &[(String, String)],
    cover: Option<&Image>,
    can_edit: bool,
    edit: Option<InfoEdit>,
) {
    c.reset_clip();
    let sc = skin.scale;
    let s = |v: i32| skin.s(v);
    let (w, h) = (c.w, c.h);
    let lut: Vec<u32> = (0..h)
        .map(|y| lerp_color((56.0, 58.0, 92.0), (30.0, 31.0, 50.0), y as f32 / h as f32))
        .collect();
    c.strip(0, w, 0, h, &lut, 0);
    let (edge, line) = (rgb(8, 8, 14), rgb(150, 152, 204));
    let b = s(3).max(1);
    let t = s(2).max(1);
    for (r, col) in [
        (Rect::new(0, 0, w, b), edge),
        (Rect::new(0, h - b, w, b), edge),
        (Rect::new(0, 0, b, h), edge),
        (Rect::new(w - b, 0, b, h), edge),
        (Rect::new(s(14), s(56), w - s(28), t), line),
        (Rect::new(s(14), h - s(16), w - s(28), t), line),
        (Rect::new(s(14), s(56), t, h - s(72)), line),
        (Rect::new(w - s(16), s(56), t, h - s(72)), line),
    ] {
        c.fill(r, col);
    }
    let caption = if edit.is_some() { "EDIT TAGS" } else { "TRACK INFO" };
    let cp = 34.0 * sc;
    let cw = fonts.width(true, caption, cp);
    let cx = (w as f32 - cw) / 2.0;
    text_mid(fonts, c, true, caption, cp, cx, s(29), rgb(255, 255, 255));
    let close = skin.r(INFO_CLOSE);
    let offer = can_edit && edit.is_none();
    let left = if offer {
        skin.r(INFO_EDIT).right() + s(12)
    } else {
        s(24)
    };
    if offer {
        word_button(c, fonts, skin.r(INFO_EDIT), "EDIT", 24.0 * sc, s(3).max(1));
    }
    for (y, col) in [(22, rgb(250, 226, 150)), (32, rgb(222, 176, 84))] {
        c.fill(Rect::ltrb(left, s(y), cx as i32 - s(18), s(y + 6)), col);
        c.fill(
            Rect::ltrb((cx + cw) as i32 + s(18), s(y), close.x - s(8), s(y + 6)),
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
        close.cx() as f32 - xw / 2.0,
        close.cy() - s(4),
        rgb(255, 160, 30),
    );

    // cover picture, or an empty frame
    let frame = skin.r(Rect::ltrb(40, 84, 380, 424));
    c.fill(frame, rgb(0, 0, 0));
    match cover {
        Some(img) => c.blit(img, frame.x + (frame.w - img.w) / 2, frame.y + (frame.h - img.h) / 2),
        None => {
            let note = "no cover picture";
            let nw = fonts.width(false, note, 24.0 * sc);
            text_mid(
                fonts,
                c,
                false,
                note,
                24.0 * sc,
                frame.cx() as f32 - nw / 2.0,
                frame.cy(),
                rgb(90, 92, 130),
            );
        }
    }
    let (lx, vx) = (s(410), s(566));
    let px = 25.0 * sc;
    if let Some(ed) = edit {
        for (k, label) in crate::tags::FIELDS.iter().enumerate() {
            let r = skin.r(info_field(k));
            text_mid(fonts, c, true, label, px, lx as f32, r.cy(), pal().label);
            let on = k == ed.focus;
            let b = s(2).max(1);
            c.fill(
                Rect::new(r.x - b, r.y - b, r.w + 2 * b, r.h + 2 * b),
                if on { rgb(255, 255, 255) } else { rgb(150, 152, 204) },
            );
            c.fill(r, rgb(0, 0, 0));
            // a text longer than its box shows its end, where the typing is
            let pad = s(8);
            let room = (r.w - 2 * pad) as f32;
            let tw = fonts.width(false, &ed.fields[k], px);
            let x = r.x as f32 + pad as f32 - (tw - room + s(4) as f32).max(0.0);
            c.set_clip(Rect::new(r.x + b, r.y, r.w - 2 * b, r.h));
            let end = text_mid(fonts, c, false, &ed.fields[k], px, x, r.cy(), pal().text);
            if on && blink_on() {
                c.fill(
                    Rect::new(end as i32 + s(2), r.y + s(6), s(2).max(1), r.h - s(12)),
                    pal().text,
                );
            }
            c.reset_clip();
        }
        for (r, word) in INFO_BUTTONS {
            word_button(c, fonts, skin.r(r), word, 19.0 * sc, s(3).max(1));
        }
        c.set_clip(Rect::ltrb(lx, s(416), w - s(30), h - s(20)));
        text_mid(fonts, c, false, ed.note, 20.0 * sc, lx as f32, s(434), pal().label);
        c.reset_clip();
        return;
    }
    c.set_clip(Rect::ltrb(lx, s(70), w - s(30), h - s(24)));
    for (k, (label, value)) in rows.iter().enumerate() {
        let cy = s(98) + k as i32 * s(30);
        text_mid(fonts, c, true, label, px, lx as f32, cy, pal().label);
        text_mid(fonts, c, false, value, px, vx as f32, cy, rgb(255, 255, 255));
    }
    c.reset_clip();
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
    text_mid(fonts, c, true, version, 28.0 * sc, x, s(178), pal().text);
    text_mid(
        fonts,
        c,
        false,
        "Player, equalizer and playlist that",
        26.0 * sc,
        x,
        s(222),
        pal().label,
    );
    text_mid(
        fonts,
        c,
        false,
        "snap together like magnets.",
        26.0 * sc,
        x,
        s(252),
        pal().label,
    );
    let link = ABOUT_URL.trim_start_matches("https://");
    let col = if hover_link { rgb(160, 255, 160) } else { pal().text };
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
        pal().label,
    );
    text_mid(
        fonts,
        c,
        false,
        "Copyright (c) 2026 Abel Brata",
        24.0 * sc,
        x,
        s(372),
        pal().label,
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
