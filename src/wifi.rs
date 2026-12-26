//! The FM-1 over Wi-Fi: an fm1-base firmware with the mirror over Wi-Fi (device/mirror_wifi.c), the FM-1 its own
//! network (192.168.4.1). While this computer is on that network, the FM-1 is linked over UDP (port 5959).
//!
//! macOS and Linux: a pair of virtual MIDI ports named "FM-1 Wi-Fi" stands for it: what the app sends there goes to the
//! FM-1 in UDP datagrams, what the FM-1 sends comes out of it. So the rest of the app sees one more FM-1 and needs
//! nothing else (screen, Big Knobs, Key Lights, the keys playing it). Other apps see the ports too (a DAW can play the
//! FM-1 over Wi-Fi).
//!
//! Windows has no virtual ports: main.rs lists "FM-1 Wi-Fi" while the link is up (direct_up) and opens it with
//! direct(), which gives it an Out that sends the datagrams and calls its input closure with what the FM-1 sends.
//! Everything else (pairing, putting messages back together, the keep-awake byte, sending twice) is the same code.
//!
//! Each datagram from the FM-1 starts with a 16-bit number (little-endian, one more each), then its slice of the F0..F7
//! stream (a message may span two): the slices are put back together into whole messages here. A gap in the numbers:
//! the message being put together is dropped and the whole screen asked for again (at most twice a second); a number
//! already had (the radio sent it again): ignored.
//!
//! Pairing (fm1-base's Wi-Fi remote, wifi_remote = true): the FM-1 takes nothing from a computer it hasn't paired. It
//! answers the first ask with a pairing frame (cmd 0x58, status 0) and shows "WI-FI CODE" and four digits at the
//! bottom of its screen; the app asks for them (PAIR_ASK, main.rs's box), sends them (cmd 0x58, the code as a 16-bit
//! number), and on status 1 goes on as before. Status 2: a wrong code (after three, the FM-1 shows a new one). The FM-1
//! keeps the pairing until it powers off: switched off and on, it asks again.

use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub const PORT_NAME: &str = "FM-1 Wi-Fi";
const FM1: &str = "192.168.4.1:5959";

/// An FM-1 on USB here (main.rs keep_linked): the cable wins, the ports step aside. An FM-1 gives its screen to one
/// viewer at a time, and both links to the one FM-1 would leave one of them with nothing (the one on USB, as its
/// firmware gives Wi-Fi's viewer the screen). Unplugged: Wi-Fi again.
pub static USB_HERE: AtomicBool = AtomicBool::new(false);
/// This computer is on the FM-1's Wi-Fi network (checked every 2 s): Wi-Fi is ready, even while the cable is used.
pub static NET: AtomicBool = AtomicBool::new(false);
/// macOS: the AirDrop / Handoff radio (awdl0) is up (checked every 3 s). It takes this computer's Wi-Fi off the FM-1's
/// channel now and then: seen 2026-12-26, half the pings to the FM-1 lost and up to 2.6 s late, notes lost and stuck;
/// with it down none lost, 15 ms. The app warns while the FM-1 comes over Wi-Fi, and offers to turn it off.
pub static AWDL: AtomicBool = AtomicBool::new(false);

/// Whether awdl0 is up ("flags=8863<UP,..." up; "flags=8822<BROADCAST,..." down).
#[cfg(target_os = "macos")]
fn awdl_up() -> bool {
    std::env::var_os("FM1_AWDL_TEST").is_some() || std::process::Command::new("/sbin/ifconfig").arg("awdl0").output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().is_some_and(|l| l.contains("<UP")))
        .unwrap_or(false)
}

/// Turns the AirDrop radio off until the Mac restarts (or AirDrop is used): Terminal opens with the command, and the
/// user types the Mac's password there (the app never asks for it).
#[cfg(target_os = "macos")]
pub fn awdl_off() {
    let cmd = "clear; echo 'FM-1 Big Screen: turning off AirDrop radio (AWDL) so Wi-Fi notes stop dropping.'; echo 'Type your Mac password and press Return (it does not show as you type).'; sudo ifconfig awdl0 down && echo 'Done. You can close this window.'";
    let _ = std::process::Command::new("osascript")
        .args(["-e", "tell application \"Terminal\" to activate", "-e", &format!("tell application \"Terminal\" to do script \"{}\"", cmd)])
        .spawn();
}
#[cfg(not(target_os = "macos"))]
pub fn awdl_off() {}

/// Whether the bridge is up (this computer on an FM-1's network).
pub static UP: AtomicBool = AtomicBool::new(false);

/// The pairing command (fm1-base device/wifi_remote.c WR_PAIR).
const PAIR: u8 = 0x58;
/// The FM-1 asks for the code its screen shows (main.rs shows a box for it).
pub static PAIR_ASK: AtomicBool = AtomicBool::new(false);
/// The last code typed was wrong.
pub static PAIR_WRONG: AtomicBool = AtomicBool::new(false);
/// The code typed, for the bridge's thread to send (taken when sent).
pub static PAIR_CODE: Mutex<Option<u16>> = Mutex::new(None);

