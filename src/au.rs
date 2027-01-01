//! The instrument plug-ins on this Mac (Audio Units: Analog Lab, Serum, Logic's own...): found, opened, played and
//! rendered. Only Apple's C functions, declared here. On other systems there are none.
//!
//! An instrument is opened by its id, "subt:manu". Opening one can take seconds and a faulty one can crash, so a helper
//! process (this same program, `--probe-instrument id file.wav`) opens each once in the background and keeps a few notes
//! of it: what the film strip plays.

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found { pub id: String, pub name: String, pub maker: String }

#[cfg(target_os = "macos")]
mod mac {
    use super::Found;
    use std::ffi::c_void;
    type P = *mut c_void;
    #[repr(C)] #[derive(Clone, Copy, Default)] struct Desc { kind: u32, sub: u32, maker: u32, flags: u32, mask: u32 }
    #[repr(C)] struct Format { rate: f64, id: u32, flags: u32, bytes_packet: u32, frames_packet: u32, bytes_frame: u32, channels: u32, bits: u32, zero: u32 }
    #[repr(C)] #[derive(Clone, Copy)] struct Buf { channels: u32, bytes: u32, data: *mut f32 }
    #[repr(C)] struct Bufs { n: u32, b: [Buf; 2] }
    #[repr(C)] #[derive(Default)] struct Stamp { sample: f64, host: u64, scalar: f64, word: u64, smpte: [u32; 6], flags: u32, zero: u32 }
    #[link(name = "AudioToolbox", kind = "framework")]
    extern "C" {
        fn AudioComponentFindNext(c: P, d: *const Desc) -> P;
        fn AudioComponentCopyName(c: P, name: *mut P) -> i32;
        fn AudioComponentGetDescription(c: P, d: *mut Desc) -> i32;
        fn AudioComponentInstanceNew(c: P, out: *mut P) -> i32;
        fn AudioComponentInstanceDispose(u: P) -> i32;
        fn AudioUnitInitialize(u: P) -> i32;
        fn AudioUnitUninitialize(u: P) -> i32;
        fn AudioUnitSetProperty(u: P, id: u32, scope: u32, el: u32, data: *const c_void, size: u32) -> i32;
        fn AudioUnitGetProperty(u: P, id: u32, scope: u32, el: u32, data: *mut c_void, size: *mut u32) -> i32;
        fn AudioUnitRender(u: P, flags: *mut u32, at: *const Stamp, bus: u32, frames: u32, data: *mut Bufs) -> i32;
        fn MusicDeviceMIDIEvent(u: P, status: u32, d1: u32, d2: u32, offset: u32) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringGetCString(s: P, buf: *mut i8, size: isize, enc: u32) -> u8;
        fn CFRelease(p: P);
        fn CFRunLoopRunInMode(mode: P, secs: f64, once: u8) -> i32;
        static kCFRunLoopDefaultMode: P;
        fn CFPropertyListCreateData(a: P, plist: P, format: isize, options: usize, err: *mut P) -> P;
        fn CFPropertyListCreateWithData(a: P, data: P, options: usize, format: *mut isize, err: *mut P) -> P;
        fn CFDataCreate(a: P, bytes: *const u8, len: isize) -> P;
        fn CFDataGetBytePtr(d: P) -> *const u8;
        fn CFDataGetLength(d: P) -> isize;
    }
    const AUMU: u32 = u32::from_be_bytes(*b"aumu");
    fn hex(x: u32) -> String { format!("{x:08x}") }
    fn desc(id: &str) -> Option<Desc> { let (s, m) = id.split_once(':')?; Some(Desc { kind: AUMU, sub: u32::from_str_radix(s, 16).ok()?, maker: u32::from_str_radix(m, 16).ok()?, flags: 0, mask: 0 }) }

