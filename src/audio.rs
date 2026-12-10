//! Playback: symphonia decodes, rodio plays; equalizer, volume and the
//! spectrum tap sit in between.
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTagKey};
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

use crate::midi;
use crate::net;

/// Centre frequencies of the ten equalizer sliders (as printed on the skin).
pub const BANDS: [f32; 10] = [
    70.0, 180.0, 320.0, 600.0, 1000.0, 3000.0, 6000.0, 12000.0, 14000.0, 16000.0,
];
pub const VIS_LEN: usize = 4096;

pub const AUDIO_EXTS: [&str; 20] = [
    "mp3", "mp2", "mp1", "wav", "wave", "flac", "ogg", "oga", "m4a", "m4b", "aac", "mp4", "aif", "aiff", "caf", "mka",
    "webm", "mid", "midi", "rmi",
];

pub fn is_audio(path: &Path) -> bool {
    ext_of(path).is_some_and(|e| AUDIO_EXTS.contains(&e.as_str()))
}

fn ext_of(path: &Path) -> Option<String> {
    path.extension().map(|e| e.to_string_lossy().to_lowercase())
}

fn is_midi(path: &Path) -> bool {
    matches!(ext_of(path).as_deref(), Some("mid" | "midi" | "rmi"))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EqParams {
    pub on: bool,
    /// dB, -12..12
    pub preamp: f32,
    pub gains: [f32; 10],
}

impl Default for EqParams {
    fn default() -> Self {
        EqParams {
            on: true,
            preamp: 0.0,
            gains: [0.0; 10],
        }
    }
}

pub struct Vis {
    pub buf: Vec<f32>,
    pub pos: usize,
}

/// Things the window thread and the audio thread both touch.
pub struct Shared {
    volume: AtomicU32,
    balance: AtomicU32,
    eq: Mutex<EqParams>,
    eq_ver: AtomicU32,
    pub vis: Mutex<Vis>,
}

struct TrackCtl {
    pos_ms: AtomicU64,
    finished: AtomicBool,
    seek: Mutex<Option<f64>>,
    /// set on a track that fades out under the next one: it no longer feeds the visualizer
    quiet: AtomicBool,
}

#[derive(Clone, Debug, Default)]
pub struct TrackInfo {
    pub duration: Option<f64>,
    pub rate: u32,
    pub channels: u32,
    pub kbps: u32,
    pub title: Option<String>,
}

/// Everything worth showing about a file: tags, technical data, cover picture.
pub struct Details {
    pub rows: Vec<(String, String)>,
    pub cover: Option<image::RgbaImage>,
}

fn tag_label(key: StandardTagKey) -> Option<(usize, &'static str)> {
    Some(match key {
        StandardTagKey::TrackTitle => (0, "Title"),
        StandardTagKey::Artist => (1, "Artist"),
        StandardTagKey::Album => (2, "Album"),
        StandardTagKey::AlbumArtist => (3, "Album artist"),
        StandardTagKey::Date => (4, "Year"),
        StandardTagKey::Genre => (5, "Genre"),
        StandardTagKey::TrackNumber => (6, "Track"),
        StandardTagKey::Composer => (7, "Composer"),
        _ => return None,
    })
}

pub fn details(path: &Path) -> Details {
    let mut tags: Vec<(usize, String, String)> = Vec::new();
    let mut cover = None;
    let mut rows = Vec::new();
    if net::is_url(path) {
        rows.push(("Address".to_string(), path.to_string_lossy().to_string()));
        return Details { rows, cover };
    }
    if !is_midi(path) {
        let mut take = |rev: &MetadataRevision| {
            for t in rev.tags() {
                let Some((order, label)) = t.std_key.and_then(tag_label) else {
                    continue;
                };
                let v = t
                    .value
                    .to_string()
                    .trim_matches(|c: char| c.is_whitespace() || c == '\0')
                    .to_string();
                if !v.is_empty() && !tags.iter().any(|x| x.0 == order) {
                    tags.push((order, label.to_string(), v));
                }
            }
            if cover.is_none() {
                cover = rev
                    .visuals()
                    .first()
                    .and_then(|v| image::load_from_memory(&v.data).ok())
                    .map(|i| i.to_rgba8());
            }
        };
        if let Ok(file) = File::open(path) {
            let mss = MediaSourceStream::new(Box::new(file), Default::default());
            let mut hint = Hint::new();
            if let Some(e) = ext_of(path) {
                hint.with_extension(&e);
            }
            let probed = symphonia::default::get_probe().format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            );
            if let Ok(mut probed) = probed {
                if let Some(m) = probed.metadata.get() {
                    if let Some(rev) = m.current() {
                        take(rev);
                    }
                }
                if let Some(rev) = probed.format.metadata().current() {
                    take(rev);
                }
            }
        }
    }
    tags.sort_by_key(|t| t.0);
    rows.extend(tags.into_iter().map(|t| (t.1, t.2)));
    if let Some(i) = probe(path) {
        if let Some(d) = i.duration {
            let s = d as u64;
            rows.push(("Length".into(), format!("{}:{:02}", s / 60, s % 60)));
        }
        let mut tech = Vec::new();
        if let Some(e) = ext_of(path) {
            tech.push(e.to_uppercase());
        }
        if i.kbps > 0 {
            tech.push(format!("{} kbps", i.kbps));
        }
        if i.rate > 0 {
            tech.push(format!("{} Hz", i.rate));
        }
        match i.channels {
            1 => tech.push("mono".into()),
            2 => tech.push("stereo".into()),
            n if n > 2 => tech.push(format!("{n} channels")),
            _ => {}
        }
        rows.push(("Format".into(), tech.join(", ")));
    }
    if let Ok(m) = std::fs::metadata(path) {
        rows.push(("Size".into(), format!("{:.1} MB", m.len() as f64 / 1_048_576.0)));
    }
    if let Some(n) = path.file_name() {
        rows.push(("File".into(), n.to_string_lossy().to_string()));
    }
    if let Some(d) = path.parent() {
        rows.push(("Folder".into(), d.to_string_lossy().to_string()));
    }
    Details { rows, cover }
}

