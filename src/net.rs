//! Internet radio: plays http(s) streams and looks stations up in the
//! Radio Browser directory (https://www.radio-browser.info, a free community
//! service).
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use symphonia::core::io::{MediaSourceStream, ReadOnlySource};

use crate::audio::{Gen, SymGen};

/// Every stream is handed to the sound card at this rate.
pub const OUT_RATE: u32 = 44100;
/// Samples (not frames) to collect before the sound starts: about 1.2 seconds.
const PRIME: usize = OUT_RATE as usize * 2 * 12 / 10;

pub fn is_url(p: &Path) -> bool {
    is_url_str(&p.to_string_lossy())
}

pub fn is_url_str(s: &str) -> bool {
    let s = s.trim_start().to_lowercase();
    s.starts_with("http://") || s.starts_with("https://")
}

/// "radio.example.org" from "https://radio.example.org:8000/live".
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |x| x.1);
    let host = rest.split(['/', '?']).next().unwrap_or(rest);
    host.rsplit('@').next().unwrap_or(host).to_string()
}

pub const RELEASES_URL: &str = "https://github.com/abelbrata/snazzamp/releases/latest";
const LATEST_API: &str = "https://api.github.com/repos/abelbrata/snazzamp/releases/latest";

/// "0.10.1" or "v0.10.1" as numbers.
fn version_parts(v: &str) -> Vec<u32> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split('.')
        .map(|p| {
            p.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

/// Is version `a` newer than version `b`?
pub fn newer(a: &str, b: &str) -> bool {
    let (mut x, mut y) = (version_parts(a), version_parts(b));
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    x > y
}

/// A newer release: its version and, when the release has one, its installer.
#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    /// where the installer is, and the SHA-256 GitHub gives for it
    pub setup: Option<(String, String)>,
}

/// Installers are taken from this repository's releases only.
const DOWNLOADS: &str = "https://github.com/abelbrata/snazzamp/releases/download/";

/// The installer of a release, from GitHub's description of the release.
fn setup_asset(release: &serde_json::Value) -> Option<(String, String)> {
    release["assets"].as_array()?.iter().find_map(|a| {
        let name = a["name"].as_str()?;
        let url = a["browser_download_url"].as_str()?;
        let digest = a["digest"].as_str()?.strip_prefix("sha256:")?;
        let good = name.ends_with("-setup.exe")
            && url.starts_with(DOWNLOADS)
            && digest.len() == 64
            && digest.chars().all(|c| c.is_ascii_hexdigit());
        good.then(|| (url.to_string(), digest.to_lowercase()))
    })
}

/// Asks GitHub, in the background, for the newest release; the answer comes
/// only when that is newer than `mine`.
pub fn check_update(mine: String) -> Receiver<Update> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Ok(resp) = agent()
            .get(LATEST_API)
            .set("Accept", "application/vnd.github+json")
            .call()
        else {
            return;
        };
        let Ok(text) = resp.into_string() else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            return;
        };
        let tag = v["tag_name"]
            .as_str()
            .unwrap_or("")
            .trim_start_matches(['v', 'V'])
            .to_string();
        if !tag.is_empty() && newer(&tag, &mine) {
            let _ = tx.send(Update {
                setup: setup_asset(&v),
                version: tag,
            });
        }
    });
    rx
}

/// How fetching an update goes.
pub enum Fetch {
    /// percent done
    Progress(u32),
    /// the checked installer
    Done(PathBuf),
    Failed(String),
}

/// Fetches the installer of an update into `dir`, in the background, and
/// checks it against the SHA-256 GitHub gives. Nothing is run here.
pub fn fetch_update(update: &Update, dir: PathBuf) -> Receiver<Fetch> {
    let (tx, rx) = std::sync::mpsc::channel();
    let update = update.clone();
    std::thread::spawn(move || {
        let done = fetch_setup(&update, &dir, |p| {
            let _ = tx.send(Fetch::Progress(p));
        });
        let _ = tx.send(match done {
            Ok(path) => Fetch::Done(path),
            Err(e) => Fetch::Failed(e),
        });
    });
    rx
}

