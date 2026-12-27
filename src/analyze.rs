//! Analyze a song: open (or drop) a music file, mark in and out, and the app finds its key, tempo and chords, shows
//! them on a timeline under the waveform, and says in plain words what makes the progression work: the famous loop it
//! uses, borrowed chords, chords that lead to another (secondary dominants), cadences, colours (sevenths), the bass
//! line and how often the chords change. "Use these chords" makes them the Chords panel's progression, so the Band
//! can play along. It's an estimate from the audio (chroma + beats), to check by ear with Play.

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, StreamTrait};
use rustfft::num_complex::Complex;

use crate::chords::{Chord, Key, Kind, NOTE_NAMES};

/// Analysis rate: enough for chords (up to ~2 kHz) and beats.
pub const RATE: u32 = 11025;

pub struct Song {
    pub name: String,
    pub path: PathBuf,
    /// mono at its own rate, to listen to
    pub full: Arc<Vec<f32>>,
    pub full_rate: u32,
    /// mono at RATE, to analyze and draw
    pub low: Vec<f32>,
    pub peaks: Vec<f32>,
}

impl Song {
    pub fn secs(&self) -> f32 { self.low.len() as f32 / RATE as f32 }
}

/// Reads a music file (MP3, M4A/AAC, WAV, AIFF, FLAC, OGG) as one channel.
pub fn load(path: &Path) -> Result<Song, String> {
    let (mono, rate) = mono(path)?;
    if mono.len() < rate as usize { return Err("The file is too short".into()); }
    let low = resample(&mono, rate, RATE);
    let peaks = peaks(&low, 1200);
    Ok(Song { name: path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), path: path.to_path_buf(), full: Arc::new(mono), full_rate: rate, low, peaks })
}
/// The sound in a file, as one channel, at its own rate.
pub fn mono(path: &Path) -> Result<(Vec<f32>, u32), String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
    use symphonia::core::errors::Error;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    let file = std::fs::File::open(path).map_err(|e| format!("Can't open it: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) { hint.with_extension(e); }
    let probed = symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|_| "This kind of file can't be read (try MP3, M4A, WAV, AIFF, FLAC or OGG)".to_string())?;
    let mut format = probed.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or("No sound in this file")?;
    let id = track.id;
    let rate = track.codec_params.sample_rate.unwrap_or(44100);
    let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| "This file's sound format isn't supported".to_string())?;
    let mut mono: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() { Ok(p) => p, Err(_) => break };
        if packet.track_id() != id { continue; }
        match dec.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                let ch = spec.channels.count().max(1);
                let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                sb.copy_interleaved_ref(buf);
                for f in sb.samples().chunks(ch) { mono.push(f.iter().sum::<f32>() / ch as f32); }
            }
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        }
        if mono.len() > rate as usize * 60 * 20 { break; }   // 20 minutes is plenty
    }
    if mono.is_empty() { return Err("No sound in this file".into()); }
    Ok((mono, rate))
}

/// Down to `to` Hz: a box filter as wide as the step, then linear steps.
fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to { return x.to_vec(); }
    let step = from as f64 / to as f64;
    let w = step.ceil().max(1.0) as usize;
    let mut csum = vec![0f64; x.len() + 1];
    for (i, v) in x.iter().enumerate() { csum[i + 1] = csum[i] + *v as f64; }
    let n = (x.len() as f64 / step) as usize;
    (0..n).map(|i| {
        let c = (i as f64 * step) as usize;
        let a = c.saturating_sub(w / 2);
        let b = (c + w - w / 2).min(x.len());
        ((csum[b] - csum[a]) / (b - a).max(1) as f64) as f32
    }).collect()
}

fn peaks(x: &[f32], n: usize) -> Vec<f32> {
    let per = (x.len() / n).max(1);
    let mut v: Vec<f32> = x.chunks(per).map(|c| c.iter().fold(0f32, |m, s| m.max(s.abs()))).collect();
    let top = v.iter().cloned().fold(1e-6, f32::max);
    v.iter_mut().for_each(|p| *p /= top);
    v
}

// ---------------------------------------------------------------- the analysis

#[derive(Clone, Debug)]
pub struct Seg {
    pub start: f32,
    pub end: f32,
    pub chord: Option<Chord>,
    pub beats: u32,
}

#[derive(Clone, Debug)]
pub struct Analysis {
    pub key: Key,
    pub bpm: f32,
    pub segs: Vec<Seg>,
    /// the loop the song keeps coming back to (indexes into segs' chords), if any
    pub loop_chords: Vec<(Chord, u32)>,
    pub repeats: usize,
    pub report: Vec<(String, String)>,
}

const SHAPES: &[(&[u8], f32)] = &[
    (&[0, 4, 7], 0.0), (&[0, 3, 7], 0.0), (&[0, 4, 7, 10], 0.07), (&[0, 4, 7, 11], 0.08), (&[0, 3, 7, 10], 0.06),
    (&[0, 3, 6], 0.05), (&[0, 5, 7], 0.05), (&[0, 3, 6, 10], 0.06),
];

/// 12 pitch-class energies for each frame, plus a bass chroma, from a short-time spectrum.
struct Chroma { frames: Vec<[f32; 12]>, bass: Vec<[f32; 12]>, hop: usize, energy: Vec<f32> }

