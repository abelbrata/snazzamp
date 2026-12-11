//! Small software renderer: pictures, sprites, rectangles and text on a u32 canvas.
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    /// left, top, right, bottom
    pub const fn ltrb(l: i32, t: i32, r: i32, b: i32) -> Rect {
        Rect {
            x: l,
            y: t,
            w: r - l,
            h: b - t,
        }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    pub fn scale(&self, s: f32) -> Rect {
        let l = (self.x as f32 * s).round() as i32;
        let t = (self.y as f32 * s).round() as i32;
        let r = (self.right() as f32 * s).round() as i32;
        let b = (self.bottom() as f32 * s).round() as i32;
        Rect::ltrb(l, t, r, b)
    }
    pub fn offset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let l = self.x.max(o.x);
        let t = self.y.max(o.y);
        let r = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        Rect::ltrb(l, t, r.max(l), b.max(t))
    }
    pub fn cx(&self) -> i32 {
        self.x + self.w / 2
    }
    pub fn cy(&self) -> i32 {
        self.y + self.h / 2
    }
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

fn mix(dst: u32, src: u32, a: u32) -> u32 {
    // a: 0..=255
    let ia = 255 - a;
    let r = (((src >> 16) & 255) * a + ((dst >> 16) & 255) * ia) / 255;
    let g = (((src >> 8) & 255) * a + ((dst >> 8) & 255) * ia) / 255;
    let b = ((src & 255) * a + (dst & 255) * ia) / 255;
    (r << 16) | (g << 8) | b
}

/// Opaque picture.
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

/// Picture with transparency.
pub struct Sprite {
    pub w: i32,
    pub h: i32,
    pub px: Vec<[u8; 4]>,
}

pub fn decode(bytes: &[u8]) -> image::RgbaImage {
    image::load_from_memory(bytes).expect("embedded picture").to_rgba8()
}

fn resized(src: &image::RgbaImage, w: i32, h: i32) -> image::RgbaImage {
    let (w, h) = (w.max(1) as u32, h.max(1) as u32);
    if src.width() == w && src.height() == h {
        src.clone()
    } else {
        image::imageops::resize(src, w, h, image::imageops::FilterType::Lanczos3)
    }
}

pub fn to_image(src: &image::RgbaImage, w: i32, h: i32) -> Image {
    let r = resized(src, w, h);
    let px = r.pixels().map(|p| rgb(p[0], p[1], p[2])).collect();
    Image {
        w: r.width() as i32,
        h: r.height() as i32,
        px,
    }
}

pub fn to_sprite(src: &image::RgbaImage, w: i32, h: i32) -> Sprite {
    let r = resized(src, w, h);
    let px = r.pixels().map(|p| p.0).collect();
    Sprite {
        w: r.width() as i32,
        h: r.height() as i32,
        px,
    }
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    clip: Rect,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        let (w, h) = (w.max(1), h.max(1));
        Canvas {
            w,
            h,
            px: vec![0; (w * h) as usize],
            clip: Rect::new(0, 0, w, h),
        }
    }
    pub fn set_clip(&mut self, r: Rect) {
        self.clip = r.intersect(&Rect::new(0, 0, self.w, self.h));
    }
    pub fn reset_clip(&mut self) {
        self.clip = Rect::new(0, 0, self.w, self.h);
    }

    /// Copies `src` (a part of `img`) so that its corner lands on (dx, dy).
    pub fn blit_part(&mut self, img: &Image, src: Rect, dx: i32, dy: i32) {
        let src = src.intersect(&Rect::new(0, 0, img.w, img.h));
        let dst = Rect::new(dx, dy, src.w, src.h).intersect(&self.clip);
        if dst.w <= 0 || dst.h <= 0 {
            return;
        }
        let sx = src.x + (dst.x - dx);
        let sy = src.y + (dst.y - dy);
        for row in 0..dst.h {
            let s0 = ((sy + row) * img.w + sx) as usize;
            let d0 = ((dst.y + row) * self.w + dst.x) as usize;
            self.px[d0..d0 + dst.w as usize].copy_from_slice(&img.px[s0..s0 + dst.w as usize]);
        }
    }
    pub fn blit(&mut self, img: &Image, dx: i32, dy: i32) {
        self.blit_part(img, Rect::new(0, 0, img.w, img.h), dx, dy);
    }

    pub fn sprite(&mut self, sp: &Sprite, dx: i32, dy: i32) {
        let dst = Rect::new(dx, dy, sp.w, sp.h).intersect(&self.clip);
        for y in dst.y..dst.bottom() {
            for x in dst.x..dst.right() {
                let p = sp.px[((y - dy) * sp.w + (x - dx)) as usize];
                if p[3] == 0 {
                    continue;
                }
                let i = (y * self.w + x) as usize;
                self.px[i] = mix(self.px[i], rgb(p[0], p[1], p[2]), p[3] as u32);
            }
        }
    }

    pub fn fill(&mut self, r: Rect, color: u32) {
        let r = r.intersect(&self.clip);
        for y in r.y..r.bottom() {
            let d0 = (y * self.w + r.x) as usize;
            self.px[d0..d0 + r.w as usize].fill(color);
        }
    }

    pub fn blend(&mut self, r: Rect, color: u32, alpha: u8) {
        self.map(r, |p| mix(p, color, alpha as u32));
    }

    /// Runs `f` over every pixel of `r`.
    pub fn map(&mut self, r: Rect, f: impl Fn(u32) -> u32) {
        let r = r.intersect(&self.clip);
        for y in r.y..r.bottom() {
            let d0 = (y * self.w + r.x) as usize;
            for p in &mut self.px[d0..d0 + r.w as usize] {
                *p = f(*p);
            }
        }
    }

    /// "Pressed button" look: the face moves down-right a little and darkens.
    pub fn press(&mut self, r: Rect, d: i32) {
        let r = r.intersect(&self.clip);
        if r.w <= d || r.h <= d {
            return;
        }
        for y in (r.y + d..r.bottom()).rev() {
            for x in (r.x + d..r.right()).rev() {
                let p = self.px[((y - d) * self.w + (x - d)) as usize];
                self.px[(y * self.w + x) as usize] = mix(p, 0, 46);
            }
        }
        self.blend(Rect::new(r.x, r.y, r.w, d), 0, 150);
        self.blend(Rect::new(r.x, r.y + d, d, r.h - d), 0, 150);
    }

    /// A vertical strip `w` wide from row `y0` down to (not including) `y1`;
    /// each row takes its colour from `lut[row - lut_top]`.
    pub fn strip(&mut self, x: i32, w: i32, y0: i32, y1: i32, lut: &[u32], lut_top: i32) {
        let r = Rect::ltrb(x, y0, x + w, y1).intersect(&self.clip);
        if lut.is_empty() || r.w <= 0 {
            return;
        }
        for y in r.y..r.bottom() {
            let k = (y - lut_top).clamp(0, lut.len() as i32 - 1) as usize;
            let d0 = (y * self.w + r.x) as usize;
            self.px[d0..d0 + r.w as usize].fill(lut[k]);
        }
    }

    pub fn pixel(&self, x: i32, y: i32) -> u32 {
        let x = x.clamp(0, self.w - 1);
        let y = y.clamp(0, self.h - 1);
        self.px[(y * self.w + x) as usize]
    }
}

