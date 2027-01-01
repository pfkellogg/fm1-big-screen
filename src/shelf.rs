//! Looks by itself, in the background, for the instruments on this computer: what's installed is listed every half
//! minute, and a new one is opened once by a helper (this program again, unseen), which keeps a few notes of it for the
//! film strip. One at a time, and never twice.

use crate::au::Found;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Clone, PartialEq, Debug)]
pub enum Heard { /** not tried yet */ Waiting, /** its notes, in this file */ Notes(PathBuf), /** it opens with no sound in it */ Empty, /** it didn't open */ No }
#[derive(Clone, Debug)]
pub struct Item { pub what: Found, pub heard: Heard, /** wasn't here the last time */ pub new: bool }

static ITEMS: Mutex<Vec<Item>> = Mutex::new(vec![]);
pub fn items() -> Vec<Item> { ITEMS.lock().unwrap().clone() }
fn dir() -> Option<PathBuf> { Some(dirs::cache_dir()?.join("FM-1 Big Screen").join("instruments")) }
fn file(id: &str) -> Option<PathBuf> { Some(dir()?.join(format!("{}.wav", id.replace(':', "-")))) }

/// The helper: true when this run is one.
pub fn helper() -> bool {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).map(String::as_str) != Some("--probe-instrument") { return false; }
    #[cfg(target_os = "macos")]
    if let (Some(id), Some(out)) = (a.get(2), a.get(3)) {
        let code = match crate::au::probe(id) {
            Ok((_, 0.0)) => 3,
            Ok((x, top)) => { let x: Vec<f32> = x.iter().map(|v| v * 0.8 / top).collect(); if crate::sampler::write_wav(std::path::Path::new(out), &crate::sampler::Sample { r: x.clone(), l: x, rate: 44_100.0 }).is_ok() { 0 } else { 5 } }
            Err(_) => 4,
        };
        std::process::exit(code);       // (at once: a plug-in may hang while closing)
    }
    std::process::exit(5);
}

/// Starts looking (once).
pub fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if cfg!(test) || !cfg!(target_os = "macos") { return; }
    #[cfg(target_os = "macos")]
    ONCE.call_once(|| { std::thread::spawn(|| loop { look(); std::thread::sleep(Duration::from_secs(30)); }); });
    let _ = &ONCE;
}

#[cfg(target_os = "macos")]
fn look() {
    let Some(d) = dir() else { return };
    let _ = std::fs::create_dir_all(&d);
    let notes = d.join("list.json");
    // id -> what came of it: "notes", "empty" or "no"
    let mut list: serde_json::Map<String, serde_json::Value> = std::fs::read(&notes).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let first = list.is_empty();
    let found = crate::au::all();
    {
        let mut items = ITEMS.lock().unwrap();
        let old = std::mem::take(&mut *items);
        for f in found {
            let heard = match list.get(&f.id).and_then(|v| v.as_str()) { Some("notes") => file(&f.id).filter(|p| p.exists()).map_or(Heard::Waiting, Heard::Notes), Some("empty") => Heard::Empty, Some("no") => Heard::No, _ => Heard::Waiting };
            let was = old.iter().find(|o| o.what.id == f.id);
            let new = was.map_or(!first && !list.contains_key(&f.id), |o| o.new);
            items.push(Item { what: f, heard, new });
        }
    }
    let todo: Vec<String> = ITEMS.lock().unwrap().iter().filter(|i| i.heard == Heard::Waiting).map(|i| i.what.id.clone()).collect();
    for id in todo {
        let (Ok(me), Some(out)) = (std::env::current_exe(), file(&id)) else { return };
        let Ok(mut c) = std::process::Command::new("/usr/bin/nice").args(["-n", "15"]).arg(me).args(["--probe-instrument", &id]).arg(&out)
            .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() else { return };
        let mut code = None;
        for _ in 0..450 { match c.try_wait() { Ok(Some(s)) => { code = s.code(); break; } Ok(None) => std::thread::sleep(Duration::from_millis(100)), Err(_) => break } }
        let _ = c.kill(); let _ = c.wait();
        let (word, heard) = match code { Some(0) => ("notes", Heard::Notes(out)), Some(3) => ("empty", Heard::Empty), _ => ("no", Heard::No) };
        list.insert(id.clone(), word.into());
        if let Ok(s) = serde_json::to_vec(&list) { let _ = std::fs::write(&notes, s); }
        if let Some(i) = ITEMS.lock().unwrap().iter_mut().find(|i| i.what.id == id) { i.heard = heard; }
    }
}

/// Base 64, for a plug-in's settings in a song.
pub fn pack(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3).flat_map(|c| { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; (0..4).map(move |i| if i > c.len() { '=' } else { A[(n >> (18 - 6 * i) & 63) as usize] as char }) }).collect()
}
pub fn unpack(s: &str) -> Vec<u8> {
    let v: Vec<u32> = s.bytes().filter_map(|c| Some(match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None } as u32)).collect();
    v.chunks(4).flat_map(|c| { let n = c.iter().enumerate().fold(0, |n, (i, x)| n | x << (18 - 6 * i)); (0..c.len().saturating_sub(1)).map(move |i| (n >> (16 - 8 * i)) as u8) }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn packs() { for n in 0..40u8 { let b: Vec<u8> = (0..n).map(|i| i.wrapping_mul(77)).collect(); assert_eq!(super::unpack(&super::pack(&b)), b); } assert_eq!(super::pack(b"Ma"), "TWE="); }
}