fn chroma(x: &[f32]) -> Chroma {
    let n = 4096usize;
    let hop = 1024usize;
    let mut planner = rustfft::FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let win: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
    // each bin's pitch class and weight (60 Hz .. 2 kHz), bass up to 250 Hz
    let mut map: Vec<(usize, usize, f32, bool)> = Vec::new();
    for b in 1..n / 2 {
        let f = b as f32 * RATE as f32 / n as f32;
        if !(55.0..2100.0).contains(&f) { continue; }
        let midi = 69.0 + 12.0 * (f / 440.0).log2();
        let near = midi.round();
        let off = (midi - near).abs();
        if off > 0.4 { continue; }
        let w = (-(off * off) / (2.0 * 0.15 * 0.15)).exp();
        map.push((b, near as usize, w, f < 250.0));
    }
    let mut frames = Vec::new();
    let mut bass = Vec::new();
    let mut energy = Vec::new();
    let mut buf = vec![Complex::new(0f32, 0f32); n];
    let mut i = 0;
    while i + n <= x.len() {
        for k in 0..n { buf[k] = Complex::new(x[i + k] * win[k], 0.0); }
        fft.process(&mut buf);
        // energy per semitone, then the overtones taken away (a note's 3rd harmonic is 19 semitones up, its 5th 28):
        // otherwise E's overtone B turns C into Cmaj7
        let mut semi = [0f32; 128];
        let mut low_semi = [false; 128];
        let mut e = 0f32;
        for &(b, m, w, low) in &map {
            let mag = buf[b].norm();
            semi[m.min(127)] += (1.0 + 20.0 * mag).ln() * w;
            if low { low_semi[m.min(127)] = true; }
            e += mag * mag;
        }
        let mut c = [0f32; 12];
        let mut bc = [0f32; 12];
        for m in 0..128 {
            let mut v = semi[m];
            if m >= 19 { v -= 0.55 * semi[m - 19]; }
            if m >= 28 { v -= 0.35 * semi[m - 28]; }
            let v = v.max(0.0);
            c[m % 12] += v;
            if low_semi[m] { bc[m % 12] += v; }
        }
        frames.push(c);
        bass.push(bc);
        energy.push(e.sqrt());
        i += hop;
    }
    Chroma { frames, bass, hop, energy }
}

/// Onset strength every 256 samples (spectral flux), for the beats.
fn onsets(x: &[f32]) -> (Vec<f32>, usize) {
    let n = 1024usize;
    let hop = 256usize;
    let mut planner = rustfft::FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let win: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
    let mut prev = vec![0f32; n / 2];
    let mut out = Vec::new();
    let mut buf = vec![Complex::new(0f32, 0f32); n];
    let mut i = 0;
    while i + n <= x.len() {
        for k in 0..n { buf[k] = Complex::new(x[i + k] * win[k], 0.0); }
        fft.process(&mut buf);
        let mut flux = 0f32;
        for b in 1..n / 2 {
            let m = (1.0 + 100.0 * buf[b].norm()).ln();
            flux += (m - prev[b]).max(0.0);
            prev[b] = m;
        }
        out.push(flux);
        i += hop;
    }
    // take away the slow trend, keep the peaks
    let w = 16;
    let o: Vec<f32> = (0..out.len()).map(|i| {
        let a = i.saturating_sub(w);
        let b = (i + w).min(out.len());
        let mean = out[a..b].iter().sum::<f32>() / (b - a) as f32;
        (out[i] - mean).max(0.0)
    }).collect();
    (o, hop)
}

/// Tempo (autocorrelation, leaning towards 110 BPM) and beat times (dynamic programming, Ellis 2007), in seconds.
fn beats(o: &[f32], hop: usize) -> (f32, Vec<f32>) {
    let fps = RATE as f32 / hop as f32;
    let (lo, hi) = ((fps * 60.0 / 190.0) as usize, (fps * 60.0 / 55.0) as usize);
    let mut best = (0usize, 0f32);
    for lag in lo..=hi.min(o.len().saturating_sub(1)) {
        let s: f32 = (lag..o.len()).map(|i| o[i] * o[i - lag]).sum::<f32>() / (o.len() - lag) as f32;
        let bpm = 60.0 * fps / lag as f32;
        let wgt = (-0.5 * ((bpm / 110.0).log2() / 0.9).powi(2)).exp();
        if s * wgt > best.1 { best = (lag, s * wgt); }
    }
    let period = best.0.max(1) as f32;
    let bpm = 60.0 * fps / period;
    // dynamic programming
    let n = o.len();
    let mut score = vec![0f32; n];
    let mut back = vec![usize::MAX; n];
    let alpha = 100.0;
    for t in 0..n {
        let (a, b) = ((t as f32 - 2.0 * period).max(0.0) as usize, (t as f32 - period / 2.0).max(0.0) as usize);
        let mut bestp = (usize::MAX, 0f32);
        for p in a..b {
            let d = ((t - p) as f32 / period).ln();
            let s = score[p] - alpha * d * d;
            if bestp.0 == usize::MAX || s > bestp.1 { bestp = (p, s); }
        }
        score[t] = o[t] + if bestp.0 != usize::MAX { bestp.1 } else { 0.0 };
        back[t] = bestp.0;
    }
    let tail = n.saturating_sub(period as usize * 2);
    let mut t = (tail..n).max_by(|&a, &b| score[a].partial_cmp(&score[b]).unwrap()).unwrap_or(0);
    let mut v = vec![];
    while t != usize::MAX && v.len() < 100000 { v.push(t as f32 / fps); t = back[t]; }
    v.reverse();
    (bpm, v)
}

fn norm(v: &mut [f32]) { let s = v.iter().map(|x| x * x).sum::<f32>().sqrt(); if s > 1e-9 { v.iter_mut().for_each(|x| *x /= s); } }

/// The key (major or minor) from the song's notes (Krumhansl–Kessler profiles).
fn find_key(total: &[f32; 12]) -> Key {
    const MAJ: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let corr = |p: &[f32; 12], r: usize| {
        let (mx, my) = (total.iter().sum::<f32>() / 12.0, p.iter().sum::<f32>() / 12.0);
        let (mut sxy, mut sx, mut sy) = (0f32, 0f32, 0f32);
        for i in 0..12 { let (a, b) = (total[(i + r) % 12] - mx, p[i] - my); sxy += a * b; sx += a * a; sy += b * b; }
        sxy / (sx * sy).sqrt().max(1e-9)
    };
    let mut best = (Key { root: 0, mode: 0 }, f32::MIN);
    for r in 0..12 {
        for (m, p) in [(0usize, &MAJ), (1, &MIN)] {
            let c = corr(p, r);
            if c > best.1 { best = (Key { root: r as u8, mode: m }, c); }
        }
    }
    best.0
}

