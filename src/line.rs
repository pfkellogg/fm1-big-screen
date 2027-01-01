//! Your own line for the band: a bass line or a melody drawn on a grid, one note at a time, one to four bars long.
//! Its rows are the notes of the home key. "Follow the chords" moves the line with each chord (row 1 is the chord's
//! root, rows 3, 5 and 7 its own third, fifth and seventh), so one bar of bass fits a whole song.

use crate::chords::{Chord, Key, NOTE_NAMES};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Note { pub at: u8, pub len: u8, pub row: u8, /** semitones above or below the row: a black key, or another octave (played in) */ pub off: i8, /** how hard it was played; 0: drawn */ pub vel: u8 }
impl Note { pub fn new(at: u8, len: u8, row: u8) -> Note { Note { at, len, row, off: 0, vel: 0 } } }

#[derive(Clone, PartialEq, Debug)]
pub struct Line { pub notes: Vec<Note>, pub bars: u8, pub follow: bool, pub octave: i8 }

impl Line {
    pub fn new(follow: bool) -> Line { Line { notes: vec![], bars: 1, follow, octave: 0 } }
    pub fn steps(&self) -> u8 { self.bars.clamp(1, 4) * 16 }
    /// The note sounding on a step (one at a time).
    pub fn on_step(&self, step: u8) -> Option<Note> { self.notes.iter().find(|n| n.at <= step && step < n.at + n.len).copied() }
    /// The note that starts on 16th `k` of the song (the line loops).
    pub fn starts(&self, k: u64) -> Option<Note> {
        let s = (k % self.steps() as u64) as u8;
        self.notes.iter().find(|n| n.at == s).map(|n| Note { len: n.len.min(self.steps() - s), ..*n })
    }
    pub fn take(&mut self, at: u8) { self.notes.retain(|n| n.at != at); }
    /// Puts a note: what it covers goes, one sounding into it ends where it starts. It stays inside the line.
    pub fn put(&mut self, n: Note) {
        if n.at >= self.steps() { return; }
        let n = Note { len: n.len.clamp(1, self.steps() - n.at), ..n };
        self.notes.retain(|o| o.at < n.at || o.at >= n.at + n.len);
        for o in &mut self.notes { if o.at < n.at && o.at + o.len > n.at { o.len = n.at - o.at; } }
        self.notes.push(n);
        self.notes.sort_by_key(|o| o.at);
    }
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({ "bars": self.bars, "follow": self.follow, "octave": self.octave, "notes": self.notes.iter().map(|n| [n.at as i32, n.len as i32, n.row as i32, n.off as i32, n.vel as i32]).collect::<Vec<_>>() })
    }
    pub fn read(v: &serde_json::Value, old: Line) -> Line {
        let Some(a) = v["notes"].as_array() else { return old };
        let mut l = Line { notes: vec![], bars: v["bars"].as_u64().unwrap_or(1).clamp(1, 4) as u8, follow: v["follow"].as_bool().unwrap_or(old.follow), octave: v["octave"].as_i64().unwrap_or(0).clamp(-2, 2) as i8 };
        for n in a {
            let g = |i: usize| n[i].as_u64().unwrap_or(0).min(64) as u8;
            if g(2) < 15 { l.put(Note { off: n[3].as_i64().unwrap_or(0).clamp(-120, 120) as i8, vel: n[4].as_u64().unwrap_or(0).min(127) as u8, ..Note::new(g(0), g(1), g(2)) }); }
        }
        l
    }
}

/// The semitones above the chord's root for row `d` (0..7) when the line follows the chords.
fn chord_row(d: usize, key: &Key, c: &Chord) -> i32 {
    let has = |from: u8, to: u8| c.tones.iter().copied().find(|t| (from..=to).contains(t)).map(|t| t as i32);
    let third = has(3, 4).or(has(5, 5)).or(has(2, 2)).unwrap_or(4);
    let fifth = has(6, 8).unwrap_or(7);
    // a note of the key between two of the chord's, the nearest to where it usually is
    let between = |lo: i32, hi: i32, usual: i32| (lo + 1..hi).filter(|s| key.pcs().contains(&((c.root as i32 + s) as u8 % 12))).min_by_key(|s| (s - usual).abs()).unwrap_or(usual.clamp(lo + 1, (hi - 1).max(lo + 1)));
    let seventh = || has(9, 11).or([11, 10, 9].into_iter().find(|s| key.pcs().contains(&((c.root as i32 + s) as u8 % 12)))).unwrap_or(10);
    match d { 0 => 0, 1 => between(0, third, 2), 2 => third, 3 => between(third, fifth, 5), 4 => fifth, 5 => between(fifth, seventh(), 9), _ => seventh() }
}

/// The MIDI note of a row. `low`: the lowest note a root may have (28 = E1 for the bass, 55 = G3 for a melody).
pub fn pitch(row: u8, line: &Line, key: &Key, chord: &Chord, low: i32) -> u8 {
    let (d, oct) = (row as usize % 7, row as i32 / 7 + line.octave as i32);
    let up = if line.follow { chord_row(d, key, chord) } else { crate::chords::MODES[key.mode].1[d] as i32 };
    let root = if line.follow { chord.root } else { key.root };
    (low + (root as i32 - low).rem_euclid(12) + up + oct * 12).clamp(0, 127) as u8
}

