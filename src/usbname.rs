//! The FM-1's name as the FM-1 says it, on a Mac. macOS remembers a USB MIDI device by its USB IDs and the port it is
//! plugged into, and keeps the name it had the first time: after a new firmware (they share the same IDs) every app
//! still sees the old one ("ChoralRoot FM-1" for LOOM-8). Here a USB MIDI device whose name differs from the USB
//! product name the FM-1 reports now (IORegistry, matched by its USB location) gets that name again, as renaming it
//! in Audio MIDI Setup would. Only FM-1s (by their new name); elsewhere it does nothing.

/// Renames stale FM-1 USB MIDI devices; returns (old, new) for each one renamed.
#[cfg(target_os = "macos")]
pub fn fix_stale_names(is_fm1: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    let usb = usb_products();
    let mut done = Vec::new();
    if usb.is_empty() {
        return done;
    }
    unsafe {
        use coremidi_sys::*;
        for i in 0..MIDIGetNumberOfDevices() {
            let d = MIDIGetDevice(i);
            if int(d, "offline") != Some(0) {
                continue;
            }
            let (Some(loc), Some(old)) = (int(d, "USBLocationID"), string(d, "name")) else { continue };
            let Some((_, product)) = usb.iter().find(|(l, _)| *l == loc as u32) else { continue };
            if old == *product || !is_fm1(product) {
                continue;
            }
            set(d, "name", product);
            set(d, "model", product);                // (Audio MIDI Setup shows it too)
            for e in 0..MIDIDeviceGetNumberOfEntities(d) {
                let en = MIDIDeviceGetEntity(d, e);
                if string(en, "name").as_deref() == Some(old.as_str()) {
                    set(en, "name", product);
                }
                let ends = (0..MIDIEntityGetNumberOfSources(en)).map(|s| MIDIEntityGetSource(en, s))
                    .chain((0..MIDIEntityGetNumberOfDestinations(en)).map(|s| MIDIEntityGetDestination(en, s)));
                for p in ends.collect::<Vec<_>>() {
                    if string(p, "name").as_deref() == Some(old.as_str()) {
                        set(p, "name", product);
                    }
                }
            }
            done.push((old, product.clone()));
        }
    }
    done
}

#[cfg(not(target_os = "macos"))]
pub fn fix_stale_names(_is_fm1: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    Vec::new()
}

/// FM-1 ports whose cable is out though CoreMIDI still lists them in this app: macOS now and then never tells a running
/// app that a USB MIDI device went (seen 2026-12-26: 5 destinations here, 4 in every other program; the app stayed on
/// USB with the cable out, sent the notes nowhere and never took Wi-Fi). Kept by watch_unplugged.
static UNPLUGGED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Is this port's cable out, whatever CoreMIDI says?
pub fn unplugged(port: &str) -> bool {
    UNPLUGGED.lock().unwrap().iter().any(|p| p == port)
}

/// Asks the USB bus itself, every 2 seconds, whether the FM-1s CoreMIDI lists are plugged in (nothing asked while it
/// lists none). Two looks in a row without it: unplugged.
#[cfg(target_os = "macos")]
pub fn watch_unplugged(is_fm1: fn(&str) -> bool) {
    let _ = std::thread::Builder::new().name("USB watch".into()).spawn(move || {
        let mut before: Vec<String> = Vec::new();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let ports: Vec<_> = midi_ports().into_iter().filter(|(n, _)| is_fm1(n)).collect();
            let now = if ports.is_empty() { Vec::new() } else { cable_out(&ports, &usb_products()) };
            let sure: Vec<String> = now.iter().filter(|n| before.contains(n)).cloned().collect();
            let mut known = UNPLUGGED.lock().unwrap();
            if *known != sure {
                if !sure.is_empty() {
                    eprintln!("the cable is out, though macOS still lists: {}", sure.join(", "));
                }
                *known = sure;
            }
            drop(known);
            before = now;
        }
    });
    let _ = std::thread::Builder::new().name("twin keyboards".into()).spawn(move || {
        let (mut last, mut looks, mut asked): (Vec<u32>, u32, Vec<u32>) = Default::default();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let devices: Vec<_> = midi_ports_named("name").into_iter().filter(|(n, _)| !is_fm1(n)).collect();
            let missing = if devices.is_empty() { Vec::new() } else { missing_twins(&devices, &usb_products()) };
            looks = if !missing.is_empty() && missing == last { looks + 1 } else { 0 };
            if missing.is_empty() {
                asked.clear();
            }
            // three looks in a row, and once only for the same ones; never while a firmware is being installed
            if looks >= 2 && missing != asked && !crate::install::busy() && !midi_ports().iter().any(|(n, _)| n.to_lowercase().contains("update")) {
                let r = unsafe { coremidi_sys::MIDIRestart() };
                eprintln!("a second keyboard of the same model is on USB but not in macOS's MIDI list: asked it to look again ({r})");
                asked = missing.clone();
            }
            last = missing;
        }
    });
}