/// A major key and its relative minor share every note: pick the one whose home chord the part leans on (its beats,
/// plus a bonus for starting and ending on it).
fn relative_choice(k: Key, segs: &[Seg]) -> Key {
    let (maj, min) = if k.mode == 0 { (k, Key { root: (k.root + 9) % 12, mode: 1 }) } else { (Key { root: (k.root + 3) % 12, mode: 0 }, k) };
    let weight = |root: u8, minor: bool| -> f32 {
        let is = |c: &Option<Chord>| c.as_ref().is_some_and(|c| c.root == root && (c.kind() == Kind::Minor) == minor);
        let mut w: f32 = segs.iter().filter(|s| is(&s.chord)).map(|s| s.beats as f32).sum();
        let chorded: Vec<&Seg> = segs.iter().filter(|s| s.chord.is_some()).collect();
        if chorded.first().is_some_and(|s| is(&s.chord)) { w += 4.0; }
        if chorded.last().is_some_and(|s| is(&s.chord)) { w += 6.0; }
        w
    };
    let (wm, wn) = (weight(maj.root, false), weight(min.root, true));
    if wm > wn * 1.1 { maj } else if wn > wm * 1.1 { min } else { k }
}

/// Chords per beat (template match + a bass hint), smoothed (Viterbi), joined into segments.
pub fn analyze(x: &[f32], start_secs: f32) -> Result<Analysis, String> {
    if x.len() < RATE as usize * 4 { return Err("Mark at least 4 seconds".into()); }
    let ch = chroma(x);
    let (o, ohop) = onsets(x);
    let (bpm, mut bt) = beats(&o, ohop);
    let secs = x.len() as f32 / RATE as f32;
    if bt.len() < 4 { bt = (0..(secs * bpm / 60.0) as usize).map(|i| i as f32 * 60.0 / bpm).collect(); }
    if bt.first().is_some_and(|&b| b > 0.3) { bt.insert(0, 0.0); }
    bt.push(secs);
    let fsec = ch.hop as f32 / RATE as f32;
    let loud = ch.energy.iter().cloned().fold(0f32, f32::max);
    // the states: 12 roots x shapes, and "no chord"
    let states: Vec<Option<(u8, usize)>> = std::iter::once(None).chain((0..12u8).flat_map(|r| (0..SHAPES.len()).map(move |s| Some((r, s))))).collect();
    let templates: Vec<[f32; 12]> = states.iter().map(|s| {
        let mut t = [0f32; 12];
        if let Some((r, si)) = s { for (k, &iv) in SHAPES[*si].0.iter().enumerate() { t[((*r + iv) % 12) as usize] = if k == 0 { 1.0 } else { 0.85 }; } }
        norm(&mut t);
        t
    }).collect();
    let mut emis: Vec<Vec<f32>> = Vec::new();
    let mut spans = Vec::new();
    let mut total = [0f32; 12];
    for w in bt.windows(2) {
        let (a, b) = (((w[0] - fsec * 2.0) / fsec).max(0.0) as usize, ((w[1] - fsec * 2.0) / fsec).max(0.0) as usize);
        let (a, b) = (a.min(ch.frames.len().saturating_sub(1)), b.max(a + 1).min(ch.frames.len()));
        let mut c = [0f32; 12];
        let mut bc = [0f32; 12];
        let mut e = 0f32;
        for f in a..b { for k in 0..12 { c[k] += ch.frames[f][k]; bc[k] += ch.bass[f][k]; } e = e.max(ch.energy[f]); }
        for k in 0..12 { total[k] += c[k]; }
        // take away the floor, so a busy mix still points at its chord
        let floor = c.iter().cloned().fold(f32::MAX, f32::min);
        c.iter_mut().for_each(|v| *v -= floor * 0.8);
        norm(&mut c);
        norm(&mut bc);
        let quiet = e < loud * 0.04;
        emis.push(states.iter().zip(&templates).map(|(s, t)| match s {
            None => if quiet { 1.0 } else { 0.35 },
            Some((r, si)) => (0..12).map(|k| c[k] * t[k]).sum::<f32>() - SHAPES[*si].1 + 0.12 * bc[*r as usize],
        }).collect());
        spans.push((w[0], w[1]));
    }
    // Viterbi: staying on a chord is favoured
    let stay = 0.16;
    let ns = states.len();
    let mut score = emis[0].clone();
    let mut back = vec![vec![0usize; ns]; emis.len()];
    for t in 1..emis.len() {
        let (bi, bv) = score.iter().enumerate().fold((0, f32::MIN), |m, (i, &v)| if v > m.1 { (i, v) } else { m });
        let mut next = vec![0f32; ns];
        for s in 0..ns {
            let (from, v) = if score[s] + stay >= bv { (s, score[s] + stay) } else { (bi, bv) };
            next[s] = v + emis[t][s];
            back[t][s] = from;
        }
        score = next;
    }
    let mut s = score.iter().enumerate().fold((0, f32::MIN), |m, (i, &v)| if v > m.1 { (i, v) } else { m }).0;
    let mut path = vec![0usize; emis.len()];
    for t in (0..emis.len()).rev() { path[t] = s; s = back[t][s]; }
    // segments
    let mut segs: Vec<Seg> = Vec::new();
    for (t, &st) in path.iter().enumerate() {
        let chord = states[st].map(|(r, si)| Chord { root: r, tones: SHAPES[si].0.to_vec() });
        match segs.last_mut() {
            Some(l) if l.chord == chord => { l.end = spans[t].1; l.beats += 1; }
            _ => segs.push(Seg { start: spans[t].0, end: spans[t].1, chord, beats: 1 }),
        }
    }
    for sg in &mut segs { sg.start += start_secs; sg.end += start_secs; }
    let key = relative_choice(find_key(&total), &segs);
    let (loop_chords, repeats) = find_loop(&segs, &key);
    let report = explain(&segs, &key, bpm, &loop_chords, repeats);
    Ok(Analysis { key, bpm, segs, loop_chords, repeats, report })
}