/// A stream of interleaved stereo samples.
pub trait Gen: Send {
    fn rate(&self) -> u32;
    /// Appends the next block to `out`; false at the end.
    fn fill(&mut self, out: &mut Vec<f32>) -> bool;
    /// Jumps to `secs`; returns where it really landed.
    fn seek(&mut self, secs: f64) -> f64;
}

// ---------------------------------------------------------------- symphonia

fn tags_title(rev: &MetadataRevision) -> Option<String> {
    let (mut artist, mut title) = (None, None);
    for t in rev.tags() {
        let v = t
            .value
            .to_string()
            .trim_matches(|c: char| c.is_whitespace() || c == '\0')
            .to_string();
        if v.is_empty() {
            continue;
        }
        match t.std_key {
            Some(StandardTagKey::Artist) if artist.is_none() => artist = Some(v),
            Some(StandardTagKey::TrackTitle) if title.is_none() => title = Some(v),
            _ => {}
        }
    }
    match (artist, title) {
        (Some(a), Some(t)) => Some(format!("{a} - {t}")),
        (None, Some(t)) => Some(t),
        _ => None,
    }
}

fn open_format(path: &Path) -> Result<(Box<dyn FormatReader>, Option<String>), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = ext_of(path) {
        hint.with_extension(&e);
    }
    let probe = symphonia::default::get_probe();
    let (fo, mo) = (FormatOptions::default(), MetadataOptions::default());
    let mut probed = match probe.format(&hint, mss, &fo, &mo) {
        Ok(p) => p,
        Err(e) => {
            // A tag the reader cannot handle (compressed ID3v2 frames, for one)
            // must not cost the music: try again from behind the tag.
            let sound = sound_after_id3(path).ok_or(e.to_string())?;
            let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(sound)), Default::default());
            probe.format(&hint, mss, &fo, &mo).map_err(|e| e.to_string())?
        }
    };
    let mut title = probed.format.metadata().current().and_then(tags_title);
    if title.is_none() {
        title = probed.metadata.get().and_then(|m| m.current().and_then(tags_title));
    }
    Ok((probed.format, title))
}

