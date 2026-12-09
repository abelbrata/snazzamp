//! MIDI files, played by a small built-in synthesizer (no soundfont needed).
use std::path::Path;

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

use crate::audio::{Gen, TrackInfo};

const RATE: u32 = 44100;
const TABLE: usize = 4096;
const MAX_VOICES: usize = 72;

#[derive(Clone, Copy)]
enum Ev {
    On { ch: u8, key: u8, vel: u8 },
    Off { ch: u8, key: u8 },
    Prog { ch: u8, p: u8 },
    Ctl { ch: u8, c: u8, v: u8 },
    Bend { ch: u8, b: f32 },
}

fn riff_unwrap(bytes: &[u8]) -> &[u8] {
    // .rmi: a MIDI file inside a RIFF container
    if bytes.len() > 20 && &bytes[0..4] == b"RIFF" {
        if let Some(i) = bytes.windows(4).position(|w| w == b"MThd") {
            return &bytes[i..];
        }
    }
    bytes
}

/// All events with their time in seconds, sorted.
fn load(path: &Path) -> Result<Vec<(f64, Ev)>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let smf = Smf::parse(riff_unwrap(&bytes)).map_err(|e| e.to_string())?;
    enum Raw {
        Tempo(u32),
        Ev(Ev),
    }
    let mut raw: Vec<(u64, Raw)> = Vec::new();
    for track in &smf.tracks {
        let mut tick = 0u64;
        for e in track {
            tick += e.delta.as_int() as u64;
            match e.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(t)) => raw.push((tick, Raw::Tempo(t.as_int()))),
                TrackEventKind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    let ev = match message {
                        MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => Ev::On {
                            ch,
                            key: key.as_int(),
                            vel: vel.as_int(),
                        },
                        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                            Ev::Off { ch, key: key.as_int() }
                        }
                        MidiMessage::ProgramChange { program } => Ev::Prog {
                            ch,
                            p: program.as_int(),
                        },
                        MidiMessage::Controller { controller, value } => Ev::Ctl {
                            ch,
                            c: controller.as_int(),
                            v: value.as_int(),
                        },
                        MidiMessage::PitchBend { bend } => Ev::Bend {
                            ch,
                            b: (bend.0.as_int() as f32 - 8192.0) / 8192.0,
                        },
                        _ => continue,
                    };
                    raw.push((tick, Raw::Ev(ev)));
                }
                _ => {}
            }
        }
    }
    raw.sort_by_key(|r| r.0); // stable: keeps the order inside a tick
    let mut out = Vec::with_capacity(raw.len());
    let (mut time, mut last, mut tempo) = (0f64, 0u64, 500_000f64);
    for (tick, r) in raw {
        let dt = (tick - last) as f64;
        time += match smf.header.timing {
            Timing::Metrical(tpb) => dt * tempo / tpb.as_int().max(1) as f64 / 1e6,
            Timing::Timecode(fps, sub) => dt / (fps.as_f32() as f64 * sub.max(1) as f64),
        };
        last = tick;
        match r {
            Raw::Tempo(t) => tempo = t as f64,
            Raw::Ev(e) => out.push((time, e)),
        }
    }
    if out.is_empty() {
        return Err("empty MIDI file".into());
    }
    Ok(out)
}

pub fn duration(path: &Path) -> Option<f64> {
    load(path).ok().map(|e| e.last().unwrap().0 + 1.5)
}

/// Harmonic amplitudes and envelope of an instrument family.
#[derive(Clone, Copy)]
struct Timbre {
    harm: [f32; 6],
    attack: f32,
    /// how fast the note falls to `sustain` (1/s)
    decay: f32,
    sustain: f32,
    release: f32,
}