/// USB devices with the product name of a MIDI keyboard macOS lists, but not listed themselves: with two of one model
/// (they have no serial number) macOS sometimes takes only one (seen 2026-12-29, two Keystation 49 MK3). Their locations.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn missing_twins(devices: &[(String, u32)], usb: &[(u32, String)]) -> Vec<u32> {
    let mut v: Vec<u32> = usb.iter().filter(|(l, n)| devices.iter().any(|(d, _)| d == n) && !devices.iter().any(|(_, d)| d == l)).map(|u| u.0).collect();
    v.sort();
    v
}

/// A MIDI input (its unique id) macOS still lists though its USB device is gone. The USB bus is read at most every 2 s.
#[cfg(target_os = "macos")]
pub fn ghost(id: &str) -> bool {
    use coremidi_sys::*;
    static BUS: std::sync::Mutex<Option<(std::time::Instant, Vec<(u32, String)>)>> = std::sync::Mutex::new(None);
    let Ok(id) = id.parse::<i32>() else { return false };
    let loc = unsafe {
        (0..MIDIGetNumberOfSources()).map(|i| MIDIGetSource(i)).find(|&s| int(s, "uniqueID") == Some(id)).and_then(|s| int(s, "USBLocationID"))
    };
    let Some(loc) = loc else { return false };
    let mut bus = BUS.lock().unwrap();
    if bus.as_ref().is_none_or(|(t, _)| t.elapsed().as_secs() >= 2) {
        *bus = Some((std::time::Instant::now(), usb_products()));
    }
    let usb = &bus.as_ref().unwrap().1;
    !usb.is_empty() && !usb.iter().any(|(l, _)| *l == loc as u32)
}
#[cfg(not(target_os = "macos"))]
pub fn ghost(_id: &str) -> bool {
    false
}

#[cfg(not(target_os = "macos"))]
pub fn watch_unplugged(_is_fm1: fn(&str) -> bool) {}

/// The ports (name, USB location) none of whose devices is on the bus. An empty bus list says nothing (ioreg failed).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn cable_out(ports: &[(String, u32)], usb: &[(u32, String)]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if usb.is_empty() {
        return out;
    }
    for (name, _) in ports {
        let here = ports.iter().any(|(n, l)| n == name && usb.iter().any(|(u, _)| u == l));
        if !here && !out.contains(name) {
            out.push(name.clone());
        }
    }
    out
}

/// The USB MIDI destinations CoreMIDI lists as here: (the name apps see, USB location).
#[cfg(target_os = "macos")]
fn midi_ports() -> Vec<(String, u32)> {
    midi_ports_named("displayName")
}

/// The same, by the port's "displayName" or its device's "name".
#[cfg(target_os = "macos")]
fn midi_ports_named(key: &str) -> Vec<(String, u32)> {
    use coremidi_sys::*;
    let mut v = Vec::new();
    unsafe {
        for i in 0..MIDIGetNumberOfDevices() {
            let d = MIDIGetDevice(i);
            if int(d, "offline") != Some(0) {
                continue;
            }
            let Some(loc) = int(d, "USBLocationID") else { continue };
            for e in 0..MIDIDeviceGetNumberOfEntities(d) {
                let en = MIDIDeviceGetEntity(d, e);
                for k in 0..MIDIEntityGetNumberOfDestinations(en) {
                    if let Some(n) = string(if key == "name" { d } else { MIDIEntityGetDestination(en, k) }, key) {
                        v.push((n, loc as u32));
                    }
                }
            }
        }
    }
    v
}

/// The USB devices plugged in now: (location, product name), from `ioreg` ("+-o LOOM-8 FM-1@02122000 <class ...").
#[cfg(target_os = "macos")]
fn usb_products() -> Vec<(u32, String)> {
    let Ok(out) = std::process::Command::new("/usr/sbin/ioreg").args(["-p", "IOUSB", "-w0"]).output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout).lines().filter_map(parse_ioreg_line).collect()
}

