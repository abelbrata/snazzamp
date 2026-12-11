//! Where everything sits on the skin.  All numbers are in the pixels of
//! assets/layout-empty.png (998 wide), relative to the top-left of each window.
use std::path::{Path, PathBuf};

use crate::gfx::{decode, to_image, to_sprite, Image, Rect, Sprite};

/// The colours of everything the program draws itself.  A skin changes them
/// with a `colors.json` in its folder; a colour it leaves out stays as it is here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    /// clock, title, list rows
    pub text: u32,
    /// "kbps", "kHz" and other small labels
    pub label: u32,
    /// the row that plays
    pub current: u32,
    /// background of a selected row
    pub selected: u32,
    /// frame of the clock and title in mini mode
    pub frame: u32,
    /// visualizer: floor, middle, top, and the falling caps
    pub vis_low: u32,
    pub vis_mid: u32,
    pub vis_high: u32,
    pub vis_peak: u32,
    /// equalizer curve: near 0 dB and at +-12 dB
    pub eq_low: u32,
    pub eq_high: u32,
}

const fn col(r: u32, g: u32, b: u32) -> u32 {
    0xff00_0000 | (r << 16) | (g << 8) | b
}

impl Colors {
    pub const DEFAULT: Colors = Colors {
        text: col(0, 228, 0),
        label: col(196, 198, 226),
        current: col(255, 255, 255),
        selected: col(18, 34, 150),
        frame: col(126, 128, 178),
        vis_low: col(20, 200, 20),
        vis_mid: col(220, 230, 30),
        vis_high: col(240, 60, 30),
        vis_peak: col(214, 220, 236),
        eq_low: col(60, 230, 70),
        eq_high: col(255, 90, 40),
    };

    /// The names in `colors.json`, in the order of the fields.
    pub const NAMES: [&'static str; 11] = [
        "text", "label", "current", "selected", "frame", "vis_low", "vis_mid", "vis_high", "vis_peak", "eq_low",
        "eq_high",
    ];

    fn slots(&mut self) -> [&mut u32; 11] {
        [
            &mut self.text,
            &mut self.label,
            &mut self.current,
            &mut self.selected,
            &mut self.frame,
            &mut self.vis_low,
            &mut self.vis_mid,
            &mut self.vis_high,
            &mut self.vis_peak,
            &mut self.eq_low,
            &mut self.eq_high,
        ]
    }

    /// From the text of a `colors.json`: `{"text": "#00e400", ...}`.  What is
    /// missing or not a colour keeps its default.
    pub fn parse(json: &str) -> Colors {
        let mut c = Colors::DEFAULT;
        let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
            return c;
        };
        for (name, slot) in Colors::NAMES.iter().zip(c.slots()) {
            if let Some(rgb) = v[*name].as_str().and_then(hex_color) {
                *slot = rgb;
            }
        }
        c
    }

    /// The same as text for a `colors.json`.
    pub fn to_json(mut self) -> String {
        let rows: Vec<String> = Colors::NAMES
            .iter()
            .zip(self.slots())
            .map(|(n, v)| format!("  \"{n}\": \"#{:06x}\"", *v & 0xff_ffff))
            .collect();
        format!("{{\n{}\n}}\n", rows.join(",\n"))
    }

    /// This colour, darker: 1.0 leaves it, 0.5 halves it.
    pub fn dim(color: u32, f: f32) -> u32 {
        let ch = |sh: u32| ((((color >> sh) & 255) as f32 * f) as u32).min(255);
        col(ch(16), ch(8), ch(0))
    }
}

/// "#rrggbb" or "rrggbb".
fn hex_color(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    u32::from_str_radix(s, 16).ok().map(|v| 0xff00_0000 | v)
}

static COLORS: std::sync::Mutex<Colors> = std::sync::Mutex::new(Colors::DEFAULT);

/// The colours in use now.
pub fn colors() -> Colors {
    *COLORS.lock().unwrap()
}

/// Takes the colours of the skin in `dir` (or the built-in ones) into use.
pub fn use_colors(dir: Option<&Path>) {
    let c = dir
        .and_then(|d| std::fs::read_to_string(d.join("colors.json")).ok())
        .map(|t| Colors::parse(&t))
        .unwrap_or(Colors::DEFAULT);
    *COLORS.lock().unwrap() = c;
}

pub const W: i32 = 998;
pub const MAIN_H: i32 = 421;
pub const EQ_H: i32 = 421;
pub const PL_H: i32 = 734;
pub const RD_H: i32 = 734;
/// height of the player in mini mode (title bar only)
pub const MINI_H: i32 = 58;
pub const MINI_CLOCK: Rect = Rect::ltrb(66, 11, 168, 43);
pub const MINI_TITLE: Rect = Rect::ltrb(180, 11, 648, 43);
/// the small transport buttons of the playlist window, reused in mini mode
pub const MINI_SRC: Rect = Rect::ltrb(462, 662, 680, 702);
pub const MINI_AT: (i32, i32) = (660, 7);