/// The chord pattern the song repeats most (2..8 chords), started on the home chord if it's in it.
fn find_loop(segs: &[Seg], key: &Key) -> (Vec<(Chord, u32)>, usize) {
    let seq: Vec<(Chord, u32)> = segs.iter().filter_map(|s| s.chord.clone().map(|c| (c, s.beats))).collect();
    let names: Vec<String> = seq.iter().map(|(c, _)| c.name()).collect();
    let mut best: (usize, usize, usize, usize) = (0, 0, 0, 0); // (coverage, len, start, count)
    for len in 2..=8.min(names.len() / 2) {
        for st in 0..names.len().saturating_sub(len) {
            let pat = &names[st..st + len];
            // a loop that just repeats one chord isn't a loop
            if pat.iter().all(|n| *n == pat[0]) { continue; }
            let mut count = 0;
            let mut i = 0;
            while i + len <= names.len() { if &names[i..i + len] == pat { count += 1; i += len; } else { i += 1; } }
            if count >= 2 && (count * len > best.0 || (count * len == best.0 && len < best.1)) { best = (count * len, len, st, count); }
        }
    }
    if best.0 == 0 { return (Vec::new(), 0); }
    let mut lp: Vec<(Chord, u32)> = seq[best.2..best.2 + best.1].to_vec();
    if let Some(h) = lp.iter().position(|(c, _)| c.root == key.root) { lp.rotate_left(h); }
    // beats per chord: the most usual for that chord in the song
    (lp, best.3)
}

fn romans(chords: &[Chord], key: &Key) -> Vec<String> { chords.iter().map(|c| { let r = c.roman(key); if r.is_empty() { c.name() } else { r } }).collect() }

/// Plain triad numerals for matching famous loops (sevenths read as triads).
fn plain(c: &Chord, key: &Key) -> String {
    let t = match c.kind() { Kind::Minor => vec![0, 3, 7], _ if c.tones.starts_with(&[0, 3, 6]) => vec![0, 3, 6], _ if c.tones.starts_with(&[0, 4]) => vec![0, 4, 7], _ => c.tones.clone() };
    Chord { root: c.root, tones: t }.roman(key)
}