/// A datagram that is a pairing answer (the only datagrams an FM-1 sends a computer it hasn't paired): its status.
fn pair_answer(d: &[u8]) -> Option<u8> {
    if d.first() != Some(&0xF0) {
        return None;
    }
    crate::install::parse(d).filter(|(c, p)| *c == PAIR && p.len() == 1).map(|(_, p)| p[0])
}

/// What an ask to the FM-1 found.
enum Answer {
    /// It answered: the socket it answered (the link goes on with it).
    Yes(UdpSocket),
    /// It wants the code its screen shows first.
    Code(UdpSocket),
    No,
}

/// While pairing (every 0.3 s): what the FM-1 sent meanwhile is read first (its "type the code" answers pile up while
/// the person reads the code, and a "paired" must not wait behind them), then the code typed, if any, is sent and its
/// answer waited for (a second and a half). Nothing typed: the mirror asked for again, which keeps the code on the
/// FM-1's screen and the Mac's Wi-Fi awake, and is answered with the screen once paired (an answer missed is not
/// waited for forever). The socket back while still pairing.
fn send_code(s: UdpSocket) -> Result<UdpSocket, Option<UdpSocket>> {
    let mut buf = [0u8; 2048];
    let paired = |s: UdpSocket| {
        PAIR_ASK.store(false, Ordering::Relaxed);
        PAIR_WRONG.store(false, Ordering::Relaxed);
        let _ = s.send(&crate::fm1base::request(1));
        Ok(s)
    };
    // what came meanwhile
    let _ = s.set_nonblocking(true);
    while let Ok(n) = s.recv(&mut buf) {
        match pair_answer(&buf[..n]) {
            Some(1) | None if n > 1 => {
                let _ = s.set_nonblocking(false);
                return paired(s);
            }
            Some(2) => PAIR_WRONG.store(true, Ordering::Relaxed),
            _ => {}
        }
    }
    let _ = s.set_nonblocking(false);
    let Some(code) = PAIR_CODE.lock().unwrap().take() else {
        let _ = s.send(&crate::fm1base::request(1));
        return Err(Some(s));
    };
    let _ = s.send(&crate::install::frame(PAIR, &code.to_le_bytes()));
    let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(1500) {
        if let Ok(n) = s.recv(&mut buf) {
            match pair_answer(&buf[..n]) {
                Some(1) => return paired(s),
                None if n > 1 => return paired(s),
                Some(2) => {
                    PAIR_WRONG.store(true, Ordering::Relaxed);
                    return Err(Some(s));
                }
                _ => {}                                   // ("type the code": one sent before the code arrived)
            }
        } else {
            let _ = s.send(&[0]);
        }
    }
    Err(Some(s))
}
/// One more each time the ports are made again: a link opened on older ones is on ports that are gone, though the
/// name is the same (main.rs drops it).
pub static GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Watches for the FM-1's network every 2 seconds, and keeps the bridge up while this computer is on it.
pub fn start() {
    #[cfg(target_os = "macos")]
    let _ = std::thread::Builder::new().name("AWDL watch".into()).spawn(|| loop {
        AWDL.store(awdl_up(), Ordering::Relaxed);
        std::thread::sleep(Duration::from_secs(3));
    });
    #[cfg(unix)]
    use unix::Bridge;
    #[cfg(not(unix))]
    use direct::Bridge;
    std::thread::Builder::new()
        .name("FM-1 Wi-Fi".into())
        .spawn(|| {
            let mut bridge: Option<Bridge> = None;
            let mut pairing: Option<UdpSocket> = None; // waiting for the code the FM-1's screen shows
            let mut off = 0u32; // looks in a row that found no FM-1 network (a Wi-Fi hiccup is not leaving it)
            let mut rejoin = Rejoin::default();
            let mut last = (9u32, false, false);
            loop {
                let was_off = off > 0;
                off = if on_fm1_network() { 0 } else { off + 1 };
                NET.store(off == 0, Ordering::Relaxed);
                rejoin.look(off == 0);
                if was_off && off == 0 && bridge.is_some() {
                    // back on the FM-1's network after losing it (the FM-1 restarted, say): the ports are kept, but the
                    // FM-1 is another start of it, so the app's links begin again with it (asking which mirror, the
                    // screen): one more generation
                    GEN.fetch_add(1, Ordering::Relaxed);
                }
                if bridge.as_ref().is_some_and(|b| b.unanswered()) || USB_HERE.load(Ordering::Relaxed) {
                    if std::env::var_os("FM1_WIFI_LOG").is_some() { eprintln!("wifi: link ends: {}", if USB_HERE.load(Ordering::Relaxed) { "USB" } else { "unanswered 5 s" }); }
                    bridge = None;                     // the FM-1 stopped answering (switched off), or it's on USB
                }
                if bridge.as_ref().is_some_and(|b| b.dead()) {
                    bridge = None;                     // (gone before a new one is made: two ports of one name at once,
                                                       // and the app took the dead one, seen 2026-12-26)
                }
                if off == 0 && !USB_HERE.load(Ordering::Relaxed) && bridge.is_none() {
                    let sock = match pairing.take() {
                        Some(s) => match send_code(s) {
                            Ok(s) => Some(s),
                            Err(s) => {
                                pairing = s;
                                None
                            }
                        },
                        None => match answers() {
                            Answer::Yes(s) => Some(s),
                            Answer::Code(s) => {
                                PAIR_ASK.store(true, Ordering::Relaxed);
                                pairing = Some(s);
                                None
                            }
                            Answer::No => None,
                        },
                    };
                    bridge = sock.and_then(Bridge::open);
                    if bridge.is_some() {
                        GEN.fetch_add(1, Ordering::Relaxed);
                    }
                } else if off >= 3 || USB_HERE.load(Ordering::Relaxed) {
                    if off >= 3 {
                        bridge = None;
                    }
                    pairing = None;
                }
                if pairing.is_none() {
                    PAIR_ASK.store(false, Ordering::Relaxed);
                }
                UP.store(bridge.is_some(), Ordering::Relaxed);
                if std::env::var_os("FM1_WIFI_LOG").is_some() {
                    let st = (off.min(3), USB_HERE.load(Ordering::Relaxed), bridge.is_some());
                    if st != last {
                        eprintln!("wifi state: off {} usb {} bridge {}", st.0, st.1, st.2);
                        last = st;
                    }
                }
                // (quicker while pairing: the code typed goes at once)
                std::thread::sleep(if pairing.is_some() { Duration::from_millis(300) } else { Duration::from_secs(2) });
            }
        })
        .ok();
}