/// The row for a note played on the keys, and how far it is from it: the nearest row, in another octave when the grid
/// doesn't reach that far.
pub fn fit(played: i32, rows: u8, line: &Line, key: &Key, chord: &Chord, low: i32) -> (u8, i8) {
    let p = |r: u8| pitch(r, line, key, chord, low) as i32;
    let mut on = played;
    while on > p(rows - 1) + 1 { on -= 12; }
    while on < p(0) - 1 { on += 12; }
    let row = (0..rows).min_by_key(|&r| (p(r) - on).abs()).unwrap_or(0);
    (row, (played - p(row)).clamp(-120, 120) as i8)
}

/// What a row is called: the note, or its place in the chord.
pub fn row_name(row: u8, line: &Line, key: &Key) -> String {
    if line.follow { if row % 7 == 0 { "Root".into() } else { format!("{}", row % 7 + 1) } }
    else { NOTE_NAMES[(key.root as usize + crate::chords::MODES[key.mode].1[row as usize % 7] as usize) % 12].into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(at: u8, len: u8, row: u8) -> Note { Note::new(at, len, row) }
    #[test]
    fn one_note_at_a_time() {
        let mut l = Line::new(true);
        l.put(n(0, 8, 0)); l.put(n(4, 2, 2));
        assert_eq!(l.notes, [n(0, 4, 0), n(4, 2, 2)]);            // the first ends where the second starts
        l.put(n(0, 16, 1));
        assert_eq!(l.notes, [n(0, 16, 1)]);                        // what a long one covers goes
        l.put(n(14, 9, 3));
        assert_eq!(l.on_step(15), Some(n(14, 2, 3)));              // not past the end
        l.put(n(20, 1, 0)); assert_eq!(l.notes.len(), 2);          // nothing outside the line
        l.take(14); assert_eq!(l.on_step(15), None);
        for i in 0..5000u32 { let r = i.wrapping_mul(2654435761); l.bars = (r % 4) as u8 + 1; l.put(n((r >> 8) as u8 % 70, (r >> 16) as u8 % 20, (r >> 24) as u8 % 15));
            for s in 0..64 { assert!(l.notes.iter().filter(|o| o.at <= s && s < o.at + o.len).count() <= 1); } }
    }
    #[test]
    fn loops_and_keeps() {
        let mut l = Line::new(false); l.bars = 2; l.put(n(17, 4, 9));
        assert_eq!(l.starts(17 + 32 * 5), Some(n(17, 4, 9))); assert_eq!(l.starts(1), None);
        assert_eq!(Line::read(&l.json(), Line::new(true)), l);
        assert_eq!(Line::read(&serde_json::Value::Null, l.clone()), l);
        l.bars = 1; assert_eq!(l.starts(1), None);                 // (bar 2 waits, it isn't played)
    }
    #[test]
    fn played_notes_fit() {
        // every note played is kept exactly, whatever the key, the chord and the grid
        for follow in [false, true] { for root in 0..12 { for deg in 0..7 { for (rows, low) in [(8, 28), (15, 55)] { for played in 12..110 {
            let k = Key { root, mode: 0 }; let c = k.stacked(deg, 3); let l = Line::new(follow);
            let (row, off) = fit(played, rows, &l, &k, &c, low);
            assert!(row < rows); assert_eq!(pitch(row, &l, &k, &c, low) as i32 + off as i32, played);
        } } } } }
        let k = Key { root: 0, mode: 0 }; let l = Line::new(false);
        assert_eq!(fit(64, 15, &l, &k, &k.stacked(0, 3), 55), (2, 0));     // E is the third row of C major
    }
    #[test]
    fn rows_are_notes() {
        let c = Key { root: 0, mode: 0 };
        let (cmaj, am, g7) = (Chord { root: 0, tones: vec![0, 4, 7] }, Chord { root: 9, tones: vec![0, 3, 7] }, Chord { root: 7, tones: vec![0, 4, 7, 10] });
        let mut l = Line::new(true);
        let all = |l: &Line, ch: &Chord| (0..8).map(|r| pitch(r, l, &c, ch, 28) as i32).collect::<Vec<_>>();
        assert_eq!(all(&l, &cmaj), [36, 38, 40, 41, 43, 45, 47, 48]);
        assert_eq!(all(&l, &am), [33, 35, 36, 38, 40, 41, 43, 45]);
        assert_eq!(all(&l, &g7), [31, 33, 35, 36, 38, 40, 41, 43]);
        l.follow = false;
        assert_eq!(all(&l, &am), all(&l, &g7));                    // stays where it was drawn
        assert_eq!(pitch(0, &l, &c, &cmaj, 55), 60);               // the melody's first row: middle C
        // every chord, key and row: in range and always rising
        l.follow = true;
        for mode in 0..crate::chords::MODES.len() { for root in 0..12 { let k = Key { root, mode }; for deg in 0..7 { for size in [3, 4] {
            let ch = k.stacked(deg, size); let p: Vec<u8> = (0..15).map(|r| pitch(r, &l, &k, &ch, 28)).collect();
            assert!(p.windows(2).all(|w| w[0] < w[1]), "{k:?} {ch:?} {p:?}");
        } } } }
    }
}