/// What makes it work, in plain words: (headline, explanation).
fn explain(segs: &[Seg], key: &Key, bpm: f32, lp: &[(Chord, u32)], repeats: usize) -> Vec<(String, String)> {
    let mut r: Vec<(String, String)> = Vec::new();
    let chords: Vec<Chord> = segs.iter().filter_map(|s| s.chord.clone()).collect();
    if chords.is_empty() { return vec![("No chords heard".into(), "Try a part of the song where the instruments play together.".into())]; }
    let mut distinct: Vec<Chord> = Vec::new();
    for c in &chords { if !distinct.contains(c) { distinct.push(c.clone()); } }
    r.push((format!("Key of {} · about {:.0} BPM", key.name(), bpm),
        format!("{} different chords in this part. {}", distinct.len(),
            if distinct.len() <= 4 { "Few chords leave room for the melody and make the song easy to remember: most hits use three or four." }
            else if distinct.len() <= 7 { "A handful of chords, mostly from the key: familiar, with a few colours." }
            else { "Many chords: rich harmony, the kind you hear in jazz, soul and film music." })));
    // the loop and the famous patterns
    if !lp.is_empty() {
        let cs: Vec<Chord> = lp.iter().map(|(c, _)| c.clone()).collect();
        let names: Vec<String> = cs.iter().map(|c| c.name()).collect();
        let rn = romans(&cs, key);
        let pl: Vec<String> = cs.iter().map(|c| plain(c, key)).collect();
        r.push((format!("The loop: {}  ({})", names.join(" – "), rn.join(" – ")),
            format!("It comes round {repeats} times here. Repetition is the hook: your ear learns the loop, then enjoys knowing what comes next.")));
        const FAMOUS: &[(&[&str], &str, &str)] = &[
            (&["I", "V", "vi", "IV"], "The pop axis", "The \"four chords\" behind hundreds of hits: home, lift, a touch of sadness (vi), then the warm IV that leads home again."),
            (&["vi", "IV", "I", "V"], "The pop axis, sad side first", "The same four chords started on vi: it feels darker and more emotional, then brightens."),
            (&["I", "vi", "IV", "V"], "The 50s progression", "Doo-wop's loop: sweet and nostalgic, the V at the end pulls you back to the start."),
            (&["ii", "V", "I"], "The ii–V–I", "Jazz's favourite way home: each chord's root falls a fifth to the next, the strongest pull there is."),
            (&["I", "IV", "V"], "Three chords and the truth", "Blues, rock and folk: home, away, tension, home. Simple and strong."),
            (&["I", "IV"], "A two-chord vamp", "Just two chords rocking back and forth: the groove and the melody carry the song."),
            (&["i", "bVII", "bVI", "V"], "The Andalusian cadence", "A minor bass line walking down four steps to a major V: flamenco, drama, \"Hit the Road Jack\"."),
            (&["i", "bVI", "bIII", "bVII"], "The epic minor loop", "Minor, then three big major chords: heroic and cinematic, loved in film music and anthems."),
            (&["i", "bVII", "bVI", "bVII"], "The minor rock loop", "A minor home with two borrowed major chords around it: dark but driving."),
            (&["I", "bVII", "IV"], "The Mixolydian rock move", "The bVII borrowed from Mixolydian: open, bluesy, a classic-rock sound."),
            (&["i", "iv"], "A minor vamp", "Two minor chords swaying: moody and hypnotic, it puts the groove in front."),
            (&["I", "V", "vi", "iii", "IV", "I", "IV", "V"], "Pachelbel's Canon", "The canon's bass walks down by step; countless songs borrow it for its calm, inevitable feel."),
            (&["vi", "V", "IV", "V"], "The minor pop climb", "From vi up through V and IV and back: restless and yearning."),
        ];
        for (pat, title, why) in FAMOUS {
            let n = pat.len();
            if pl.len() == n && (0..n).any(|rot| (0..n).all(|i| pl[(i + rot) % n] == pat[i])) {
                r.push((title.to_string(), why.to_string()));
            } else if n == 3 && pl.len() >= 3 && pl.windows(3).any(|w| w == *pat) && *title == "The ii–V–I" {
                r.push((title.to_string(), why.to_string()));
            }
        }
    }
    // well-known three-chord moves anywhere in the part
    {
        let mut pl: Vec<String> = chords.iter().map(|c| plain(c, key)).collect();
        pl.dedup();
        const MOVES: &[(&[&str], &str, &str)] = &[
            (&["i", "iv", "V"], "i – iv – V: the minor key's story", "Home, a darker step away, then the major V full of tension that must go home. Boleros, tangos and ballads live on it."),
            (&["iv", "V", "i"], "iv – V – i: the minor cadence", "Away, tension, home: the minor key's strongest ending."),
            (&["ii", "V", "I"], "ii – V – I", "Jazz's favourite way home: roots falling by fifths."),
            (&["IV", "V", "I"], "IV – V – I", "The classic major-key ending: away, tension, home."),
            (&["iiø7", "V", "i"], "ii – V – i in minor", "The minor version of jazz's ii–V–I: dark and smooth."),
        ];
        for (pat, t, e) in MOVES {
            if pl.windows(3).any(|w| w == *pat) && !r.iter().any(|(h, _)| h == t) { r.push((t.to_string(), e.to_string())); }
        }
    }
    // borrowed chords
    let mut said: Vec<(u8, bool, bool)> = Vec::new();
    for c in &distinct {
        if c.in_key(key) { continue; }
        // G and G7 are one idea
        let fam = (c.root, c.kind() == Kind::Minor, c.tones == [0, 4, 7, 10]);
        if said.contains(&fam) { continue; }
        said.push(fam);
        let rn = c.roman(key);
        let off = (c.root + 12 - key.root) % 12;
        let why = match (key.mode, off, c.kind()) {
            (0, 5, Kind::Minor) => "the iv borrowed from the minor key: the bittersweet \"sigh\" before going home (Beatles, Radiohead, Coldplay).",
            (0, 10, _) => "the bVII borrowed from the minor key or Mixolydian: rock's favourite surprise, open and bold.",
            (0, 8, _) => "the bVI borrowed from the minor key: a big, cinematic lift, as if the sun breaks through.",
            (0, 3, _) => "the bIII borrowed from the minor key: a bluesy, rocky colour.",
            (1, 7, Kind::Major) => "the major V in a minor key (from harmonic minor): a strong pull back to the minor home.",
            (1, 5, Kind::Major) => "the major IV in a minor key (from Dorian): a hopeful, soulful lift.",
            (1, 0, Kind::Major) => "the major I in a minor key (a Picardy third): a sudden brightness, often right before a new section or at the very end.",
            (1, 2, Kind::Major) => "the major II in a minor key: the V of V, it pushes hard towards the dominant.",
            (_, 1, _) => "the bII (Neapolitan): dark, dramatic, classical.",
            _ => "",
        };
        // a major chord a fifth above a chord that follows it: a secondary dominant
        let leads = segs.windows(2).find(|w| w[0].chord.as_ref() == Some(c)).and_then(|w| w[1].chord.clone());
        let secondary = matches!(c.kind(), Kind::Major) && leads.as_ref().is_some_and(|n| (c.root + 12 - n.root) % 12 == 7 && n.in_key(key) && n.root != key.root);
        if secondary {
            let n = leads.unwrap();
            r.push((format!("{} leads to {} (V of {})", c.name(), n.name(), plain(&n, key)),
                format!("{} isn't in the key: it's the dominant of {}, borrowed for a moment so {} feels like a new home. A secondary dominant: the trick that makes progressions feel like they're going somewhere.", c.name(), n.name(), n.name())));
        } else if !why.is_empty() {
            r.push((format!("Borrowed chord: {} ({})", c.name(), rn), format!("{} is {}", c.name(), why)));
        } else {
            r.push((format!("Outside the key: {} ({})", c.name(), if rn.is_empty() { "?".into() } else { rn }), format!("{} has a note outside {}: a colour that catches the ear.", c.name(), key.name())));
        }
    }
    // cadences
    let tonic_major = key.mode == 0;
    let mut seen = std::collections::HashSet::new();
    for w in chords.windows(2) {
        let (a, b) = ((w[0].root + 12 - key.root) % 12, (w[1].root + 12 - key.root) % 12);
        let item = match (a, b) {
            (7, 0) if matches!(w[0].kind(), Kind::Major) => Some((if tonic_major { "Perfect cadence: V to I" } else { "Perfect cadence: V to i" }, "The dominant resolves home: the most satisfying \"full stop\" in music.")),
            (5, 0) => Some((if tonic_major { "Plagal cadence: IV to I" } else { "Plagal cadence: iv to i" }, "The \"amen\" ending: gentle, warm, a hymn's way home.")),
            (7, 9) if tonic_major => Some(("Deceptive cadence: V to vi", "You expect home and get the sad vi instead: a small surprise that keeps the song going.")),
            (2, 7) => Some(("ii to V", "The ii sets up the V: half of jazz's ii–V–I, smooth because the root falls a fifth.")),
            _ => None,
        };
        if let Some((t, e)) = item { if seen.insert(t) { r.push((t.into(), e.into())); } }
    }
    // colours
    let sev = |suffix: &str| distinct.iter().filter(|c| c.name().ends_with(suffix)).count();
    if sev("maj7") > 0 { r.push(("Major sevenths".into(), "maj7 chords add a dreamy, jazzy shimmer: the major chord with a note just below the octave.".into())); }
    if distinct.iter().any(|c| c.tones == [0, 3, 7, 10]) { r.push(("Minor sevenths".into(), "m7 chords soften the minor chord: smooth and soulful (R&B, neo-soul, bossa).".into())); }
    if distinct.iter().any(|c| c.tones == [0, 4, 7, 10]) { r.push(("Dominant sevenths".into(), "The 7 chord has a tritone inside that wants to resolve: bluesy, and it pushes to the next chord.".into())); }
    // bass line
    let roots: Vec<i32> = chords.iter().map(|c| c.root as i32).collect();
    let step_down = roots.windows(4).any(|w| w.windows(2).all(|p| { let d = (p[0] - p[1]).rem_euclid(12); d == 1 || d == 2 }));
    if step_down { r.push(("A bass line walking down".into(), "The chord roots fall step by step: an easy, inevitable feel your ear follows without thinking.".into())); }
    let fifths = roots.windows(2).filter(|p| (p[0] - p[1]).rem_euclid(12) == 7).count();
    if fifths * 3 >= roots.len().max(1) && roots.len() > 3 { r.push(("Falling fifths".into(), "Many roots fall a fifth (or rise a fourth) to the next: the strongest chord move there is, used since Bach.".into())); }
    // harmonic rhythm
    let beats: Vec<u32> = segs.iter().filter(|s| s.chord.is_some()).map(|s| s.beats).collect();
    if !beats.is_empty() {
        let avg = beats.iter().sum::<u32>() as f32 / beats.len() as f32;
        let how = if avg >= 7.0 { "about every two bars: relaxed, room to breathe" } else if avg >= 3.5 { "about once a bar: the steady pulse of most pop and rock" } else if avg >= 1.8 { "about every two beats: busy and lively" } else { "on almost every beat: fast harmony that keeps the ear moving" };
        r.push(("How often the chords change".into(), format!("The chords change {how}.")));
    }
    r
}

