//! Player state: playlist, transport, settings.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use serde::{Deserialize, Serialize};

use crate::audio::{self, Engine, EqParams, TrackInfo};

/// Number of spectrum bars.
pub const NB: usize = 19;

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
    List,
    Scroll,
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
    pub playlist: Vec<String>,
    pub current: Option<usize>,
    pub eq_mem: HashMap<String, Vec<f32>>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            scale: 0.0,
            has_pos: false,
            pos: [[0; 2]; 3],
            visible: [true; 3],
            pl_h: crate::skin::PL_H,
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
            playlist: Vec::new(),
            current: None,
            eq_mem: HashMap::new(),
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
    Some(
        PathBuf::from(std::env::var_os("APPDATA")?)
            .join("SnazzAMP")
            .join("config.json"),
    )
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

fn read_m3u(path: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let base = path.parent().unwrap_or(Path::new("."));
    text.lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let p = PathBuf::from(l);
            if p.is_absolute() {
                p
            } else {
                base.join(p)
            }
        })
        .collect()
}

pub fn is_playlist_file(p: &Path) -> bool {
    matches!(
        p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref(),
        Some("m3u" | "m3u8")
    )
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
    pub show_remaining: bool,
    pub seek_drag: Option<f32>,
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
            show_remaining: cfg.show_remaining,
            seek_drag: None,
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
        for p in paths {
            if p.is_dir() {
                walk(p, &mut files, 0);
            } else if is_playlist_file(p) {
                files.extend(read_m3u(p));
            } else {
                files.push(p.clone());
            }
        }
        let first = self.list.len();
        for path in files {
            let id = self.next_id;
            self.next_id += 1;
            let _ = self.scan_tx.send((id, path.clone()));
            self.list.push(Entry {
                id,
                title: file_title(&path),
                path,
                dur: None,
                sel: false,
            });
        }
        (self.list.len() > first).then_some(first)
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
        match self.engine.start(&path) {
            Ok(info) => {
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
        let n = self.list.len();
        if n == 0 {
            return self.stop();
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
        // a little notch in the middle makes "centre" easy to hit
        self.balance = if b.abs() < 0.08 { 0.0 } else { b.clamp(-1.0, 1.0) };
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
        if cur_id.is_some() && self.current.is_none() {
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
        if self.play == Play::Playing && self.engine.finished() {
            self.next(false);
            changed = true;
        }
        // spectrum
        if self.play == Play::Playing {
            let mut now = [0f32; NB];
            audio::spectrum(&self.engine.shared, self.engine.rate, &mut now);
            for i in 0..NB {
                self.bars[i] = now[i].max(self.bars[i] - 0.07);
                self.peaks[i] = self.bars[i].max(self.peaks[i] - 0.012);
            }
        } else if self.play == Play::Stopped {
            for i in 0..NB {
                self.bars[i] = (self.bars[i] - 0.07).max(0.0);
                self.peaks[i] = (self.peaks[i] - 0.03).max(0.0);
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
        cfg.playlist = self.list.iter().map(|e| e.path.to_string_lossy().to_string()).collect();
        cfg.current = self.current;
        cfg.eq_mem = self.eq_mem.clone();
    }

    pub fn save_m3u(&self, path: &Path) -> std::io::Result<()> {
        let mut s = String::from("#EXTM3U\r\n");
        for e in &self.list {
            s += &format!(
                "#EXTINF:{},{}\r\n{}\r\n",
                e.dur.map_or(-1, |d| d as i64),
                e.title,
                e.path.display()
            );
        }
        std::fs::write(path, s)
    }
}