    /// Every instrument installed, by maker and name (only the system's list is read: nothing is opened).
    pub fn all() -> Vec<Found> {
        let want = Desc { kind: AUMU, ..Default::default() };
        let (mut out, mut c) = (vec![], std::ptr::null_mut());
        loop {
            // SAFETY: plain calls with valid pointers; the name is ours to release
            unsafe {
                c = AudioComponentFindNext(c, &want);
                if c.is_null() { break; }
                let (mut d, mut s) = (Desc::default(), std::ptr::null_mut());
                if AudioComponentGetDescription(c, &mut d) != 0 || AudioComponentCopyName(c, &mut s) != 0 || s.is_null() { continue; }
                let mut b = [0i8; 512];
                let ok = CFStringGetCString(s, b.as_mut_ptr(), 512, 0x0800_0100) != 0;
                CFRelease(s);
                if !ok { continue; }
                let full = std::ffi::CStr::from_ptr(b.as_ptr()).to_string_lossy().to_string();
                let (maker, name) = full.split_once(": ").map_or(("", full.as_str()), |x| x);
                out.push(Found { id: format!("{}:{}", hex(d.sub), hex(d.maker)), name: name.trim().into(), maker: maker.trim().into() });
            }
        }
        out.sort_by_key(|f| (f.maker.to_lowercase(), f.name.to_lowercase()));
        out.dedup_by(|a, b| a.id == b.id);
        out
    }

    /// An instrument open and ready to play.
    pub struct Unit { u: P, at: f64 }
    // SAFETY: used by one thread at a time (behind a lock); Audio Units may render on another thread than the one that made them
    unsafe impl Send for Unit {}
    pub const MOST: usize = 4096;
    impl Unit {
        /// On the main thread: many plug-ins need it.
        pub fn open(id: &str, rate: f64) -> Result<Unit, String> {
            let d = desc(id).ok_or("not an instrument")?;
            // SAFETY: as Apple's documentation has it: made, its format set, initialised
            unsafe {
                let c = AudioComponentFindNext(std::ptr::null_mut(), &d);
                if c.is_null() { return Err("It isn't on this computer any more".into()); }
                let mut u = std::ptr::null_mut();
                let e = AudioComponentInstanceNew(c, &mut u);
                if e != 0 || u.is_null() { return Err(format!("It didn't open ({e})")); }
                let me = Unit { u, at: 0.0 };
                let f = Format { rate, id: u32::from_be_bytes(*b"lpcm"), flags: 1 | 8 | 32, bytes_packet: 4, frames_packet: 1, bytes_frame: 4, channels: 2, bits: 32, zero: 0 };
                let e = AudioUnitSetProperty(u, 8, 2, 0, &f as *const _ as *const c_void, std::mem::size_of::<Format>() as u32);
                if e != 0 { return Err(format!("It doesn't play in stereo here ({e})")); }
                let n = MOST as u32;
                AudioUnitSetProperty(u, 14, 0, 0, &n as *const _ as *const c_void, 4);
                let e = AudioUnitInitialize(u);
                if e != 0 { return Err(format!("It didn't start ({e})")); }
                Ok(me)
            }
        }
        pub fn midi(&mut self, a: u8, b: u8, c: u8) { unsafe { MusicDeviceMIDIEvent(self.u, a as u32, b as u32, c as u32, 0); } }
        /// Its sound into `l` and `r` (replacing what's there); silence when it can't.
        pub fn render(&mut self, l: &mut [f32], r: &mut [f32]) {
            let n = l.len().min(r.len());
            let mut i = 0;
            while i < n {
                let k = (n - i).min(MOST);
                let (a, b) = (&mut l[i..i + k], &mut r[i..i + k]);
                let (pa, pb) = (a.as_mut_ptr(), b.as_mut_ptr());
                let size = (k * 4) as u32;
                let mut bufs = Bufs { n: 2, b: [Buf { channels: 1, bytes: size, data: pa }, Buf { channels: 1, bytes: size, data: pb }] };
                let at = Stamp { sample: self.at, scalar: 1.0, flags: 1, ..Default::default() };
                let mut flags = 0;
                // SAFETY: both buffers hold `k` samples; a unit may answer with its own buffers instead (copied)
                unsafe {
                    if AudioUnitRender(self.u, &mut flags, &at, 0, k as u32, &mut bufs) != 0 { a.fill(0.0); b.fill(0.0); }
                    else {
                        if bufs.b[0].data != pa && !bufs.b[0].data.is_null() { std::ptr::copy(bufs.b[0].data, pa, k); }
                        if bufs.b[1].data != pb && !bufs.b[1].data.is_null() { std::ptr::copy(bufs.b[1].data, pb, k); }
                    }
                }
                for v in a.iter_mut().chain(b.iter_mut()) { if !v.is_finite() { *v = 0.0; } }
                self.at += k as f64;
                i += k;
            }
        }
    }
    /// All a unit's settings (the sound picked in it), to keep and give back (by its raw pointer: no waiting on the sound).
    pub fn state(u: usize) -> Option<Vec<u8>> {
        let u = u as P;
        {
            // SAFETY: the property list and the data made from it are ours to release
            unsafe {
                let (mut p, mut size): (P, u32) = (std::ptr::null_mut(), 8);
                if AudioUnitGetProperty(u, 0, 0, 0, &mut p as *mut _ as *mut c_void, &mut size) != 0 || p.is_null() { return None; }
                let d = CFPropertyListCreateData(std::ptr::null_mut(), p, 200, 0, std::ptr::null_mut());
                CFRelease(p);
                if d.is_null() { return None; }
                let v = std::slice::from_raw_parts(CFDataGetBytePtr(d), CFDataGetLength(d) as usize).to_vec();
                CFRelease(d);
                Some(v)
            }
        }
    }
    impl Unit {
        pub fn set_state(&mut self, v: &[u8]) -> bool {
            // SAFETY: as above
            unsafe {
                let d = CFDataCreate(std::ptr::null_mut(), v.as_ptr(), v.len() as isize);
                if d.is_null() { return false; }
                let p = CFPropertyListCreateWithData(std::ptr::null_mut(), d, 0, std::ptr::null_mut(), std::ptr::null_mut());
                CFRelease(d);
                if p.is_null() { return false; }
                let e = AudioUnitSetProperty(self.u, 0, 0, 0, &p as *const _ as *const c_void, 8);
                CFRelease(p);
                e == 0
            }
        }
        /// For its window (auview.rs).
        pub fn raw(&self) -> P { self.u }
    }
    impl Drop for Unit { fn drop(&mut self) { unsafe { AudioUnitUninitialize(self.u); AudioComponentInstanceDispose(self.u); } } }