/// Back onto the FM-1's network after losing it (macOS). The FM-1 restarting takes its network away for a while,
/// and macOS then joins another one it knows (the home network) and stays there, though the FM-1 is back. For 3 minutes
/// after losing it, every 6 seconds: join the FM-1's network again by its name, among the ones this Mac has joined
/// before ("FM1-" and 4 hex digits, fm1-base's), the one it was on first. macOS gives the password (it keeps it);
/// one not in reach is not joined, and the network the Mac is on is kept. After 3 minutes it stops: someone who left
/// the FM-1's network on purpose isn't pulled back.
#[derive(Default)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
struct Rejoin {
    on_at: Option<Instant>,
    tried_at: Option<Instant>,
    /// The FM-1 network last joined (macOS hides the name of the one it's on: found by joining).
    known: Option<String>,
    trying: Option<String>,
}

impl Rejoin {
    fn look(&mut self, on: bool) {
        if on {
            self.on_at = Some(Instant::now());
            if let Some(t) = self.trying.take() {
                self.known = Some(t);
            }
            return;
        }
        #[cfg(target_os = "macos")]
        {
            let lost_recently = self.on_at.is_some_and(|t| t.elapsed() < Duration::from_secs(180));
            if !lost_recently || self.tried_at.is_some_and(|t| t.elapsed() < Duration::from_secs(6)) {
                return;
            }
            self.tried_at = Some(Instant::now());
            let Some(dev) = mac::wifi_device() else { return };
            let mut names = mac::fm1_networks(&dev);
            if let Some(k) = &self.known {
                names.retain(|n| n != k);
                names.insert(0, k.clone());
            }
            // one a try, in turn (a try takes a few seconds)
            let i = self.trying.as_ref().and_then(|t| names.iter().position(|n| n == t)).map_or(0, |i| (i + 1) % names.len().max(1));
            if let Some(n) = names.get(i) {
                if std::env::var_os("FM1_WIFI_LOG").is_some() { eprintln!("wifi rejoin: trying {n} on {dev}"); }
                mac::join(&dev, n);
                self.trying = Some(n.clone());
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::process::Command;

    fn run(args: &[&str]) -> String {
        Command::new("/usr/sbin/networksetup").args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
    }

    /// The Wi-Fi interface (en0 or en1...).
    pub fn wifi_device() -> Option<String> {
        let out = run(&["-listallhardwareports"]);
        let mut lines = out.lines();
        while let Some(l) = lines.next() {
            if l.starts_with("Hardware Port:") && (l.contains("Wi-Fi") || l.contains("AirPort")) {
                return lines.next().and_then(|d| d.strip_prefix("Device: ")).map(|d| d.trim().to_string());
            }
        }
        None
    }

    /// fm1-base networks this Mac has joined before, in its order.
    pub fn fm1_networks(dev: &str) -> Vec<String> {
        run(&["-listpreferredwirelessnetworks", dev])
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|n| n.len() == 8 && n.starts_with("FM1-") && n[4..].chars().all(|c| c.is_ascii_hexdigit()))
            .collect()
    }

    /// Joins it if it's in reach (the password from macOS); the network the Mac is on is kept if not.
    pub fn join(dev: &str, name: &str) {
        let _ = run(&["-setairportnetwork", dev, name]);
    }
}

/// Whether an FM-1 answers on its network: asks once for its mirror (keep on) and waits a second for any reply. The
/// ports stand for an FM-1 only while there is one: switched off, it's gone from the app as when unplugged.
/// The FM-1 answers: the socket it answered (the bridge goes on with it: the FM-1 counts each socket that asks as a
/// viewer, and sends each one everything).
fn answers() -> Answer {
    let Some(s) = UdpSocket::bind("0.0.0.0:0").ok().filter(|s| s.connect(FM1).is_ok()) else { return Answer::No };
    let _ = s.send(&crate::fm1base::request(1));
    let mut buf = [0u8; 2048];
    // (a byte the FM-1 ignores every 0.2 s meanwhile: the Mac's Wi-Fi kept awake for the answer, as in Bridge)
    let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
    for _ in 0..12 {   // (2.4 s: over the Mac's Wi-Fi an answer can take more than a second)
        if let Ok(n) = s.recv(&mut buf) {
            return if pair_answer(&buf[..n]) == Some(0) { Answer::Code(s) } else { Answer::Yes(s) };
        }
        let _ = s.send(&[0]);
    }
    Answer::No
}

/// This computer has an address on the FM-1's network (the way to 192.168.4.1 leaves from 192.168.4.x).
fn on_fm1_network() -> bool {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect(FM1).map(|_| s))
        .and_then(|s| s.local_addr())
        .map(|a| a.ip().to_string().starts_with("192.168.4."))
        .unwrap_or(false)
}

/// A note's release (note off, or note on at 0), or all notes / sound off.
fn is_release(m: &[u8]) -> bool {
    match m {
        [s, _, v, ..] if s & 0xF0 == 0x90 => *v == 0,
        [s, ..] if s & 0xF0 == 0x80 => true,
        [s, c, ..] if s & 0xF0 == 0xB0 => *c == 120 || *c == 123,
        _ => false,
    }
}

/// Whole messages from the FM-1's numbered datagrams.
#[derive(Default)]
struct Stream {
    next: Option<u16>,
    part: Vec<u8>,
    inside: bool,
}

enum Got {
    /// A datagram already had.
    Again,
    /// Datagrams missing before this one (what was being put together is gone).
    Gap,
    Fine,
}

impl Stream {
    /// Feeds one datagram; whole messages go to `out`.
    fn feed(&mut self, d: &[u8], out: &mut impl FnMut(&[u8])) -> Got {
        if d.len() < 2 {
            return Got::Fine;
        }
        let n = u16::from_le_bytes([d[0], d[1]]);
        let mut got = Got::Fine;
        if let Some(want) = self.next {
            let ahead = n.wrapping_sub(want);
            if ahead >= 0x8000 {
                return Got::Again;
            }
            if ahead != 0 {
                self.part.clear();
                self.inside = false;
                got = Got::Gap;
            }
        }
        self.next = Some(n.wrapping_add(1));
        for &b in &d[2..] {
            if b == 0xF0 {
                self.part.clear();
                self.part.push(b);
                self.inside = true;
            } else if b >= 0xF8 {
                // real time: may come between any two bytes
            } else if self.inside && b == 0xF7 {
                self.part.push(b);
                self.inside = false;
                out(&self.part);
            } else if self.inside && b < 0x80 {
                self.part.push(b);
            } else {
                self.inside = false;
            }
        }
        got
    }
}

/// What the app sends an FM-1 on (main.rs Link.out, and on to Keys, the Band, the Sampler...): its MIDI port, or on
/// Windows the Wi-Fi itself (Windows has no virtual ports).
pub enum Out {
    Midi(midir::MidiOutputConnection),
    Wifi(Sender),
}

impl Out {
    /// One message (or several, as on a MIDI port). Over Wi-Fi it always says sent, as a virtual port does on the
    /// Mac: a datagram lost is not the FM-1 gone (that's the bridge's to find out).
    pub fn send(&mut self, m: &[u8]) -> Result<(), midir::SendError> {
        match self {
            Out::Midi(c) => c.send(m),
            Out::Wifi(s) => {
                s.send(m);
                Ok(())
            }
        }
    }
}

/// What the app reads an FM-1 on, kept while the link is (dropped: closed).
#[allow(dead_code)] // (held for their drop alone)
pub enum In {
    Midi(midir::MidiInputConnection<()>),
    Wifi(direct::Listening),
}

/// The FM-1 over Wi-Fi straight, with no MIDI ports (Windows): its Out and its In while the link to it is up, with
/// `deliver` given each whole message it sends (as midir's connect gives a port's).
pub fn direct(deliver: impl FnMut(&[u8]) + Send + 'static) -> Option<(Out, In)> {
    let s = direct::SENDER.lock().unwrap().clone()?;
    Some((Out::Wifi(s), In::Wifi(direct::listen(deliver))))
}

/// Whether the FM-1 over Wi-Fi is up with no ports for it (Windows): main.rs lists it as PORT_NAME, and opens it
/// with direct(). Never on macOS and Linux, where the ports stand for it.
pub fn direct_up() -> bool {
    cfg!(not(unix)) && UP.load(Ordering::Relaxed)
}

/// A message sent twice (a lost release leaves the note on, a lost remote release the key held; the FM-1 does a remote
/// seq once, and answers a mirror request again).
fn twice(m: &[u8]) -> bool {
    is_release(m) || (m.len() <= 24 && m.first() == Some(&0xF0))
}

/// The mirror's messages: an ask (0x50: Some(1 or 2)) or a remote press or turn (0x54: Some(1)), which the FM-1
/// answers with the same command. (0, off, is not one to be asked again.)
fn mirror_ask(m: &[u8]) -> Option<u8> {
    match crate::install::parse(m)? {
        (crate::fm1base::REQUEST, p) if p.len() == 1 && p[0] != 0 => Some(p[0]),
        (0x54, _) => Some(1),
        _ => None,
    }
}

/// An ask not answered yet: which (2: the whole screen), when it was last sent, how often. fm1-base's Wi-Fi mirror (to
/// Dec 2026) takes about half the asks as from the future (its clock's last bit) and switches the screen OFF, with no
/// answer, until a later ask: the display stood still for seconds with a key lit. So: no answer in 40 ms, again.
type Asked = Arc<Mutex<Option<(u8, Instant, u32)>>>;
const ASK_AGAIN: Duration = Duration::from_millis(40);
const ASK_TRIES: u32 = 40;

/// Sends to the FM-1 (what the app sends it, through the ports or straight).
#[derive(Clone)]
pub struct Sender {
    /// the link's socket, swapped for a fresh one when the FM-1 stops answering the old one (seen 2026-12-26: every
    /// ~50 s the FM-1 went silent to a socket while a new one was answered at once)
    sock: Arc<RwLock<Arc<UdpSocket>>>,
    /// releases sent lately (note offs, sustain up): sent again on a fresh socket, as the FM-1 may have missed them
    /// while it was quiet (a note left sounding, the user heard one 2026-12-26)
    released: Arc<Mutex<Vec<(Instant, Vec<u8>)>>>,
    /// when the app first sent something not yet answered by anything from the FM-1 (None: all answered)
    waiting: Arc<Mutex<Option<Instant>>>,
    asked: Asked,
}

impl Sender {
    fn new(sock: UdpSocket) -> Option<Sender> {
        sock.set_read_timeout(Some(Duration::from_millis(500))).ok()?;
        Some(Sender { sock: Arc::new(RwLock::new(Arc::new(sock))), released: Arc::default(), waiting: Arc::default(), asked: Arc::default() })
    }

