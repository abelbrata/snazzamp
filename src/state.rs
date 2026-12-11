//! Player state: playlist, transport, settings.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use serde::{Deserialize, Serialize};

use crate::audio::{self, Engine, EqParams, TrackInfo};
use crate::net::{self, Station};

/// Number of spectrum bars.
pub const NB: usize = 19;
/// The fire visualizer is worked out on a small grid of heat and drawn enlarged.
pub const FW: usize = 220;
pub const FH: usize = 72;
/// Number of bars of the full-screen visualizer.
pub const FB: usize = 64;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Play {
    Stopped,
    Playing,
    Paused,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Drag,
    Menu,
    Min,
    Shade,
    Close,
    Prev,
    Play,
    Pause,
    Stop,
    Next,
    Eject,
    Shuffle,
    Repeat,
    EqBtn,
    PlBtn,
    Volume,
    Balance,
    Seek,
    TimeDisp,
    Vis,
    Logo,
    EqOn,
    EqAuto,
    Presets,
    Band(usize),
    Add,
    Rem,
    Sel,
    Misc,
    Opts,
    Grip,
    ScaleGrip,
    List,
    Scroll,
    RadioBtn,
    RdField,
    RdSearch,
    RdCountry,
    RdGenre,
    RdFav,
    RdList,
    RdScroll,
    RdPlay,
    RdAdd,
    RdAddAll,
}

pub struct Entry {
    pub id: u64,
    pub path: PathBuf,
    pub title: String,
    pub dur: Option<f64>,
    pub sel: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub scale: f32,
    pub has_pos: bool,
    pub pos: [[i32; 2]; 3],
    pub visible: [bool; 3],
    /// playlist height in skin pixels
    pub pl_h: i32,
    pub volume: f32,
    pub balance: f32,
    pub shuffle: bool,
    pub repeat: bool,
    pub eq_on: bool,
    pub eq_auto: bool,
    pub preamp: f32,
    pub gains: [f32; 10],
    pub on_top: bool,
    pub show_remaining: bool,
    pub vis_style: u8,
    pub playlist: Vec<String>,
    pub current: Option<usize>,
    pub eq_mem: HashMap<String, Vec<f32>>,
    pub radio_visible: bool,
    pub radio_has_pos: bool,
    pub radio_pos: [i32; 2],
    /// radio window height in skin pixels
    pub radio_h: i32,
    pub radio_favs: Vec<Station>,
    /// names of the stations in the playlist, by address
    pub stations: HashMap<String, String>,
    /// seconds of crossfade between tracks; 0 = off
    pub crossfade: u32,
    pub mini: bool,
    /// name of the skin folder; empty = the built-in skin
    pub skin: String,
    /// ask GitHub at start whether a newer SnazzAMP exists
    pub check_updates: bool,
    /// an icon in the notification area
    pub tray: bool,
    /// the close button hides the player into the tray instead of ending it
    pub close_to_tray: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            scale: 0.0,
            has_pos: false,
            pos: [[0; 2]; 3],
            visible: [true; 3],
            // as tall as the player and the equalizer together, to stand beside them
            pl_h: crate::skin::MAIN_H + crate::skin::EQ_H,
            volume: 0.8,
            balance: 0.0,
            shuffle: false,
            repeat: false,
            eq_on: true,
            eq_auto: false,
            preamp: 0.0,
            gains: [0.0; 10],
            on_top: false,
            show_remaining: false,
            vis_style: 0,
            playlist: Vec::new(),
            current: None,
            eq_mem: HashMap::new(),
            radio_visible: false,
            radio_has_pos: false,
            radio_pos: [0; 2],
            radio_h: crate::skin::MAIN_H + crate::skin::EQ_H,
            radio_favs: Vec::new(),
            stations: HashMap::new(),
            crossfade: 0,
            mini: false,
            skin: String::new(),
            check_updates: true,
            tray: true,
            close_to_tray: false,
        }
    }
}

fn config_path() -> Option<PathBuf> {
    // portable copy: a "portable.txt" beside the exe keeps the settings there too
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        if dir.join("portable.txt").exists() {
            return Some(dir.join("settings").join("config.json"));
        }
    }
    #[cfg(windows)]
    let dir = PathBuf::from(std::env::var_os("APPDATA")?).join("SnazzAMP");
    #[cfg(target_os = "macos")]
    let dir = PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/SnazzAMP");
    #[cfg(target_os = "linux")]
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?
        .join("snazzamp");
    Some(dir.join("config.json"))
}

/// The folder of the settings (and of skins, and of notes between two starts).
pub fn config_dir() -> Option<PathBuf> {
    config_path().and_then(|p| p.parent().map(PathBuf::from))
}

impl Config {
    pub fn load() -> Config {
        config_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        if let Some(p) = config_path() {
            let _ = std::fs::create_dir_all(p.parent().unwrap());
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(p, s);
            }
        }
    }
}

pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn file_title(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if net::is_url(path) {
        return net::host_of(&path.to_string_lossy());
    }
    stem.replace('_', " ")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    items.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    for p in items {
        if p.is_dir() {
            if depth < 8 {
                walk(&p, out, depth + 1);
            }
        } else if audio::is_audio(&p) {
            out.push(p);
        }
    }
}

fn ext_lower(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Playlist text: UTF-8 (.m3u8, with or without a byte-order mark) or, failing
/// that, the one-byte Windows text that classic .m3u and .pls files use.
fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

/// One line of a playlist: a file or a stream address, and for a stream the
/// name the playlist gives it.
#[derive(Debug, PartialEq)]
pub struct PlItem {
    pub path: PathBuf,
    pub title: Option<String>,
}

/// The entries of a playlist: .m3u / .m3u8 (one per line, `#` lines are
/// comments) or .pls (`File1=...`).  Relative names are relative to `base`.
pub fn parse_playlist(text: &str, pls: bool, base: &Path) -> Vec<PlItem> {
    let mut out: Vec<PlItem> = Vec::new();
    // .pls: titles by number; .m3u: the #EXTINF line before an entry
    let mut pls_titles: HashMap<String, String> = HashMap::new();
    let mut numbers: Vec<String> = Vec::new();
    let mut extinf: Option<String> = None;
    for l in text.lines().map(str::trim) {
        let (name, number) = if pls {
            let Some((key, value)) = l.split_once('=') else {
                continue;
            };
            let key = key.trim().to_lowercase();
            if let Some(n) = key.strip_prefix("title") {
                pls_titles.insert(n.to_string(), value.trim().to_string());
                continue;
            }
            match key.strip_prefix("file") {
                Some(n) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => (value.trim(), n.to_string()),
                _ => continue,
            }
        } else if let Some(info) = l.strip_prefix("#EXTINF:") {
            extinf = info
                .split_once(',')
                .map(|x| x.1.trim().to_string())
                .filter(|t| !t.is_empty());
            continue;
        } else if l.starts_with('#') {
            continue;
        } else {
            (l, String::new())
        };
        let title = extinf.take();
        if name.is_empty() {
            continue;
        }
        let path = if net::is_url_str(name) {
            PathBuf::from(name)
        } else {
            let name = if let Some(path) = name.strip_prefix("file:///") {
                if cfg!(windows) {
                    path
                } else {
                    &name["file://".len()..]
                }
            } else {
                name
            };
            if name.contains("://") {
                // other kinds of addresses (mms, rtsp ...) cannot be played
                continue;
            }
            let p = PathBuf::from(name);
            if p.is_absolute() {
                p
            } else {
                base.join(p)
            }
        };
        let title = title.filter(|_| net::is_url(&path));
        out.push(PlItem { path, title });
        numbers.push(number);
    }
    for (item, n) in out.iter_mut().zip(numbers) {
        if item.title.is_none() && net::is_url(&item.path) {
            item.title = pls_titles.get(&n).filter(|t| !t.is_empty()).cloned();
        }
    }
    out
}

pub fn read_playlist(path: &Path) -> Vec<PlItem> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let base = path.parent().unwrap_or(Path::new("."));
    parse_playlist(&decode_text(&bytes), ext_lower(path) == "pls", base)
}

pub fn is_playlist_file(p: &Path) -> bool {
    matches!(ext_lower(p).as_str(), "m3u" | "m3u8" | "pls")
}

/// Moves the selected entries `delta` rows up (negative) or down, keeping
/// their order; returns how many rows they really moved.
pub fn move_selected(list: &mut [Entry], delta: i64) -> i64 {
    let n = list.len();
    let mut done = 0;
    if n < 2 || !list.iter().any(|e| e.sel) {
        return 0;
    }
    for _ in 0..delta.unsigned_abs() {
        if delta < 0 {
            if list[0].sel {
                break;
            }
            for i in 1..n {
                if list[i].sel && !list[i - 1].sel {
                    list.swap(i - 1, i);
                }
            }
            done -= 1;
        } else {
            if list[n - 1].sel {
                break;
            }
            for i in (0..n - 1).rev() {
                if list[i].sel && !list[i + 1].sel {
                    list.swap(i, i + 1);
                }
            }
            done += 1;
        }
    }
    done
}

