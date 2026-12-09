//! Where everything sits on the skin.  All numbers are in the pixels of
//! assets/layout-empty.png (998 wide), relative to the top-left of each window.
use crate::gfx::{decode, to_image, to_sprite, Image, Rect, Sprite};

pub const W: i32 = 998;
pub const MAIN_H: i32 = 421;
pub const EQ_H: i32 = 421;
pub const PL_H: i32 = 734;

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
}

impl Skin {
    pub fn new(scale: f32) -> Skin {
        let s = |v: i32| (v as f32 * scale).round() as i32;
        let pic = |bytes: &[u8], h: i32| to_image(&decode(bytes), s(W), s(h));
        let spr = |bytes: &[u8], w: i32, h: i32| to_sprite(&decode(bytes), s(w), s(h));
        Skin {
            scale,
            main: pic(include_bytes!("../assets/skin/main.png"), MAIN_H),
            eq: pic(include_bytes!("../assets/skin/eq.png"), EQ_H),
            pl: pic(include_bytes!("../assets/skin/pl.png"), PL_H),
            seek: spr(include_bytes!("../assets/skin/handle_seek.png"), 112, 34),
            vol: spr(include_bytes!("../assets/skin/handle_vol.png"), 46, 27),
            eqh: spr(include_bytes!("../assets/skin/handle_eq.png"), 31, 42),
            scroll: spr(include_bytes!("../assets/skin/handle_scroll.png"), 22, 70),
            icon: to_image(&decode(include_bytes!("../assets/skin/icon.png")), s(130), s(130)),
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