fn fetch_setup(update: &Update, dir: &Path, progress: impl Fn(u32)) -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};
    const LIMIT: u64 = 200 << 20;
    let (url, digest) = update.setup.as_ref().ok_or("this release has no installer")?;
    if !url.starts_with(DOWNLOADS) {
        return Err("the installer is not on the SnazzAMP release page".into());
    }
    let resp = agent().get(url).call().map_err(|e| e.to_string())?;
    let total: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let version: String = update
        .version
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let path = dir.join(format!("SnazzAMP-{version}-setup.exe"));
    let part = dir.join("download.part");
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut reader = resp.into_reader();
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    let (mut got, mut shown) = (0u64, u32::MAX);
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > LIMIT {
            return Err("the download is larger than an installer can be".into());
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        let p = (got * 100).checked_div(total).unwrap_or(0).min(100) as u32;
        if p != shown {
            shown = p;
            progress(p);
        }
    }
    drop(file);
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if &sum != digest {
        let _ = std::fs::remove_file(&part);
        return Err("the download does not match the release (checksum differs)".into());
    }
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .redirects(6)
        .user_agent(concat!("SnazzAMP/", env!("CARGO_PKG_VERSION")))
        .build()
}

// ------------------------------------------------------------------ stream

/// What the player window shows about a stream.
#[derive(Default)]
pub struct NetStatus {
    /// "Connecting...", "Buffering..." or empty while the music plays
    pub state: Mutex<String>,
    /// the song on air, when the station tells
    pub title: Mutex<Option<String>>,
    /// the station's own name
    pub name: Mutex<Option<String>>,
    pub kbps: AtomicU32,
    pub channels: AtomicU32,
    pub rate: AtomicU32,
    /// set with `state` holding the reason: the stream could not be played at all
    pub failed: AtomicBool,
    stop: AtomicBool,
    done: AtomicBool,
    queued: AtomicUsize,
    /// file type of the stream as it comes from the server ("mp3", "aac" ...)
    ext: Mutex<String>,
    rec: Mutex<Option<Recorder>>,
}

/// Writes the stream to files as it arrives, a new file for every song.
struct Recorder {
    dir: PathBuf,
    file: Option<std::fs::File>,
    /// the song the open file belongs to
    song: Option<String>,
}

/// A name Windows accepts as a file name.
pub fn safe_name(s: &str) -> String {
    let clean: String = s
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean: String = clean.trim_matches(['.', ' ']).chars().take(120).collect();
    if clean.is_empty() {
        "radio".to_string()
    } else {
        clean
    }
}

impl NetStatus {
    fn set_state(&self, s: &str) {
        *self.state.lock().unwrap() = s.to_string();
    }

    /// Starts recording into `dir`, or stops with None.
    pub fn record(&self, dir: Option<PathBuf>) {
        *self.rec.lock().unwrap() = dir.map(|dir| Recorder {
            dir,
            file: None,
            song: None,
        });
    }

    pub fn recording(&self) -> bool {
        self.rec.lock().unwrap().is_some()
    }

    /// The stream's own bytes, as they arrive.
    fn tee(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let song = self.title.lock().unwrap().clone();
        let mut guard = self.rec.lock().unwrap();
        let Some(rec) = guard.as_mut() else { return };
        let ext = self.ext.lock().unwrap().clone();
        // an Ogg stream cannot be cut anywhere: it stays one file
        if rec.file.is_none() || (rec.song != song && ext != "ogg") {
            let station = self.name.lock().unwrap().clone().unwrap_or_else(|| "Radio".into());
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let base = match &song {
                Some(s) => safe_name(&format!("{station} - {s}")),
                None => safe_name(&format!("{station} {stamp}")),
            };
            let _ = std::fs::create_dir_all(&rec.dir);
            let mut path = rec.dir.join(format!("{base}.{ext}"));
            let mut n = 2;
            while path.exists() {
                path = rec.dir.join(format!("{base} ({n}).{ext}"));
                n += 1;
            }
            rec.file = std::fs::File::create(path).ok();
            rec.song = song;
        }
        let ok = rec.file.as_mut().is_some_and(|f| f.write_all(bytes).is_ok());
        if !ok {
            // disk full or folder gone: stop instead of failing on every block
            *guard = None;
        }
    }
}