// ---- main window
pub const M_MENU: Rect = Rect::ltrb(12, 8, 54, 46);
pub const M_MIN: Rect = Rect::ltrb(892, 8, 925, 48);
pub const M_SHADE: Rect = Rect::ltrb(926, 8, 958, 48);
pub const M_CLOSE: Rect = Rect::ltrb(959, 8, 994, 48);
pub const M_VIS: Rect = Rect::ltrb(39, 82, 370, 230);
/// upper part of the display: the clock
pub const M_TIME: Rect = Rect::ltrb(39, 82, 370, 150);
/// lower part of the display: the visualizer (click area, and where it is drawn)
pub const M_SPEC: Rect = Rect::ltrb(39, 150, 370, 230);
pub const M_SPECAREA: Rect = Rect::ltrb(54, 158, 358, 224);
pub const M_TITLE: Rect = Rect::ltrb(393, 86, 960, 127);
pub const M_KBPS: Rect = Rect::ltrb(392, 148, 459, 184);
pub const M_KHZ: Rect = Rect::ltrb(557, 148, 608, 184);
pub const M_MONO: Rect = Rect::ltrb(783, 152, 864, 184);
pub const M_STEREO: Rect = Rect::ltrb(872, 152, 964, 184);
pub const M_RADIO: Rect = Rect::ltrb(672, 148, 773, 184);
pub const M_VOL: Rect = Rect::ltrb(393, 223, 628, 230);
pub const M_BAL: Rect = Rect::ltrb(652, 223, 773, 230);
pub const M_EQBTN: Rect = Rect::ltrb(793, 209, 872, 245);
pub const M_EQLED: Rect = Rect::ltrb(804, 216, 828, 238);
pub const M_PLBTN: Rect = Rect::ltrb(881, 209, 959, 245);
pub const M_PLLED: Rect = Rect::ltrb(889, 216, 913, 238);
pub const M_SEEK: Rect = Rect::ltrb(60, 262, 958, 292);
pub const M_PREV: Rect = Rect::ltrb(56, 318, 133, 380);
pub const M_PLAY: Rect = Rect::ltrb(141, 318, 216, 380);
pub const M_PAUSE: Rect = Rect::ltrb(224, 318, 300, 380);
pub const M_STOP: Rect = Rect::ltrb(309, 318, 385, 380);
pub const M_NEXT: Rect = Rect::ltrb(391, 318, 469, 380);
pub const M_EJECT: Rect = Rect::ltrb(494, 320, 574, 378);
pub const M_SHUFFLE: Rect = Rect::ltrb(601, 326, 758, 372);
pub const M_SHUFLED: Rect = Rect::ltrb(611, 334, 636, 356);
pub const M_REPEAT: Rect = Rect::ltrb(767, 326, 861, 372);
pub const M_REPLED: Rect = Rect::ltrb(776, 334, 801, 356);
pub const M_LOGO: Rect = Rect::ltrb(903, 320, 970, 390);

// ---- equalizer
pub const E_SHADE: Rect = Rect::ltrb(924, 8, 957, 46);
pub const E_CLOSE: Rect = Rect::ltrb(959, 8, 994, 46);
pub const E_ON: Rect = Rect::ltrb(50, 64, 137, 107);
pub const E_ONLED: Rect = Rect::ltrb(58, 72, 82, 95);
pub const E_AUTO: Rect = Rect::ltrb(146, 64, 258, 107);
pub const E_AUTOLED: Rect = Rect::ltrb(154, 72, 178, 95);
pub const E_GRAPH: Rect = Rect::ltrb(315, 62, 718, 127);
pub const E_PRESETS: Rect = Rect::ltrb(786, 65, 946, 107);
/// Centre x of the preamp slider and the ten band sliders.
pub const E_SLIDER_X: [f32; 11] = [
    97.5, 308.0, 373.0, 438.0, 504.0, 569.0, 634.5, 699.0, 765.0, 830.0, 896.0,
];
pub const E_SLIDER_TOP: i32 = 145;
pub const E_SLIDER_BOTTOM: i32 = 356;