/// The bytes of a file behind its ID3v2 tag; None when it has no such tag.
fn sound_after_id3(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    let h = bytes.get(..10)?;
    if &h[..3] != b"ID3" || h[6..10].iter().any(|b| b & 0x80 != 0) {
        return None;
    }
    let size = h[6..10].iter().fold(0usize, |n, &b| (n << 7) | b as usize);
    let footer = if h[5] & 0x10 != 0 { 10 } else { 0 };
    bytes.get(10 + size + footer..).map(<[u8]>::to_vec)
}

fn file_info(path: &Path, format: &dyn FormatReader, title: Option<String>) -> Result<(u32, TrackInfo), String> {
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("no audio track")?;
    let p = &track.codec_params;
    let rate = p.sample_rate.unwrap_or(44100);
    let duration = match (p.n_frames, p.time_base) {
        (Some(n), Some(tb)) => {
            let t = tb.calc_time(n);
            Some(t.seconds as f64 + t.frac)
        }
        (Some(n), None) => Some(n as f64 / rate as f64),
        _ => None,
    };
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut kbps = match duration {
        Some(d) if d > 0.5 => (size as f64 * 8.0 / d / 1000.0).round() as u32,
        _ => 0,
    };
    // tags make the file a bit bigger than the sound alone: show the usual round number
    for std in [32u32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320] {
        if kbps >= std && kbps <= std + std / 40 + 1 {
            kbps = std;
        }
    }
    let channels = p.channels.map_or(2, |c| c.count() as u32);
    Ok((
        track.id,
        TrackInfo {
            duration,
            rate,
            channels,
            kbps,
            title,
        },
    ))
}

/// Title and length without starting playback (for the playlist).
pub fn probe(path: &Path) -> Option<TrackInfo> {
    if is_midi(path) {
        return midi::duration(path).map(|d| TrackInfo {
            duration: Some(d),
            ..Default::default()
        });
    }
    let (format, title) = open_format(path).ok()?;
    file_info(path, format.as_ref(), title).ok().map(|(_, i)| i)
}

pub(crate) struct SymGen {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    rate: u32,
    tb: Option<TimeBase>,
    sbuf: Option<SampleBuffer<f32>>,
    sbuf_frames: usize,
    pending: Vec<f32>,
}

impl SymGen {
    fn open(path: &Path) -> Result<(SymGen, TrackInfo), String> {
        let (format, title) = open_format(path)?;
        let (track_id, mut info) = file_info(path, format.as_ref(), title)?;
        let params = format
            .tracks()
            .iter()
            .find(|t| t.id == track_id)
            .unwrap()
            .codec_params
            .clone();
        let decoder = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|e| e.to_string())?;
        let mut g = SymGen {
            format,
            decoder,
            track_id,
            rate: info.rate,
            tb: params.time_base,
            sbuf: None,
            sbuf_frames: 0,
            pending: Vec::new(),
        };
        // The first block tells the real sample rate and channel count.
        let mut first = Vec::new();
        let mut channels = info.channels;
        if !g.decode_next(&mut first, Some(&mut channels)) {
            return Err("cannot decode this file".into());
        }
        g.pending = first;
        info.rate = g.rate;
        info.channels = channels;
        Ok((g, info))
    }

    /// A stream that cannot be rewound (internet radio); `ext` says what the
    /// server called it.  Also returns the number of channels.
    pub(crate) fn from_stream(mss: MediaSourceStream, ext: &str) -> Result<(SymGen, u32), String> {
        let mut hint = Hint::new();
        if !ext.is_empty() {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
            .map_err(|e| e.to_string())?
            .format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or("no audio track")?;
        let (track_id, params) = (track.id, track.codec_params.clone());
        let decoder = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|e| e.to_string())?;
        let mut g = SymGen {
            format,
            decoder,
            track_id,
            rate: params.sample_rate.unwrap_or(44100),
            tb: params.time_base,
            sbuf: None,
            sbuf_frames: 0,
            pending: Vec::new(),
        };
        let mut first = Vec::new();
        let mut channels = 2;
        if !g.decode_next(&mut first, Some(&mut channels)) {
            return Err("cannot decode this stream".into());
        }
        g.pending = first;
        Ok((g, channels))
    }

    fn decode_next(&mut self, out: &mut Vec<f32>, mut first: Option<&mut u32>) -> bool {
        let mut errors = 0;
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => return false,
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            let buf = match self.decoder.decode(&packet) {
                Ok(b) => b,
                Err(SymError::DecodeError(_)) | Err(SymError::IoError(_)) => {
                    errors += 1;
                    if errors > 200 {
                        return false;
                    }
                    continue;
                }
                Err(_) => return false,
            };
            let spec = *buf.spec();
            let ch = spec.channels.count();
            if buf.frames() == 0 || ch == 0 {
                continue;
            }
            if let Some(c) = first.as_deref_mut() {
                *c = ch as u32;
                self.rate = spec.rate;
            }
            if self.sbuf.is_none() || self.sbuf_frames != buf.capacity() {
                self.sbuf_frames = buf.capacity();
                self.sbuf = Some(SampleBuffer::<f32>::new(buf.capacity() as u64, spec));
            }
            let sb = self.sbuf.as_mut().unwrap();
            sb.copy_interleaved_ref(buf);
            let s = sb.samples();
            match ch {
                1 => out.extend(s.iter().flat_map(|&v| [v, v])),
                2 => out.extend_from_slice(s),
                _ => out.extend(s.chunks_exact(ch).flat_map(|f| [f[0], f[1]])),
            }
            return true;
        }
    }
}