    fn now(&self) -> Arc<UdpSocket> {
        self.sock.read().unwrap().clone()
    }

    fn send(&self, m: &[u8]) {
        self.waiting.lock().unwrap().get_or_insert_with(Instant::now);
        let pedal_up = matches!(m, [s, 64, v, ..] if s & 0xF0 == 0xB0 && *v < 64);
        if is_release(m) || pedal_up {
            let mut r = self.released.lock().unwrap();
            r.retain(|(t, _)| t.elapsed() < Duration::from_secs(8));
            r.push((Instant::now(), m.to_vec()));
        }
        let sock = self.now();
        let ask = mirror_ask(m);
        if let Some(op) = ask {
            let mut a = self.asked.lock().unwrap();
            let op = a.map_or(op, |(o, ..)| o.max(op));   // (the whole screen still owed: not forgotten)
            *a = Some((op, Instant::now(), 0));
        }
        let r = sock.send(m);
        // (an ask is watched and sent again if need be; its second copy could switch the screen off again)
        if twice(m) && ask.is_none() {
            std::thread::sleep(Duration::from_millis(3));
            let _ = sock.send(m);
        }
        if std::env::var_os("FM1_WIFI_LOG").is_some() { eprintln!("wifi out {} B {:?}", m.len(), r.err()); }
    }
}

/// The link to a paired FM-1, the same on every system: the keep-awake byte, and what the FM-1 sends put back
/// together into whole messages for `deliver` (to the virtual port on macOS and Linux, to the app on Windows).
struct Wire {
    stop: Arc<AtomicBool>,
    dead: Arc<AtomicBool>,
    waiting: Arc<Mutex<Option<Instant>>>,
}

impl Wire {
    fn run(sender: Sender, mut deliver: impl FnMut(&[u8]) + Send + 'static) -> Option<Wire> {
        let Sender { sock, released, waiting, asked } = sender;
        let stop = Arc::new(AtomicBool::new(false));
        let dead = Arc::new(AtomicBool::new(false));
        // the Mac's Wi-Fi kept awake: a byte the FM-1 ignores, every 0.2 s. Left alone it dozes between its own
        // sends and misses the FM-1's datagrams (measured: no screen at all without it, all of it with it)
        let (ws, wst, wa) = (sock.clone(), stop.clone(), asked.clone());
        std::thread::Builder::new()
            .name("FM-1 Wi-Fi awake".into())
            .spawn(move || {
                let mut woke = Instant::now() - Duration::from_secs(1);
                while !wst.load(Ordering::Relaxed) {
                    if woke.elapsed() >= Duration::from_millis(200) {
                        woke = Instant::now();
                        let _ = ws.read().unwrap().send(&[0]);
                    }
                    let again = {
                        let mut a = wa.lock().unwrap();
                        match a.as_mut() {
                            Some((_, _, n)) if *n >= ASK_TRIES => { *a = None; None }   // (not this mirror's, or gone)
                            Some((op, t, n)) if t.elapsed() >= ASK_AGAIN => { *t = Instant::now(); *n += 1; Some(*op) }
                            _ => None,
                        }
                    };
                    if let Some(op) = again {
                        if std::env::var_os("FM1_WIFI_LOG").is_some() { eprintln!("wifi: asked again ({op})"); }
                        let _ = ws.read().unwrap().send(&crate::fm1base::request(op));
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            })
            .ok()?;
        let (st, dd, wr) = (stop.clone(), dead.clone(), waiting.clone());
        std::thread::Builder::new()
            .name("FM-1 Wi-Fi in".into())
            .spawn(move || {
                let mut stream = Stream::default();
                let mut buf = [0u8; 2048];
                let mut refreshed = Instant::now() - Duration::from_secs(1);
                let opened = Instant::now();
                let mut probed = Instant::now();
                let mut swapped = false;   // a fresh socket since the FM-1 last answered (once only: twice unanswered = gone)
                while !st.load(Ordering::Relaxed) {
                    let now = sock.read().unwrap().clone();
                    let n = match now.recv(&mut buf) {
                        Ok(n) => n,
                        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                            // a still screen sends nothing back, and the app's keep-alive asks aren't answered: after
                            // 2 s with no reply, ask for the whole screen (always answered over Wi-Fi; its name is not), so a calm FM-1 never looks gone
                            // (1.4.15 dropped the link every ~50 s, the user saw it 2026-12-26)
                            let quiet = wr.lock().unwrap().map(|t| t.elapsed()).unwrap_or_default();
                            if quiet > Duration::from_secs(2) && probed.elapsed() > Duration::from_secs(2) {
                                probed = Instant::now();
                                // first the whole screen asked on this socket; still nothing a second later: a fresh
                                // socket (the FM-1 answers a new one at once), the app's ports and screen kept
                                if quiet > Duration::from_millis(3200) && !swapped {
                                    swapped = true;
                                    if let Some(f) = UdpSocket::bind("0.0.0.0:0").ok().filter(|f| f.connect(FM1).is_ok()
                                        && f.set_read_timeout(Some(Duration::from_millis(500))).is_ok())
                                    {
                                        if std::env::var_os("FM1_WIFI_LOG").is_some() { eprintln!("wifi: fresh socket (no answer {:?})", quiet); }
                                        *sock.write().unwrap() = Arc::new(f);
                                        *wr.lock().unwrap() = Some(Instant::now());
                                        let again: Vec<Vec<u8>> = released.lock().unwrap().iter()
                                            .filter(|(t, _)| t.elapsed() < Duration::from_secs(8)).map(|(_, m)| m.clone()).collect();
                                        let fresh = sock.read().unwrap().clone();
                                        for m in again {
                                            let _ = fresh.send(&m);   // (a release twice is harmless)
                                        }
                                    }
                                }
                                *asked.lock().unwrap() = Some((2, Instant::now(), 0));
                                let _ = sock.read().unwrap().send(&crate::fm1base::request(2));   // (always answered, with its hello)
                            }
                            continue;
                        }
                        // anything else (refused: nothing at 5959 yet; no route: the FM-1 restarting, a Wi-Fi
                        // hiccup; Windows' "reset" after one of those): keep listening, the same link; only leaving
                        // the network ends this
                        Err(_) => {
                            std::thread::sleep(Duration::from_millis(200));
                            continue;
                        }
                    };
                    if pair_answer(&buf[..n]) == Some(0) {
                        if opened.elapsed() < Duration::from_secs(4) {
                            continue;                     // (a late answer to an ask made while pairing: over a slow
                                                          // Wi-Fi it can come after the "paired" one)
                        }
                        if std::env::var_os("FM1_WIFI_LOG").is_some() { eprintln!("wifi: link ends: the FM-1 says not paired"); }
                        break;                            // (the FM-1 restarted and forgot this computer: pair again)
                    }
                    *wr.lock().unwrap() = None;       // (the FM-1 is there)
                    swapped = false;
                    let log = std::env::var_os("FM1_WIFI_LOG").is_some();
                    let got = stream.feed(&buf[..n], &mut |m| {
                        if m.len() < 32 && mirror_ask(m).is_some() || crate::install::parse(m).is_some_and(|(c, _)| c == crate::fm1base::REQUEST) {
                            *asked.lock().unwrap() = None;          // (answered: its screen is on)
                        }
                        if log { eprintln!("wifi in msg {} B", m.len()); }
                        deliver(m);
                    });
                    if let Got::Gap = got {
                        if refreshed.elapsed() > Duration::from_millis(150) {
                            refreshed = Instant::now();
                            *asked.lock().unwrap() = Some((2, Instant::now(), 0));
                            let _ = now.send(&crate::fm1base::request(2));
                        }
                    }
                }
                dd.store(true, Ordering::Relaxed);
            })
            .ok()?;
        Some(Wire { stop, dead, waiting })
    }

    /// The app has sent for 5 s and nothing came back (the app asks every second or two, and every ask is
    /// answered: a calm screen is not this).
    fn unanswered(&self) -> bool {
        self.waiting.lock().unwrap().is_some_and(|t| t.elapsed() > Duration::from_secs(5))
    }

    fn dead(&self) -> bool {
        self.dead.load(Ordering::Relaxed)
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// macOS and Linux: a pair of virtual MIDI ports for the Wire, for the app and any other app.
#[cfg(unix)]
mod unix {
    use super::*;
    use midir::os::unix::{VirtualInput, VirtualOutput};
    use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput};

    pub struct Bridge {
        wire: Wire,
        _to_fm1: MidiInputConnection<()>,
    }

    impl Bridge {
        pub fn open(sock: UdpSocket) -> Option<Bridge> {
            let sender = Sender::new(sock)?;
            // what the FM-1 sends: out of a virtual source, for the app (and others) to read
            let mut from_fm1 = MidiOutput::new("FM-1 Big Screen Wi-Fi").ok()?.create_virtual(PORT_NAME).ok()?;
            // what the app sends: into a virtual destination, on to the FM-1
            let mut input = MidiInput::new("FM-1 Big Screen Wi-Fi").ok()?;
            input.ignore(Ignore::None);
            let s = sender.clone();
            let to_fm1 = input.create_virtual(PORT_NAME, move |_, m, _| s.send(m), ()).ok()?;
            let wire = Wire::run(sender, move |m| {
                let r = from_fm1.send(m);
                if r.is_err() && std::env::var_os("FM1_WIFI_LOG").is_some() { eprintln!("wifi in: {:?}", r.err()); }
            })?;
            Some(Bridge { wire, _to_fm1: to_fm1 })
        }

        pub fn unanswered(&self) -> bool {
            self.wire.unanswered()
        }

        pub fn dead(&self) -> bool {
            self.wire.dead()
        }
    }
}

/// Windows (no virtual ports there): the Wire straight to the app. While it's up its Sender is here for main.rs's
/// link (direct()), and what the FM-1 sends goes to the link listening last.
#[cfg_attr(unix, allow(dead_code))] // (on macOS and Linux the ports stand for it; here for the tests)
mod direct {
    use super::*;

    type Deliver = Arc<Mutex<Box<dyn FnMut(&[u8]) + Send>>>;

    pub(super) static SENDER: Mutex<Option<Sender>> = Mutex::new(None);
    /// The link listening, by number (a link dropped stops only its own listening, not a newer one's).
    static LISTENER: Mutex<Option<(u64, Deliver)>> = Mutex::new(None);
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    /// A link listening (dropped: it stops).
    pub struct Listening(u64);

    impl Drop for Listening {
        fn drop(&mut self) {
            let mut l = LISTENER.lock().unwrap();
            if l.as_ref().is_some_and(|(id, _)| *id == self.0) {
                *l = None;
            }
        }
    }

    pub(super) fn listen(deliver: impl FnMut(&[u8]) + Send + 'static) -> Listening {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        *LISTENER.lock().unwrap() = Some((id, Arc::new(Mutex::new(Box::new(deliver)))));
        Listening(id)
    }

    /// A whole message from the FM-1 to the link listening (none: dropped, as a port no one has open). The listener is
    /// taken out first, so a link dropped meanwhile never waits for the app's handling of a message.
    pub(super) fn deliver(m: &[u8]) {
        let d = LISTENER.lock().unwrap().as_ref().map(|(_, d)| d.clone());
        if let Some(d) = d {
            (d.lock().unwrap())(m);
        }
    }

    pub struct Bridge {
        wire: Wire,
        sock: Arc<RwLock<Arc<UdpSocket>>>,
    }

    impl Bridge {
        pub fn open(sock: UdpSocket) -> Option<Bridge> {
            let sender = Sender::new(sock)?;
            let sock = sender.sock.clone();
            let wire = Wire::run(sender.clone(), deliver)?;
            *SENDER.lock().unwrap() = Some(sender);
            Some(Bridge { wire, sock })
        }

        pub fn unanswered(&self) -> bool {
            self.wire.unanswered()
        }

        pub fn dead(&self) -> bool {
            self.wire.dead()
        }
    }

    impl Drop for Bridge {
        fn drop(&mut self) {
            // (its own Sender only: a dead one is dropped after the new one is up)
            let mut s = SENDER.lock().unwrap();
            if s.as_ref().is_some_and(|s| Arc::ptr_eq(&s.sock, &self.sock)) {
                *s = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_answers() {
        for st in 0..3u8 {
            assert_eq!(pair_answer(&crate::install::frame(PAIR, &[st])), Some(st));
        }
        assert_eq!(pair_answer(&crate::install::frame(0x50, &[1])), None); // (a hello: not a pairing answer)
        assert_eq!(pair_answer(&[0, 0, 0xF0, 1, 0xF7]), None); // (a numbered mirror datagram)
    }

    #[test]
    fn whole_messages_across_datagrams_gaps_and_repeats() {
        let mut s = Stream::default();
        let mut got: Vec<Vec<u8>> = vec![];
        let mut out = |m: &[u8]| got.push(m.to_vec());
        assert!(matches!(s.feed(&[0, 0, 0xF0, 1, 2], &mut out), Got::Fine));
        assert!(matches!(s.feed(&[1, 0, 3, 0xF7, 0xF0, 9], &mut out), Got::Fine));
        assert!(matches!(s.feed(&[1, 0, 3, 0xF7], &mut out), Got::Again));
        assert!(matches!(s.feed(&[3, 0, 8, 0xF7, 0xF0, 5, 0xF7], &mut out), Got::Gap)); // (2 lost: the F0 9.. is gone)
        assert_eq!(got, vec![vec![0xF0, 1, 2, 3, 0xF7], vec![0xF0, 5, 0xF7]]);
    }

    #[test]
    fn what_is_sent_twice() {
        assert!(twice(&[0x80, 60, 0]) && twice(&[0x93, 60, 0]) && twice(&[0xB0, 123, 0]));
        assert!(!twice(&[0x90, 60, 100]) && !twice(&[0xB0, 7, 100]));
        assert!(twice(&crate::fm1base::request(1)));      // (a short SysEx: a mirror ask, a remote press)
        assert!(!twice(&[[0xF0].as_slice(), &[1; 30], &[0xF7]].concat()));
    }

    /// A pretend FM-1 on this computer (127.0.0.1, nothing leaves it) and a socket linked to it, as answers() gives.
    fn pretend_fm1() -> (UdpSocket, UdpSocket) {
        let fm1 = UdpSocket::bind("127.0.0.1:0").unwrap();
        let app = UdpSocket::bind("127.0.0.1:0").unwrap();
        app.connect(fm1.local_addr().unwrap()).unwrap();
        fm1.connect(app.local_addr().unwrap()).unwrap();
        fm1.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        (fm1, app)
    }

    /// What the pretend FM-1 got within `wait`, the keep-awake bytes left out.
    fn got(fm1: &UdpSocket, wait: Duration) -> Vec<Vec<u8>> {
        let mut v = vec![];
        let mut buf = [0u8; 2048];
        let t = Instant::now();
        fm1.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        while t.elapsed() < wait {
            if let Ok(n) = fm1.recv(&mut buf) {
                if n > 1 {
                    v.push(buf[..n].to_vec());
                }
            }
        }
        v
    }

    #[test]
    fn the_wire_both_ways() {
        let (fm1, app) = pretend_fm1();
        let sender = Sender::new(app).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let wire = Wire::run(sender.clone(), move |m| tx.send(m.to_vec()).unwrap()).unwrap();
        // the app sends: a release goes twice, a note on once
        sender.send(&[0x90, 60, 100]);
        sender.send(&[0x80, 60, 0]);
        let sent = got(&fm1, Duration::from_millis(300));
        assert_eq!(sent, vec![vec![0x90, 60, 100], vec![0x80, 60, 0], vec![0x80, 60, 0]]);
        assert!(wire.waiting.lock().unwrap().is_some());           // (not answered yet)
        // the FM-1 sends: whole messages back, and a gap asks for the whole screen
        fm1.send(&[0, 0, 0xF0, 1, 2]).unwrap();
        fm1.send(&[1, 0, 3, 0xF7]).unwrap();
        fm1.send(&[3, 0, 0xF0, 5, 0xF7]).unwrap();
        let w = Duration::from_secs(2);
        assert_eq!(rx.recv_timeout(w).unwrap(), vec![0xF0, 1, 2, 3, 0xF7]);
        assert_eq!(rx.recv_timeout(w).unwrap(), vec![0xF0, 5, 0xF7]);
        assert!(got(&fm1, Duration::from_millis(300)).contains(&crate::fm1base::request(2)));
        assert!(wire.waiting.lock().unwrap().is_none() && !wire.unanswered() && !wire.dead());
        drop(wire);
    }

    #[test]
    fn an_ask_not_answered_is_asked_again() {
        let (fm1, app) = pretend_fm1();
        let sender = Sender::new(app).unwrap();
        let wire = Wire::run(sender.clone(), |_| {}).unwrap();
        let (one, two) = (crate::fm1base::request(1), crate::fm1base::request(2));
        sender.send(&two);
        sender.send(&one);                                          // (the whole screen is still owed)
        let g = got(&fm1, Duration::from_millis(300));
        assert_eq!(g[..2], [two.clone(), one.clone()]);
        assert!(g.len() >= 4 && g[2..].iter().all(|m| *m == two), "{}", g.len());
        // its hello: answered, nothing more asked
        let mut d = vec![0, 0];
        d.extend(crate::install::frame(crate::fm1base::REQUEST, &[5, 1, 239, 239]));
        fm1.send(&d).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        got(&fm1, Duration::from_millis(60));
        assert!(got(&fm1, Duration::from_millis(300)).is_empty());
        drop(wire);
    }

    #[test]
    fn straight_to_the_app_as_on_windows() {
        // (the one test with the listener and the Sender: they are the program's own)
        assert!(direct(|_| {}).is_none());                          // (nothing up)
        let (fm1, app) = pretend_fm1();
        let bridge = direct::Bridge::open(app).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (tx2, rx2) = std::sync::mpsc::channel();
        let (_, old) = direct(move |m| tx.send(m.to_vec()).unwrap()).unwrap();
        let (mut out, newer) = direct(move |m| tx2.send(m.to_vec()).unwrap()).unwrap();
        drop(old);                                                  // (an old link dropped: the newer keeps listening)
        fm1.send(&[0, 0, 0xF0, 7, 0xF7]).unwrap();
        assert_eq!(rx2.recv_timeout(Duration::from_secs(2)).unwrap(), vec![0xF0, 7, 0xF7]);
        assert!(rx.try_recv().is_err());
        assert!(out.send(&[0xB0, 123, 0]).is_ok());
        assert_eq!(got(&fm1, Duration::from_millis(300)), vec![vec![0xB0, 123, 0]; 2]);
        drop(newer);
        direct::deliver(&[0xF0, 8, 0xF7]);                          // (no one listening: dropped)
        drop(bridge);
        assert!(direct(|_| {}).is_none());
    }
}