// ---------------------------------------------------------------- the player

pub struct Player {
    _stream: Option<cpal::Stream>,
    pub pos: Arc<AtomicU64>,
    pub playing: Arc<AtomicBool>,
    range: Arc<Mutex<(u64, u64, bool)>>,
    song: Option<Arc<Vec<f32>>>,
}

impl Default for Player { fn default() -> Self { Player { _stream: None, pos: Arc::new(AtomicU64::new(0)), playing: Arc::new(AtomicBool::new(false)), range: Arc::new(Mutex::new((0, 0, true))), song: None } } }

impl Player {
    /// Plays `song` (its own rate) from `a` to `b` seconds, looping or not.
    pub fn play(&mut self, song: &Song, a: f32, b: f32, looping: bool) -> Result<(), String> {
        let rate = song.full_rate as f32;
        *self.range.lock().unwrap() = ((a * rate) as u64, (b * rate) as u64, looping);
        self.pos.store((a * rate) as u64 * 1000, Ordering::Relaxed);
        let same = self.song.as_ref().is_some_and(|s| Arc::ptr_eq(s, &song.full));
        if !same || self._stream.is_none() {
            self._stream = None;
            let device = crate::mellotron::output().ok_or("No sound output")?;
            let config = device.default_output_config().map_err(|_| "The sound output can't be opened")?;
            if config.sample_format() != cpal::SampleFormat::F32 { return Err("This sound output isn't supported".into()); }
            let channels = config.channels() as usize;
            let step = (song.full_rate as f64 / config.sample_rate().0 as f64 * 1000.0) as u64;
            let (data, pos, playing, range) = (song.full.clone(), self.pos.clone(), self.playing.clone(), self.range.clone());
            let sc: cpal::StreamConfig = config.into();
            let stream = device.build_output_stream(&sc, move |d: &mut [f32], _: &_| {
                let (a, b, lp) = *range.lock().unwrap();
                let mut p = pos.load(Ordering::Relaxed);
                for f in d.chunks_mut(channels) {
                    let mut v = 0.0;
                    if playing.load(Ordering::Relaxed) {
                        let i = (p / 1000) as usize;
                        if i as u64 >= b || i + 1 >= data.len() {
                            if lp { p = a * 1000; } else { playing.store(false, Ordering::Relaxed); }
                        } else {
                            let fr = (p % 1000) as f32 / 1000.0;
                            v = data[i] * (1.0 - fr) + data[i + 1] * fr;
                            p += step;
                        }
                    }
                    f.iter_mut().for_each(|s| *s = v * 0.9);
                }
                pos.store(p, Ordering::Relaxed);
            }, |_| {}, None).map_err(|e| format!("Sound output: {e}"))?;
            stream.play().map_err(|e| format!("Sound output: {e}"))?;
            self._stream = Some(stream);
            self.song = Some(song.full.clone());
        }
        self.playing.store(true, Ordering::Relaxed);
        Ok(())
    }
    pub fn stop(&self) { self.playing.store(false, Ordering::Relaxed); }
    pub fn is_playing(&self) -> bool { self.playing.load(Ordering::Relaxed) }
    /// Where it's playing, in seconds.
    pub fn secs(&self, rate: u32) -> f32 { (self.pos.load(Ordering::Relaxed) / 1000) as f32 / rate as f32 }
}

// ---------------------------------------------------------------- the panel's state

#[derive(Default)]
pub struct Analyzer {
    pub open: bool,
    pub song: Option<Song>,
    pub a: f32,
    pub b: f32,
    pub looping: bool,
    pub player: Player,
    pub result: Option<Analysis>,
    pub error: Option<String>,
    loading: Option<Arc<Mutex<Option<Result<Song, String>>>>>,
    working: Option<Arc<Mutex<Option<Result<Analysis, String>>>>>,
    drag: Option<u8>,
}

impl Analyzer {
    pub fn busy(&self) -> bool { self.loading.is_some() || self.working.is_some() || self.player.is_playing() }

    pub fn open_file(&mut self, path: PathBuf) {
        self.player.stop();
        let slot = Arc::new(Mutex::new(None));
        self.loading = Some(slot.clone());
        self.error = None;
        std::thread::spawn(move || { let r = load(&path); *slot.lock().unwrap() = Some(r); });
    }

    fn poll(&mut self) {
        if let Some(s) = &self.loading {
            let done = s.lock().unwrap().take();
            if let Some(r) = done {
                self.loading = None;
                match r {
                    Ok(song) => { self.b = song.secs().min(60.0); self.a = 0.0; self.song = Some(song); self.result = None; }
                    Err(e) => self.error = Some(e),
                }
            }
        }
        if let Some(s) = &self.working {
            let done = s.lock().unwrap().take();
            if let Some(r) = done {
                self.working = None;
                match r { Ok(a) => self.result = Some(a), Err(e) => self.error = Some(e) }
            }
        }
    }