/// Removes the "now playing" notes a Shoutcast/Icecast server mixes into the
/// sound every `metaint` bytes, and keeps the newest one.
struct IcyReader {
    inner: Box<dyn Read + Send + Sync>,
    metaint: usize,
    left: usize,
    st: Arc<NetStatus>,
}

/// The song title in an ICY note such as `StreamTitle='Artist - Song';StreamUrl='';`.
pub fn icy_title(meta: &str) -> Option<String> {
    let start = meta.find("StreamTitle='")? + "StreamTitle='".len();
    let rest = &meta[start..];
    let end = rest.find("';").or_else(|| rest.rfind('\''))?;
    let t = rest[..end].trim();
    (!t.is_empty()).then(|| t.to_string())
}

impl Read for IcyReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.metaint == 0 {
            let got = self.inner.read(buf)?;
            self.st.tee(&buf[..got]);
            return Ok(got);
        }
        if self.left == 0 {
            let mut len = [0u8; 1];
            self.inner.read_exact(&mut len)?;
            let mut meta = vec![0u8; len[0] as usize * 16];
            self.inner.read_exact(&mut meta)?;
            if !meta.is_empty() {
                let text = String::from_utf8_lossy(&meta);
                if let Some(t) = icy_title(text.trim_end_matches('\0')) {
                    *self.st.title.lock().unwrap() = Some(t);
                }
            }
            self.left = self.metaint;
        }
        let n = buf.len().min(self.left);
        let got = self.inner.read(&mut buf[..n])?;
        self.left -= got;
        self.st.tee(&buf[..got]);
        Ok(got)
    }
}

/// Changes the sample rate by straight-line interpolation: plenty for radio.
struct Resampler {
    step: f64,
    pos: f64,
    last: [f32; 2],
}

impl Resampler {
    fn new(from: u32, to: u32) -> Resampler {
        Resampler {
            step: from.max(1) as f64 / to.max(1) as f64,
            pos: 0.0,
            last: [0.0; 2],
        }
    }
    fn run(&mut self, inp: &[f32]) -> Vec<f32> {
        if self.step == 1.0 {
            return inp.to_vec();
        }
        let n = inp.len() / 2;
        let mut out = Vec::with_capacity((n as f64 / self.step) as usize * 2 + 4);
        // position p lies between frame p-1 (the last one of the block before, for p < 1) and frame p
        while self.pos < n as f64 {
            let i = self.pos as usize;
            let f = (self.pos - i as f64) as f32;
            let a = if i == 0 {
                self.last
            } else {
                [inp[i * 2 - 2], inp[i * 2 - 1]]
            };
            let b = [inp[i * 2], inp[i * 2 + 1]];
            out.push(a[0] + (b[0] - a[0]) * f);
            out.push(a[1] + (b[1] - a[1]) * f);
            self.pos += self.step;
        }
        self.pos -= n as f64;
        if n > 0 {
            self.last = [inp[n * 2 - 2], inp[n * 2 - 1]];
        }
        out
    }
}

enum End {
    /// a file on a web server played to its end
    Finished,
    /// nobody listens any more
    Dropped,
}

/// The first stream address in a small playlist a station hands out instead of sound.
fn first_stream(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter_map(|l| {
            if is_url_str(l) {
                return Some(l);
            }
            let (key, value) = l.split_once('=')?;
            (key.trim().to_lowercase().starts_with("file") && is_url_str(value)).then(|| value.trim())
        })
        .next()
        .map(str::to_string)
}

