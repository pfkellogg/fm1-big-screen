//! Mute FM-1 on a real FM-1: a note with MASTER as it is, then with MASTER at 0 from the app; the USB sound's level and
//! a microphone's (levels only, nothing kept), then MASTER back. `cargo run --example mute_check -- [microphone name]`
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{sync::{Arc, Mutex}, thread::sleep, time::Duration};

type Sum = Arc<Mutex<(f64, u64)>>;
fn listen(name: &str) -> Option<(cpal::Stream, Sum)> {
    let d = cpal::default_host().input_devices().ok()?.find(|d| d.name().is_ok_and(|n| n.contains(name)))?;
    let c = d.default_input_config().ok()?;
    let s: Sum = Default::default();
    let t = s.clone();
    let st = d.build_input_stream(&c.config(), move |x: &[f32], _: &_| {
        let mut g = t.lock().unwrap();
        for v in x { g.0 += (*v as f64).powi(2); g.1 += 1; }
    }, |_| {}, None).ok()?;
    st.play().ok()?;
    Some((st, s))
}
fn db(s: &Sum) -> f64 { let g = std::mem::take(&mut *s.lock().unwrap()); 10.0 * (g.0 / g.1.max(1) as f64).max(1e-12).log10() }

fn main() {
    let mic = std::env::args().nth(1);
    let o = midir::MidiOutput::new("mute check").unwrap();
    let p = o.ports().into_iter().find(|p| o.port_name(p).is_ok_and(|n| n.contains("Felucca"))).expect("no FM-1");
    let mut c = o.connect(&p, "mute").unwrap();
    let usb = listen("Felucca").expect("no USB sound");
    let mic = mic.and_then(|m| listen(&m));
    let master = |c: &mut midir::MidiOutputConnection, v: u16| c.send(&[0xF0, 0x7D, b'F', b'S', 6, (v & 127) as u8, (v >> 7) as u8, 0xF7]).unwrap();
    sleep(Duration::from_millis(800));
    for (what, v) in [("MASTER 400", 400u16), ("muted     ", 0), ("back      ", 400)] {
        if std::env::var_os("LISTEN").is_none() { master(&mut c, v); }
        sleep(Duration::from_millis(500));
        db(&usb.1); if let Some(m) = &mic { db(&m.1); }
        sleep(Duration::from_millis(700));
        let quiet = (db(&usb.1), mic.as_ref().map(|m| db(&m.1)));
        c.send(&[0x90, 60, 80]).unwrap();
        sleep(Duration::from_millis(900));
        let on = (db(&usb.1), mic.as_ref().map(|m| db(&m.1)));
        c.send(&[0x80, 60, 0]).unwrap();
        sleep(Duration::from_millis(900));
        println!("{what}  usb: silence {:.1} note {:.1} dB   mic: silence {:.1} note {:.1} dB", quiet.0, on.0, quiet.1.unwrap_or(0.0), on.1.unwrap_or(0.0));
    }
}