    /// The Mac's own work on the main thread, for a while (plug-ins load their sounds with it).
    pub fn wait(secs: f64) { unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, secs, 0); } }
}
#[cfg(target_os = "macos")]
pub use mac::{all, state, wait, Unit};

/// The helper: opens one instrument, plays three notes unheard, writes them. Ok: how loud it was.
#[cfg(target_os = "macos")]
pub fn probe(id: &str) -> Result<(Vec<f32>, f32), String> {
    let mut u = Unit::open(id, 44_100.0)?;
    let (mut l, mut r) = (vec![0f32; 512], vec![0f32; 512]);
    let mut all: Vec<f32> = vec![];
    // it may still be loading its sound: tried a few times
    for wait_s in [0.6, 1.5, 3.0, 5.0] {
        wait(wait_s);
        all.clear();
        for block in 0..(44_100 * 19 / 10 / 512) {
            let ms = block * 512 * 1000 / 44_100;
            let was = if block == 0 { -1 } else { ((block - 1) * 512 * 1000 / 44_100) as i64 };
            for (at, on, note) in [(0i64, true, 60u8), (420, false, 60), (430, true, 64), (850, false, 64), (860, true, 67), (1600, false, 67)] {
                if at > was && at <= ms as i64 { u.midi(if on { 0x90 } else { 0x80 }, note, if on { 100 } else { 0 }); }
            }
            u.render(&mut l, &mut r);
            all.extend(l.iter().zip(&r).map(|(a, b)| (a + b) * 0.5));
        }
        let top = all.iter().fold(0f32, |m, v| m.max(v.abs()));
        if top > 0.001 { return Ok((all, top)); }
    }
    Ok((all, 0.0))
}