fn timbre(program: u8) -> Timbre {
    let t = |harm, attack, decay, sustain, release| Timbre {
        harm,
        attack,
        decay,
        sustain,
        release,
    };
    match program {
        0..=7 => t([1.0, 0.45, 0.22, 0.10, 0.05, 0.02], 0.003, 2.2, 0.0, 0.20), // pianos
        8..=15 => t([1.0, 0.0, 0.35, 0.0, 0.12, 0.0], 0.002, 3.5, 0.0, 0.30),   // bells, mallets
        16..=23 => t([1.0, 0.6, 0.4, 0.0, 0.2, 0.0], 0.010, 0.0, 1.0, 0.08),    // organs
        24..=31 => t([1.0, 0.5, 0.33, 0.25, 0.15, 0.08], 0.002, 3.0, 0.0, 0.15), // guitars
        32..=39 => t([1.0, 0.55, 0.20, 0.10, 0.0, 0.0], 0.003, 2.0, 0.15, 0.10), // basses
        40..=55 => t([1.0, 0.5, 0.33, 0.25, 0.2, 0.16], 0.070, 1.0, 0.8, 0.25), // strings, choirs
        56..=63 => t([1.0, 0.6, 0.45, 0.3, 0.2, 0.1], 0.030, 2.0, 0.75, 0.12),  // brass
        64..=71 => t([1.0, 0.1, 0.5, 0.05, 0.25, 0.0], 0.025, 2.0, 0.8, 0.10),  // reeds
        72..=79 => t([1.0, 0.25, 0.08, 0.0, 0.0, 0.0], 0.040, 1.0, 0.9, 0.12),  // flutes
        80..=87 => t([1.0, 0.0, 0.33, 0.0, 0.2, 0.0], 0.005, 1.0, 0.8, 0.10),   // synth leads
        88..=95 => t([1.0, 0.4, 0.25, 0.1, 0.05, 0.0], 0.150, 0.6, 0.85, 0.50), // pads
        _ => t([1.0, 0.3, 0.15, 0.05, 0.0, 0.0], 0.004, 3.0, 0.05, 0.15),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Drum {
    Kick,
    Snare,
    Hat(f32),
    Tom(f32),
    Other,
}

#[derive(Clone, Copy)]
struct Voice {
    ch: u8,
    key: u8,
    freq: f32,
    phase: f32,
    amp: f32,
    age: u32,
    fall: f32,
    rel: f32,
    released: bool,
    tim: Timbre,
    drum: Option<Drum>,
    last_noise: f32,
}

#[derive(Clone, Copy)]
struct Chan {
    program: u8,
    volume: f32,
    expr: f32,
    pan: f32,
    bend: f32,
}

impl Default for Chan {
    fn default() -> Self {
        Chan {
            program: 0,
            volume: 100.0 / 127.0,
            expr: 1.0,
            pan: 0.5,
            bend: 0.0,
        }
    }
}

pub struct MidiGen {
    events: Vec<(f64, Ev)>,
    next: usize,
    frame: u64,
    end: f64,
    voices: Vec<Voice>,
    chans: [Chan; 16],
    sine: Vec<f32>,
    seed: u32,
}

impl MidiGen {
    pub fn open(path: &Path) -> Result<(MidiGen, TrackInfo), String> {
        let events = load(path)?;
        let end = events.last().unwrap().0 + 1.5;
        let sine = (0..TABLE)
            .map(|i| (i as f32 / TABLE as f32 * std::f32::consts::TAU).sin())
            .collect();
        let gen = MidiGen {
            events,
            next: 0,
            frame: 0,
            end,
            voices: Vec::new(),
            chans: [Chan::default(); 16],
            sine,
            seed: 0x1234_5678,
        };
        let info = TrackInfo {
            duration: Some(end),
            rate: RATE,
            channels: 2,
            kbps: 0,
            title: None,
        };
        Ok((gen, info))
    }

    fn apply(&mut self, ev: Ev, notes: bool) {
        match ev {
            Ev::On { ch, key, vel } if notes => {
                if self.voices.len() >= MAX_VOICES {
                    self.voices.remove(0);
                }
                let c = self.chans[ch as usize & 15];
                let drum = (ch == 9).then_some(match key {
                    35 | 36 => Drum::Kick,
                    37..=40 => Drum::Snare,
                    42 | 44 => Drum::Hat(70.0),
                    46 => Drum::Hat(9.0),
                    49 | 51 | 52 | 53 | 55 | 57 | 59 => Drum::Hat(3.5),
                    41 | 43 | 45 | 47 | 48 | 50 => Drum::Tom(70.0 + (key as f32 - 41.0) * 14.0),
                    _ => Drum::Other,
                });
                self.voices.push(Voice {
                    ch,
                    key,
                    freq: 440.0 * 2f32.powf((key as f32 - 69.0) / 12.0),
                    phase: 0.0,
                    amp: (vel as f32 / 127.0).powf(1.4),
                    age: 0,
                    fall: 1.0,
                    rel: 1.0,
                    released: false,
                    tim: timbre(c.program),
                    drum,
                    last_noise: 0.0,
                });
            }
            Ev::Off { ch, key } => {
                for v in self.voices.iter_mut() {
                    if v.ch == ch && v.key == key && !v.released && v.drum.is_none() {
                        v.released = true;
                        break;
                    }
                }
            }
            Ev::Prog { ch, p } => self.chans[ch as usize & 15].program = p,
            Ev::Ctl { ch, c, v } => {
                let chan = &mut self.chans[ch as usize & 15];
                match c {
                    7 => chan.volume = v as f32 / 127.0,
                    10 => chan.pan = v as f32 / 127.0,
                    11 => chan.expr = v as f32 / 127.0,
                    120 | 123 => {
                        for vo in self.voices.iter_mut().filter(|vo| vo.ch == ch) {
                            vo.released = true;
                        }
                    }
                    _ => {}
                }
            }
            Ev::Bend { ch, b } => self.chans[ch as usize & 15].bend = b,
            _ => {}
        }
    }

    /// Adds `n` frames of all voices to `out` (interleaved stereo).
    fn render(&mut self, out: &mut [f32], n: usize) {
        let dt = 1.0 / RATE as f32;
        let nyq = RATE as f32 * 0.45;
        let sine = &self.sine;
        let mut seed = self.seed;
        let mut noise = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f32 / u32::MAX as f32) * 2.0 - 1.0
        };
        for v in self.voices.iter_mut() {
            let c = self.chans[v.ch as usize & 15];
            let level = v.amp * c.volume * c.expr * 0.20;
            let (gl, gr) = if v.drum.is_some() {
                (level, level)
            } else {
                (level * (1.0 - c.pan) * 2.0, level * c.pan * 2.0)
            };
            match v.drum {
                Some(d) => {
                    for i in 0..n {
                        let t = v.age as f32 * dt;
                        let s = match d {
                            Drum::Kick => {
                                v.phase = (v.phase + (45.0 + 120.0 * (-t * 30.0).exp()) * dt).fract();
                                sine[(v.phase * TABLE as f32) as usize % TABLE] * (-t * 13.0).exp() * 2.2
                            }
                            Drum::Snare => {
                                v.phase = (v.phase + 190.0 * dt).fract();
                                noise() * (-t * 22.0).exp() * 0.9
                                    + sine[(v.phase * TABLE as f32) as usize % TABLE] * (-t * 30.0).exp() * 0.6
                            }
                            Drum::Hat(rate) => {
                                let x = noise();
                                let hp = x - v.last_noise;
                                v.last_noise = x;
                                hp * (-t * rate).exp() * 0.35
                            }
                            Drum::Tom(base) => {
                                v.phase = (v.phase + base * (1.0 + 0.6 * (-t * 20.0).exp()) * dt).fract();
                                sine[(v.phase * TABLE as f32) as usize % TABLE] * (-t * 9.0).exp() * 1.4
                            }
                            Drum::Other => noise() * (-t * 40.0).exp() * 0.4,
                        };
                        out[i * 2] += s * gl;
                        out[i * 2 + 1] += s * gr;
                        v.age += 1;
                    }
                    if v.age as f32 * dt > 1.6 {
                        v.rel = 0.0;
                    }
                }
                None => {
                    let freq = v.freq * 2f32.powf(c.bend * 2.0 / 12.0);
                    let step = freq * dt;
                    // only the harmonics below the Nyquist limit, so high notes do not alias
                    let mut harm = [(0f32, 0f32); 6];
                    for (k, a) in v.tim.harm.iter().enumerate() {
                        if freq * (k as f32 + 1.0) < nyq {
                            harm[k] = (k as f32 + 1.0, *a);
                        }
                    }
                    let fall_k = (-v.tim.decay * dt).exp();
                    let rel_k = (-6.9 * dt / v.tim.release.max(0.01)).exp();
                    let attack = (v.tim.attack * RATE as f32).max(1.0);
                    for i in 0..n {
                        let mut s = 0.0;
                        for &(k, a) in harm.iter().filter(|h| h.1 != 0.0) {
                            let ph = (v.phase * k).fract();
                            s += a * sine[(ph * TABLE as f32) as usize % TABLE];
                        }
                        let att = (v.age as f32 / attack).min(1.0);
                        let env = att * (v.tim.sustain + (1.0 - v.tim.sustain) * v.fall) * v.rel;
                        out[i * 2] += s * env * gl;
                        out[i * 2 + 1] += s * env * gr;
                        v.phase = (v.phase + step).fract();
                        v.fall *= fall_k;
                        if v.released {
                            v.rel *= rel_k;
                        }
                        v.age += 1;
                    }
                    if v.tim.sustain < 0.01 && v.fall < 0.002 {
                        v.rel = 0.0;
                    }
                }
            }
        }
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223) | 1;
        self.voices.retain(|v| v.rel > 0.001);
    }
}