pub struct State {
    pub engine: Engine,
    pub list: Vec<Entry>,
    pub current: Option<usize>,
    pub play: Play,
    pub info: Option<TrackInfo>,
    pub volume: f32,
    pub balance: f32,
    pub shuffle: bool,
    pub repeat: bool,
    pub eq: EqParams,
    pub eq_auto: bool,
    pub eq_mem: HashMap<String, Vec<f32>>,
    pub scroll: usize,
    /// rows that fit in the playlist window (set when it is drawn)
    pub rows: usize,
    pub anchor: Option<usize>,
    pub bars: [f32; NB],
    pub peaks: [f32; NB],
    pub marquee: f32,
    /// watchdog: the last position seen, and when it last changed
    watch: (f64, std::time::Instant),
    pub show_remaining: bool,
    /// index into draw::VIS_STYLES
    pub vis_style: u8,
    /// newest samples, for the oscilloscope
    pub wave: Vec<f32>,
    /// bars of the full-screen visualizer (only kept up to date while it is open)
    pub fbars: Vec<f32>,
    pub fpeaks: Vec<f32>,
    /// heat of the fire visualizer: FH rows that show, and two rows of embers under them
    pub fire: Vec<u8>,
    /// the tongues of the fire: strength now and the strength each is moving to
    tongues: Vec<(f32, f32)>,
    pub full_open: bool,
    pub seek_drag: Option<f32>,
    /// the song a radio station says it is playing, or what the connection is doing
    pub live: Option<String>,
    /// a radio station played straight from the radio window, not from the list
    pub station: Option<Entry>,
    /// tracks to play next, before the list goes on (entry ids)
    pub queue: Vec<u64>,
    /// "find in the playlist": the text typed so far, and the chosen match
    pub find: Option<String>,
    pub find_sel: usize,
    pub sleep_at: Option<std::time::Instant>,
    /// sleep timer: stop when this track ends
    pub sleep_eot: bool,
    pub crossfade: u32,
    fade_next: f32,
    pub on_top: bool,
    pub message: Option<String>,
    history: Vec<u64>,
    rng: u64,
    next_id: u64,
    scan_tx: Sender<(u64, PathBuf)>,
    scan_rx: Receiver<(u64, Option<TrackInfo>)>,
}