// ---- playlist (bottom parts are for the 734 high layout; they follow the bottom edge)
pub const P_SHADE: Rect = Rect::ltrb(924, 8, 957, 46);
pub const P_CLOSE: Rect = Rect::ltrb(959, 8, 994, 46);
pub const P_LIST_X0: i32 = 38;
pub const P_LIST_X1: i32 = 962;
pub const P_LIST_TOP: i32 = 71;
pub const P_LIST_BOTTOM: i32 = 594;
pub const P_SLICE_TOP: i32 = 108;
pub const P_SLICE_MID: i32 = 300;
pub const P_SLICE_BOTTOM: i32 = 558;
pub const P_ROW: i32 = 53;
pub const P_ADD: Rect = Rect::ltrb(38, 616, 128, 681);
pub const P_REM: Rect = Rect::ltrb(144, 616, 233, 681);
pub const P_SEL: Rect = Rect::ltrb(250, 616, 339, 681);
pub const P_MISC: Rect = Rect::ltrb(356, 616, 445, 681);
pub const P_INFO: Rect = Rect::ltrb(472, 616, 804, 653);
pub const P_MINI: [Rect; 6] = [
    Rect::ltrb(466, 664, 496, 700),
    Rect::ltrb(500, 664, 535, 700),
    Rect::ltrb(538, 664, 572, 700),
    Rect::ltrb(574, 664, 606, 700),
    Rect::ltrb(608, 664, 638, 700),
    Rect::ltrb(640, 664, 676, 700),
];
pub const P_TIME: Rect = Rect::ltrb(684, 668, 804, 696);
pub const P_OPTS: Rect = Rect::ltrb(826, 616, 919, 681);
pub const P_GRIP: Rect = Rect::ltrb(924, 652, 984, 712);

// ---- radio (numbers in the pixels of assets/skin/radio.png; bottom parts follow the bottom edge)
pub const R_MENU: Rect = Rect::ltrb(14, 4, 48, 38);
pub const R_CLOSE: Rect = Rect::ltrb(950, 4, 984, 38);
pub const R_FIELD: Rect = Rect::ltrb(23, 62, 704, 97);
pub const R_SEARCH: Rect = Rect::ltrb(722, 60, 839, 100);
pub const R_COUNTRY: Rect = Rect::ltrb(23, 130, 141, 170);
pub const R_GENRE: Rect = Rect::ltrb(151, 130, 252, 170);
pub const R_FAV: Rect = Rect::ltrb(262, 130, 387, 170);
pub const R_LIST_X0: i32 = 23;
pub const R_LIST_X1: i32 = 953;
pub const R_LIST_TOP: i32 = 197;
pub const R_LIST_BOTTOM: i32 = 618;
pub const R_SLICE_TOP: i32 = 240;
pub const R_SLICE_MID: i32 = 400;
pub const R_SLICE_BOTTOM: i32 = 590;
pub const R_ROW: i32 = 44;
pub const R_PLAY: Rect = Rect::ltrb(23, 650, 103, 688);
pub const R_ADD: Rect = Rect::ltrb(111, 650, 181, 688);
pub const R_ADDALL: Rect = Rect::ltrb(189, 650, 322, 688);
pub const R_STATUS: Rect = Rect::ltrb(341, 652, 660, 687);
pub const R_GRIP: Rect = Rect::ltrb(936, 670, 994, 728);

/// Every picture of a skin: its file name (without ".png") and the built-in picture.
pub const PIECES: &[(&str, &[u8])] = &[
    ("main", include_bytes!("../assets/skin/main.png")),
    ("eq", include_bytes!("../assets/skin/eq.png")),
    ("pl", include_bytes!("../assets/skin/pl.png")),
    ("radio", include_bytes!("../assets/skin/radio.png")),
    ("handle_seek", include_bytes!("../assets/skin/handle_seek.png")),
    ("handle_vol", include_bytes!("../assets/skin/handle_vol.png")),
    ("handle_eq", include_bytes!("../assets/skin/handle_eq.png")),
    ("handle_scroll", include_bytes!("../assets/skin/handle_scroll.png")),
    ("icon", include_bytes!("../assets/skin/icon.png")),
    ("rb_search", include_bytes!("../assets/skin/rb_search.png")),
    ("rb_country", include_bytes!("../assets/skin/rb_country.png")),
    ("rb_genre", include_bytes!("../assets/skin/rb_genre.png")),
    ("rb_favorites", include_bytes!("../assets/skin/rb_favorites.png")),
    (
        "rb_favorites_down",
        include_bytes!("../assets/skin/rb_favorites_down.png"),
    ),
    ("rb_play", include_bytes!("../assets/skin/rb_play.png")),
    ("rb_add", include_bytes!("../assets/skin/rb_add.png")),
    ("rb_addall", include_bytes!("../assets/skin/rb_addall.png")),
    ("rb_menu", include_bytes!("../assets/skin/rb_menu.png")),
    ("rb_close", include_bytes!("../assets/skin/rb_close.png")),
    ("rb_radio_off", include_bytes!("../assets/skin/rb_radio_off.png")),
    ("rb_radio_on", include_bytes!("../assets/skin/rb_radio_on.png")),
];