impl Gen for SymGen {
    fn rate(&self) -> u32 {
        self.rate
    }
    fn fill(&mut self, out: &mut Vec<f32>) -> bool {
        if !self.pending.is_empty() {
            out.append(&mut self.pending);
            return true;
        }
        self.decode_next(out, None)
    }
    fn seek(&mut self, secs: f64) -> f64 {
        self.pending.clear();
        let to = SeekTo::Time {
            time: Time::from(secs.max(0.0)),
            track_id: Some(self.track_id),
        };
        match self.format.seek(SeekMode::Accurate, to) {
            Ok(s) => {
                self.decoder.reset();
                match self.tb {
                    Some(tb) => {
                        let t = tb.calc_time(s.actual_ts);
                        t.seconds as f64 + t.frac
                    }
                    None => s.actual_ts as f64 / self.rate as f64,
                }
            }
            Err(_) => secs,
        }
    }
}

// ---------------------------------------------------------------- equalizer

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: [f32; 2],
    z2: [f32; 2],
}

impl Biquad {
    fn peaking(&mut self, freq: f32, db: f32, q: f32, rate: f32) {
        let a = 10f32.powf(db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / rate;
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        self.b0 = (1.0 + alpha * a) / a0;
        self.b1 = -2.0 * w0.cos() / a0;
        self.b2 = (1.0 - alpha * a) / a0;
        self.a1 = self.b1;
        self.a2 = (1.0 - alpha / a) / a0;
    }
    #[inline]
    fn run(&mut self, x: f32, ch: usize) -> f32 {
        let y = self.b0 * x + self.z1[ch];
        self.z1[ch] = self.b1 * x - self.a1 * y + self.z2[ch];
        self.z2[ch] = self.b2 * x - self.a2 * y;
        y
    }
}

// ------------------------------------------------------------------- source

struct TrackSource {
    gen: Box<dyn Gen>,
    rate: u32,
    buf: Vec<f32>,
    idx: usize,
    frames: u64,
    shared: Arc<Shared>,
    ctl: Arc<TrackCtl>,
    eq_ver: u32,
    eq_on: bool,
    preamp: f32,
    filters: [Biquad; 10],
    active: [bool; 10],
    gain: [f32; 2],
}

impl TrackSource {
    fn refresh(&mut self) {
        let v = f32::from_bits(self.shared.volume.load(Relaxed)).clamp(0.0, 1.0);
        let b = f32::from_bits(self.shared.balance.load(Relaxed)).clamp(-1.0, 1.0);
        let v = v.powf(1.6);
        self.gain = [v * (1.0 - b).min(1.0), v * (1.0 + b).min(1.0)];

        let ver = self.shared.eq_ver.load(Relaxed);
        if ver != self.eq_ver {
            self.eq_ver = ver;
            let p = *self.shared.eq.lock().unwrap();
            self.eq_on = p.on;
            self.preamp = 10f32.powf(p.preamp / 20.0);
            let nyquist = self.rate as f32 * 0.47;
            for i in 0..10 {
                // coefficients change, filter memory stays: a moving slider does not click
                self.active[i] = BANDS[i] < nyquist && p.gains[i].abs() >= 0.05;
                if self.active[i] {
                    self.filters[i].peaking(BANDS[i], p.gains[i], 1.1, self.rate as f32);
                } else {
                    self.filters[i] = Biquad::default();
                }
            }
        }
    }