#[cfg(not(target_os = "macos"))]
pub fn all() -> Vec<Found> { vec![] }

/// A plug-in's own window, where its sound is picked. On the main thread.
#[cfg(target_os = "macos")]
pub mod view {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{class, msg_send};
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    use std::ffi::c_void;
    #[link(name = "AudioToolbox", kind = "framework")]
    extern "C" { fn AudioUnitGetProperty(u: *mut c_void, id: u32, scope: u32, el: u32, data: *mut c_void, size: *mut u32) -> i32; }

    pub struct Window(Retained<AnyObject>);
    impl Window {
        pub fn open(unit: usize, title: &str) -> Option<Window> {
            // SAFETY: as Apple's "Cocoa UI" protocol has it: the unit gives a bundle and a class that makes its view
            unsafe {
                let mut info: [*mut AnyObject; 2] = [std::ptr::null_mut(); 2];
                let mut size = 16u32;
                if AudioUnitGetProperty(unit as *mut c_void, 31, 0, 0, info.as_mut_ptr() as *mut c_void, &mut size) != 0 || info[0].is_null() || info[1].is_null() { return None; }
                let (url, name) = (Retained::from_raw(info[0])?, Retained::from_raw(info[1])?);
                let bundle: Option<Retained<AnyObject>> = msg_send![class!(NSBundle), bundleWithURL: &*url];
                let c: Option<&AnyClass> = msg_send![&*bundle?, classNamed: &*name];
                let maker: Option<Retained<AnyObject>> = msg_send![c?, new];
                let view: Option<Retained<AnyObject>> = msg_send![&*maker?, uiViewForAudioUnit: unit as *mut c_void as *mut AuOpaque, withSize: NSSize::new(900.0, 600.0)];
                let view = view?;
                let f: NSRect = msg_send![&*view, frame];
                let (w, h) = (f.size.width.clamp(300.0, 1800.0), f.size.height.clamp(150.0, 1000.0));
                let win: objc2::rc::Allocated<AnyObject> = msg_send![class!(NSWindow), alloc];
                let r = NSRect::new(NSPoint::new(60.0, 60.0), NSSize::new(w, h));
                let win: Option<Retained<AnyObject>> = msg_send![win, initWithContentRect: r, styleMask: 1usize | 2 | 4, backing: 2usize, defer: Bool::NO];
                let win = win?;
                let _: () = msg_send![&*win, setReleasedWhenClosed: Bool::NO];
                let _: () = msg_send![&*win, setTitle: &*NSString::from_str(title)];
                let _: () = msg_send![&*win, setContentView: &*view];
                let _: () = msg_send![&*win, setLevel: 5isize];            // (over the app's own window, which stays on top)
                let _: () = msg_send![&*win, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
                Some(Window(win))
            }
        }
        pub fn front(&self) { unsafe { let _: () = msg_send![&*self.0, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()]; } }
        pub fn shown(&self) -> bool { unsafe { let b: Bool = msg_send![&*self.0, isVisible]; b.as_bool() } }
    }
    impl Drop for Window { fn drop(&mut self) { unsafe { let _: () = msg_send![&*self.0, setContentView: std::ptr::null::<AnyObject>()]; let _: () = msg_send![&*self.0, close]; } } }
    #[repr(C)] pub struct AuOpaque { _p: [u8; 0] }
    // SAFETY: an AudioUnit's type in Objective-C ("^{ComponentInstanceRecord=[1q]}")
    unsafe impl objc2::encode::RefEncode for AuOpaque { const ENCODING_REF: objc2::encode::Encoding = objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("ComponentInstanceRecord", &[objc2::encode::Encoding::Array(1, &objc2::encode::Encoding::LongLong)])); }
}