type Glyph = (fontdue::Metrics, Vec<u8>);

pub struct Fonts {
    regular: fontdue::Font,
    bold: fontdue::Font,
    cache: HashMap<(bool, char, u32), Glyph>,
}

impl Fonts {
    /// Loads the desktop fonts used to render the skin.
    pub fn load() -> Result<Fonts, String> {
        use std::path::PathBuf;

        #[cfg(windows)]
        let (dir, regular, bold) = (
            PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into())).join("Fonts"),
            &["arial.ttf", "segoeui.ttf", "tahoma.ttf", "verdana.ttf"][..],
            &["arialbd.ttf", "segoeuib.ttf", "tahomabd.ttf", "verdanab.ttf"][..],
        );
        #[cfg(target_os = "macos")]
        let (dir, regular, bold) = (
            PathBuf::from("/System/Library/Fonts/Supplemental"),
            &["Arial.ttf", "Verdana.ttf", "Tahoma.ttf"][..],
            &["Arial Bold.ttf", "Verdana Bold.ttf", "Tahoma Bold.ttf"][..],
        );
        #[cfg(target_os = "linux")]
        let (dir, regular, bold) = (
            if PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf").exists() {
                PathBuf::from("/usr/share/fonts/truetype/dejavu")
            } else {
                PathBuf::from("/usr/share/fonts/dejavu-sans-fonts")
            },
            &["DejaVuSans.ttf"][..],
            &["DejaVuSans-Bold.ttf"][..],
        );
        let first = |names: &[&str]| -> Result<fontdue::Font, String> {
            for n in names {
                if let Ok(bytes) = std::fs::read(dir.join(n)) {
                    if let Ok(f) = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()) {
                        return Ok(f);
                    }
                }
            }
            Err(format!("No usable font found in {}", dir.display()))
        };
        Ok(Fonts {
            regular: first(regular)?,
            bold: first(bold)?,
            cache: HashMap::new(),
        })
    }

    fn glyph(&mut self, bold: bool, ch: char, px: f32) -> &Glyph {
        let key = (bold, ch, (px * 8.0).round() as u32);
        let font = if bold { &self.bold } else { &self.regular };
        if self.cache.len() > 6000 {
            self.cache.clear();
        }
        self.cache.entry(key).or_insert_with(|| font.rasterize(ch, px))
    }

    pub fn width(&mut self, bold: bool, text: &str, px: f32) -> f32 {
        text.chars().map(|ch| self.glyph(bold, ch, px).0.advance_width).sum()
    }

    /// Draws `text` with its baseline at `base`; returns the x after the last glyph.
    pub fn draw(&mut self, c: &mut Canvas, bold: bool, text: &str, px: f32, x: f32, base: i32, color: u32) -> f32 {
        let mut pen = x;
        let clip = c.clip;
        for ch in text.chars() {
            let (m, bits) = self.glyph(bold, ch, px);
            let gx = pen.round() as i32 + m.xmin;
            let gy = base - m.ymin - m.height as i32;
            for row in 0..m.height as i32 {
                let y = gy + row;
                if y < clip.y || y >= clip.bottom() {
                    continue;
                }
                for col in 0..m.width as i32 {
                    let xx = gx + col;
                    if xx < clip.x || xx >= clip.right() {
                        continue;
                    }
                    let a = bits[(row * m.width as i32 + col) as usize] as u32;
                    if a > 0 {
                        let i = (y * c.w + xx) as usize;
                        c.px[i] = mix(c.px[i], color, a);
                    }
                }
            }
            pen += m.advance_width;
        }
        pen
    }
}