    fn process(&mut self) {
        if self.eq_on {
            let pre = self.preamp;
            for (i, s) in self.buf.iter_mut().enumerate() {
                let ch = i & 1;
                let mut v = *s * pre;
                for (f, on) in self.filters.iter_mut().zip(self.active) {
                    if on {
                        v = f.run(v, ch);
                    }
                }
                *s = v;
            }
        }
        // soft ceiling so boosted bands do not crackle
        for s in self.buf.iter_mut() {
            let a = s.abs();
            if a > 0.9 {
                *s = s.signum() * (0.9 + 0.1 * ((a - 0.9) / 0.1).tanh());
            }
        }
        if self.ctl.quiet.load(Relaxed) {
            return;
        }
        let mut vis = self.shared.vis.lock().unwrap();
        for f in self.buf.as_chunks::<2>().0 {
            let p = vis.pos;
            vis.buf[p] = (f[0] + f[1]) * 0.5;
            vis.pos = (p + 1) % VIS_LEN;
        }
    }
}

impl Iterator for TrackSource {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.idx >= self.buf.len() {
            if let Some(t) = self.ctl.seek.lock().unwrap().take() {
                let at = self.gen.seek(t);
                self.frames = (at * self.rate as f64) as u64;
            }
            self.buf.clear();
            self.idx = 0;
            if !self.gen.fill(&mut self.buf) || self.buf.len() < 2 {
                self.ctl.finished.store(true, Relaxed);
                return None;
            }
            self.buf.truncate(self.buf.len() & !1);
            self.refresh();
            self.process();
            if !self.ctl.quiet.load(Relaxed) {
                self.ctl.pos_ms.store(self.frames * 1000 / self.rate as u64, Relaxed);
            }
        }
        let ch = self.idx & 1;
        let s = self.buf[self.idx] * self.gain[ch];
        self.idx += 1;
        self.frames += ch as u64;
        Some(s)
    }
}

impl rodio::Source for TrackSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

// ------------------------------------------------------------------- engine

pub struct Engine {
    _stream: Option<rodio::OutputStream>,
    handle: Option<rodio::OutputStreamHandle>,
    sink: Option<rodio::Sink>,
    pub shared: Arc<Shared>,
    ctl: Option<Arc<TrackCtl>>,
    pub rate: u32,
    /// set while an internet stream plays
    pub net: Option<Arc<net::NetStatus>>,
    /// crossfade: the track on its way out, and the one on its way in
    fading: Option<(rodio::Sink, std::time::Instant, f32)>,
    fade_in: Option<(std::time::Instant, f32)>,
}

impl Engine {
    fn open_output() -> (Option<rodio::OutputStream>, Option<rodio::OutputStreamHandle>) {
        match rodio::OutputStream::try_default() {
            Ok((s, h)) => (Some(s), Some(h)),
            Err(_) => (None, None),
        }
    }

    /// Connects again to whatever is the default sound device now.  Needed
    /// when the device that was playing went away (headphones unplugged,
    /// Bluetooth off, a monitor with speakers asleep): its stream is dead.
    pub fn reopen_output(&mut self) -> bool {
        self.stop();
        self.handle = None;
        self._stream = None;
        (self._stream, self.handle) = Engine::open_output();
        self.handle.is_some()
    }