impl Gen for MidiGen {
    fn rate(&self) -> u32 {
        RATE
    }

    fn fill(&mut self, out: &mut Vec<f32>) -> bool {
        const STEP: usize = 64;
        let time = self.frame as f64 / RATE as f64;
        if time > self.end || (self.next >= self.events.len() && self.voices.is_empty() && time > self.end - 1.4) {
            return false;
        }
        let start = out.len();
        out.resize(start + STEP * 16 * 2, 0.0);
        for block in 0..16 {
            let now = (self.frame + STEP as u64) as f64 / RATE as f64;
            while self.next < self.events.len() && self.events[self.next].0 <= now {
                let ev = self.events[self.next].1;
                self.apply(ev, true);
                self.next += 1;
            }
            let from = start + block * STEP * 2;
            let mut tmp = [0f32; STEP * 2];
            self.render(&mut tmp, STEP);
            out[from..from + STEP * 2].copy_from_slice(&tmp);
            self.frame += STEP as u64;
        }
        true
    }

    fn seek(&mut self, secs: f64) -> f64 {
        let secs = secs.clamp(0.0, self.end);
        self.voices.clear();
        self.chans = [Chan::default(); 16];
        self.next = 0;
        while self.next < self.events.len() && self.events[self.next].0 < secs {
            let ev = self.events[self.next].1;
            self.apply(ev, false);
            self.next += 1;
        }
        self.frame = (secs * RATE as f64) as u64;
        secs
    }
}