fn play_once(url: &str, tx: &SyncSender<Vec<f32>>, st: &Arc<NetStatus>, depth: u32) -> Result<End, String> {
    let resp = agent().get(url).set("Icy-MetaData", "1").call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("the server answered {code}"),
        other => other.to_string(),
    })?;
    let ctype = resp.content_type().to_lowercase();
    let path = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    let ext = path.rsplit('.').next().unwrap_or("").to_string();
    let listing = ctype.contains("mpegurl") || ctype.contains("scpls") || ctype.contains("pls+xml");
    if listing || matches!(ext.as_str(), "m3u" | "m3u8" | "pls") {
        let mut text = String::new();
        let _ = resp.into_reader().take(256 * 1024).read_to_string(&mut text);
        if text.contains("#EXT-X-") {
            return Err("this station uses HLS, which is not supported yet".into());
        }
        return match first_stream(&text) {
            Some(next) if depth < 3 => play_once(&next, tx, st, depth + 1),
            _ => Err("no stream address in the station's playlist".into()),
        };
    }
    if ctype.starts_with("text/") || ctype.contains("html") {
        return Err("that address is a web page, not a stream".into());
    }
    let metaint: usize = resp
        .header("icy-metaint")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    let live = metaint > 0 || resp.header("content-length").is_none();
    if let Some(name) = resp.header("icy-name").map(str::trim).filter(|n| !n.is_empty()) {
        *st.name.lock().unwrap() = Some(name.to_string());
    }
    let kbps = resp
        .header("icy-br")
        .and_then(|v| v.split(',').next()?.trim().parse::<u32>().ok())
        .unwrap_or(0);
    st.kbps.store(kbps, Relaxed);
    let hint = if ctype.contains("aac") {
        "aac"
    } else if ctype.contains("ogg") {
        "ogg"
    } else if ctype.contains("flac") {
        "flac"
    } else if ctype.contains("mpeg") || ctype.contains("mp3") {
        "mp3"
    } else {
        ext.as_str()
    };
    *st.ext.lock().unwrap() = if hint.is_empty() {
        "mp3".to_string()
    } else {
        hint.to_string()
    };
    let reader = IcyReader {
        inner: resp.into_reader(),
        metaint,
        left: metaint,
        st: st.clone(),
    };
    let mss = MediaSourceStream::new(Box::new(ReadOnlySource::new(reader)), Default::default());
    let (mut gen, channels) = SymGen::from_stream(mss, hint)?;
    st.rate.store(gen.rate(), Relaxed);
    st.channels.store(channels, Relaxed);
    st.set_state("Buffering...");
    let mut rs = Resampler::new(gen.rate(), OUT_RATE);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if !gen.fill(&mut buf) {
            return if live {
                Err("the stream ended".into())
            } else {
                Ok(End::Finished)
            };
        }
        buf.truncate(buf.len() & !1);
        let out = rs.run(&buf);
        st.queued.fetch_add(out.len(), Relaxed);
        if tx.send(out).is_err() || st.stop.load(Relaxed) {
            return Ok(End::Dropped);
        }
    }
}