    pub fn new() -> Engine {
        let (stream, handle) = Engine::open_output();
        Engine {
            _stream: stream,
            handle,
            sink: None,
            shared: Arc::new(Shared {
                volume: AtomicU32::new(0.8f32.to_bits()),
                balance: AtomicU32::new(0f32.to_bits()),
                eq: Mutex::new(EqParams::default()),
                eq_ver: AtomicU32::new(1),
                vis: Mutex::new(Vis {
                    buf: vec![0.0; VIS_LEN],
                    pos: 0,
                }),
            }),
            ctl: None,
            rate: 44100,
            net: None,
            fading: None,
            fade_in: None,
        }
    }

    pub fn set_volume(&self, v: f32) {
        self.shared.volume.store(v.to_bits(), Relaxed);
    }
    pub fn set_balance(&self, b: f32) {
        self.shared.balance.store(b.to_bits(), Relaxed);
    }
    pub fn set_eq(&self, p: EqParams) {
        *self.shared.eq.lock().unwrap() = p;
        self.shared.eq_ver.fetch_add(1, Relaxed);
    }

    /// Loads `path` and starts playing it.
    /// Starts a track.  With `fade` seconds above zero the track that plays
    /// now fades out under it instead of being cut.
    pub fn start(&mut self, path: &Path, fade: f32) -> Result<TrackInfo, String> {
        let old = if fade > 0.0 {
            self.sink.take().zip(self.ctl.take())
        } else {
            None
        };
        self.stop();
        if let Some((sink, ctl)) = old {
            ctl.quiet.store(true, Relaxed);
            let now = std::time::Instant::now();
            self.fading = Some((sink, now, fade));
            self.fade_in = Some((now, fade));
        }
        let handle = self.handle.as_ref().ok_or("no audio output device")?;
        let (gen, info): (Box<dyn Gen>, TrackInfo) = if net::is_url(path) {
            // the connection is made on its own thread; the sound follows when it is there
            let (g, status) = net::NetGen::open(&path.to_string_lossy());
            self.net = Some(status);
            let info = TrackInfo {
                rate: net::OUT_RATE,
                channels: 2,
                ..Default::default()
            };
            (Box::new(g), info)
        } else if is_midi(path) {
            let (g, i) = midi::MidiGen::open(path)?;
            (Box::new(g), i)
        } else {
            let (g, i) = SymGen::open(path)?;
            (Box::new(g), i)
        };
        let ctl = Arc::new(TrackCtl {
            pos_ms: AtomicU64::new(0),
            finished: AtomicBool::new(false),
            seek: Mutex::new(None),
            quiet: AtomicBool::new(false),
        });
        let rate = gen.rate().max(1);
        let src = TrackSource {
            gen,
            rate,
            buf: Vec::new(),
            idx: 0,
            frames: 0,
            shared: self.shared.clone(),
            ctl: ctl.clone(),
            eq_ver: 0,
            eq_on: false,
            preamp: 1.0,
            filters: [Biquad::default(); 10],
            active: [false; 10],
            gain: [0.0; 2],
        };
        let sink = rodio::Sink::try_new(handle).map_err(|e| e.to_string())?;
        if self.fade_in.is_some() {
            sink.set_volume(0.0);
        }
        sink.append(src);
        self.sink = Some(sink);
        self.ctl = Some(ctl);
        self.rate = rate;
        Ok(info)
    }