    pub fn run(&mut self) {
        let Some(song) = &self.song else { return };
        let (a, b) = ((self.a * RATE as f32) as usize, ((self.b * RATE as f32) as usize).min(song.low.len()));
        if b <= a { return; }
        let x = song.low[a..b].to_vec();
        let start = self.a;
        let slot = Arc::new(Mutex::new(None));
        self.working = Some(slot.clone());
        self.error = None;
        std::thread::spawn(move || { let r = analyze(&x, start); *slot.lock().unwrap() = Some(r); });
    }

    /// The analyzer's part of the Chords panel. Returns a chord to hear on the FM-1, and the chords to use.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> (Option<Chord>, Option<(Vec<(Chord, u32)>, u32, Key)>) {
        use egui::{Color32, Sense, Stroke};
        self.poll();
        let mut hear = None;
        let mut use_it = None;
        // a file dropped on the window
        let dropped = ui.ctx().input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        if let Some(p) = dropped { self.open = true; self.open_file(p); }
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Analyze a song").strong());
            if ui.button("Open a song…").on_hover_text("MP3, M4A, WAV, AIFF, FLAC or OGG; or drop a file on this window").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Music", &["mp3", "m4a", "aac", "mp4", "wav", "aif", "aiff", "flac", "ogg"]).pick_file() { self.open_file(p); }
            }
        });
        if self.loading.is_some() { ui.horizontal(|ui| { ui.spinner(); ui.label("Reading the song…"); }); }
        if let Some(e) = &self.error { ui.label(egui::RichText::new(e).color(Color32::from_rgb(255, 196, 40))); }
        let Some(song) = &self.song else {
            ui.label(egui::RichText::new("Open a song, mark the part you love, and see its chords and why they work.").size(13.0).color(Color32::from_gray(170)));
            return (None, None);
        };
        let total = song.secs();
        ui.label(egui::RichText::new(&song.name).size(13.0));
        // the waveform with in and out marks, the chords under it
        let w = ui.available_width().min(440.0);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 56.0), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 4.0, Color32::from_gray(28));
        let x_of = |t: f32| rect.left() + rect.width() * (t / total).clamp(0.0, 1.0);
        let t_of = |x: f32| ((x - rect.left()) / rect.width()).clamp(0.0, 1.0) * total;
        p.rect_filled(egui::Rect::from_x_y_ranges(x_of(self.a)..=x_of(self.b), rect.y_range()), 0.0, Color32::from_rgba_unmultiplied(214, 132, 52, 40));
        let n = song.peaks.len();
        for (i, pk) in song.peaks.iter().enumerate() {
            let x = rect.left() + rect.width() * i as f32 / n as f32;
            let h = pk * rect.height() * 0.45;
            p.line_segment([egui::pos2(x, rect.center().y - h), egui::pos2(x, rect.center().y + h)], Stroke::new(1.0, Color32::from_gray(140)));
        }
        for (t, c) in [(self.a, Color32::from_rgb(90, 200, 120)), (self.b, Color32::from_rgb(230, 90, 80))] {
            p.line_segment([egui::pos2(x_of(t), rect.top()), egui::pos2(x_of(t), rect.bottom())], Stroke::new(2.0, c));
        }
        let now = self.player.secs(song.full_rate);
        if self.player.is_playing() { p.line_segment([egui::pos2(x_of(now), rect.top()), egui::pos2(x_of(now), rect.bottom())], Stroke::new(1.5, Color32::WHITE)); }
        if resp.drag_started() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let (da, db) = ((pos.x - x_of(self.a)).abs(), (pos.x - x_of(self.b)).abs());
                self.drag = Some(if da < db { 0 } else { 1 });
            }
        }
        if resp.dragged() {
            if let (Some(d), Some(pos)) = (self.drag, resp.interact_pointer_pos()) {
                let t = t_of(pos.x);
                if d == 0 { self.a = t.min(self.b - 1.0).max(0.0); } else { self.b = t.max(self.a + 1.0).min(total); }
            }
        }
        if resp.drag_stopped() { self.drag = None; }
        if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = t_of(pos.x);
                if ui.input(|i| i.modifiers.shift) { self.b = t.max(self.a + 1.0); } else { self.a = t.min(self.b - 1.0); }
            }
        }
        resp.on_hover_text("Drag the green (in) and red (out) lines; click sets in, Shift-click sets out");
        // chords under the waveform
        if let Some(res) = &self.result {
            // the analyzed part only, so the names fit
            let (t0, t1) = (res.segs.first().map_or(0.0, |s| s.start), res.segs.last().map_or(total, |s| s.end));
            let span = (t1 - t0).max(0.1);
            let (crect, cresp) = ui.allocate_exact_size(egui::vec2(w, 30.0), Sense::click());
            let p = ui.painter_at(crect);
            let cx = |t: f32| crect.left() + crect.width() * ((t - t0) / span).clamp(0.0, 1.0);
            for sg in &res.segs {
                let r = egui::Rect::from_x_y_ranges(cx(sg.start)..=cx(sg.end), crect.y_range()).shrink2(egui::vec2(0.5, 1.0));
                let Some(c) = &sg.chord else { continue };
                let col = if !c.in_key(&res.key) { Color32::from_rgb(150, 110, 200) } else { match c.kind() { Kind::Major => Color32::from_rgb(214, 132, 52), Kind::Minor => Color32::from_rgb(60, 120, 200), Kind::Other => Color32::from_gray(110) } };
                let lit = self.player.is_playing() && now >= sg.start && now < sg.end;
                p.rect_filled(r, 2.0, if lit { Color32::from_rgb(255, 210, 60) } else { col });
                if r.width() > 16.0 { p.text(r.center(), egui::Align2::CENTER_CENTER, c.name(), egui::FontId::proportional(if r.width() > 30.0 { 12.0 } else { 9.5 }), Color32::BLACK); }
            }
            if cresp.clicked() {
                if let Some(pos) = cresp.interact_pointer_pos() {
                    let t = crect.left();
                    let at = t0 + ((pos.x - t) / crect.width()) * span;
                    hear = res.segs.iter().find(|s| at >= s.start && at < s.end).and_then(|s| s.chord.clone());
                }
            }
            cresp.on_hover_text("Click a chord to hear it on the FM-1 (purple: outside the key)");
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(format!("{} – {}", mmss(self.a), mmss(self.b))).size(13.0));
            if self.player.is_playing() {
                if ui.button("■ Stop").clicked() { self.player.stop(); }
            } else if ui.button("▶ Play the part").clicked() {
                let (a, b, l) = (self.a, self.b, self.looping);
                if let Some(s) = &self.song { if let Err(e) = self.player.play(s, a, b, l) { self.error = Some(e); } }
            }
            ui.checkbox(&mut self.looping, "Loop");
            if self.working.is_some() { ui.spinner(); ui.label("Listening…"); }
            else if ui.add(egui::Button::new(egui::RichText::new("Analyze").strong())).on_hover_text("Find the key, the tempo and the chords of the marked part").clicked() { self.run(); }
        });
        if let Some(res) = self.result.clone() {
            if !res.loop_chords.is_empty() || !res.segs.is_empty() {
                ui.horizontal(|ui| {
                    if ui.button("Use these chords").on_hover_text("Make them the progression above (the loop if there is one), at the song's tempo and key: then Play with the band").clicked() {
                        let chords: Vec<(Chord, u32)> = if !res.loop_chords.is_empty() { res.loop_chords.clone() } else { res.segs.iter().filter_map(|s| s.chord.clone().map(|c| (c, s.beats.clamp(1, 8)))).take(32).collect() };
                        use_it = Some((chords, res.bpm.round() as u32, res.key));
                    }
                });
            }
            ui.add_space(4.0);
            ui.label(egui::RichText::new("What makes it work").strong());
            for (h, e) in &res.report {
                ui.label(egui::RichText::new(h).size(14.0).color(Color32::from_rgb(255, 210, 120)));
                ui.label(egui::RichText::new(e).size(13.0).color(Color32::from_gray(200)));
            }
            ui.label(egui::RichText::new("An estimate from the sound: check it by ear (click a chord to hear it).").size(12.0).color(Color32::from_gray(140)));
        }
        if self.busy() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(50)); }
        (hear, use_it)
    }
}