/// A skin's own picture if it has a readable one, else the built-in picture.
fn piece(dir: Option<&Path>, name: &str) -> image::RgbaImage {
    let own = dir
        .and_then(|d| std::fs::read(d.join(format!("{name}.png"))).ok())
        .and_then(|bytes| image::load_from_memory(&bytes).ok());
    match own {
        Some(img) => img.to_rgba8(),
        None => decode(PIECES.iter().find(|p| p.0 == name).expect("skin piece").1),
    }
}

/// Where skins are looked for: "skins" beside the program, and in the settings folder.
pub fn skin_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        v.push(d.join("skins"));
        #[cfg(target_os = "macos")]
        v.extend(d.parent().map(|bundle| bundle.join("Resources/skins")));
    }
    #[cfg(target_os = "linux")]
    v.push(PathBuf::from("/usr/share/snazzamp/skins"));
    if let Some(d) = crate::state::config_dir() {
        let d = d.join("skins");
        if !v.contains(&d) {
            v.push(d);
        }
    }
    v
}

/// Skins on this computer: every folder in a skins folder that holds a picture.
pub fn list() -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = Vec::new();
    for root in skin_dirs() {
        let Ok(rd) = std::fs::read_dir(root) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            let has = PIECES.iter().any(|n| p.join(format!("{}.png", n.0)).is_file());
            if p.is_dir() && has && !v.iter().any(|x| x.0.eq_ignore_ascii_case(&name)) {
                v.push((name, p));
            }
        }
    }
    v.sort_by_key(|x| x.0.to_lowercase());
    v
}

pub struct Skin {
    pub scale: f32,
    pub main: Image,
    pub eq: Image,
    pub pl: Image,
    pub seek: Sprite,
    pub vol: Sprite,
    pub eqh: Sprite,
    pub scroll: Sprite,
    pub icon: Image,
    pub radio: Image,
    /// SEARCH, COUNTRY, GENRE, FAVORITES, PLAY, ADD, ADD ALL
    pub rb: [Sprite; 7],
    pub rb_fav_on: Sprite,
    pub tb_menu: Sprite,
    pub tb_close: Sprite,
    pub radio_off: Sprite,
    pub radio_on: Sprite,
}

impl Skin {
    /// Builds the skin at a scale.  Pictures found in `dir` replace the built-in ones.
    pub fn new(scale: f32, dir: Option<&Path>) -> Skin {
        let s = |v: i32| (v as f32 * scale).round() as i32;
        let pic = |name: &str, h: i32| to_image(&piece(dir, name), s(W), s(h));
        let spr = |name: &str, r: Rect| to_sprite(&piece(dir, name), s(r.w), s(r.h));
        let size = |w: i32, h: i32| Rect::new(0, 0, w, h);
        Skin {
            scale,
            main: pic("main", MAIN_H),
            eq: pic("eq", EQ_H),
            pl: pic("pl", PL_H),
            seek: spr("handle_seek", size(112, 34)),
            vol: spr("handle_vol", size(46, 27)),
            eqh: spr("handle_eq", size(31, 42)),
            scroll: spr("handle_scroll", size(22, 70)),
            icon: to_image(&piece(dir, "icon"), s(130), s(130)),
            radio: pic("radio", RD_H),
            rb: [
                spr("rb_search", R_SEARCH),
                spr("rb_country", R_COUNTRY),
                spr("rb_genre", R_GENRE),
                spr("rb_favorites", R_FAV),
                spr("rb_play", R_PLAY),
                spr("rb_add", R_ADD),
                spr("rb_addall", R_ADDALL),
            ],
            rb_fav_on: spr("rb_favorites_down", R_FAV),
            tb_menu: spr("rb_menu", R_MENU),
            tb_close: spr("rb_close", R_CLOSE),
            radio_off: spr("rb_radio_off", M_RADIO),
            radio_on: spr("rb_radio_on", M_RADIO),
        }
    }
    /// Skin pixels to screen pixels.
    pub fn s(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
    pub fn r(&self, r: Rect) -> Rect {
        r.scale(self.scale)
    }
}

pub fn icon_rgba() -> (Vec<u8>, u32, u32) {
    let img = decode(include_bytes!("../assets/skin/icon.png"));
    let (w, h) = (img.width(), img.height());
    (img.into_raw(), w, h)
}

#[cfg(test)]
mod tests {
    use super::Colors;

    #[test]
    fn skin_colours_read_and_write() {
        let c = Colors::parse(r##"{"text": "#ff8000", "label": "nonsense", "selected": "102030"}"##);
        assert_eq!(c.text, 0xffff8000);
        assert_eq!(c.selected, 0xff102030);
        assert_eq!(c.label, Colors::DEFAULT.label);
        assert_eq!(Colors::parse(&c.to_json()), c);
        assert_eq!(Colors::parse("not json"), Colors::DEFAULT);
        assert_eq!(Colors::dim(0xff64c800, 0.5), 0xff326400);
    }
}