fn run(url: String, tx: SyncSender<Vec<f32>>, st: Arc<NetStatus>) {
    let mut played = false;
    loop {
        if st.stop.load(Relaxed) {
            return;
        }
        st.set_state(if played { "Reconnecting..." } else { "Connecting..." });
        match play_once(&url, &tx, &st, 0) {
            Ok(End::Finished) => break,
            Ok(End::Dropped) => return,
            Err(e) => {
                // a station that never played is given up; one that did is tried again for ever
                if !played && st.rate.load(Relaxed) == 0 {
                    st.set_state(&e);
                    st.failed.store(true, Relaxed);
                    break;
                }
                st.set_state("Reconnecting...");
                for _ in 0..20 {
                    if st.stop.load(Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        played = true;
    }
    st.done.store(true, Relaxed);
}

/// Sound from the internet.  A second thread fetches and decodes; the sound
/// card takes what is ready and gets silence while the line is slow.
pub struct NetGen {
    rx: Receiver<Vec<f32>>,
    st: Arc<NetStatus>,
    primed: bool,
}

impl NetGen {
    pub fn open(url: &str) -> (NetGen, Arc<NetStatus>) {
        let st = Arc::new(NetStatus::default());
        st.set_state("Connecting...");
        // about six seconds of sound may wait in the line
        let (tx, rx) = sync_channel(256);
        let (url, st2) = (url.trim().to_string(), st.clone());
        std::thread::spawn(move || run(url, tx, st2));
        (
            NetGen {
                rx,
                st: st.clone(),
                primed: false,
            },
            st,
        )
    }
}

impl Drop for NetGen {
    fn drop(&mut self) {
        self.st.stop.store(true, Relaxed);
    }
}

impl Gen for NetGen {
    fn rate(&self) -> u32 {
        OUT_RATE
    }
    fn fill(&mut self, out: &mut Vec<f32>) -> bool {
        if !self.primed {
            if self.st.queued.load(Relaxed) < PRIME && !self.st.done.load(Relaxed) {
                out.resize(2048, 0.0);
                return true;
            }
            self.primed = true;
            if !self.st.failed.load(Relaxed) {
                self.st.set_state("");
            }
        }
        match self.rx.try_recv() {
            Ok(block) => {
                self.st
                    .queued
                    .fetch_sub(block.len().min(self.st.queued.load(Relaxed)), Relaxed);
                out.extend_from_slice(&block);
                if out.len() < 2 {
                    out.resize(2, 0.0);
                }
                true
            }
            Err(TryRecvError::Empty) => {
                self.primed = false;
                if !self.st.done.load(Relaxed) && self.st.state.lock().unwrap().is_empty() {
                    self.st.set_state("Buffering...");
                }
                out.resize(2048, 0.0);
                true
            }
            Err(TryRecvError::Disconnected) => false,
        }
    }
    fn seek(&mut self, secs: f64) -> f64 {
        secs
    }
}

// --------------------------------------------------------------- directory

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Station {
    pub name: String,
    pub url: String,
    pub country: String,
    pub codec: String,
    pub bitrate: u32,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawStation {
    name: String,
    url: String,
    url_resolved: String,
    countrycode: String,
    codec: String,
    bitrate: u32,
    hls: u8,
}

/// Turns the directory's answer into stations this player can play.
pub fn parse_stations(json: &str) -> Result<Vec<Station>, String> {
    let raw: Vec<RawStation> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut seen = std::collections::HashSet::new();
    Ok(raw
        .into_iter()
        .filter(|r| r.hls == 0)
        .filter(|r| {
            let c = r.codec.to_uppercase();
            c.contains("MP3") || c.contains("AAC") || c.contains("OGG") || c.contains("FLAC") || c.is_empty()
        })
        .filter_map(|r| {
            let url = if is_url_str(&r.url_resolved) {
                r.url_resolved
            } else {
                r.url
            };
            let name = r.name.split_whitespace().collect::<Vec<_>>().join(" ");
            (is_url_str(&url) && !name.is_empty() && seen.insert(url.clone())).then_some(Station {
                name,
                url,
                country: r.countrycode.to_uppercase(),
                codec: r.codec.to_uppercase(),
                bitrate: r.bitrate,
            })
        })
        .collect())
}

/// The directory runs on several equal servers.
const SERVERS: [&str; 4] = [
    "de1.api.radio-browser.info",
    "de2.api.radio-browser.info",
    "fi1.api.radio-browser.info",
    "nl1.api.radio-browser.info",
];

/// Looks stations up; empty arguments mean "any".  Blocks: call it on a thread.
pub fn search_stations(name: &str, country: &str, tag: &str) -> Result<Vec<Station>, String> {
    let mut last = String::from("no directory server answered");
    for server in SERVERS {
        let mut req = agent()
            .get(&format!("https://{server}/json/stations/search"))
            .query("limit", "300")
            .query("hidebroken", "true")
            .query("order", "clickcount")
            .query("reverse", "true");
        for (key, value) in [("name", name), ("countrycode", country), ("tag", tag)] {
            if !value.is_empty() {
                req = req.query(key, value);
            }
        }
        match req.call() {
            Ok(resp) => match resp.into_string() {
                Ok(body) => return parse_stations(&body),
                Err(e) => last = e.to_string(),
            },
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

pub const COUNTRIES: [(&str, &str); 37] = [
    ("Any country", ""),
    ("Argentina", "AR"),
    ("Australia", "AU"),
    ("Austria", "AT"),
    ("Belgium", "BE"),
    ("Brazil", "BR"),
    ("Canada", "CA"),
    ("China", "CN"),
    ("Colombia", "CO"),
    ("Czechia", "CZ"),
    ("France", "FR"),
    ("Germany", "DE"),
    ("Greece", "GR"),
    ("India", "IN"),
    ("Indonesia", "ID"),
    ("Ireland", "IE"),
    ("Italy", "IT"),
    ("Japan", "JP"),
    ("Malaysia", "MY"),
    ("Mexico", "MX"),
    ("Netherlands", "NL"),
    ("New Zealand", "NZ"),
    ("Philippines", "PH"),
    ("Poland", "PL"),
    ("Portugal", "PT"),
    ("Singapore", "SG"),
    ("South Africa", "ZA"),
    ("South Korea", "KR"),
    ("Spain", "ES"),
    ("Sweden", "SE"),
    ("Switzerland", "CH"),
    ("Thailand", "TH"),
    ("Turkey", "TR"),
    ("Ukraine", "UA"),
    ("United Kingdom", "GB"),
    ("United States", "US"),
    ("Vietnam", "VN"),
];

pub const GENRES: [&str; 25] = [
    "Any genre",
    "pop",
    "rock",
    "jazz",
    "classical",
    "news",
    "talk",
    "dance",
    "electronic",
    "house",
    "hip hop",
    "oldies",
    "80s",
    "90s",
    "country",
    "blues",
    "soul",
    "reggae",
    "latin",
    "metal",
    "indie",
    "folk",
    "ambient",
    "chillout",
    "lounge",
];

/// The station browser's contents.
pub struct Radio {
    pub query: String,
    pub country: usize,
    pub genre: usize,
    pub fav_view: bool,
    pub results: Vec<Station>,
    pub favs: Vec<Station>,
    pub sel: Option<usize>,
    pub scroll: usize,
    pub rows: usize,
    pub status: String,
    rx: Option<Receiver<Result<Vec<Station>, String>>>,
}

impl Radio {
    pub fn new(favs: Vec<Station>) -> Radio {
        Radio {
            query: String::new(),
            country: 0,
            genre: 0,
            fav_view: false,
            results: Vec::new(),
            favs,
            sel: None,
            scroll: 0,
            rows: 8,
            status: String::new(),
            rx: None,
        }
    }

    /// The stations on show: search results or favourites.
    pub fn shown(&self) -> &[Station] {
        if self.fav_view {
            &self.favs
        } else {
            &self.results
        }
    }

    pub fn selected(&self) -> Option<&Station> {
        self.sel.and_then(|i| self.shown().get(i))
    }

    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    pub fn show_favs(&mut self, on: bool) {
        self.fav_view = on;
        self.sel = None;
        self.scroll = 0;
        if on {
            self.status = format!("{} favorites", self.favs.len());
        } else {
            self.status = format!("{} stations", self.results.len());
        }
    }

    pub fn is_fav(&self, s: &Station) -> bool {
        self.favs.iter().any(|f| f.url == s.url)
    }

    pub fn toggle_fav(&mut self, s: &Station) {
        match self.favs.iter().position(|f| f.url == s.url) {
            Some(i) => {
                self.favs.remove(i);
            }
            None => self.favs.push(s.clone()),
        }
        if self.fav_view {
            self.show_favs(true);
        }
    }

    /// Starts a search with the text and filters as they are now.
    pub fn search(&mut self) {
        let (name, country, tag) = (
            self.query.trim().to_string(),
            COUNTRIES[self.country].1,
            if self.genre == 0 { "" } else { GENRES[self.genre] },
        );
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(search_stations(&name, country, tag));
        });
        self.rx = Some(rx);
        self.fav_view = false;
        self.status = "Searching...".into();
    }

    /// Takes a finished search in; true when something changed.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let answer = match rx.try_recv() {
            Ok(a) => a,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("the search stopped".to_string()),
        };
        self.rx = None;
        match answer {
            Ok(list) => {
                self.status = match list.len() {
                    0 => "No stations found".into(),
                    n => format!("{n} stations"),
                };
                self.results = list;
                self.sel = None;
                self.scroll = 0;
            }
            Err(e) => self.status = format!("No answer: {e}"),
        }
        true
    }

    pub fn clamp_scroll(&mut self) {
        let max = self.shown().len().saturating_sub(self.rows);
        self.scroll = self.scroll.min(max);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_comes_from_our_releases_only() {
        let sum = "a".repeat(64);
        let rel = |url: &str, digest: &str| {
            serde_json::json!({"assets": [
                {"name": "SnazzAMP-9.9.9-windows-x64-portable.zip", "browser_download_url": url, "digest": digest},
                {"name": "SnazzAMP-9.9.9-windows-x64-setup.exe", "browser_download_url": url, "digest": digest},
            ]})
        };
        let ours =
            "https://github.com/abelbrata/snazzamp/releases/download/v9.9.9/SnazzAMP-9.9.9-windows-x64-setup.exe";
        let digest = format!("sha256:{sum}");
        assert_eq!(setup_asset(&rel(ours, &digest)), Some((ours.to_string(), sum.clone())));
        assert_eq!(setup_asset(&rel("https://example.com/setup.exe", &digest)), None);
        assert_eq!(setup_asset(&rel(ours, "sha256:1234")), None);
        assert_eq!(setup_asset(&rel(ours, &format!("md5:{sum}"))), None);
        assert_eq!(setup_asset(&serde_json::json!({})), None);
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("0.10.0", "0.9.5"));
        assert!(newer("v0.3.1", "0.3.0"));
        assert!(newer("1.0", "0.9.9"));
        assert!(!newer("0.3.0", "0.3.0"));
        assert!(!newer("0.3", "0.3.0"));
        assert!(!newer("0.2.9", "0.3.0"));
    }

    #[test]
    fn recorded_files_get_safe_names() {
        assert_eq!(safe_name("AC/DC: Back in Black?"), "AC DC Back in Black");
        assert_eq!(safe_name("  ...  "), "radio");
    }

    #[test]
    fn icy_notes_give_the_song() {
        assert_eq!(
            icy_title("StreamTitle='Artist - It's a Song';StreamUrl='';"),
            Some("Artist - It's a Song".into())
        );
        assert_eq!(icy_title("StreamTitle='';"), None);
        assert_eq!(icy_title("StreamUrl='x';"), None);
    }

    #[test]
    fn resampler_keeps_the_length_right() {
        let mut rs = Resampler::new(48000, 44100);
        let block: Vec<f32> = (0..4800).flat_map(|i| [i as f32, -(i as f32)]).collect();
        let total: usize = (0..10).map(|_| rs.run(&block).len() / 2).sum();
        assert!((total as i64 - 44100).abs() <= 2, "{total}");
        // a ramp stays a ramp
        let mut rs = Resampler::new(22050, 44100);
        let out = rs.run(&[0.0, 0.0, 2.0, -2.0, 4.0, -4.0]);
        assert_eq!(&out[4..], &[0.0, 0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0]);
    }

    #[test]
    fn directory_answer_is_filtered() {
        let json = r#"[
            {"name":"  Jazz   One ","url":"http://a/x","url_resolved":"https://a/live","countrycode":"de","codec":"MP3","bitrate":128,"hls":0},
            {"name":"HLS only","url_resolved":"https://b/x.m3u8","codec":"AAC","hls":1},
            {"name":"Twice","url_resolved":"https://a/live","codec":"MP3","hls":0},
            {"name":"Odd codec","url_resolved":"https://c/x","codec":"WMA","hls":0}
        ]"#;
        let got = parse_stations(json).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "Jazz One");
        assert_eq!((got[0].url.as_str(), got[0].country.as_str()), ("https://a/live", "DE"));
    }

    #[test]
    fn station_playlists_lead_to_the_stream() {
        assert_eq!(
            first_stream("#EXTM3U\n#EXTINF:-1,Radio\nhttp://s/live\n"),
            Some("http://s/live".into())
        );
        assert_eq!(
            first_stream("[playlist]\nFile1=https://s/live.aac\nTitle1=Radio\n"),
            Some("https://s/live.aac".into())
        );
        assert_eq!(
            host_of("https://user@radio.example.org:8000/live?x=1"),
            "radio.example.org:8000"
        );
    }
}