fn mmss(t: f32) -> String { format!("{}:{:04.1}", (t / 60.0) as u32, t % 60.0) }

#[allow(dead_code)]
pub fn chord_label(c: &Chord) -> String { format!("{}{}", NOTE_NAMES[c.root as usize], &c.name()[NOTE_NAMES[c.root as usize].len()..]) }

#[cfg(test)]
mod tests {
    use super::*;
    /// A synthetic song: C, G, Am, F, two seconds each, played twice (piano-like tones with overtones and a bass).
    fn song() -> Vec<f32> {
        let prog: [&[f32]; 4] = [&[48.0, 60.0, 64.0, 67.0], &[43.0, 59.0, 62.0, 67.0], &[45.0, 60.0, 64.0, 69.0], &[41.0, 60.0, 65.0, 69.0]];
        let mut x = Vec::new();
        for _ in 0..3 {
            for notes in prog {
                for i in 0..(2 * RATE) as usize {
                    let t = i as f32 / RATE as f32;
                    let env = (-(t % 0.5) * 3.0).exp();
                    let mut v = 0.0;
                    for &m in notes {
                        let f = 440.0 * 2f32.powf((m - 69.0) / 12.0);
                        for h in 1..4 { v += (std::f32::consts::TAU * f * h as f32 * t).sin() / h as f32; }
                    }
                    x.push(v * env * 0.05);
                }
            }
        }
        x
    }
    #[test]
    fn finds_the_pop_axis() {
        let a = analyze(&song(), 0.0).unwrap();
        let names: Vec<String> = a.segs.iter().filter_map(|s| s.chord.as_ref().map(|c| c.name())).collect();
        assert!(names.contains(&"C".to_string()) && names.contains(&"G".to_string()) && names.contains(&"Am".to_string()) && names.contains(&"F".to_string()), "{names:?}");
        assert_eq!(a.key.root, 0, "key {:?}", a.key);
        let lp: Vec<String> = a.loop_chords.iter().map(|(c, _)| c.name()).collect();
        assert_eq!(lp, ["C", "G", "Am", "F"], "loop {lp:?} from {names:?}");
        assert!(a.report.iter().any(|(h, _)| h.contains("pop axis")), "{:?}", a.report);
        assert!((a.bpm - 120.0).abs() < 8.0 || (a.bpm - 60.0).abs() < 4.0 || (a.bpm - 240.0).abs() < 12.0, "bpm {}", a.bpm);
    }
    #[test]
    fn resamples() {
        let x: Vec<f32> = (0..44100).map(|i| (i as f32 * 0.01).sin()).collect();
        assert_eq!(resample(&x, 44100, RATE).len(), RATE as usize);
    }
}

#[cfg(test)]
mod real {
    /// FM1_ANALYZE=<file> [FM1_ANALYZE_AT=start,end] cargo test --release analyze_a_file -- --ignored --nocapture
    #[test]
    #[ignore]
    fn analyze_a_file() {
        let Ok(p) = std::env::var("FM1_ANALYZE") else { return };
        let s = super::load(std::path::Path::new(&p)).unwrap();
        let (a, b) = std::env::var("FM1_ANALYZE_AT").ok().and_then(|v| { let mut i = v.split(',').map(|x| x.parse::<f32>().ok()); Some((i.next()??, i.next()??)) }).unwrap_or((0.0, 60.0f32.min(s.secs())));
        let r = super::analyze(&s.low[(a * super::RATE as f32) as usize..((b * super::RATE as f32) as usize).min(s.low.len())], a).unwrap();
        println!("{} ({:.0} s): key {}  {:.0} BPM", s.name, s.secs(), r.key.name(), r.bpm);
        for sg in &r.segs { print!("{:.1} {} ({}) | ", sg.start, sg.chord.as_ref().map_or("N".into(), |c| c.name()), sg.beats); }
        println!();
        for (h, e) in &r.report { println!("* {h}\n    {e}"); }
    }
}