fn parse_ioreg_line(line: &str) -> Option<(u32, String)> {
    let rest = &line[line.find("+-o ")? + 4..];
    let (head, _) = rest.split_once("  <class IOUSB")?;
    let (name, loc) = head.rsplit_once('@')?;
    Some((u32::from_str_radix(loc.trim(), 16).ok()?, name.to_string()))
}

#[cfg(target_os = "macos")]
fn cf(s: &str) -> core_foundation_sys::string::CFStringRef {
    let c = std::ffi::CString::new(s).unwrap();
    unsafe {
        core_foundation_sys::string::CFStringCreateWithCString(std::ptr::null(), c.as_ptr(),
            core_foundation_sys::string::kCFStringEncodingUTF8)
    }
}

#[cfg(target_os = "macos")]
unsafe fn int(o: coremidi_sys::MIDIObjectRef, key: &str) -> Option<i32> {
    let k = cf(key);
    let mut v: i32 = 0;
    let r = coremidi_sys::MIDIObjectGetIntegerProperty(o, k, &mut v);
    core_foundation_sys::base::CFRelease(k as _);
    (r == 0).then_some(v)
}

#[cfg(target_os = "macos")]
unsafe fn string(o: coremidi_sys::MIDIObjectRef, key: &str) -> Option<String> {
    use core_foundation_sys::string::*;
    let k = cf(key);
    let mut s: CFStringRef = std::ptr::null();
    let r = coremidi_sys::MIDIObjectGetStringProperty(o, k, &mut s);
    core_foundation_sys::base::CFRelease(k as _);
    if r != 0 || s.is_null() {
        return None;
    }
    let mut buf = [0i8; 256];
    let ok = CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as _, kCFStringEncodingUTF8);
    core_foundation_sys::base::CFRelease(s as _);
    (ok != 0).then(|| std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
}

#[cfg(target_os = "macos")]
unsafe fn set(o: coremidi_sys::MIDIObjectRef, key: &str, value: &str) {
    let (k, v) = (cf(key), cf(value));
    coremidi_sys::MIDIObjectSetStringProperty(o, k, v);
    core_foundation_sys::base::CFRelease(k as _);
    core_foundation_sys::base::CFRelease(v as _);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_keyboard_macos_left_out_is_seen() {
        let k = "Keystation 49 MK3".to_string();
        let bus = vec![(0x02230000, k.clone()), (0x02243000, k.clone()), (0x02240000, "USB2.0 Hub".to_string())];
        assert_eq!(missing_twins(&[(k.clone(), 0x02230000)], &bus), [0x02243000]);
        assert!(missing_twins(&[(k.clone(), 0x02230000), (k.clone(), 0x02243000)], &bus).is_empty());
        assert!(missing_twins(&[(k, 0x02230000)], &bus[..1]).is_empty());
    }

    #[test]
    fn a_cable_out_is_seen_though_midi_lists_it() {
        let ports = vec![("CLASSICAL WIFI FM-1".to_string(), 0x100), ("h1 FM-1".to_string(), 0x200)];
        let bus = |l: &[u32]| l.iter().map(|&x| (x, "a device".to_string())).collect::<Vec<_>>();
        assert!(cable_out(&ports, &bus(&[0x100, 0x200, 0x300])).is_empty());
        assert_eq!(cable_out(&ports, &bus(&[0x200, 0x300])), ["CLASSICAL WIFI FM-1"]);
        assert!(cable_out(&ports, &[]).is_empty());          // (the bus could not be read: nobody is thrown out)
        // two of one name: one still here keeps it
        let two = vec![("FM-1".to_string(), 0x100), ("FM-1".to_string(), 0x200)];
        assert!(cable_out(&two, &bus(&[0x200])).is_empty());
    }

    /// With a USB MIDI device plugged in: its location is found on the bus (so a plugged-in one is never thrown out).
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn real_usb_midi_is_on_the_bus() {
        let (p, u) = (midi_ports(), usb_products());
        eprintln!("{p:x?}\n{u:x?}");
        assert!(!p.is_empty());
        assert!(cable_out(&p, &u).is_empty());
    }

    #[test]
    fn reads_an_ioreg_line() {
        let l = "  | +-o LOOM-8 FM-1@02122000  <class IOUSBHostDevice, id 0x10009cce9, registered, matched, active>";
        assert_eq!(parse_ioreg_line(l), Some((0x02122000, "LOOM-8 FM-1".to_string())));
        assert_eq!(parse_ioreg_line("+-o Root  <class IORegistryEntry, id 0x100000100>"), None);
    }
}
