//! The tours' voice: each line said by the narrator (Kokoro bf_emma, made by tools/tour_voice.sh), one small Ogg Vorbis
//! file a line in this repo's tours/voice/<tour>/, named by its words (the first 12 hex of their SHA-256): a line that
//! changed is simply not found, and the computer's own voice says it instead. Downloaded the first time a tour runs,
//! kept with the settings for next time.
use cpal::traits::{DeviceTrait, StreamTrait};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const BASE: &str = "https://raw.githubusercontent.com/pfkellogg/fm1-mirror/master/tours/voice";

/// A line's file name: its words' hash.
pub fn name(text: &str) -> String {
    let h = Sha256::digest(text.as_bytes());
    h.iter().take(6).map(|b| format!("{b:02x}")).collect::<String>() + ".ogg"
}

fn dir(tour: &str) -> Option<PathBuf> {
    Some(dirs::config_dir()?.join(crate::SETTINGS_DIR).join("tours").join(tour))
}

/// Fetches the tour's lines not yet here (on a thread of its own: the window goes on).
pub fn fetch(tour: &str, lines: Vec<String>) {
    let tour = tour.to_string();
    std::thread::spawn(move || {
        let Some(d) = dir(&tour) else { return };
        let _ = std::fs::create_dir_all(&d);
        for text in lines {
            let f = d.join(name(&text));
            if f.exists() {
                continue;
            }
            let url = format!("{BASE}/{tour}/{}", name(&text));
            if let Ok(r) = ureq::get(&url).set("User-Agent", "FM-1-Big-Screen").call() {
                let mut bytes = Vec::new();
                if std::io::Read::read_to_end(&mut r.into_reader(), &mut bytes).is_ok() && bytes.starts_with(b"OggS") {
                    let _ = std::fs::write(&f, bytes);
                }
            }
        }
    });
}

/// The line's sound (mono, its rate), if it's here.
fn load(tour: &str, text: &str) -> Option<(Vec<f32>, u32)> {
    decode(std::fs::read(dir(tour)?.join(name(text))).ok()?)
}

/// Ogg Vorbis to mono samples and their rate.
fn decode(bytes: Vec<u8>) -> Option<(Vec<f32>, u32)> {
    let mut r = lewton::inside_ogg::OggStreamReader::new(std::io::Cursor::new(bytes)).ok()?;
    let (rate, ch) = (r.ident_hdr.audio_sample_rate, r.ident_hdr.audio_channels.max(1) as usize);
    let mut out = Vec::new();
    while let Ok(Some(p)) = r.read_dec_packet_itl() {
        out.extend(p.chunks(ch).map(|f| f.iter().map(|&v| v as f32).sum::<f32>() / (ch as f32 * 32768.0)));
    }
    (!out.is_empty()).then_some((out, rate))
}

/// Says one line in the narrator's voice on this computer's sound; how long it takes, or None (not here: the caller
/// uses the computer's own voice). The stream returned plays it: keep it until the next line.
pub fn say(tour: &str, text: &str) -> Option<(cpal::Stream, Duration)> {
    play(load(tour, text)?)
}

/// Plays a clip that comes with the app (Ogg Vorbis): its stream (dropped: it stops) and how long it is.
pub fn clip(ogg: &[u8]) -> Option<(cpal::Stream, Duration)> { play(decode(ogg.to_vec())?) }

fn play((samples, rate): (Vec<f32>, u32)) -> Option<(cpal::Stream, Duration)> {
    let out = crate::mellotron::output()?;
    let cfg = out.default_output_config().ok()?;
    let (orate, och) = (cfg.sample_rate().0 as f32, cfg.channels() as usize);
    let step = rate as f32 / orate;
    let len = Duration::from_secs_f32(samples.len() as f32 / rate as f32);
    let data = Arc::new(samples);
    let pos = Arc::new(Mutex::new(0.0f32));
    let fill = move |d: &mut [f32]| {
        let mut p = pos.lock().unwrap();
        for frame in d.chunks_mut(och.max(1)) {
            let i = *p as usize;
            let v = if i + 1 < data.len() { let f = *p - i as f32; data[i] + (data[i + 1] - data[i]) * f } else { 0.0 };
            *p += step;
            frame.iter_mut().for_each(|s| *s = v * 0.9);
        }
    };
    let stream = match cfg.sample_format() {
        cpal::SampleFormat::F32 => out.build_output_stream(&cfg.config(), move |d: &mut [f32], _: &_| fill(d), |_| {}, None).ok()?,
        cpal::SampleFormat::I16 => {
            let mut buf = Vec::new();
            let fill = fill;
            out.build_output_stream(&cfg.config(), move |d: &mut [i16], _: &_| {
                buf.resize(d.len(), 0.0);
                fill(&mut buf);
                for (o, v) in d.iter_mut().zip(&buf) { *o = (v.clamp(-1.0, 1.0) * 32767.0) as i16; }
            }, |_| {}, None).ok()?
        }
        _ => return None,
    };
    stream.play().ok()?;
    Some((stream, len))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_lines_file_is_named_by_its_words() {
        // the same as tools/tour_voice.sh: printf %s "$text" | shasum -a 256 | cut -c1-12
        assert_eq!(super::name("And back."), "1d2f67ff0bf3.ogg");
    }

    #[test]
    fn every_tour_line_is_here_and_plays() {
        // each tour's every line has its voice in tours/voice (run tools/tour_voice.sh after changing a tour)
        let t = crate::tour::Tour::for_firmware("SLOOP", false);
        for id in ["sloop", "h1", "any"] {
            let firmware = match id { "sloop" => "SLOOP", "h1" => "h1 FM-1", _ => "?" };
            let t2 = crate::tour::Tour::for_firmware(firmware, false);
            assert_eq!(t2.id, id);
            for line in t2.lines() {
                let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tours/voice").join(id).join(super::name(&line));
                let (s, rate) = super::decode(std::fs::read(&p).unwrap_or_else(|_| panic!("no voice for {id}: {line}"))).expect("decodes");
                assert_eq!(rate, 16000);
                assert!(s.len() as f32 / rate as f32 > 0.5 && s.iter().fold(0.0f32, |m, v| m.max(v.abs())) > 0.05, "{id}: {line}");
            }
        }
        drop(t);
    }
}