    /// Moves a crossfade along; called from the window thread's tick.
    pub fn tick_fade(&mut self) {
        if let Some((sink, t0, d)) = &self.fading {
            let k = t0.elapsed().as_secs_f32() / d.max(0.1);
            if k >= 1.0 {
                self.fading = None;
            } else {
                sink.set_volume((1.0 - k).sqrt());
            }
        }
        if let Some((t0, d)) = self.fade_in {
            let k = (t0.elapsed().as_secs_f32() / d.max(0.1)).min(1.0);
            if let Some(s) = &self.sink {
                s.set_volume(k.sqrt());
            }
            if k >= 1.0 {
                self.fade_in = None;
            }
        }
    }
    pub fn pause(&self) {
        for s in self.sink.iter().chain(self.fading.iter().map(|f| &f.0)) {
            s.pause();
        }
    }
    pub fn resume(&self) {
        for s in self.sink.iter().chain(self.fading.iter().map(|f| &f.0)) {
            s.play();
        }
    }
    pub fn stop(&mut self) {
        self.fading = None;
        self.fade_in = None;
        self.sink = None;
        self.ctl = None;
        self.net = None;
        let mut vis = self.shared.vis.lock().unwrap();
        vis.buf.fill(0.0);
    }
    pub fn seek(&self, secs: f64) {
        if let Some(c) = &self.ctl {
            *c.seek.lock().unwrap() = Some(secs);
            c.pos_ms.store((secs * 1000.0) as u64, Relaxed);
        }
    }
    pub fn position(&self) -> f64 {
        self.ctl
            .as_ref()
            .map_or(0.0, |c| c.pos_ms.load(Relaxed) as f64 / 1000.0)
    }
    pub fn finished(&self) -> bool {
        self.ctl.as_ref().is_some_and(|c| c.finished.load(Relaxed))
    }
}

/// Decodes a whole file without playing it: (seconds decoded, seconds the
/// file claims to have).  For `--check`.
pub fn check(path: &Path) -> Result<(f64, Option<f64>), String> {
    let run = || -> Result<(f64, Option<f64>), String> {
        let (mut gen, info): (Box<dyn Gen>, TrackInfo) = if is_midi(path) {
            let (g, i) = midi::MidiGen::open(path)?;
            (Box::new(g), i)
        } else {
            let (g, i) = SymGen::open(path)?;
            (Box::new(g), i)
        };
        let rate = gen.rate().max(1);
        let mut buf = Vec::new();
        let mut frames = 0u64;
        while gen.fill(&mut buf) && buf.len() >= 2 {
            frames += buf.len() as u64 / 2;
            buf.clear();
        }
        Ok((frames as f64 / rate as f64, info.duration))
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|_| Err("PANIC in decoder".into()))
}

// ----------------------------------------------------------------- spectrum

/// In-place radix-2 FFT; `re.len()` must be a power of two.
pub fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = ncr;
            }
        }
        len <<= 1;
    }
}

/// The newest samples (mono mix), oldest first, for the oscilloscope.
pub fn waveform(shared: &Shared, out: &mut [f32]) {
    let vis = shared.vis.lock().unwrap();
    let n = out.len().min(VIS_LEN);
    for (i, o) in out.iter_mut().take(n).enumerate() {
        *o = vis.buf[(vis.pos + VIS_LEN - n + i) % VIS_LEN];
    }
}

/// Levels 0..1 for `out.len()` bars, from the newest samples.
pub fn spectrum(shared: &Shared, rate: u32, out: &mut [f32]) {
    const N: usize = 2048;
    let mut re = [0f32; N];
    let mut im = [0f32; N];
    {
        let vis = shared.vis.lock().unwrap();
        for (i, r) in re.iter_mut().enumerate() {
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos();
            *r = vis.buf[(vis.pos + VIS_LEN - N + i) % VIS_LEN] * w;
        }
    }
    fft(&mut re, &mut im);
    let bars = out.len();
    let (lo, hi) = (50.0f32, 16000.0f32.min(rate as f32 * 0.48));
    let hz = rate as f32 / N as f32;
    for (b, o) in out.iter_mut().enumerate() {
        let f0 = lo * (hi / lo).powf(b as f32 / bars as f32);
        let f1 = lo * (hi / lo).powf((b + 1) as f32 / bars as f32);
        let k0 = ((f0 / hz) as usize).clamp(1, N / 2 - 1);
        let k1 = ((f1 / hz).ceil() as usize).clamp(k0 + 1, N / 2);
        let mut m = 0f32;
        for k in k0..k1 {
            m = m.max((re[k] * re[k] + im[k] * im[k]).sqrt());
        }
        // a little tilt so the high bars are not always tiny
        let db = 20.0 * (m / (N as f32 / 4.0) + 1e-9).log10() + 3.0 * (b as f32 / bars as f32) * 4.0;
        *o = ((db + 54.0) / 54.0).clamp(0.0, 1.0);
    }
}