impl State {
    pub fn new(cfg: &Config) -> State {
        // titles and lengths are read on a second thread, so adding a big folder stays quick
        let (scan_tx, job_rx) = channel::<(u64, PathBuf)>();
        let (res_tx, scan_rx) = channel();
        std::thread::spawn(move || {
            for (id, path) in job_rx {
                if res_tx.send((id, audio::probe(&path))).is_err() {
                    break;
                }
            }
        });
        let engine = Engine::new();
        let eq = EqParams {
            on: cfg.eq_on,
            preamp: cfg.preamp,
            gains: cfg.gains,
        };
        engine.set_volume(cfg.volume);
        engine.set_balance(cfg.balance);
        engine.set_eq(eq);
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64)
            | 1;
        State {
            engine,
            list: Vec::new(),
            current: None,
            play: Play::Stopped,
            info: None,
            volume: cfg.volume,
            balance: cfg.balance,
            shuffle: cfg.shuffle,
            repeat: cfg.repeat,
            eq,
            eq_auto: cfg.eq_auto,
            eq_mem: cfg.eq_mem.clone(),
            scroll: 0,
            rows: 8,
            anchor: None,
            bars: [0.0; NB],
            peaks: [0.0; NB],
            marquee: 0.0,
            watch: (0.0, std::time::Instant::now()),
            show_remaining: cfg.show_remaining,
            vis_style: cfg.vis_style.min(5),
            wave: vec![0.0; 1024],
            fbars: vec![0.0; FB],
            fpeaks: vec![0.0; FB],
            fire: vec![0; FW * (FH + 2)],
            tongues: vec![(0.5, 0.5); FW / 6 + 2],
            full_open: false,
            seek_drag: None,
            live: None,
            station: None,
            queue: Vec::new(),
            find: None,
            find_sel: 0,
            sleep_at: None,
            sleep_eot: false,
            crossfade: cfg.crossfade.min(12),
            fade_next: 0.0,
            on_top: cfg.on_top,
            message: None,
            history: Vec::new(),
            rng: seed,
            next_id: 1,
            scan_tx,
            scan_rx,
        }
    }

    fn rand(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    /// Adds files, folders and playlists; returns the index of the first new entry.
    pub fn add_paths(&mut self, paths: &[PathBuf]) -> Option<usize> {
        let mut files = Vec::new();
        let mut items: Vec<PlItem> = Vec::new();
        for p in paths {
            if net::is_url(p) {
                items.push(PlItem {
                    path: p.clone(),
                    title: None,
                });
            } else if p.is_dir() {
                walk(p, &mut files, 0);
                items.extend(files.drain(..).map(|path| PlItem { path, title: None }));
            } else if is_playlist_file(p) {
                items.extend(read_playlist(p));
            } else {
                items.push(PlItem {
                    path: p.clone(),
                    title: None,
                });
            }
        }
        let first = self.list.len();
        for PlItem { path, title } in items {
            let id = self.next_id;
            self.next_id += 1;
            if !net::is_url(&path) {
                let _ = self.scan_tx.send((id, path.clone()));
            }
            self.list.push(Entry {
                id,
                title: title.unwrap_or_else(|| file_title(&path)),
                path,
                dur: None,
                sel: false,
            });
        }
        (self.list.len() > first).then_some(first)
    }

    /// Puts a radio station into the list (once) and returns its row.
    pub fn add_station(&mut self, name: &str, url: &str) -> usize {
        let path = PathBuf::from(url.trim());
        if let Some(i) = self.list.iter().position(|e| e.path == path) {
            return i;
        }
        let id = self.next_id;
        self.next_id += 1;
        let title = if name.trim().is_empty() {
            file_title(&path)
        } else {
            name.trim().to_string()
        };
        self.list.push(Entry {
            id,
            title,
            path,
            dur: None,
            sel: false,
        });
        self.list.len() - 1
    }

    /// Stations keep the names they had when the program was closed.
    pub fn name_stations(&mut self, names: &HashMap<String, String>) {
        for e in self.list.iter_mut().filter(|e| net::is_url(&e.path)) {
            if let Some(n) = names.get(&*e.path.to_string_lossy()) {
                e.title = n.clone();
            }
        }
    }

    pub fn duration(&self) -> Option<f64> {
        self.info.as_ref().and_then(|i| i.duration)
    }

    pub fn total_time(&self, selected_only: bool) -> f64 {
        self.list
            .iter()
            .filter(|e| !selected_only || e.sel)
            .filter_map(|e| e.dur)
            .sum()
    }

    fn start_index(&mut self, i: usize) -> bool {
        let Some(entry) = self.list.get(i) else { return false };
        let path = entry.path.clone();
        match self.engine.start(&path, std::mem::take(&mut self.fade_next)) {
            Ok(info) => {
                self.station = None;
                let e = &mut self.list[i];
                if info.duration.is_some() {
                    e.dur = info.duration;
                }
                if let Some(t) = &info.title {
                    e.title = t.clone();
                }
                self.history.push(e.id);
                if self.history.len() > 500 {
                    self.history.remove(0);
                }
                self.info = Some(info);
                self.current = Some(i);
                self.play = Play::Playing;
                self.marquee = 0.0;
                self.message = None;
                if self.eq_auto {
                    if let Some(m) = self.eq_mem.get(&path.to_string_lossy().to_string()) {
                        if m.len() == 11 {
                            self.eq.preamp = m[0];
                            self.eq.gains.copy_from_slice(&m[1..]);
                            self.engine.set_eq(self.eq);
                        }
                    }
                }
                self.show_current();
                true
            }
            Err(e) => {
                self.message = Some(format!("{}: {}", file_title(&path), e));
                false
            }
        }
    }

    pub fn recover_output(&mut self) {
        let pos = self.engine.position();
        let Some(path) = self.now().map(|e| e.path.clone()) else {
            return;
        };
        if !self.engine.reopen_output() {
            self.message = Some("No sound device - waiting for one".into());
            return;
        }
        match self.engine.start(&path, 0.0) {
            Ok(_) => {
                self.engine.seek(pos);
                self.message = None;
            }
            Err(e) => self.message = Some(format!("{}: {}", file_title(&path), e)),
        }
    }

    /// Changes a music file on disk.  If it is the one that plays, the player
    /// lets go of it first and goes on at the same place afterwards.
    pub fn rewrite_file(&mut self, path: &Path, change: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let mine = self.station.is_none() && self.play != Play::Stopped && self.now().is_some_and(|e| e.path == path);
        let pos = self.engine.position();
        if mine {
            self.engine.stop();
        }
        let done = change();
        if mine {
            match self.engine.start(path, 0.0) {
                Ok(_) => {
                    self.engine.seek(pos);
                    if self.play == Play::Paused {
                        self.engine.pause();
                    }
                }
                Err(e) => {
                    self.play = Play::Stopped;
                    self.message = Some(format!("{}: {}", file_title(path), e));
                }
            }
        }
        // the playlist shows the new title
        for e in self.list.iter().filter(|e| e.path == path) {
            let _ = self.scan_tx.send((e.id, e.path.clone()));
        }
        done
    }

    /// One step of the fire: the spectrum is the bed of embers, and heat
    /// rises from it, swaying and cooling on the way up.
    fn tick_fire(&mut self) {
        let n = if self.full_open { FB } else { NB };
        let level = |s: &State, i: usize| if s.full_open { s.fbars[i] } else { s.bars[i] };
        let bass = (0..3.min(n)).map(|i| level(self, i)).sum::<f32>() / 3.0;
        // tongues: places along the bed that burn stronger for a while, then weaker
        for k in 0..self.tongues.len() {
            if self.rand().is_multiple_of(9) {
                self.tongues[k].1 = (self.rand() % 1000) as f32 / 1000.0;
            }
            let (now, to) = self.tongues[k];
            self.tongues[k].0 = now + (to - now) * 0.12;
        }
        let mut strength = [0f32; FW];
        for (x, s) in strength.iter_mut().enumerate() {
            let t = x as f32 / 6.0;
            let k = t as usize;
            let f = t - k as f32;
            let f = f * f * (3.0 - 2.0 * f);
            *s = self.tongues[k].0 + (self.tongues[k + 1].0 - self.tongues[k].0) * f;
        }
        for (x, tongue) in strength.iter().enumerate() {
            let t = x as f32 / (FW - 1) as f32 * (n - 1) as f32;
            let i = (t as usize).min(n - 1);
            let f = t - i as f32;
            let v = level(self, i) + (level(self, (i + 1).min(n - 1)) - level(self, i)) * f;
            let flicker = 0.72 + (self.rand() % 72) as f32 / 255.0;
            // a kick of the bass drum lifts the whole fire a little
            let heat = if v < 0.02 {
                0.0
            } else {
                let base = (v * 2.1 + bass * 0.25).min(1.0).powf(0.7);
                (base * flicker * (0.4 + 0.6 * tongue) * 255.0).min(255.0)
            };
            self.fire[FH * FW + x] = heat as u8;
            self.fire[(FH + 1) * FW + x] = heat as u8;
        }
        for y in 0..FH {
            for (x, tongue) in strength.iter().enumerate() {
                let r = self.rand();
                // taken from a little left or right below: that makes the flames sway
                let sx = (x + (r % 3) as usize).saturating_sub(1).min(FW - 1);
                let below = (y + 1) * FW;
                let sum = self.fire[below + sx.saturating_sub(1)] as u32
                    + self.fire[below + sx] as u32
                    + self.fire[below + (sx + 1).min(FW - 1)] as u32
                    + self.fire[below + FW + sx] as u32;
                // between the tongues the heat is lost sooner
                let cool = ((r >> 8) % (4 + ((1.0 - tongue) * 10.0) as u64)) as u32;
                self.fire[y * FW + x] = (sum / 4).saturating_sub(cool) as u8;
            }
        }
    }

    /// What plays (or would play): the station from the radio window, else the current list entry.
    pub fn now(&self) -> Option<&Entry> {
        self.station
            .as_ref()
            .or_else(|| self.current.and_then(|c| self.list.get(c)))
    }

    /// Plays a radio station without putting it into the list.
    pub fn play_url(&mut self, name: &str, url: &str) {
        let path = PathBuf::from(url.trim());
        let title = if name.trim().is_empty() {
            file_title(&path)
        } else {
            name.trim().to_string()
        };
        match self.engine.start(&path, 0.0) {
            Ok(info) => {
                self.info = Some(info);
                self.station = Some(Entry {
                    id: 0,
                    path,
                    title,
                    dur: None,
                    sel: false,
                });
                self.play = Play::Playing;
                self.marquee = 0.0;
                self.message = None;
            }
            Err(e) => self.message = Some(format!("{title}: {e}")),
        }
    }

    pub fn queue_pos(&self, id: u64) -> Option<usize> {
        self.queue.iter().position(|q| *q == id)
    }

    /// Puts the selected entries at the end of the queue, or takes them out if they all are in it.
    pub fn toggle_queue(&mut self) {
        let ids: Vec<u64> = self.list.iter().filter(|e| e.sel).map(|e| e.id).collect();
        if !ids.is_empty() && ids.iter().all(|id| self.queue.contains(id)) {
            self.queue.retain(|q| !ids.contains(q));
        } else {
            for id in ids {
                if !self.queue.contains(&id) {
                    self.queue.push(id);
                }
            }
        }
    }

    /// Rows whose title holds every word typed into "find".
    pub fn find_matches(&self) -> Vec<usize> {
        let Some(text) = &self.find else { return Vec::new() };
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        self.list
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                let t = e.title.to_lowercase();
                words.iter().all(|w| t.contains(w.as_str()))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Is there a track for a crossfade to go to?
    fn has_next(&self) -> bool {
        let n = self.list.len();
        !self.queue.is_empty() || (self.shuffle && n > 1) || self.repeat || self.current.is_some_and(|c| c + 1 < n)
    }

    /// Plays entry `i`; files that cannot be played are skipped in direction `dir`.
    pub fn play_index(&mut self, i: usize, dir: i64) {
        let n = self.list.len();
        if n == 0 {
            return;
        }
        let mut i = i.min(n - 1);
        for _ in 0..n {
            if self.start_index(i) {
                return;
            }
            let next = i as i64 + dir.signum().max(-1);
            if dir == 0 || next < 0 || next >= n as i64 {
                break;
            }
            i = next as usize;
        }
        self.stop();
    }

    pub fn show_current(&mut self) {
        if let Some(c) = self.current {
            if c < self.scroll {
                self.scroll = c;
            } else if c >= self.scroll + self.rows {
                self.scroll = c + 1 - self.rows;
            }
        }
    }

    pub fn play(&mut self) {
        match self.play {
            Play::Paused => {
                self.engine.resume();
                self.play = Play::Playing;
            }
            _ => {
                if let Some((name, url)) = self
                    .station
                    .as_ref()
                    .map(|s| (s.title.clone(), s.path.to_string_lossy().to_string()))
                {
                    return self.play_url(&name, &url);
                }
                let i = self
                    .current
                    .or_else(|| self.list.iter().position(|e| e.sel))
                    .unwrap_or(0);
                self.play_index(i, 1);
            }
        }
    }

    pub fn pause(&mut self) {
        match self.play {
            Play::Playing => {
                self.engine.pause();
                self.play = Play::Paused;
            }
            Play::Paused => {
                self.engine.resume();
                self.play = Play::Playing;
            }
            Play::Stopped => {}
        }
    }

    pub fn stop(&mut self) {
        self.engine.stop();
        self.play = Play::Stopped;
        self.seek_drag = None;
    }

    pub fn next(&mut self, manual: bool) {
        self.station = None;
        let n = self.list.len();
        if n == 0 {
            return self.stop();
        }
        while !self.queue.is_empty() {
            let id = self.queue.remove(0);
            if let Some(i) = self.list.iter().position(|e| e.id == id) {
                return self.play_index(i, 1);
            }
        }
        let i = if self.shuffle && n > 1 {
            loop {
                let r = (self.rand() % n as u64) as usize;
                if Some(r) != self.current {
                    break r;
                }
            }
        } else {
            match self.current {
                Some(c) if c + 1 < n => c + 1,
                Some(_) if self.repeat || manual => 0,
                Some(_) => {
                    self.stop();
                    return;
                }
                None => 0,
            }
        };
        self.play_index(i, 1);
    }

    pub fn prev(&mut self) {
        self.station = None;
        let n = self.list.len();
        if n == 0 {
            return;
        }
        if self.shuffle && self.history.len() >= 2 {
            self.history.pop();
            let id = self.history.pop().unwrap();
            if let Some(i) = self.list.iter().position(|e| e.id == id) {
                return self.play_index(i, -1);
            }
        }
        let i = match self.current {
            Some(0) | None => n - 1,
            Some(c) => c - 1,
        };
        self.play_index(i, -1);
    }

    pub fn seek_to(&mut self, secs: f64) {
        if let Some(d) = self.duration() {
            self.engine.seek(secs.clamp(0.0, (d - 0.5).max(0.0)));
        }
    }

    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
        self.engine.set_volume(self.volume);
    }

    pub fn set_balance(&mut self, b: f32) {
        self.balance = b.clamp(-1.0, 1.0);
        self.engine.set_balance(self.balance);
    }

    pub fn eq_changed(&mut self) {
        self.engine.set_eq(self.eq);
        if self.eq_auto {
            if let Some(e) = self.current.and_then(|c| self.list.get(c)) {
                let mut v = vec![self.eq.preamp];
                v.extend_from_slice(&self.eq.gains);
                self.eq_mem.insert(e.path.to_string_lossy().to_string(), v);
            }
        }
    }

    /// Keeps only the entries for which `keep` is true.
    pub fn retain(&mut self, keep: impl Fn(&Entry) -> bool) {
        let cur_id = self.current.map(|c| self.list[c].id);
        self.list.retain(|e| keep(e));
        self.after_reorder(cur_id);
    }

    pub fn after_reorder(&mut self, cur_id: Option<u64>) {
        self.current = cur_id.and_then(|id| self.list.iter().position(|e| e.id == id));
        let list = &self.list;
        self.queue.retain(|q| list.iter().any(|e| e.id == *q));
        if cur_id.is_some() && self.current.is_none() && self.station.is_none() {
            self.stop();
            self.info = None;
        }
        self.anchor = None;
        self.clamp_scroll();
    }

    pub fn current_id(&self) -> Option<u64> {
        self.current.map(|c| self.list[c].id)
    }

    pub fn shuffle_list(&mut self) {
        let id = self.current_id();
        for i in (1..self.list.len()).rev() {
            let j = (self.rand() % (i as u64 + 1)) as usize;
            self.list.swap(i, j);
        }
        self.after_reorder(id);
    }

    pub fn clamp_scroll(&mut self) {
        let max = self.list.len().saturating_sub(self.rows);
        self.scroll = self.scroll.min(max);
    }

    /// Called ~30 times a second.  Returns true when the playlist text changed.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        while let Ok((id, info)) = self.scan_rx.try_recv() {
            if let (Some(e), Some(info)) = (self.list.iter_mut().find(|e| e.id == id), info) {
                if let Some(t) = info.title {
                    e.title = t;
                }
                if info.duration.is_some() {
                    e.dur = info.duration;
                }
                changed = true;
            }
        }
        changed |= self.tick_stream();
        self.engine.tick_fade();
        if self.sleep_at.is_some_and(|t| std::time::Instant::now() >= t) {
            self.sleep_at = None;
            self.stop();
            changed = true;
        }
        // crossfade: the next track comes in under the last seconds of this one
        if self.crossfade > 0
            && self.play == Play::Playing
            && self.station.is_none()
            && self.seek_drag.is_none()
            && !self.sleep_eot
            && self.has_next()
        {
            let xf = self.crossfade as f64;
            if let Some(d) = self.duration() {
                if d > xf * 3.0 && self.engine.position() >= d - xf {
                    self.fade_next = xf as f32;
                    self.next(false);
                    changed = true;
                }
            }
        }
        if self.play == Play::Playing && self.engine.finished() {
            // a station that could not be played leaves its reason on the display
            let failed = self
                .engine
                .net
                .as_ref()
                .filter(|n| n.failed.load(std::sync::atomic::Ordering::Relaxed));
            let why = failed.map(|n| n.state.lock().unwrap().clone());
            let name = self.now().map(|e| e.title.clone());
            if self.station.is_some() || self.sleep_eot {
                self.sleep_eot = false;
                self.stop();
            } else {
                self.next(false);
            }
            if let (Some(why), Some(name), Play::Stopped) = (why, name, self.play) {
                self.message = Some(format!("{name}: {why}"));
            }
            changed = true;
        }
        // Sound that stands still while it should play means the output
        // device is gone: connect to the current one and carry on from there.
        let pos = self.engine.position();
        if self.play != Play::Playing || pos != self.watch.0 {
            self.watch = (pos, std::time::Instant::now());
        } else if self.watch.1.elapsed().as_secs_f32() > 2.5 {
            self.watch.1 = std::time::Instant::now();
            self.recover_output();
        }
        // spectrum
        if self.play == Play::Playing {
            let mut now = [0f32; NB];
            audio::spectrum(&self.engine.shared, self.engine.rate, &mut now);
            for i in 0..NB {
                self.bars[i] = now[i].max(self.bars[i] - 0.07);
                self.peaks[i] = self.bars[i].max(self.peaks[i] - 0.012);
            }
            audio::waveform(&self.engine.shared, &mut self.wave);
            if self.full_open {
                let mut now = [0f32; FB];
                audio::spectrum(&self.engine.shared, self.engine.rate, &mut now);
                for i in 0..FB {
                    self.fbars[i] = now[i].max(self.fbars[i] - 0.05);
                    self.fpeaks[i] = self.fbars[i].max(self.fpeaks[i] - 0.008);
                }
            }
        } else if self.play == Play::Stopped {
            for i in 0..NB {
                self.bars[i] = (self.bars[i] - 0.07).max(0.0);
                self.peaks[i] = (self.peaks[i] - 0.03).max(0.0);
            }
            for i in 0..FB {
                self.fbars[i] = (self.fbars[i] - 0.05).max(0.0);
                self.fpeaks[i] = (self.fpeaks[i] - 0.02).max(0.0);
            }
            self.wave.iter_mut().for_each(|w| *w *= 0.8);
        }
        if self.vis_style == 5 {
            self.tick_fire();
        }
        changed
    }

    /// Follows an internet stream: station name, song on air, bitrate.
    fn tick_stream(&mut self) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        let Some(net) = self.engine.net.clone() else {
            return self.live.take().is_some();
        };
        let state = net.state.lock().unwrap().clone();
        let song = net.title.lock().unwrap().clone();
        let live = if !state.is_empty() { Some(state) } else { song };
        let mut changed = live != self.live;
        self.live = live;
        if let Some(info) = self.info.as_mut() {
            let (kbps, rate, ch) = (
                net.kbps.load(Relaxed),
                net.rate.load(Relaxed),
                net.channels.load(Relaxed),
            );
            if rate > 0 {
                (info.kbps, info.rate, info.channels) = (kbps, rate, ch);
            }
        }
        // a station opened by its address gets its real name
        let entry = match self.station.as_mut() {
            Some(s) => Some(s),
            None => self.current.and_then(|c| self.list.get_mut(c)),
        };
        if let (Some(name), Some(e)) = (net.name.lock().unwrap().clone(), entry) {
            if e.title == file_title(&e.path) && e.title != name {
                e.title = name;
                changed = true;
            }
        }
        changed
    }

    pub fn to_config(&self, cfg: &mut Config) {
        cfg.volume = self.volume;
        cfg.balance = self.balance;
        cfg.shuffle = self.shuffle;
        cfg.repeat = self.repeat;
        cfg.eq_on = self.eq.on;
        cfg.eq_auto = self.eq_auto;
        cfg.preamp = self.eq.preamp;
        cfg.gains = self.eq.gains;
        cfg.on_top = self.on_top;
        cfg.show_remaining = self.show_remaining;
        cfg.vis_style = self.vis_style;
        cfg.playlist = self.list.iter().map(|e| e.path.to_string_lossy().to_string()).collect();
        cfg.current = self.current;
        cfg.eq_mem = self.eq_mem.clone();
        cfg.crossfade = self.crossfade;
        cfg.stations = self
            .list
            .iter()
            .filter(|e| net::is_url(&e.path))
            .map(|e| (e.path.to_string_lossy().to_string(), e.title.clone()))
            .collect();
    }

    /// Drag in the playlist: the selected rows travel `delta` rows.
    pub fn drag_selected(&mut self, delta: i64) -> i64 {
        let id = self.current_id();
        let moved = move_selected(&mut self.list, delta);
        self.current = id.and_then(|id| self.list.iter().position(|e| e.id == id));
        if let Some(a) = self.anchor.as_mut() {
            *a = (*a as i64 + moved).max(0) as usize;
        }
        moved
    }

    /// Writes the list as .m3u8, .m3u or .pls, chosen by the file name.
    pub fn save_playlist(&self, path: &Path) -> std::io::Result<()> {
        let ext = ext_lower(path);
        let mut s = String::new();
        if ext == "pls" {
            s += "[playlist]\r\n";
            for (i, e) in self.list.iter().enumerate() {
                let n = i + 1;
                s += &format!("File{n}={}\r\nTitle{n}={}\r\n", e.path.display(), e.title);
                s += &format!("Length{n}={}\r\n", e.dur.map_or(-1, |d| d as i64));
            }
            s += &format!("NumberOfEntries={}\r\nVersion=2\r\n", self.list.len());
        } else {
            s += "#EXTM3U\r\n";
            for e in &self.list {
                let secs = e.dur.map_or(-1, |d| d as i64);
                s += &format!("#EXTINF:{secs},{}\r\n{}\r\n", e.title, e.path.display());
            }
        }
        // .m3u8 is UTF-8 by definition.  Classic players read .m3u and .pls as
        // one-byte text, so those are written that way whenever the names allow it.
        let bytes: Vec<u8> = if ext != "m3u8" && s.chars().all(|c| (c as u32) < 256) {
            s.chars().map(|c| c as u8).collect()
        } else {
            s.into_bytes()
        };
        std::fs::write(path, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(sel: &[bool]) -> Vec<Entry> {
        sel.iter()
            .enumerate()
            .map(|(i, &sel)| Entry {
                id: i as u64,
                path: PathBuf::new(),
                title: String::new(),
                dur: None,
                sel,
            })
            .collect()
    }
    fn ids(list: &[Entry]) -> Vec<u64> {
        list.iter().map(|e| e.id).collect()
    }

    #[test]
    fn selected_rows_move_together() {
        let mut l = entries(&[false, true, true, false, false]);
        assert_eq!(move_selected(&mut l, 2), 2);
        assert_eq!(ids(&l), [0, 3, 4, 1, 2]);
        assert_eq!(move_selected(&mut l, -3), -3);
        assert_eq!(ids(&l), [1, 2, 0, 3, 4]);
    }

    #[test]
    fn rows_stop_at_the_ends() {
        let mut l = entries(&[false, false, true]);
        assert_eq!(move_selected(&mut l, 5), 0);
        assert_eq!(move_selected(&mut l, -5), -2);
        assert_eq!(ids(&l), [2, 0, 1]);
    }

    #[cfg(windows)]
    const PLAYLIST_PATHS: (&str, &str, &str) = (r"D:\Lists", r"C:\Music\a.mp3", r"sub\b.flac");
    #[cfg(not(windows))]
    const PLAYLIST_PATHS: (&str, &str, &str) = ("/home/music/lists", "/home/music/a.mp3", "sub/b.flac");

    #[test]
    fn reads_m3u_with_comments_and_relative_names() {
        let (base, absolute, relative) = PLAYLIST_PATHS;
        let uri = if cfg!(windows) {
            "file:///C:/Music/c.mp3"
        } else {
            "file:///home/music/c.mp3"
        };
        let uri_path = if cfg!(windows) {
            "C:/Music/c.mp3"
        } else {
            "/home/music/c.mp3"
        };
        let text = format!("#EXTM3U\r\n#EXTINF:215,Artist - Song\r\n{absolute}\r\n{relative}\r\n{uri}\r\n\r\n#EXTINF:-1,Radio One\r\nhttp://radio.example/stream\r\nmms://old.example/x\r\n");
        let base = Path::new(base);
        let got = parse_playlist(&text, false, base);
        let file = |path| PlItem { path, title: None };
        assert_eq!(
            got,
            [
                file(PathBuf::from(absolute)),
                file(base.join(relative)),
                file(PathBuf::from(uri_path)),
                PlItem {
                    path: PathBuf::from("http://radio.example/stream"),
                    title: Some("Radio One".into()),
                },
            ]
        );
    }

    #[test]
    fn reads_pls() {
        let (base, absolute, _) = PLAYLIST_PATHS;
        let text = format!("[playlist]\nFile1={absolute}\nTitle1=Song\nLength1=215\nfile2 = b.ogg\nFile3=https://radio.example/live\nTitle3=Radio Two\nNumberOfEntries=3\nVersion=2\n");
        let base = Path::new(base);
        let got = parse_playlist(&text, true, base);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].path, PathBuf::from(absolute));
        assert_eq!(got[1].path, base.join("b.ogg"));
        assert_eq!(got[2].title.as_deref(), Some("Radio Two"));
        assert_eq!(got[0].title, None);
    }

    #[test]
    fn old_one_byte_text_is_read() {
        // "Café.mp3" as Windows-1252 bytes is not valid UTF-8
        assert_eq!(decode_text(b"Caf\xe9.mp3"), "Caf\u{e9}.mp3");
        assert_eq!(decode_text("\u{feff}Caf\u{e9}.mp3".as_bytes()), "Caf\u{e9}.mp3");
    }
}
