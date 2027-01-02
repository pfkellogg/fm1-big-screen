# FM-1 Big Screen: the full guide

[← Back to the short page](../README.md)

*Formerly called FM-1 Mirror: same app, new name.*

🎭 **Support the Patrick Kellogg Foundation for the Performing Arts in Colombia** 🎭 Ko-fi: https://ko-fi.com/aikellogg

The M-VAVE FM-1 is a wonderful little FM synth, but its screen is only 1.54 inches across. If your
eyes aren't what they were, it's hard to read. **FM-1 Big Screen shows the FM-1's screen on your
computer, tablet or phone, as big as you like**: the whole window or the whole monitor, sharp, in colour, or in
high-contrast looks such as yellow on black.

It's live. Turn a knob, press a button, play a note, and the big screen changes with the little one. From 1.3.18 it also has a built-in **Mellotron** (flute, strings, choir) that the FM-1's keys play, out of the computer.

![The FM-1's screen in FM-1 Big Screen](big-screen.png)

It also plays the FM-1 from a keyboard (**Keys**) and shows the notes and chords you play in a
**spyglass** beside the screen, and on a Mac it works over **Bluetooth** as well as USB.

**No cable? Wi-Fi.** The app connects over the FM-1's own Wi-Fi on Mac, Windows and Linux (see
[Over Wi-Fi](#over-wi-fi-mac-windows-and-linux-new-in-1415)) and on
[Android](https://github.com/pfkellogg/fm1-big-screen-android/releases/latest) (Android 10 and up). The FM-1 needs a
firmware with Wi-Fi: [Big Screen Classical Wi-Fi 1.2](https://github.com/pfkellogg/fm1-base-wifi/releases/tag/classical-wifi-1.2);
Wi-Fi is coming to the other Big Screen firmwares. USB always comes first.

## Download (free, for every device)

| Device | Max (with Mellotrons) | Basic (smaller) |
|---|---|---|
| Mac (Apple silicon and Intel) | [FM-1-Mirror-mac.zip](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-mac.zip) | [FM-1-Mirror-mac-lite.zip](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-mac-lite.zip) |
| Windows 10 and 11 | [FM-1-Mirror-windows.exe](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-windows.exe) | [FM-1-Mirror-windows-lite.exe](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-windows-lite.exe) |
| Linux | [FM-1-Mirror-linux](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-linux) | [FM-1-Mirror-linux-lite](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-linux-lite) |
| Android tablet or phone, Fire Stick, onn TV stick | [FM-1-Mirror-Spyglass-android.apk](https://github.com/pfkellogg/fm1-big-screen-android/releases/latest/download/FM-1-Mirror-Spyglass-android.apk) | [FM-1-Mirror-Spyglass-android-lite.apk](https://github.com/pfkellogg/fm1-big-screen-android/releases/latest/download/FM-1-Mirror-Spyglass-android-lite.apk) |

How to open each one the first time is in [Download](#download-1) below. The Android app's code, its setup steps and its own
releases are at [pfkellogg/fm1-big-screen-android](https://github.com/pfkellogg/fm1-big-screen-android).

**Watch it:** [FM-1 Big Screen: Studio Effects + 14 Guitars (first pass)](https://youtu.be/0iIhTzOu04s): every Studio Effect, then all 14 guitars one by one (also in [Español](https://youtu.be/fWfVJzHVLgE)). Earlier: [FM-1 Mirror's Big Update](https://youtu.be/Cve21r8oZJs): Smooth, the floating spyglass, the firmware name and Melodee on a Big Screen.

Questions, or something not working? Write to me:
**pfkellogg@gmail.com**

**No FM-1?** [MIDI Spyglass](https://github.com/pfkellogg/midi-spyglass) is the spyglass on its own, for any MIDI keyboard: the notes and chords, the staff, the waveform, and FROM → TO pairs that play your synths (Mac, Windows, Linux and Android; [video](https://youtu.be/GMLf3W4oTp4)).

## What's new about it

The FM-1 doesn't normally share its screen with anything. What I added is a small piece of intelligence inside its
firmware: **the FM-1 sends its display only when my app asks for it.** About once a second the app says "I'm watching";
while it does, the FM-1 sends each part of the screen it redraws, and when the app goes quiet the FM-1 stops. With no app
asking it sends nothing, and it plays exactly as before.

That's why the firmware matters: the regular releases of SLOOP, JIANT, Melodee and the others don't have this part, so
there's nothing to show. Their **Big Screen** versions are the same firmwares with this one small addition (free, MIT
licensed, so any firmware author can include it; it's offered to M-VAVE, SLOOP, Erik37 and NACHTFAHRT).

On the other end, my app catches the screen and makes it readable: as big as you like, smoothed and sharpened, in
high-contrast colours if you want, with the spyglass for notes and chords beside it. FM-1 Big Screen runs on Mac, Windows,
Linux and Android, and iPhone and iPad are coming.

> **SHRUB is no longer supported (December 30, 2026).** SHRUB is a wonderful synth, but it is not built to share its screen in an optimized way, so its picture arrives slowly. It may still show in this app, but it will not be fixed or improved here any more. For SHRUB, please use Steve Duda's own [online editor](https://shrub.audio/editor/), or his [plug-in](https://shrub.audio/plugin/) in your favorite DAW. The older notes about SHRUB on this page are kept as history.

### New in 1.4.34: SPLFM-MINI1, and older Macs

- **SPLFM-MINI1** ([splntrAVdesigns/splfm-mini1](https://github.com/splntrAVdesigns/splfm-mini1)), a new synth firmware for the FM-1, by SPLNTR: the app now finds the FM-1 when it runs it. Big Screen is already inside that firmware.
- **Macs with macOS 10.15 (Catalina)**: the app is now made to open there too. It is not tried on a real Catalina Mac yet: please tell us if it opens. The first time, right-click the app and choose **Open**.

### New in 1.4.33: Bandleader, sounds into FM-1 slots, and Master sync

Watch it and hear it (5 minutes): [English](https://youtu.be/ccCb-p3IYkI), [español](https://youtu.be/WSZjbCKFC6w), [Deutsch](https://youtu.be/V8w0VJbA5W0), [français](https://youtu.be/1lWJNWuJVgY).

**Bandleader** is a band beside your FM-1. Press **H** for Chords, then click the yellow **Bandleader** button. It opens in
its own window.

- **Four players**: drums, bass, chords and melody. Each can have several sounds at once, and effects, each with its own loudness.
- **Each player plays where you say**: on this computer, on the FM-1, or on other MIDI gear, on the channel you pick.
- **The film strip**: click **+ Sound** and the sounds go by. Each one stops in the light and you hear it with your song.
  **My instruments** shows your own plug-ins (Mac only).
- **Drums, bass line and melody** on grids of up to 4 bars, or press **Record** and play them in. Reggaeton is a new style,
  and **Throb** is a new effect: the sound pumps with the beat.
- **Songs** are saved under their names.

**Put in an FM-1 slot** (SLOOP): under the film strip. The sound you picked is made small enough for a slot (about 7 seconds in
80 KB), and the slot editor opens. Nothing is written until you press Save, and Undo brings the old sound back.

**Master sync**: a button at the top of Bandleader. The computer keeps the time, and every FM-1 that listens starts, stops and
keeps the beat with it. On SLOOP: press GLO, go to SYSTEM and set SYNC to USB. Good to know: Start also starts the FM-1's own
sequencer, so notes stored in its tracks play too. Other firmwares follow only if they listen to an outside clock.

**At the bottom of the main screen**: the **Sampler** button moved here, beside **Settings** and **Mute FM-1**. New beside them:
**Dim FM-1** makes the FM-1's own screen dark, for a dark stage. Click again to make it bright. (It works with firmwares that can
dim their screen from here.)

Tested on a Mac with one real FM-1 and SLOOP 2.8.5. Master sync with several FM-1s, playing other MIDI gear, and Windows and
Linux have not been tried by hand.

### New in 1.4.32: SHRUB's knobs move at once

With [SHRUB](https://shrub.audio) on the FM-1, its picture takes about 5 seconds to come round. Now you don't wait for a knob:

- **Drag a big knob in the picture** (CUTOFF, RES and the others), or roll the wheel over it. It moves at once, and SHRUB gets the
  new value right away. While you turn, it shows a percent; SHRUB's own number (Hz, seconds) comes with its picture.
- **MONO / POLY** on the VOICING page and **SLOT** on the SAVE page move at once too. While the slot number is new, the line at the
  top says CHECKING... until SHRUB itself says what that slot holds, so a full slot never looks free.
- SHRUB can miss a turn of those two while it's busy. The app checks, and sends the missing part again.
- **Quick drags turn knobs further**, on every firmware. A slow drag is as fine as before.
- The app works the computer less while SHRUB sends its picture, and the keys answer sooner.

New pages still take up to 5 seconds or so: SHRUB sends those. Knobs such as WARP and MIX turn as before. Tested on one real FM-1
with SHRUB V2.84, on a Mac: CUTOFF, RES, MONO / POLY and SLOT. The other knobs were tested in an emulator, and the app wasn't tried
by hand on Windows or Linux.

### New in 1.4.31: the SMK-37

- **An M-VAVE SMK-37 (Pro, Elite, MKE-P37) shows its screen here**, when the firmware on it sends one. Steve Duda's
  [SHRUB](https://shrub.audio) for the SMK-37 does: with V2.84 on the keyboard there's nothing to flash.
  [How to set it up](https://aikellogg.com/#/smk37), and our own SLOOP test build for it.
- **This app never installs anything on an SMK-37.** Its built-in firmware is for the FM-1 only.
- If the keyboard doesn't send its screen, the app says so, and **Use it as a keyboard** lets it just play notes. Beside an
  FM-1 it's the FM-1's keyboard, as before.
- Not tested on a real SMK-37 yet: SHRUB V2.84 for the SMK-37 Pro ran in an emulator, and what it sent was shown in the app.
  On Android it needs 1.7.18 or newer. The iPhone and iPad app doesn't know the SMK-37 yet.

### New in 1.4.30: Slots on HALF-DUSK, and a clearer spyglass

- **Slots on HALF-DUSK** (David Aparicio's firmware, 2.19 or later): click **Slots** to see its eight pieces. Keep a piece on
  your computer, as many as you like, and put a kept one into any of the eight. The app reads it back to check it, and **Undo**
  brings back what was there.
- **The spyglass always says who is playing**, on any firmware, even when the app doesn't know the sound's name.
- **The note's name sits higher**, clear of the staff and of high notes.

### New in 1.4.29: two keyboards of the same model

Two Keystation 49s, say: each one plays, with its own panel, **#1** and **#2**. (Before, the app took them for one.)

- **The spyglass says who is playing, live:** "Keystation 49 MK3 #1", "#2", or "#1 + #2" when both play.
- **Each its own sound:** press 1, 2, 3 or Dr on a keyboard's panel to pick the FM-1 track it plays.
- On a Mac, macOS sometimes lists only one of the two. The app notices, and asks macOS to look again.

### New in 1.4.27: the Music Spectrum Display

Click the **Spectrum** icon (coloured bars, top left) to see the FM-1's sound move: low notes on the left, high notes on the right,
each bar as tall as it's loud. White marks show the highest point of the last moments.

- The bars take the piano's place, so the FM-1's screen stays just as big. In the simple view they go at its two sides.
- **Click the bars** to fill the window; click again, or press Esc, to make them small.
- **Click the icon again** to put the piano back.

It shows the FM-1's own sound from its USB cable, with any firmware that sends its sound over USB. With the FM-1 over Bluetooth or
Wi-Fi alone there's no sound to show, and it says so.

### New in 1.4.26: one Slots button, the right page for your firmware

The app looks at which firmware is on the FM-1, and **Slots** opens the page made for it. The title says which one.

| Firmware on the FM-1 | What a slot holds | What the page does |
|---|---|---|
| SLOOP | A recorded sound, in USR1 to USR4 | Effects, places, music styles, record the FM-1, Before and Now, save in a slot |
| SHRUB | A synth sound with its sequence lanes, 101 to 128 | Chords or single notes for the sound and for a lane, save in a free slot |
| Any other | | Says there is no slot editor for it. Nothing on the FM-1 is changed |

Put another firmware on the FM-1, and the page changes with it.

### New in 1.4.25: chords on SHRUB, in four clicks

Many SHRUB sounds play one note at a time. That is only a setting. With SHRUB on the FM-1, the **Slots** button (under the bug)
now opens a page for it:

- **Chords / Single notes** for the sound, and **Lane: chords / Lane: single notes** for the sequence lane.
- **Save in a free slot** saves the sound and its lanes in a slot from 101 to 128 that SHRUB itself shows as free (REPLACES INIT).
  It never saves over another sound.

The app presses the FM-1's buttons for you and reads its screen to check each step, so don't touch the FM-1 while it works.
It isn't faster than quick hands: about 10 to 20 seconds for a chord button, about a minute or more for a save. If a step can't be
checked, it stops and says so.

This is new. It was tested on one real FM-1 with SHRUB V2.73, and on V2.78 in a browser. If it gives up on yours, please
[tell me](https://github.com/pfkellogg/fm1-big-screen/issues).

Also: long gold messages now wrap, so they are no longer cut off at the sides.

### New in 1.4.24: Mute FM-1

Recording the FM-1 into Ableton, or listening on your computer? **Mute FM-1**, beside **Settings** at the bottom, silences the FM-1's
own speaker and headphones. The computer still gets the full sound over USB. Click it again, turn MASTER, or quit the app,
and the FM-1 is heard again. No guitar or effect has to be on.

| Firmware on the FM-1 | What Mute FM-1 does |
|---|---|
| SLOOP 2.8.5 + Big Screen (build of December 26, 2026 or later) | One click, nothing to set |
| Older SLOOP Big Screen, and other firmware that takes the app's knobs | Turns MASTER to 0. The computer keeps the sound if the firmware can send it at full level (SLOOP: hold HOME, SELECT to AUDIO, KNOB 2 to FULL). If USB goes quiet too, the app turns the FM-1 back up, or tells you what to check |
| SHRUB | Shows the steps for SHRUB's own setting: press GLO three times, SELECT to PORTS, ALGORITHM to USB LEVEL, any knob to SPK OFF |
| Others (firmware with fm1-base's mirror, for now) | The button is gray. Plugging something into the headphone jack silences the speaker |

### New in 1.4.23: music styles, places, and who plays together

All of this is in the **Slot editor** (the **Slots** button, under the bug), for an FM-1 with SLOOP.

- **Seventeen music styles.** One key plays your sound in that style's rhythm: Reggae, Reggaeton, Salsa, Tango, Bolero,
  Waltz, Disco, Rap, R&B, Soul, Jazz, Country, Honky-tonk, Rockabilly, Heavy metal, Chamber music and Opera.
- **New places:** Arena, Small club and Woodstock, beside Canyon, Cathedral, Taj Mahal, Under water, Old radio and
  Backwards. (Giant bird is gone.)
- **Mix anything.** Places, music, Studio Effects and guitars all work together. Click a button again to turn it off.
- **Who plays together?** A button for each track: let two, three or all four play. What plays is what **Record the FM-1**
  puts in a slot.
- **Before and now** for every slot, and a map of the FM-1's memory with your four slots in pink. A slot fills up while
  it's being saved.
- **Play it on the FM-1:** the app sets a track to your slot for you, and says each step.
- **Sitar** is a quick pick in **Put another sound here**. The guitar Stevie is now **Stevie Ray**.
- **Undo** remembers an empty slot, too, after you leave it. Save and Undo sit beside the slot's name.
- Good to know: a music style plays once each time you press a key, so the app keeps fewer, longer recordings for it.

### New in 1.4.22: empty slots, and eight birds in one

- **Empty slots open too.** Put any sound in one (a file, the AIK Grand Piano, a bird, a Rich instrument), or press
  **Record the FM-1**. Undo makes the slot empty again.
- **Eight birds, a key each**: one press puts eight real bird songs on eight keys of one slot.
- What most people want first is now at the top of **Put another sound here**.

### New in 1.4.21: the Slot editor, for SLOOP

A **slot** is one of SLOOP's four places for your own recordings (USR1 to USR4). The **Slots** button, under the bug, opens
the editor. It needs [SLOOP](https://github.com/isod89/sloop-fm1) on the FM-1 and the USB cable.

- **Hear it live, save it where it lives.** Pick a slot, press play, and try effects on it: Canyon, Cathedral, Taj Mahal,
  all the Studio Effects and the 14 guitars, in any combination, plus nine knobs. You hear them from the computer. **Save**
  writes the sound into the slot, then reads it back to check it. **Undo** puts the original back: the app keeps a copy.
- **Put another sound in a slot.** One of the app's sounds, a Rich instrument, a bird or a file of yours, made to fit by itself.
  You choose how many keys are recorded, and quality or length.
- **Record the FM-1.** All its tracks together become one sound on one key, with effects if you like.
- **Taj Mahal** is a live effect too, beside Shimmer.
- Under the bug: **Slots info** (what's in each slot, with play and pause) and **How the FM-1 works**.
- Good to know: saving replaces what's in that slot, so make a backup of the FM-1 first. Saving
  was tested on a Mac with a real FM-1, in USR1 and USR4; not yet with an FM-1 on Windows or Linux.

### New in 1.4.13: Abbey and Wright, a slider for the FM-1's own sound, new-look sliders

- **Studio is now Abbey, and Floyd is now Wright** (after Richard Wright). Same sounds, new names, in every language.
- **FM-1's own sound:** wherever the app says *Best: hear only this computer* (Leslie, Tube, Abbey, Guitars, Juno
  Chorus, Melancholy), a slider beside it turns the FM-1's own speaker and headphones down. If this computer goes
  quiet too, set USB AUDIO to FULL on the FM-1 (SLOOP: hold HOME, SELECT to AUDIO, KNOB 2 to FULL). The real MASTER
  knob takes over again as soon as you turn it.
- **Every slider has a studio look:** a slim rail that fills in amber up to the value, and a fader cap.

### New in 1.4.12: the user manual, in 8 languages

- **The manual:** all 130 functions of FM-1 Big Screen, numbered, in a large-type PDF in English, Spanish, Portuguese, French, German, Italian, Japanese and Russian, with a 12-minute video that walks through it live: [aikellogg.com/manual](https://aikellogg.com/manual/). Its source is in [docs/manual](manual) (`python3 make_pdf.py`).
- **Chord training** no longer gives the answer away: the spyglass used to name the chord being asked.
- **My groove and Euclid** now play with the band when there's no progression yet (they were silent).

### New in 1.4.11: a band, a song analyzer and two courses (in Chords, press H)

- **Play with the band:** drums and a base line on the computer, the chords on the FM-1, while you play along on its keys. Ten styles: Rock, Pop, Funk, Swing, Bossa, Latin, Reggae, Ballad, **My groove** (a 16-step drum grid you click) and **Euclid** (each drum's hits spread evenly round a circle, drawn as a polygon: add hits, turn the circle). Count-in, levels, and an FM-1 timing slider.
- **Analyze a song:** open or drop an MP3, M4A, WAV, AIFF, FLAC or OGG file, mark in and out, and it finds the key, the tempo and the chords, shown on a timeline under the waveform (click one to hear it on the FM-1). **What makes it work** explains it in plain words: the famous loop it uses, borrowed chords, secondary dominants, cadences, sevenths, the bass line, how often the chords change. **Use these chords** makes them your progression, so the band can play it.
- **Chord training:** ear training for chords, built in. The FM-1 plays, you name it: major or minor, the four triads, sevenths, inversions, the chord's number in the key, famous progressions, and play it yourself. 8 right of the last 10 opens the next lesson; progress is kept.
- **Sing a melody over chords:** a course on how a melody fits the chords, over a C – G – Am – F loop: chord tones, following the root, moving to the nearest note, passing notes, tension and release, writing your own melody, and singing over the loop. It listens to your voice (the computer's microphone) or the FM-1's keys and colours each note: root, chord note, in the key, or outside.

### New in 1.4.10: Chords (press H)

- **A chord helper beside the Big Screen**, in its own window: pick a key and mode, and every chord in it is laid out as buttons (triads, sevenths, sus and power chords), orange for major, blue for minor, grey for the rest, with Roman numerals.
- **Click a chord to hear it on the FM-1**; hold the click to hold the chord. Choose the inversion, the octave and an extra bass note.
- **Borrow chords:** step round the circle of fifths or switch the mode; a filled dot means every note is in your home key, a hollow dot means it borrows a note.
- **Build a progression**, play and loop it at any tempo, and **save it as a MIDI file** for your DAW.
- **Match what I played:** play a few notes and it finds the chords that hold them. The guide keyboard colours each note you play: root, chord note, a passing note in the key, or outside the key.

### New in 1.4.9: knobs and buttons as SHRUB draws them

- **Knobs like SHRUB's:** a flat slate top with a light line round its edge, a thick black ring with a dark track, an orange arc up to where the knob points, a small dot at each end, and a white pointer. Same size as before.
- **Buttons in SHRUB's own colours** (from its editor at shrub.audio): square corners, no outline, slate with grey-blue letters; on = near black with yellow letters.

### New in 1.4.8: flat buttons like SHRUB's

- **The buttons are flat, as on SHRUB:** nearly square, dark, with a thin outline.

### New in 1.4.7: click a key and SHRUB plays

- **The keyboard under the screen plays on SHRUB:** click a key with the mouse and you hear it. SHRUB takes the app's buttons and knobs but not its key presses, so for SHRUB the keys now send plain notes (following OCT- and OCT+).
- **Knobs that look like SHRUB's:** a dark face in a black rim, an orange arc to where the knob points, and a white pointer line, the same size as before.
- **Tube** in Studio Effects: a vari-mu tube compressor of our own, in the style of the RCA BA-6A (1951) broadcast limiter. Input, Recovery, Warmth, Mix, Level, and a needle meter.
- **Sound menu:** Berlin Bass (an FM fretless) under Basses, and four physically modelled bowed strings under Modeled strings: violin, viola, cello and double bass.
- **SHRUB macros:** "17. Song mode: arrange a whole song", for the new lesson of [FM-1 Academy's SHRUB course](https://aikellogg.com/#/shrub-course).

### New in 1.4.6: SHRUB's lesson macros follow the course

- **SHRUB macros, fixed:** the macros for lessons 1, 3, 11 and 15 now press GLO three times to reach GLOBAL (SHRUB's GLO goes VOICING, MAIN OUT, then GLOBAL: they stopped on MAIN OUT before). Thanks to John Ghadimi for spotting it.
- **"1. Get SHRUB on your FM-1"** is now the first lesson macro, as it is the first lesson of [FM-1 Academy's SHRUB course](https://aikellogg.com/#/shrub-course) (installing comes before the history).
- Also on Android **1.7.8**.

### New in 1.4.5: six woodwinds and eight synth basses in the Sound menu

- **Six woodwinds** (Sound › Get sounds…, then under **Woodwinds**): Alto Flute, Bass Flute, Contrabass Flute, **Low Flutes** (the three big flutes an octave apart on every key, for deep, dark chords), Cor Anglais and Bassoon. Made from scratch by a program, not one recording. Video: [6 New Woodwinds](https://youtu.be/8VSDkwWfaUw).
- **Eight synth basses** (under the new **Basses**): Model Bass, Funk Pluck, Sub Bass, Squelch Bass, Growl Bass, Pulse Bass, Rubber Bass and Fat Bass: the classic recipe, up to three oscillators into a Moog-style ladder filter, made from scratch. Set the FM-1 an octave or two down to play them where a bass lives.
- Each shows by its own name in the Sound menu. The sounds download in any version (they come from the online list); this version puts them in their families with proper names.
- Also on Android **1.7.7**, and playable with no app at [aikellogg.com/#/play](https://aikellogg.com/#/play).

### New in 1.4.4: the Juno Chorus

- **Juno Chorus** (Studio Effects, or press **J**): the famous stereo chorus of the Roland Juno-60 synthesizer (1982), on the FM-1's own sound, with any firmware. The Juno-60's three buttons: **I** (slow and wide), **II** (faster and deeper) and **I+II** (a quick shimmer). **Mix** sets how much chorus you hear and **Dry** how much of the plain sound; **Reset** goes back. It hears the FM-1's sound over its USB cable and plays it in stereo from the computer, so plug the FM-1 in with USB. Best: turn the FM-1's own volume down and listen to the computer alone. Kept for next time.
- On Android too: **1.7.6** has it in the Sound menu, with an **Amount** slider, on an Android tablet, a Fire Stick or an onn TV stick.

### New in 1.4.3: lesson macros for SHRUB, and a debugger under the bug

- **Macros for SHRUB, one for each lesson:** the Macros panel now has SHRUB's macros, named like the 16 lessons of FM-1 Academy's SHRUB course ("7. The filter", "3. Find your way around"), in three kinds: **Learn** (one per lesson), **Play** (play or stop, arp on or off, drums, live drum pads, octave down and up) and **Perform** (a filter sweep, a macro rise, start the beat). One click does the presses: each one glows gold, and with Speak on it's said out loud. No macro ever presses SAVE, and the knobs a macro turns go back where they were.
- **The Macros panel never looks cut off:** a solid scroll bar, and "more below" over the last button when there's more to scroll.
- **The bug button** (under the person button, top right): the debugger takes the window, with every message between the app and the FM-1 decoded, breakpoints, and the app's state. Macros are traced: each step shows in the log as "macro 7. The filter: press EDIT". Back with **Back to the Big Screen** or Esc. Dark, like the Big Screen (Light is one click away).
- **A protocol analyzer**, in the debugger: the bytes each way, each kind of message's share, and a check sum of the screen before and after every picture, so you see how many pictures changed nothing (on SHRUB V2.73, more than half of the screen's bytes), how many bytes each changed pixel took, and suggestions: send a row only when it changed, and for flash, RAM, the pool and sounds, our free [FM-1 Squeeze](https://aikellogg.com/#/squeeze) (developer-only parts, like the USB serial console, debug stats and crash history, aren't needed in a public build: the player never sees them). **Copy report** puts it all in text.
- **SHRUB found without asking:** SHRUB doesn't always say its name, so the app knows it by its pages, and its button lights and macros work from the first page.

### New in 1.4.2: room for two keyboards' sliders

- With two keyboards, the one on the right sits under the FM-1's buttons. When it's tight there, its little screen ("Ready") steps aside, so its Volume, Pitch and Mod sliders keep their height.

### New in 1.4.1: laid out like the real FM-1, with a bigger screen

- **As on the real FM-1:** MASTER, SELECT, PRESETS and ALGORITHM two by two left of the screen, with OCT- and OCT+ under them; KNOB 1 to 4 two by two on the right, with the twelve buttons under them in a rounded box, two rows of six. The piano keys sit alone under the screen, in their own rounded bed.
- **A bigger screen:** the settings fold away behind one **Settings** button, so the FM-1's screen is about twice as big. It stays square, in a dark rounded frame like the FM-1's own; in the simple view it has rounded corners and room at the bottom.
- **The buttons follow SHRUB:** SHRUB sends its screen but not its button lights, so the Big Screen now reads which page SHRUB shows and lights that page's button: GLO on VOICING or GLOBAL, EDIT on OSC A, OSC B or FILTER, and so on.
- **Clicks said out loud:** with Speak on, each button you click and each knob you turn goes gold for a moment and is said: "GLO clicked", "ALGORITHM, right, 1 click".
- **Thinner sliders** for your keyboard's Volume, Pitch and Mod.
- **Your keyboard's panel stays:** if the keyboard you picked goes away (unplugged, or the IAC Driver switched off), another plugged-in keyboard's panel shows instead of none.

### New in 1.4.0: a new look, as on the wooden Big Screen

- **Four groups:** the buttons at the bottom are sorted into Screen, Sound, FM-1, and Language and help, each with its name in gold.
- **Switches you can see:** a switch that's on is lit teal with a small green light, and switches never change size.
- **Real-looking controls:** faders like a MiniLab's, dark knobs with gold pointers, and buttons that light up yellow.
- **The figure button** (top right of the screen): just the FM-1's screen, as big as it goes, or the whole app. With several FM-1s, the simple view shows all their screens in a grid.
- Everything else works as in 1.3.75, with the same settings. Want the old look back? Download [1.3.75](https://github.com/pfkellogg/fm1-big-screen/releases/tag/v1.3.75).

### New in 1.3.75: 14 Guitars, Sieve, and effects that stop when you switch them off

**Guitars** (**Studio Effects** > **🎸 Guitars**): the FM-1's sound as a lead guitar, in the style of 14 players, each with its own drawn guitar: Jimmy (Jimi Hendrix), Carlos (Carlos Santana), Jeff (Jeff Beck), George (George Harrison), Keith (Keith Richards), Page (Jimmy Page), Edge (U2's The Edge), Buddy (Buddy Holly), Chuck (Chuck Berry), Eric (Eric Clapton), Stevie Ray (Stevie Ray Vaughan), Segovia (Andrés Segovia), B.B. (B.B. King) and Pete (Pete Townshend). We call it a baker's dozen. Pick one, or several at once (B.B. and George together, say); **Pedals** under a guitar opens its sliders. Best with a lead sound, one note at a time. The guitar styles are our own code, inspired by each player; no recordings of the artists are used.

- **FM-1 / Guitar** slider: all guitar (the default), the FM-1 plain, or a blend, on this computer.
- **Mute FM-1**: the FM-1's own speaker and headphones go quiet (its MASTER to 0), so you hear only the guitars. It needs SLOOP's **USB AUDIO** set to **FULL** (on the FM-1: hold HOME, SELECT to AUDIO, KNOB 2 to FULL), so the sound the guitars play from stays full. If it isn't, the app turns the FM-1 back up and tells you how. Click again, or quit, and MASTER goes back.

**Sieve**, a spectral gate inspired by BLEASS Spectral Gate: each frequency passes only while it's louder than the threshold, so only the loud part of the sound gets through. Auto, Tilt, Sharp, Attack, Release, Freeze and Delta. Our own code.

**Fixed:** on a Mac, a Studio Effect you switched off could keep playing in the background, so after a few on-and-offs the effects piled up and distorted. Every effect now stops when you switch it off.

**Languages:** English, Spanish and French are built in. Portuguese, German, Italian, Japanese and Russian are marked ⬇ in the Language menu: pick one and it downloads once (about 50 KB, from this repo's [lang](../lang) folder), then the app uses it. **Other language…** asks for yours. Speak talks in the language you picked.

This is a first pass: improvements and refinements to come. Watch it: [English](https://youtu.be/0iIhTzOu04s), [Español](https://youtu.be/fWfVJzHVLgE).

### New in 1.3.74: your keyboard follows the FM-1's OCT buttons

Press **OCT-** or **OCT+** (on the FM-1, or on the app's Lights strip) and the keyboard plugged into this computer (a Keystation, say) moves by the same octave, the way the FM-1's own keys do. Both together: back to normal. A note you're holding lets go where it was played, even if you change the octave meanwhile. A keyboard set to play an app sound isn't moved. Clicks in the app are counted exactly; a press on the FM-1 itself is followed by its lights (one octave up or down).

### New in 1.3.73: Floyd (now Wright), a tape echo (a Merry Christmas gift)

**Floyd** (the **Floyd** button in the bar), a 1960s British tape echo inspired by the WEM Copicat (Charlie Watkins's machine) and by Knightcat, the tape echo plugin by Jonathan Knightsnare. Floyd is our own code, written from how the machine works. A loop of tape runs past three playback heads, **S**, **M** and **L** (short, medium and long): each head you turn on is an echo. **Swell** sends the heads back round, darker each time, until the tape sings by itself (it never runs away). **Speed** runs the tape from half to double (the pitch slides while it moves), **Wear** adds wow, flutter and hiss, then **Echo** and **Level**. **Heads** shows the controls. Any firmware: it plays the FM-1's USB sound on this computer. Tip: hear only this computer. Merry Christmas, and happy holidays!

### New in 1.3.72: Studio (now Abbey), Studio Orchestra (with Eleanor Rigby Strings) and Studio Brass

**Studio** (the **Studio** button in the bar), inspired by the Waves Abbey Road Collection: the FM-1's sound through a 1960s London studio, with any firmware. **Tape** (warm tube tape: fuller lows, a softer top), **Compress** (a slow tube compressor that evens out loud and quiet notes), **Chamber** (a bright stone echo room), **Echo** (a tape echo blooming into the room) and **Level**. **Desk** shows the sliders. Tip: hear only this computer.

**Studio Orchestra** (in the **Sound** menu), inspired by Spitfire Audio's Abbey Road One: the free hi-res **Rich** instruments (GeneralUser GS) layered into a film orchestra in a big hall. Six sections: **Full Orchestra**, **Strings**, **Brass**, **Woodwinds**, **Choir** and **Eleanor Rigby Strings** (the 1966 close-miked string octet: four violins, two violas and two cellos, solo instruments with almost no room, so every bow stroke bites). The sections always show in the Sound menu; clicking one turns the orchestra on. Needs Rich (**Get sounds**).

**Studio Brass** (in the **Sound** menu), inspired by Arturia's Abbey Road Brass: Rich's trumpets, trombones, French horns and brass section, layered. **Brass knobs** opens a panel with eight knobs (**Brightness**, **Timbre**, **Time**, **Movement**, **Chorus Mix**, **Phaser Mix**, **Delay Volume**, **Reverb Volume**) and a master **Bass**, **Mid**, **Treble** and level. Drag a knob up or right; double-click puts it back. Needs Rich.

**The FM-1's own sound turns down properly** with a sound from this computer picked: a keyboard remembered from before but not plugged in no longer keeps it up.

### New in 1.3.71: the BBD Resonator

**BBD Resonator** (in the **Sound** menu, built in, nothing to download), inspired by the Morphor ECHON 6: six voices, each an exciter (a burst of noise, a saw or a pulse) ringing a bucket-brigade delay line, darkened and gently driven the way BBD chips are, so it rings like a string, a pipe or a struck bar. Five settings: **Pluck**, **Airy Flute**, **Bowed Strings**, **Struck Bar** and **Dark Drone**. The FM-1's keys and your keyboard play it, out of this computer's sound, with any firmware. A **BBD** button appears beside the track buttons.

**A keyboard set to play this computer's sound** goes back to the FM-1 when no sound from this computer is picked (before, it played nothing).

### New in 1.3.69: a Sampler, a truer Leslie, keys that follow the track

**Sampler** (the **Sampler** button at the bottom of the main screen; before 1.4.33 it was in the bar): 16 pads in a window of their own beside the FM-1's screen, which stays big. A built-in kit (drums, bass, stab, pad, a loop and a sliced loop), made inside the app, nothing to download. Every pad plays four ways: **One-shot**, **Loop** (always in time with the tempo, starting on the bar), **Slice** and **Keys** (up and down the keyboard). 16 steps for every pad, 4 patterns that change at the end of the bar, swing, accents and step recording; a mixer (level, pan, mute, solo, echo and room sends) with a ping-pong echo and a room in time with the beat. **Record the FM-1** straight into a pad (free, or 1, 2 or 4 bars), or **Auto-sample**: the app plays the FM-1 note by note and records each one, so a pad plays the FM-1's sound up and down your keyboard. Drop in your own WAV files. Keys 1234 QWER ASDF ZXCV play the pads, Space plays and stops; the FM-1's keys and your keyboard play the selected pad (or C2 to D#3 the 16 pads). The kit is kept between runs. Tried on a Mac with a real FM-1 (SLOOP); the Windows and Linux builds carry it too. Video: https://youtu.be/qZkq1Sz6Jxg

**Leslie, a truer cabinet:** a steep crossover, the horn's honk and top roll-off, the wooden box's thump, and two microphones each hearing the horn and the drum at their own distance plus the back wall. Tip: hear only this computer (the FM-1's own output hides the spin).

**On-screen keys follow the selected track** on SLOOP-family firmware, as your real keyboard already did.

### New in 1.3.68 (a pre-release): several FM-1s, colour-coded

With two or more FM-1s plugged in, each has **its own colour**: its tab, the label over its screen and its border in Side by side all match, so you can tell your synths apart at a glance. Right-click a tab or a screen to choose its **colour** (eight easy-to-tell-apart ones, or any), its **border** (none, thin, medium, thick) and a **name** ("Drums", "Bass"…). The app remembers them for each FM-1. The one you're working with has a yellow ring and ▶ on its tab. ⚠️ Tried with one real FM-1 plus pretend ones; with just one FM-1 nothing changes.

### New in 1.3.67: the Spyglass's wave shows how loud the sound is

The Spyglass draws a loud sound full height and a quiet one smaller. A sound too faint to hear (a note stuck at the softest velocity, the line's hiss) shows no wave at all. Before, every sound was stretched to full height, so one nobody could hear looked like a note playing.

### New in 1.3.66: the Shimmer and Double sliders stay

Shimmer's and Double's sliders now stay in the bar until you click **Buttons**. Before, they went away 4 seconds after the mouse stopped moving.

### New in 1.3.65: Shimmer, the cinematic sound out of the box

**Shimmer** (in the bar, beside Double) puts the FM-1's sound in a big, glowing space, with any firmware and nothing to buy: a **shimmer reverb** whose tail climbs an octave as it fades, and **echoes that bounce left and right**. It's the "Blade Runner" sound players get in a music program with two paid plug-ins (a shimmer reverb and a ping-pong delay). Like Double, the FM-1's USB sound comes in and only the effect plays on this computer's sound, so you hear the FM-1 itself plus the space around it. **Sliders** (remembered): **Space** (how long it rings, 1 to 15 s), **Shimmer** (how much climbs the octave), **Echo** (time between bounces, 0 for none), **Level**.

### New in 1.3.64: the Keystation's own buttons work the FM-1

On a Keystation 49 MK3, the buttons on its top left now do something on the FM-1, not only light up on screen: **Play**, **Stop** and **Rec** start, stop and record; **Up** and **Down** turn SELECT (on SLOOP's main page that's the tempo; on other pages it moves along the choices); **Left** and **Right** turn PRESETS (the sound before or after); the **middle** button presses SEL. The panel's little screen says what each one moved.

### New in 1.3.63: finds the FM-1 every time

If the FM-1 or your keyboards weren't found when the app opened (this can happen right after an update or after another copy quits), the app now keeps looking every second instead of saying "FM-1: not found" until restarted.

### New in 1.3.62: each keyboard its own sound

Video: [FM-1 Big Screen - Features](https://youtu.be/xZdgauVCSk4) (one track per keyboard, the app's sitar, Ableton Live,
FL Studio and GarageBand playing the FM-1 track by track, and FM-1 Knobs). Also in [Español](https://youtu.be/Lg2SYPOCkr4), [Deutsch](https://youtu.be/XmeniVWFvqc) and [日本語](https://youtu.be/BZkk6NAmtUo); [Short](https://youtube.com/shorts/nabxU0B1HXI).

- **Each keyboard plays its own sound.** In each keyboard's panel beside the FM-1 screen, the buttons **1 2 3 Dr**
  pick the FM-1 track it plays: on SLOOP, channel 1, 2 and 3 play tracks 1, 2 and 3 (AIK GRAND, WURLI, TAJ MAHAL
  here) and channel 10 the drums. With a sound from this computer picked in **Sound** (Violin, say), a fifth button
  plays that sound instead, on this computer only. Over the buttons it says where the sound comes from: *Plays: FM-1
  track 1*, *Plays: Violin (this computer)*. Tap the lit button again to go back to the Keys menu's channel. The same
  choice is at the top of **Keys**. Remembered. While a keyboard plays one of the FM-1's tracks, the FM-1 stays up even
  with a sound from this computer on.
- **Two keyboards plugged in: both panels, always**, one each side of the screen, nothing covering the screen. One
  keyboard: one panel. A keyboard plugged in shows at once, before you play it; unplugged, its panel goes.
- **Each keyboard's name in a brass frame**, over its panel and at the top of its little screen (*Keystation*,
  *Arturia*).
- **How each sound from this computer is made, and its memory:** on the bar, a gold level and a line such as
  *Violin 23.6 MB · recorded notes, like tape* (35 recorded notes, one per key), *Rich 30 MB · SoundFont + synth*, or
  *FM, recorded ahead*. Point at it for the whole story and how many notes are sounding.
- In **Keys**, *Send on* (the channel) is a small menu of its own.
- **Panels fit a small window:** a slimmer little screen, the Keystation's transport buttons only when there is room,
  the MiniLab's knobs scaled down (faders only with room), never over the track buttons.
- **Your music program plays the FM-1, track by track.** On SLOOP a MIDI channel is a track (1, 2, 3 = tracks 1, 2,
  3; 10 = drums), so Ableton Live, FL Studio or GarageBand can send each part to its own FM-1 track over USB. A part
  sent to the **IAC bus** plays a sound from this computer (the Sitar, say) once you give the IAC bus its own sound in
  Keys: Live's fifth track played the app's sitar in the video.
- **FM-1 Knobs comes with FM-1 Big Screen, at no charge** (it was $15 on its own): the FM-1's knobs (select,
  algorithm, the four big knobs, presets, master) inside Ableton Live 10 and 12, FL Studio and GarageBand. The
  GarageBand/Logic plug-in now has a **TRACK** setting (1, 2, 3, or 10 for drums), so each GarageBand track plays its
  own FM-1 track.

### New in 1.3.60 and 1.3.61: Big Screen version 2 with a panel, two keyboards, old tunings

Watch it: [FM-1 Big Screen - The New Way](https://youtu.be/wbFrQYOAYTk) (2:48): whole frames, knobs that talk back, two keyboards, old tunings.

- **The screen goes out a new way** (David Konsumer's version 2, with SLOOP's new Big Screen build). Before, the FM-1
  sent its screen in pieces with nothing to say when a picture was finished, so you could catch half of one. Now SLOOP
  sends each line it redraws, packed small, and then says **"frame done"**: the app shows only whole pictures. The
  FM-1's lights, the keys you click and the knob turns go the version 2 way too, in the same stream.
- **Two-way knobs.** The FM-1 now tells the app what its four knobs are for and what they're set to (SWING 0,
  LEVEL 100, …): the names show in yellow under the big knobs, and when you turn a real knob, its big knob turns with it.
  Its MASTER knob too.
- **Every keyboard plugged in plays** (Keys menu, on by default): a MiniLab and a Keystation together, say.
- **The panel follows your hands.** The panel beside the screen and the spyglass show the keyboard you played last.
  Play both within a few seconds and both panels show, one each side, each with its own little screen. Each keyboard's
  sliders and knobs are remembered while the other shows, and the next time the app starts.
- **Old tunings** on the bar: **Tuning** (Regular, Stretched, Rick's flavor, Adaptive, and BIG SCREEN CLASSICAL's six:
  Werckmeister III, Kirnberger III, Vallotti, Meantone, Pythagorean, Just in C) and **concert pitch** (A = 415, 430,
  432, 440, 442, 443 or 466 Hz) for the app's own sounds (the AIK Piano, the Mellotron sounds). The spyglass's Hz follows
  them, and the AIK Piano's recordings are now pitch-corrected, so what you hear is within 1 cent of the number shown.
  (The FM-1 itself plays in regular tuning, A 440: when you hear the FM-1, the spyglass shows that.)
- **The bar stays on** (no more Buttons button), with a small **FM-1 screen** brightness slider in it.
- **Each keyboard listed once** (1.3.61): a device the system lists twice (after a replug, or a firmware that restarts
  its USB) shows once in Keys.

Tested on a real FM-1 with the SLOOP 2.8.5 version 2 build (both keyboards, a real knob turn followed, key presses,
remote knob turns). Not tested yet: Windows and Linux.

### Speak the screen (for blind and low-vision players)

Click **Speak** (or press **V**) and the app reads the FM-1's screen out loud. The whole screen is read once,
then only what changes: turn to a new sound and you hear its name, nothing else. Press **R** to hear the whole
screen again. With VoiceOver on, it speaks through VoiceOver, in your own voice and speed.
Speak stays on: if it was on when you closed the app, it is on again the next time you open it (new in 1.3.51).
The very first time on a Mac it takes about a minute to get ready (it says so); after that it reads in a moment.

On a Mac the words are found by the Mac's own text recognition, on your computer: nothing is sent anywhere.
Firmwares that send their sound's name (like BIG SCREEN CLASSICAL) have it said the moment it changes.
On Windows (from 1.3.50) the words are found by Windows' own text recognition, and with Narrator, NVDA or JAWS running
it speaks through your screen reader; otherwise in Windows' voice. On Linux it reads the screen with Tesseract when
it's installed (`sudo apt install tesseract-ocr`), through Orca when it's running, else `spd-say`; without Tesseract,
only the sound names are spoken.

### Volume Clamping: kids can't blast it (new in 1.3.55)

The FM-1 is loud, and its MASTER knob is easy to turn all the way up. **Volume Clamping** sets a top limit: MASTER's
whole travel is spread over 0 up to the limit, so the FM-1 is never louder than that, whoever turns the knob. It's kept
on the FM-1 itself, so it's still there after a power-off and with no computer plugged in.

- **From the app:** the **Volume clamping** menu in the bar (after Screen): **OFF**, or **10%** to **95%** in steps of 5.
  The menu only shows when the FM-1's firmware has Volume Clamping.
- **On the FM-1:** hold **ENV + LFO** for a second, then turn **MASTER**: the screen shows **VOL CLAMP nn%**; let go to
  set it. MASTER all the way up turns it **OFF**.
- **A red light:** while it's on, the app shows a red **"Volume clamping on: nn%"** (also when the bar is hidden), and the
  FM-1's **PLAY** button glows dim red (drawn red on the app's Lights strip too). Change it on the FM-1 and the app follows.
- **Firmware needed:** our [SLOOP Big Screen build](https://aikellogg.com/#/bigscreen-fws) with Volume Clamping
  (SLOOP 2.8.5 by isod89; Volume Clamping is our addition). It caps the speaker and the 3.5 mm output; the USB audio
  stream to a computer is not capped.

Video: [Volume Clamping: Kids Can't Blast It](https://youtu.be/Mkve1UoV2so)

### Macros: one click for jobs that take many presses (new in 1.3.54)

Click **Macros** in the bar (or press **K**) and a window opens beside the big screen (never over it), as tall as
the app, with one-click jobs for the firmware on your FM-1. Each one does what would take several presses, held
buttons or menu dives on the FM-1 itself. The app says "Done" when a macro has finished. Hover over a macro to see
what it does and where in the firmware's manual that comes from.

For **SLOOP** there are 72, under headings:
- **Play**: play or stop, back to the tracks, undo, redo, fill the next bar.
- **Tempo and click**: tempo 80 / 90 / 100 / 110 / 120 exactly, tempo up or down 5, swing off / 25 / 50, the metronome
  off, on, or only while recording.
- **Mix**: mute or solo track 1–4, the selected track's level (full, 100, half).
- **Arpeggiator**: up, down, up and down, random, off; hold on and off.
- **Key, scale and chords**: the song's key (C, D, E, F, G, A), the scale (chromatic, major, minor, pentatonic, blues),
  one-finger chords (triads, 7ths, power, off), the octave back to 0.
- **Pattern**: the selected track's length, 8, 16, 32 or 64 steps.
- **MIDI**: tracks 1–4 on channels 1–4, the drums on channel 10.
- **Sections** and **Save and clear**: play or save section A–D, save the sound to user slot U31 or U32, clear the
  pattern, reset the sound, a new project. These change or erase what you've made, so they ask first
  (**Yes, do it** / **Cancel**).

Settings are set straight to their value through SLOOP's own editor messages, so a macro always lands on the
right choice (SLOOP's menu choices wrap round, so turning a knob a number of clicks can't promise that). Buttons
and keys are pressed the way you'd press them. All 52 macros that can be read back were checked on a real FM-1
(2026-12-12) with `tools/sloop_macro_test.py`, which runs them, reads each result back from SLOOP, and puts every
setting back. Other firmwares get their own list as it's written: a list is one small text file in `macros/`
([how to write one](../macros/README.md)).
Video: [One Click Instead of Many Presses](https://youtu.be/X-9_XVQMpP8) (in German: [Ein Klick statt vieler Tastendrücke](https://youtu.be/U_0YZ5yzuaE)).

### Birds of the World (new in 1.3.52)

For the free [BIG SCREEN BIRDS OF THE WORLD](https://aikellogg.com/birds/) firmware (27 of the world's most beautiful
bird songs, traced from real recordings; [source](https://github.com/pfkellogg/fm1-birds)). With a Birds FM-1 plugged in:

- **Get bird pack** (in the bar, or **Sound › Get sounds… › Birds of the World**, about 6 MB): each bird's real
  recording, its photo and its names. All from Wikimedia Commons (public domain, CC0, CC BY or CC BY-SA); who made each
  one is in the pack's `CREDITS.md`.
- **REAL:** press **SEL** on the FM-1 and this computer plays the bird's real recording, the very stretch the FM-1's
  whistles were traced from, so you hear the difference.
- **The spyglass shows the bird** on the FM-1's screen: its photo, its rank and its English and Spanish names.
- **Upload bird song…:** pick any recording of a bird; it's traced into whistles and sent to the FM-1, which keeps it as
  **YOUR BIRD** (OCT+ after #27). SEL then plays your own recording.

### The Lookout (new in 1.3.40)

**Nobody waits.** Open the app with nothing plugged in and it plays at once:

- **No synth?** The built-in **AIK Piano** plays what your keyboard plays, out of this device's speakers. It's a grand piano inside the app: the Salamander Grand Piano, the same recordings as our free FM-1 piano AIK GRAND.
- **No MIDI keyboard?** A **keyboard on the screen** (two octaves, black keys too): click or touch it.
- **An FM-1 but no MIDI keyboard?** **Lights** comes on by itself: the FM-1's own keys, under its screen, light up blue
  as you play them (Big Screen firmwares with Key Lights). It goes off again when a keyboard is plugged in, unless you set it yourself.
- **Four AIK Piano flavors** (the **Sound** menu, at the bottom, any time; or the **AIK Piano: … ›** button on the Lookout screen; remembered). They tune the built-in **AIK Piano** and the **AIK Grand Piano** sound
  (the Sound menu's piano, which plays with the FM-1), and the spyglass says which ("AIK Piano · Rick's flavor"):
  - **Regular**: equal temperament, today's tuning.
  - **Stretched**: like a piano tuner leaves a real piano, the lows a little flat and the highs a little sharp (the Railsback curve).
  - **Rick's flavor**: quarter-comma meantone on C, for Rick Doss, whose favorite it is: pure major thirds, sweet in C and nearby keys, and the G#–Eb "wolf" fifth.
  - **Adaptive** (pure in every key): it follows what you play, like Rick's Roland: the notes you hold are found as a chord
    and tuned pure from its root, thirds and fifths pure in every key, no wolf. The root stays at equal temperament, so
    the piano never drifts; a held note glides the few cents to its new place when the chord changes.
  A4 stays at 440 in all four. Hear the first three: https://youtu.be/MuuqBqdE2Kc
- **The Lookout:** the app keeps watching. Plug in an **FM-1** or **any USB synth** and a big **"New hardware synth found"**
  fills the screen for a few seconds; the synth is added to what your keyboard plays (the Sound menu to change). Plug in a
  keyboard and **"New MIDI keyboard found"** says so, and the keyboard on the screen steps aside.
- "How to plug in an FM-1 ›" opens the step-by-step page whenever you want it.

## Download

Click the file for your computer. These links always give the newest version.

**Two versions: Basic and Max.** From 1.3.20 every computer has both. Pick one; either can replace the other later.

- **Max (with Mellotrons)**: everything, with a Mellotron's **flute, strings and choir built in**, ready to play from the
  FM-1's keys. About 35 MB (Linux 48 MB).
- **Basic**: bare bones, just the big screen, the spyglass and the built-in piano. About 8 MB (Linux 20 MB). No Mellotron sounds
  inside, but it can **download them** (and every new one we make) whenever you want: **Sound › Get sounds…**.

In the files, Basic is the one ending in **-lite**.

| Computer | Max (with Mellotrons) | Basic | First time you open it |
|---|---|---|---|
| Mac (Apple silicon and Intel) | [**FM-1-Mirror-mac.zip**](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-mac.zip) | [**FM-1-Mirror-mac-lite.zip**](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-mac-lite.zip) | Double-click the zip to unzip it, drag **FM-1 Big Screen** (the app, with the FM-1 Big Screen name) to Applications and open it. It isn't from the App Store, so the first time macOS may refuse: open **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to FM-1 Big Screen. |
| Windows 10 and 11 | [**FM-1-Mirror-windows.exe**](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-windows.exe) | [**FM-1-Mirror-windows-lite.exe**](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-windows-lite.exe) | Double-click. If Windows says "protected your PC", click **More info → Run anyway**. |
| Linux | [**FM-1-Mirror-linux**](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-linux) | [**FM-1-Mirror-linux-lite**](https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/FM-1-Mirror-linux-lite) | `chmod +x` the file and run it. |
| Android (tablet, phone, Fire Stick or onn TV stick) | [**FM-1-Mirror-Spyglass-android.apk**](https://github.com/pfkellogg/fm1-big-screen-android/releases/latest/download/FM-1-Mirror-Spyglass-android.apk) (Basic: [**-lite.apk**](https://github.com/pfkellogg/fm1-big-screen-android/releases/latest/download/FM-1-Mirror-Spyglass-android-lite.apk)); the app's page is [FM-1 Big Screen + Spyglass](https://github.com/pfkellogg/fm1-big-screen-android), also in Basic and Max (from 1.5.0 also Android 7.1 and a Fire TV Stick 4K, with a built-in piano; from 1.5.4 it also finds an FM-1 running Erik37) | Its own page, with the download and how to plug it in. |

**Several FM-1s at once?** ⚠️ **Not thoroughly tested yet.** That's [1.3.33, a pre-release](https://github.com/pfkellogg/fm1-big-screen/releases/tag/v1.3.33) (tried with one real FM-1 plus pretend ones, not yet with two real FM-1s). **If you have just one FM-1, use the downloads above** (the latest release, 1.3.32). Tell us how several FM-1s go.

> **Not the green "Code" button.** GitHub's green **Code → Download ZIP** button at the top of this
> page gives the app's source code (a folder called `fm1-mirror-master`), which doesn't run. Use the
> links above, or **Releases** on the right of the page.

Plug the FM-1 into the computer with a USB **data** cable (some cables only charge), turn it on, and
open FM-1 Big Screen.

**On Android:** see [FM-1 Big Screen + Spyglass](https://github.com/pfkellogg/fm1-big-screen-android).

## The sounds (45, and Rich)

**Sound › Get sounds…** lists every sound, each to download on its own, or **Get all** flute, strings, choir, shakuhachi, flugelhorn, trumpet, violin, brass, sitar, French horn, harmonica, alto sax, clarinet, oboe, accordion, vibraphone, triangle, Tibetan bells (tingsha) and Triangle Bells (FM: the triangle frequency-modulated by the Tibetan bells), five more FM sounds: FM Electric Piano, FM Tubular Bells, Glass Choir (the choir modulated by the Tibetan bells), Crystal Strings (the strings by the vibraphone) and Glass Harmonica (the flute by the vibraphone), the Taj Mahal Flute, six woodwinds (Alto Flute, Bass Flute, Contrabass Flute, Low Flutes: the three big flutes an octave apart, Cor Anglais and Bassoon) and eight analog-style synth basses (Model Bass, Funk Pluck, Sub Bass, Squelch Bass, Growl Bass, Pulse Bass, Rubber Bass, Fat Bass: up to three oscillators into a Moog-style ladder filter; play them with the FM-1 an octave or two down), all
Mellotron-style tape sounds made from scratch by programs (no recordings: free to use in your own music), the **AIK Grand Piano**
(made from the [Salamander Grand Piano](https://github.com/sfzinstruments/SalamanderGrandPiano), a Yamaha C5 recorded by Alexander Holm,
CC-BY 3.0), and **Rich**
(GeneralUser GS by S. Christian Collins, from our own copy).

**Or download them in a browser:** each sound's zip, or [everything in one file](https://github.com/pfkellogg/fm1-big-screen-android/releases/download/sounds-7/fm1-big-screen-sounds.zip)
(about 350 MB). From 1.3.31 FM-1 Big Screen finds them in your **Downloads** folder by itself when it starts (and when
you open Get sounds…) and adds them to the Sound menu: nothing to unzip.

**Or play them with no app at all:** [aikellogg.com/#/play](https://aikellogg.com/#/play): plug in the FM-1, click Connect
(Chrome or Edge), and play; pick several sounds to layer them.

## How it works, in plain words

The FM-1 doesn't normally tell a computer what's on its screen. So the FM-1 needs slightly different
firmware (the software inside it) that does.

- **M-VAVE's Open firmware.** In October 2026 M-VAVE made the FM-1's firmware *open*: they published
  its source code so the community can improve it, plus a free web page, the
  [FM1 Workbench](https://open.m-vave.com/fm1-workbench), that installs it. That's called "Official
  Open firmware", and it's M-VAVE's own.
- **FM-1 Big Screen firmware.** This is M-VAVE's Open firmware with one small addition: while FM-1
  Mirror is running, the FM-1 also sends its screen to the computer over the same USB cable it already
  uses for MIDI. When nothing is asking, it sends nothing, and the FM-1 plays exactly as before.
  ([The source code and what changed.](https://github.com/pfkellogg/fm1_open/blob/screen-out/BIG_SCREEN.md))
- **FM-1 Big Screen** asks for the screen about once a second and draws it big.

Everything else about the FM-1 is M-VAVE's Open firmware: its sounds, sequencer and menus.

## Setting it up

FM-1 Big Screen walks you through this itself. Open it with the FM-1 plugged in and it tells you which
firmware your FM-1 has and what to do next.

**If your FM-1 still has the firmware it came with (most FM-1s), it's two steps:**

1. **Put M-VAVE's Official Open firmware on it, on M-VAVE's own page.** In Chrome or Edge, open the
   [FM1 Workbench](https://open.m-vave.com/fm1-workbench) and go to **Device update**.
   Open **Recovery & force update**, tick **Force flash (migrate from other firmware)**, click
   **Connect device**, tick **I have backed up…** and click **Force flash**. Allow MIDI access if
   Chrome asks. It takes about two minutes and the FM-1 restarts by itself.
   - This replaces the FM-1's sounds with M-VAVE's factory sounds. If you made your own, save them
     first: the page's **Projects & sounds** tab can read and export each group of 32 voices as a
     `.syx` file, and load them back afterwards with **Replace this group…**.
2. **Install Big Screen from FM-1 Big Screen.** Back in FM-1 Big Screen, click **Install Big Screen…**, then
   **Install now**. A progress bar shows how it goes; it takes a minute or two and the FM-1 restarts
   by itself. Your sound library stays (save any unsaved work on the FM-1 first, as with any update).

![Installing from FM-1 Big Screen](installing.png)

**If your FM-1 already runs M-VAVE's Open firmware**, only step 2.

**On Android**, step 2 works the same in FM-1 Big Screen + Spyglass. Step 1 is easiest on a computer: the
workbench page needs Chrome or Edge, and then the FM-1 goes back on the tablet for step 2.

Keep the FM-1 plugged in and turned on while either step runs. On Windows, close other music apps
that use the FM-1 first (Windows lets only one app use a MIDI device at a time).

## Going back is easy

Nothing here is permanent, and you don't need FM-1 Big Screen to undo it. M-VAVE's own
[FM1 Workbench](https://open.m-vave.com/fm1-workbench) can put either of their firmwares back,
whenever you like, the same way as step 1:

- **Back to M-VAVE's Official Open firmware:** Device update → tick **I have backed up…** →
  Connect device → **Start update**.
- **Back to the original firmware the FM-1 came with:** Device update → **Recovery & force update**
  → **Restore original V15** → Connect device → tick **I have backed up…** → **Install original V15**.
  That also puts back the 128 factory sounds.

If an update is ever interrupted (a cable pulled out, the computer asleep, the computer losing the
FM-1 while it restarts into its updater), nothing is broken: the FM-1 waits in its updater for the
rest of the firmware. Plug it back in if it came out and open FM-1 Big Screen: it says **The FM-1 is
waiting in its updater** and **Finish installing Big Screen** carries on from there. M-VAVE's page,
or M-Upgrade, can finish it too.

If the computer keeps losing the FM-1 during Step 2:

- Close every other app that uses the FM-1 first (a DAW, Synth Spyglass, M-VAVE's page in a browser
  tab). On Windows only one app can use it at a time, and the FM-1 reappears under a new name partway
  through the update, so another app can grab it.
- Plug the FM-1 straight into the computer, not through a hub, with a USB data cable.

Coming from M-VAVE's **V16** firmware: the FM-1 keeps V16's updater, which names itself `ota-FM-1_016`. FM-1 Big Screen
1.3.0 / FM-1 Big Screen + Spyglass 1.4.0 and later find it; **older versions looked only for V15's updater**, said the
connection was lost partway through Step 2, and left the FM-1 waiting in its updater (M-Upgrade or M-VAVE's page
finishes it). With an older version, put the original V15 back first (Recovery & force update › Restore original V15).
Thanks to a viewer who reported it.

Tested on a real FM-1 that had been on V16 (2026-11-04): V16, then Official Open, then FM-1 Big Screen 1.3.0 installed Big Screen with no lost connection. Installing Big Screen replaces V16: V16 is closed source, so the screen can't be added to it. The results, and two M-Upgrade problems with their fixes, are in [docs/V16-TEST.md](V16-TEST.md). Watch it: [Every M-VAVE FM-1 Firmware Explained, and What Happened When We Tested V16](https://youtu.be/WOjvFdw5KMA).

If M-Upgrade says "invalid device information", unplug other MIDI gear such as a 2-port keyboard, then restart M-Upgrade.

## Using FM-1 Big Screen

- **F**: full screen (Esc to leave). Drag the window to another monitor or a TV first if you like.
- **M**, or **Hide mirror** in the bar: hides the FM-1's screen, to keep only the spyglass. **Show mirror** brings it back.
- **S**, or **Smooth: off / on** in the bar: takes the jaggies off the FM-1's text and lines (on to begin with, every time FM-1 Big Screen starts). It's a smoothed copy, so turning it off shows exactly what the FM-1 sends. From 1.3.9 it's smooth *and* sharp: a Lanczos enlargement and a sharpening, so letters stay crisp, also on firmwares that shade their screens with dots (Erik37); 1.3.10 sharpens more firmly.
- **Looks**: Color, Bright color (lifts dark text and lines, like purple on black, so they can be read; from 1.3.16 it leaves pictures, panels and dotted backgrounds in their own colours, so Erik37's piano isn't washed out; from 1.3.56 it leaves near-black backgrounds dark, so PERF-1's filter and LFO graphs don't turn grey), Yellow on black, White on black, Black on white.
- The button bar stays on (from 1.3.60; before, it hid after a few seconds).
- **FM-1 screen** (new in 1.3.53; from 1.3.60 a small slider in the bar, its name above it): dims **the FM-1's own little screen**: 100%, 50%, 25% or
  12%, each step half the light of the one above, kept and set again whenever the FM-1 starts. **Match the FM-1**
  (right-click the slider) dims the FM-1's picture in this window the same way. It shows with the Big Screen
  builds on aikellogg.com made from 2026-12-10 on: they draw every pixel darker on its way to the FM-1's screen, so
  any level works, with no flicker. (Blinking the backlight, the other way, barely dims it: the FM-1's backlight stays
  lit through short gaps and switches itself off, until a power-off, after longer ones. We measured it with a camera.)
- When a newer Big Screen firmware comes with a new FM-1 Big Screen, a button offers to update the FM-1.
  Bluetooth needs the Big Screen build from FM-1 Big Screen 1.2 or later: an older one sends its screen
  over USB only.
- **Your keyboard's own controls, beside the FM-1's screen** (1.3.59): a **MiniLab 3** is taken by itself when it's
  plugged in (pick another keyboard and it stays off until it's plugged in again), with its 8 knobs and 4 sliders on the
  left and, on the right, big, what was touched last and its value, as on its little screen. A **Keystation** shows its
  volume slider, pitch and mod wheels, and Stop / Play / Rec for the FM-1. They follow the real ones, and can be dragged.
  From 1.3.64 the Keystation's own buttons work the FM-1 too: Play / Stop / Rec, Up and Down turn SELECT, Left and
  Right turn PRESETS, the middle one presses SEL.
  Watch it: [Your MIDI Keyboard's Knobs Beside the Screen](https://youtu.be/t82dDfEfYfU) (2:13), or the
  [44-second Short](https://youtube.com/shorts/f-JgMmpTZGg).
- **Keys**: a keyboard plugged into the computer plays the FM-1 through FM-1 Big Screen. It's picked by
  itself (a keyboard first, not an audio interface's MIDI port); choose another (or **None**) in the
  Keys menu. **Send on** picks the channel: **channel 1** by default, where the FM-1 listens (a keyboard
  knocked onto another channel would be silent); another channel for a firmware that listens there
  ([ChoralRoot's MIDI Keys](https://github.com/pfkellogg/ChoralRootFM1/blob/big-screen/BIG_SCREEN.md#playing-it-from-a-usb-keyboard),
  for its chord engine); or **as they come**. SysEx is never passed on. If another app (MIDI Bridge, Synth
  Spyglass) also plays the FM-1 from the same keyboard, set Keys to **None**, or you'll hear notes twice.
  **The show goes on** (since the 2026-11-10 source): the keyboard opens with or without an FM-1, so the spyglass
  shows what you play even before the FM-1 is plugged in, and plays the FM-1 the moment it arrives (FM-1 Big Screen
  looks every second). With the spyglass on, no "Waiting" panel covers it: a line says the FM-1's screen shows
  when it's plugged in. With the spyglass off, the panel says **No FM-1 yet**.
- **Spyglass**: a round brass eyepiece over the screen with the note or chord you play (the pitch to one decimal, "C4 261.6 Hz"), on a staff,
  and how hard you hit the key. On top of it, the **sound playing** (`T1 FM6 ICE BELL`), when the firmware
  says it: [JIANT FM + Big Screen](https://github.com/pfkellogg/JIANT/blob/big-screen/BIG_SCREEN.md) and
  [Melodee + Big Screen](https://github.com/pfkellogg/melodee/blob/big-screen/BIG_SCREEN.md) do, others don't yet (then there's nothing on top). Drag it to move it; drag the brass grip on its rim, or scroll over it, to resize it; **Spyglass** in the
  bar puts it away. **Float** lifts it out of the window into one of its own, see-through and on top of other windows, and it keeps going when FM-1 Big Screen is minimized. The FM-1's own keys show too, once **KEY OUT** is on: on the FM-1, press **SEQ**,
  turn **ALGO** to page **6/8 MIDI TRACK**, and turn **K4 (KEY OUT)** to **ON** (K3, OUT PORT, on
  USB+BLE).
  From 1.3.2 a note or chord clears 3 seconds after the last key comes up, leaving empty staves over "play a note".
  From 1.3.6 the glass is clean (no dot of light at its top left), and the Mac app has its own icon.
  From 1.3.7 the Mac app keeps its own icon in the Dock while it runs (before, it turned into an "e").
  From 1.3.8, with the spyglass floating, a click on the Dock icon brings back the minimized FM-1 Big Screen window (before, only the spyglass came back).
  From 1.3.13, with a community firmware's regular release (SLOOP, JIANT FM, Melodee, ChoralRoot, Skiff, Erik37, NACHTFAHRT, LOOM-8), FM-1 Big Screen names it and says what to do: install its Big Screen version (a button opens its download page), since the regular release doesn't send its screen.
  From 1.3.12 the Mac window's title bar is solid, so its "FM-1 Big Screen" title is clear (before, it was drawn over whatever was behind the window), and Smooth is on every time FM-1 Big Screen starts.
  From 1.3.3 it also shows the **waveform** of the FM-1's real sound beside the staff, over USB (not Bluetooth). A Mac asks once to use the microphone, because it counts any audio input as one: FM-1 Big Screen listens only to the FM-1. It finds the FM-1's sound by its name, also, from 1.3.11, when a community firmware names it after itself (Erik37's is "ERIK37"; SLOOP, Skiff and LOOM-8 too).
- **Mellotron**, from 1.3.18 (and Android 1.6.8): the **Sound** menu in the bar (from 1.3.26; before it, the Mellotron button) picks a built-in Mellotron's **flute**, **strings** or **choir** (remembered). The FM-1's own keys play it (its KEY OUT on; SLOOP sends its keys as it comes), and so does a keyboard plugged into the computer: while the Mellotron is on, the keyboard's notes play it instead of the FM-1 (its knobs and pedal still go to the FM-1). The sound comes out of the computer (the default output, never the FM-1's own USB audio). Like the real one, every key has its own 8-second tape strip (35 keys, G2 to F5) that runs out if held longer, with no velocity; the spyglass shows who's playing ("FM-1 → Mellotron flute", or the keyboard's name from 1.3.19, "Keystation 49 MK3 → Mellotron strings") and the Mellotron's real waveform. **Mellotron sounds** (from 1.3.20): **Sound › Get sounds…** for the list of sounds online; click **Download** next to one, or **Remove** next to a downloaded one. New sounds are added to that list (in the Android repo's sounds/sounds.json), so they arrive without an update; the app goes online only for that list and those downloads. To record a demo, `FM1_MELLOTRON_OUTPUT=BlackHole` (any part of an output's name) sends the Mellotron to that output without changing the Mac's sound settings. Why in the app and not in the FM-1: the FM-1 has 1 MB of flash for everything, and one Mellotron sound is about 25 MB. The three sounds are made from scratch by programs (no recordings: the Android repo's tools/make_mellotron_*.py), free to use in your own music. The flute is now **v7** (2026-11-23): less hiss, a reedier low end, livelier vibrato; Basic downloads it as the new flute (version 2 in the sounds list), and the [Mellotron Flute Lab](https://aikellogg.com/#/flute-lab) puts its whole recipe on sliders. Video: [A Mellotron on the M-VAVE FM-1's keys](https://youtu.be/xG2tBLl4yOA) (on Android).
- **No sound?** A keyboard's volume slider (a Keystation has one) sets the FM-1's volume: keep it up.
- **An old firmware's name on a Mac?** macOS remembers a USB MIDI device by its USB IDs and port, and keeps its first name: after a new firmware, every app may still show the old one ("ChoralRoot FM-1" for LOOM-8). From 1.3.5, FM-1 Big Screen gives it back the name the FM-1 reports, for every app on the Mac (M-Flasher too).
- **The bottom bar** names the firmware the FM-1 says it runs ("FM-1: SLOOP 2.8.4"), from 1.3.1. A Mac can remember an older name for the FM-1's port ("ChoralRoot FM-1" on an FM-1 now running SLOOP), and earlier versions showed that. Firmware that doesn't say, like M-VAVE's Open, still shows the port's name.

**Over Bluetooth (Mac):** the FM-1's Bluetooth MIDI has to be on (on the FM-1, hold **HOME** and
press **GLO**: **K1 BLUETOOTH ON**, **K3 BLE ROLE DEVICE**). Then once, in **Audio MIDI Setup**,
**Window › Show MIDI Studio**, click the **Bluetooth** button and **Connect** next to **FM1
Community_BLE**; FM-1 Big Screen finds it by itself (the bottom bar says "FM1 Community_BLE Bluetooth").
It's slower than USB but follows the screen well. USB comes first whenever the FM-1 is plugged in,
and firmware is only ever installed over USB. The FM-1 takes one Bluetooth connection at a time, so
close FM-1 Big Screen on the tablet before connecting the Mac, and the other way round.

- **Double**, from 1.3.36 (desktop): double tracking in one click, with **any** firmware. **Double** in the bar (or the
  **D** key) plays a second take of the FM-1's sound on this computer: a copy 25 ms late, wandering a little out of tune,
  to the right, so with the FM-1 itself you hear two takes, like Abbey Road's ADT (Ken Townsend, 1966). It works on the
  FM-1's USB sound, so it needs no firmware setting: on SLOOP the same by hand is EDIT, VOICE, UNI and DTUNE, or two
  tracks, two pans and QUANT off, and other firmwares hide it elsewhere or don't have it. While it's on, four sliders take the
  bar's own strip (from 1.3.39: nothing covers the FM-1's screen or the knobs, and nothing shrinks; **Buttons** goes back
  to the bar's buttons, **Sliders** there brings them back): **Delay** (5 to 50 ms, how late), **Drift** (0 to 5 ms, how out of
  tune), **Level** (0 to 150 %, how loud), **Width** (0 to 100 %, from the middle to hard right), and **Reset**; they're
  remembered. The copy plays on the computer's sound (the Mellotron's output; `FM1_MELLOTRON_OUTPUT` picks another), so
  listen to the FM-1 and the computer together. For demos: `FM1_DOUBLE=1` starts with it on, `FM1_DOUBLE_REC=file`
  writes the FM-1's sound and the copy side by side (raw 32-bit float, 48 kHz, stereo). Video:
  [Double Tracking in One Click on the M-VAVE FM-1](https://youtu.be/olhb0ZMjPMM).
- **Learn this firmware**, from 1.3.38 (desktop): **Learn** in the bar (or the **L** key) gives a spoken tour of the
  firmware on your FM-1, about three minutes, slow and relaxed. Each step is said, then that button is pressed or that
  knob turned for you, so the page shows big on Big Screen, with a pause to look; a caption shows the words and a
  **Stop** button in the bar's own strip (it never covers the FM-1's screen or the knobs). It only opens pages and turns things back: it never records,
  saves, clears or changes your sound, and a loop that was playing is stopped first and started again at the end.
  Tours so far: **SLOOP** (Felucca family) and **h1** (fm1-base family); other firmwares get a tour of the FM-1's
  panel that presses nothing. The narrator's voice (about 0.7 MB a tour) is downloaded the first time a tour runs and
  kept; without it, the computer's own voice says the words. A tour is one small text file in `tours/`.
- **The spyglass follows every source**, from 1.3.36 (desktop): every MIDI input plugged in (keyboards, pads, a DAW, other
  apps; shown only, never passed on), and, while no MIDI notes are coming, the notes **heard** in the FM-1's own USB
  sound, so a firmware's sequencer or arpeggio shows even when it sends no MIDI (SLOOP with OUT on KEYS, say). From
  1.3.37, with Double on, its label says "+ Double" and the copy's wave shows in gold over the FM-1's blue one.

**On Android**, [FM-1 Big Screen + Spyglass](https://github.com/pfkellogg/fm1-big-screen-android) does all of this on a tablet or phone,
Bluetooth included. Watch it: [FM-1 Mirror + Spyglass for Android](https://youtu.be/XDqrabQf5uY).

Also playing it from a USB keyboard? [Synth Spyglass](https://youtu.be/KoUeE4bOoy0) (a separate
app) recognises the Big Screen FM-1 too, shows the name of the sound it's playing, and has a **See
big screen** button of its own.

## Over Wi-Fi (Mac, Windows and Linux; new in 1.4.15)

No cable and no router: the FM-1 makes its own Wi-Fi network, and the computer joins it. It needs an fm1-base
firmware built with the Wi-Fi remote (`wifi_remote = true`, merged into fm1-base in
[pull request #132](https://github.com/charlesvestal/fm1-base/pull/132); see fm1-base's docs/wifi/REMOTE.md). So far
that is the test firmware **Big Screen Classical Wi-Fi**; Wi-Fi comes to the other Big Screen firmwares next.

1. Switch the FM-1 on and **hold PLAY for 2 seconds**: its screen shows its network's name (**FM1-** and four
   letters) and its password, for 30 seconds.
2. Join that network with that password: on the Mac from the Wi-Fi menu, on Windows from the network icon on the
   taskbar, on Linux from your network settings. The computer has no internet over Wi-Fi while it's on the FM-1's
   network: use Ethernet for the internet, or join your own network again afterwards.
3. FM-1 Big Screen finds the FM-1 by itself. The first time (after each time the FM-1 is switched on), the app says,
   big and out loud, **Hold PLAY on the FM-1 for 2 seconds**. Hold PLAY for 2 seconds: this computer is let in. A quick
   press still plays the music, so a stray device on the network can't take PLAY away mid-set. Until then the FM-1
   takes nothing from this computer, so no one else on its network can play it or watch it without being at the FM-1.
   (Or type the four-digit code the FM-1 shows under WI-FI: HOLD PLAY in the app's box and press Return.)
4. A small **green light marked Wi-Fi** beside the FM-1's screen says the screen comes over Wi-Fi; the keys, knobs,
   buttons and your MIDI keyboard play the FM-1 over it too.

The small light under the bug button at the top right always says how the FM-1 is linked: **USB** (gold), **Wi-Fi** (green) or **BT** (blue). With the cable in and the FM-1's network joined too, it says **USB** and **Wi-Fi ready** under it: the cable wins, and unplugging it moves to Wi-Fi within about 10 seconds.

**On Windows** (not yet tried on a real Windows PC: tell us how it goes) the first time, Windows' firewall may ask whether FM-1 Big Screen may use the network: allow it
(private networks are enough), or the FM-1's screen never arrives. Windows has no virtual MIDI ports, so there the
FM-1 over Wi-Fi is the app's alone (a DAW can't play it over Wi-Fi as on the Mac or Linux). The app doesn't move
Windows back onto the FM-1's network after the FM-1 was switched off and on (on the Mac it does): tick **Connect
automatically** when you join it.

- **Quicker and steadier**, from 1.4.19: keys in the FM-1's display no longer stay lit or go missing, and a pulled cable
  is noticed. Best with [Big Screen Classical Wi-Fi 1.2](https://github.com/pfkellogg/fm1-base-wifi/releases/tag/classical-wifi-1.2),
  where holding PLAY no longer starts the music.
- **AirDrop on the Mac**, from 1.4.18: the Mac's AirDrop and Handoff radio pulls its Wi-Fi off the FM-1's channel now and
  then, so notes get lost or stick. While it's on, **AirDrop!** shows under the green light, and a box at the bottom
  right has **Turn it off**: it opens Terminal, where you type your Mac password. It comes back when the Mac restarts
  or AirDrop is used.
- **Closing the app**, from 1.4.18, lets go of every key and the sustain pedal on the FM-1 first, so no note is left
  sounding.
- **The cable wins:** plug the FM-1 in and the app moves to USB; unplug it and Wi-Fi takes over within about 10 seconds.
- **Switched off:** the FM-1 disappears from the app. Switched on again within 3 minutes, the Mac rejoins its network
  by itself (macOS otherwise goes back to your home network and stays there); hold PLAY again to let it back in.
- **Several at once:** the FM-1 serves up to four paired devices over Wi-Fi, plus one on its cable (a computer and a
  tablet can watch the same FM-1; each is let in once).
- **The computer's Wi-Fi dozes** when it has nothing to send, and then misses the FM-1's answers; the app keeps it
  awake with a 1-byte message five times a second. Every key release is sent twice, and the FM-1 lets go of every key
  if the app goes quiet for 3 seconds.

Why Wi-Fi rather than Bluetooth for the screen: Bluetooth MIDI carries about 10 KB/s at best, and a busy FM-1 screen
needs up to about 100 KB/s, which we measured going through over Wi-Fi with room to spare. The FM-1 has one radio
for both, and the Wi-Fi test builds keep Bluetooth off.

## Other firmwares: ChoralRoot, JIANT FM and Skiff

The screen messages work with any FM-1 firmware that sends them (the screen part is MIT). The first community firmware
with it: **ChoralRoot + FM-1 Big Screen** ([pfkellogg/ChoralRootFM1](https://github.com/pfkellogg/ChoralRootFM1/blob/big-screen/BIG_SCREEN.md)),
Quixotic7's chord instrument with 32 lines added. Over USB; "Update FM-1" doesn't show on it (it would replace it).

The second: **JIANT FM + FM-1 Big Screen** ([pfkellogg/JIANT](https://github.com/pfkellogg/JIANT/blob/big-screen/BIG_SCREEN.md)),
juanjiant's music system (synths, drums, a sequencer, songs), V10.49 with 38 lines added. Also over USB only, and
"Update FM-1" doesn't show on it either. JIANT has daily builds; ours stays at V10.49 until the screen is added to a newer one. Watch it: [JIANT FM on a Big Screen](https://youtu.be/7o5s0EDJX5c).
JIANT also says which sound is playing, shown on top of the spyglass, and the app finds it by its own USB name,
"JIANT" (both since 1.3.0; earlier versions kept waiting for the FM-1).

The third: **Skiff + FM-1 Big Screen** ([pfkellogg/skiff](https://github.com/pfkellogg/skiff/blob/big-screen/BIG_SCREEN.md)),
illuminus5's six-track groovebox, Skiff 2.1.1 with about 37 lines added, and the sound playing on the spyglass too. USB only.
All three come from Leo Kuroshita's Felucca, and so do 23 of the 25 most popular FM-1 firmwares
([FIRMWARE_FAMILY.md](https://github.com/pfkellogg/skiff/blob/big-screen/FIRMWARE_FAMILY.md)). Watch it: [Skiff on a Big Screen + the FM-1 Firmware Family Tree](https://youtu.be/lmMT-FtAoSE).

The fourth: **[SLOOP + FM-1 Big Screen](https://github.com/pfkellogg/sloop-fm1/blob/big-screen/BIG_SCREEN.md)**, isod89's live groovebox and the most starred FM-1 firmware, SLOOP 2.8.5 with about 40 lines added, and the sound playing on the spyglass too. Tested on a real FM-1 (2026-11-07) on a Mac. Download it from its [Releases](https://github.com/pfkellogg/sloop-fm1/releases). Watch it: [SLOOP on a Big Screen](https://youtu.be/Pd4Bm6JvtkU).

The fifth: **[Melodee + FM-1 Big Screen](https://github.com/pfkellogg/melodee/blob/big-screen/BIG_SCREEN.md)**, keremimo's multi-engine synth and sequencer, Melodee 1.6.1 with the mirror added, and the sound playing on the spyglass too. USB only. Tested on a real FM-1 (2026-11-07) on a Mac and an Android tablet. Download it from its [Releases](https://github.com/pfkellogg/melodee/releases). Plain Melodee doesn't send its screen: it's fine to keep using it, and you only need this build to see it here. Watch it: [FM-1 Mirror's Big Update: Smooth, a Floating Spyglass, and Melodee on a Big Screen](https://youtu.be/Cve21r8oZJs).

The sixth: **[Erik37 + FM-1 Big Screen](https://github.com/pfkellogg/erik37/blob/big-screen/BIG_SCREEN.md)**, genkigenki's grand piano firmware, Erik37 1.3 with the mirror added, and the sound playing on the spyglass too. USB only (Erik37 builds without Bluetooth). Tested on a real FM-1 (2026-11-14). The code is public; there's no download while it's offered to genkigenki ([pull request #13](https://github.com/genkigenki/erik37/pull/13)). Watch it: [FM-1 Big Screen: Sharper Text, Erik37's Damper Sound, and Coming to iPhone & iPad](https://youtu.be/S677yseRAsM).

The seventh: **[NACHTFAHRT + FM-1 Big Screen](https://github.com/pfkellogg/fm1-nachtfahrt/blob/big-screen/BIG_SCREEN.md)**, Cranky Man's generative Berlin School instrument, NACHTFAHRT 1.0 with the mirror added, and the piece playing on the spyglass. USB only. Tested on a real FM-1 (2026-11-17). The code is public; no download while it's offered to Cranky Man ([pull request #9](https://github.com/FartyPants/fm1-nachtfahrt/pull/9)). Its sibling NACHTBAR (a tenor sax in a late-night jazz bar) hasn't published its source yet; it's asked for ([issue #3](https://github.com/FartyPants/fm1-nachtbar/issues/3)) so it can get the same. Watch it: [NACHTBAR, and NACHTFAHRT on a Big Screen (Before/After)](https://youtu.be/TzhZUkLPeHU).

**Built in by its author.** **[Skiff Atlatl](https://github.com/LIkst4/skiff-atlatl)** 1.2 by LIkst4, a six-track groovebox forked from Skiff, has the screen part in its own release: install it as it is, from its [Releases](https://github.com/LIkst4/skiff-atlatl/releases), and FM-1 Big Screen shows it big. No Big Screen version needed. Thank you, LIkst4! Tested on a real FM-1 (2026-11-21). The app names it "Skiff Atlatl" from Mac 1.3.15 and Android 1.6.5 (earlier versions call it "Skiff").

**Sound menu** (from 1.3.26): one **Sound** menu in the bar picks what you hear, in one click: **FM-1 only**, **Rich sounds**, or a Mellotron (flute, strings, choir); **Hear the FM-1 too** (on: the FM-1's own sound as well; off: only the one from the computer), **Sweeten**, Rich's instrument, and **Get sounds…** are in it too. It replaces the Mellotron button (which stepped through the sounds, then off, with no quick way back), the FM-1 / Mellotron lights and the Sweeten button. The bar wraps onto a new row when the window is narrow, so nothing is cut off.

**Sounds together, and a light for each** (from 1.3.32): the **Sound** menu is sorted into families (**Keys**: AIK Grand Piano, Vibraphone, Accordion; **Strings and voices**: Strings, Violin, Choir, Sitar; **Brass**: Trumpet, Flugelhorn, Brass, French Horn; **Woodwinds**: Flute, Shakuhachi, Alto Sax, Clarinet, Oboe, Harmonica; **Rich**), each sound with a light: click one to light it, click it again to turn it off, and light as many as you like to play them together (the menu stays open while you pick). In the bar, right after the Sound button, a small green light shows each sound you hear, the FM-1's own included (with **Hear the FM-1 too**): two sounds, two lights; three, three. They stay together on one row. Click a light in the bar to turn that sound off. The Sound button names what's on ("Sound: Sitar + Strings", or "Sound: 3 sounds"). The **Get sounds…** window always fits inside the app with its ✕ in sight (in 1.3.31 a long list could push it off the top), and the names read properly: Grand Piano, Alto Sax, French Horn.

**A Contour ShuttleXpress (or ShuttlePRO) as a knob remote** (from 1.3.34, a pre-release; tested on a Mac with a real ShuttleXpress, Windows and Linux built but not yet tried): plug it in and the app finds it, no Contour software needed ([video](https://youtu.be/mReQ0qHMnH4); Android: 1.6.21). The **inner dial** turns the chosen knob, one notch = one click of the real knob; the **outer ring** turns it fast (further = faster). **Button 1 / 2**: previous / next knob (it's ringed in yellow in the Big Knobs); **hold 1**: says which FM-1 and knob you're on; **hold 2**: speech on or off. **Button 3**: SEL, pressed as long as you hold it. **Button 4**: the next FM-1 (**hold 4**: Side by side or one at a time). **Button 5**: the lock (locked, one turn moves every FM-1, the real ones included). Everything is said out loud (the system's voice) and shown big. On Linux, reading the Shuttle may need a udev rule giving your user access to it (vendor 0b33).

**Several FM-1s at once** (from 1.3.33, ⚠️ **not thoroughly tested**: a pre-release; with one FM-1, use 1.3.32, the latest release): plug in two or more and each is linked and shown. A **tab** for each at the top of the bar (**FM-1 1**, **FM-1 2**, … with the firmware it runs), each in its own colour (from 1.3.68: right-click a tab or screen for its colour, border and name): the one with the yellow ring and ▶ is the FM-1 the bar, Big Knobs, Key Lights and your keyboard work with; click another to switch (remembered). **Side by side** shows every FM-1's screen at once, live, its name above it and the one picked framed in yellow; click a screen to pick it. With the **spyglass** on, every FM-1 there has its own (from 1.3.46), in the empty room under or beside its screen, never over it: that FM-1's notes and its sound; the one picked also shows your keyboard and the waveform (while the spyglass floats, the picked FM-1's is the floating one). The **lock**: **LOCKED: knobs move all** sends every Big Knob turn and every Key Lights button or key to all the FM-1s together; **Unlocked: one FM-1** only to the one picked. (It covers the app's knobs and buttons: turning a physical knob on one FM-1 doesn't move the others.) A new FM-1 appears by itself; unplug one and the others go on. Firmware installs only with one FM-1 plugged in, so it can't reach the wrong one. With one FM-1 nothing changes. For testing without a second FM-1: `tools/fm1sim.py` (a pretend FM-1 on a virtual MIDI port).

**Click the firmware's own switches** (from 1.3.27): on B3 ORGAN (fm1-dock), the switches on its screen are clickable on the big screen: **PERC** (and 3RD, FAST, SOFT), **LES**, **OD**, **KEYS** and the vibrato (**UP ON**). The pointer turns into a hand over them, and a click presses the FM-1 button that switches it (PERC is ENV, OD is SEL, and so on). Quick clicks on the Lights strip's buttons and keys always count now too: before 1.3.27 a click shorter than one frame could be lost.

**SHRUB's knobs and buttons** (from 1.3.30): SHRUB now takes the app's Big Knobs and button presses too (Steve Duda's newest SHRUB), so Knobs and Lights show for it again; it's named as a firmware with its own Big Screen, so the "older Big Screen" note never shows for it.

**SHRUB on the big screen** (from 1.3.29): Steve Duda (Xfer Records) added FM-1 Big Screen to SHRUB himself, in its own way: its screen shows big, full size. A firmware whose author added the screen like this, and that doesn't take the app's knobs and buttons, gets no "older Big Screen" note and no Knobs or Lights rows that would do nothing. Also: a missed frame from an fm1-base firmware asks for the whole screen again, so nothing stays wrong.

**After a flash, you hear the new firmware first** (from 1.3.28): when a different firmware connects than last time, the app's own sound (Rich or a Mellotron) turns off, so it never plays over the new firmware's sound, and the Sound menu says "New firmware: Sound FM-1 only" for a few seconds. Turn it back on in the Sound menu. The same firmware again changes nothing.

**Rich sounds** (from 1.3.26 on Mac, Windows and Linux; Android and Fire TV from 1.6.16): a real sampled instrument for the sound the FM-1 is playing, out of the computer, the way the Mellotron is: the FM-1's 1 MB of flash has no room for samples. Rich uses [GeneralUser GS](https://github.com/mrbumpy409/GeneralUser-GS) by S. Christian Collins (128 General MIDI instruments, 32 MB, free to use), downloaded once from **Sound › Get sounds…**, played by [rustysynth](https://github.com/sinshu/rustysynth). **Auto** follows the FM-1: it reads the name of the sound the firmware says is playing and picks the closest instrument (B3 ORGAN: a Drawbar Organ; with percussion on, a Percussive Organ; with overdrive, a Rock Organ; a sound named FLUTE, STRINGS, PIANO, BELL...: that instrument), or pick any of the 128 in the Sound menu. It follows a sound only as far as the firmware names it: fm1-dock's Big Screen build (from aikellogg.com) sends the synth playing, and B3 ORGAN its preset and switches too.

**Sweeten** (from 1.3.22 and Android 1.6.13): the **Sweeten** button (now in the Sound menu) makes the Mellotron sound the way a good stereo does: a little warmth and air, soft tape saturation, stereo width (a slow chorus) and a small room. Remembered. The same recipe is on the [Flute Lab](https://aikellogg.com). Video, with real recordings of the Mellotron flute squeezed into 79 KB on the FM-1 itself: [A Mellotron Flute Squeezed into 79 KB on the M-VAVE FM-1](https://youtu.be/I_IcpR6xEdA).

**Big Knobs and Key Lights** (from 1.3.23; Android 1.6.14): two buttons on the bar, both remembered. **Knobs** shows the FM-1's eight knobs big (SELECT, ALGORITHM, KNOB 1–4, PRESETS and MASTER): drag one (up or right is clockwise) or scroll on it, and the real one turns; MASTER holds until you move the FM-1's own MASTER knob. **Lights** shows the FM-1's 14 buttons and 27 keys big, lit when they're lit on the FM-1 (bright amber) and glowing when they glow (soft amber), so you can see them while your fingers cover the real ones; and the notes you're playing (the FM-1's keys, or a keyboard through Keys) in blue, folded onto the FM-1's keys by octaves. They need firmware that speaks them: Charles Vestal's fm1-base firmwares with their mirror on (Polly, LOOM-8 up to 0.18.2 and others: his mirror already sends its lights and takes remote turns, thank you Charles), and the new Big Screen builds made with Big Knobs and Key Lights (coming soon on [aikellogg.com](https://aikellogg.com)). With other firmware the knobs do nothing and the strip shows only the notes you play. **Click or hold** a button or key on the strip (from 1.3.24) and the real one is pressed, holds and combinations too (FX plus a key, say). **Every key plays** (fixed after 1.3.44): firmwares that read the keys' velocity (BIG SCREEN CLASSICAL, SFX and other fm1-base builds with velocity) dropped clicks on the keys the FM-1 reads by touch, the lower ones on most FM-1s; the strip now also sends the keys held through fm1-base's console remote, which those firmwares take (the cause, in fm1-base: [charlesvestal/fm1-base#105](https://github.com/charlesvestal/fm1-base/issues/105)).

**The way to a Big Screen firmware** (from 1.3.25; Android 1.6.15): an FM-1 whose firmware has no Big Screen shows **You need to install a Big Screen firmware of your choice** with a big button to [aikellogg.com › Make a Big Screen](https://aikellogg.com/#/make-big-screen) (pick any FM-1 firmware from The Firmware Hub, get it with Big Screen, Big Knobs and Key Lights); **No FM-1 yet** has that button too. A firmware with the older Big Screen (the screen only, no Key Lights) shows, in the strip's place, that its new version brings Big Knobs and Key Lights, with the same button.

**Big Screen version 2.** David Konsumer's [bigscreen.h](https://github.com/konsumer/foma/tree/main/bigscreen) (MIT) is the next version of the Big Screen protocol: the FM-1 sends only the parts of the screen that changed, compressed, and says when a frame is whole, so the picture never shows half a frame (about 0.7 KB a frame instead of 1.8 KB, and half the lag). FM-1 Big Screen asks for version 2 first and falls back to version 1 by itself, so every Big Screen firmware keeps working; firmware using bigscreen.h (fomajam, and the ones that switch to it) shows whole frames. Thank you, David! Tested on a real FM-1 from 1.3.60 with SLOOP's version 2 build, which adds a panel to version 2: the lights, key presses and knob turns, and the knobs' names and values sent back (see "New in 1.3.60").

**Only what changed (2026-12-23).** Our new Big Screen firmware builds skip screen rows the app already has: each row remembers the last pieces it sent with a small checksum, and sends a piece again only when it really changed (a new viewer still gets the whole screen). Measured on a real FM-1 with S1VAVE and a bassline playing: 94 KB a second with version 1, 69 with version 2, and **6 with version 2 + skipping**, about 16 times less; nothing at all while the screen is still. The app needs no change. Worked out from those numbers: one shared USB link has room for about 148 FM-1s this way (about 9 before). Video: [Big Screen: 16 times less](https://youtu.be/de2LiwWndVs) ([en español](https://youtu.be/kLDjJTrZ-9c)); S1VAVE on FM-1 Big Screen: [English](https://youtu.be/o8x_vMJop6w), [español](https://youtu.be/ybm3ld7YCD4). Thank you, Andrew GG ([S1VAVE](https://github.com/AndrewGG88/S1Vave)); the code is on [pfkellogg/S1Vave, branch big-screen-v2](https://github.com/pfkellogg/S1Vave/tree/big-screen-v2).

**Firmware built on fm1-base, with its own mirror.** Charles Vestal's [fm1-base](https://github.com/charlesvestal/fm1-base) has a screen mirror of its own (his protocol, not Big Screen's). From 1.3.17 (and Android 1.6.7) FM-1 Big Screen understands it too, so firmware built on fm1-base with that mirror turned on (`mirror = true`) shows big with nothing else to install, for example Polly, LOOM-8 (0.13 to 0.18.2), Ocarina, Mutable Dreams, ECHOFIELD, JAMTRACK, Kris Jangle and LOAF BREAKER. Thank you, Charles! Tested on a real FM-1 with Polly 0.6.4 (2026-11-21) on a Mac and a Fire TV Stick. **LOOM-8 0.13 to 0.18.2 only:** from 0.19 (27 Nov 2026) LOOM-8 builds with its mirror off (its RAM went to new engines), so it sends no screen and nothing can show it; use [LOOM-8 0.18.2](https://github.com/charlesvestal/fm1-loom/releases/tag/v0.18.2) for Big Screen.

**Offered to the authors.** The screen part is offered to each firmware's own author, so it can be in their official releases: M-VAVE's Official Open ([m-vave/fm1_open#24](https://github.com/m-vave/fm1_open/pull/24), tested on a real FM-1), SLOOP ([isod89/sloop-fm1#263](https://github.com/isod89/sloop-fm1/pull/263)), Erik37 ([#13](https://github.com/genkigenki/erik37/pull/13)) and NACHTFAHRT ([#9](https://github.com/FartyPants/fm1-nachtfahrt/pull/9)). Melodee's author is happy with the separate build (no room in Melodee itself for now).

**The spyglass works with any firmware.** It needs no change to the firmware and no Big Screen: it shows the notes played through FM-1 Big Screen (a keyboard on **Keys**), on the staff, with the waveform of the FM-1's real sound. With a firmware that doesn't send its screen (NACHTBAR, say) the spyglass still works. On its own, for any MIDI keyboard, it's [MIDI Spyglass](https://github.com/pfkellogg/midi-spyglass).

**LOOM-8** ([Charles Vestal's groovebox](https://github.com/charlesvestal/fm1-loom)) mirrors its own screen: from LOOM-8 0.13, its [Mirror page](https://charlesvestal.github.io/fm1-loom/mirror/) (Chrome or Edge, over USB) shows it and lets you play the panel from there. It speaks its own messages, not FM-1 Big Screen's, and there's no Big Screen build of it here: Charles prefers one LOOM-8, so use its page.

With Keys on SLOOP, a keyboard plays track 1 only: FM-1 Big Screen sends it on channel 1, while the FM-1's own keys play the selected track. Tested 2026-11-04: on track 1 both play the same sound. To have the keyboard follow the selected track, SLOOP's manual gives GLO > MIDI 2 > IN = CH 1 (not tested yet).

### Newer FM-1s (a different flash chip)

FM-1s sold from late 2026 have a different memory chip (UCUN UC25HQ80, ID `0xB36014`; the first ones have a Puya P25Q80,
`0x856014`). You can't tell them apart by the logo or the colour: [M-Flasher](https://github.com/jvitkauskas/m-flasher) reads the chip and says which one yours has.
On a newer FM-1:

- **SLOOP + Big Screen** (2.8.5), **Melodee + Big Screen** (1.6.1) and **Erik37 + Big Screen** (1.3) know the new chip: saving works.
- **NACHTFAHRT** (and so NACHTFAHRT + Big Screen) has a report on its own tracker that it doesn't work properly on newer FM-1s.
- **ChoralRoot, JIANT FM and Skiff + Big Screen** don't know it yet. They don't damage anything, but they keep your
  work in memory only: it's gone when you switch off, and installing another firmware from them may fail. Their own
  authors have fixed it (ChoralRoot 0.32, Skiff 2.2, JIANT in its newest test builds), and these Big Screen builds will
  follow. Until then, on a newer FM-1, use those firmwares without the big screen, or SLOOP or Melodee with it.
- If an FM-1 doesn't start after an install, [M-Flasher](https://github.com/jvitkauskas/m-flasher) or M-VAVE's recovery can put a firmware back.

Not yet tested by us on a newer FM-1 (2026-11-08).

## For firmware authors: the best-practice guide

**[Fix your firmware](https://aikellogg.com/#/fix-your-firmware)** on aikellogg.com has the best-practice guide for FM-1
Big Screen, and a free form: send us your firmware's repository and we check its Big Screen part and send you the fix
(a pull request or a patch). The short version, learnt making h1 by Jake Handy show big
([video: Best Practice Guide for FM-1 Big Screen](https://youtu.be/En7lYeFrhkk)):

1. **Know the budget:** USB MIDI carries about 85 KB a second to a computer, whatever the firmware: about three and a
   half full screens of pixels.
2. **Send only what changed,** in full-width rows where you can.
3. **Never drop: wait for the link** while the big screen is connected (a dropped piece is never sent again by a
   firmware that redraws only what changes).
4. **Keep your picture** and let the mirror ask for a row of it (`APP_MIRROR_ROW`), or at least redraw when asked
   (fm1-base's `APP_REDRAW`).
5. **Draw so it packs small:** flat colours and long runs.
6. **Light the keys and read the knobs through the platform:** Key Lights and Big Knobs then just work.
7. **Leave a little room;** never shrink the mirror's buffers to fit.
8. **Test with the app** on your busiest screen, and count what was dropped: it should stay at zero.

Every FM-1 firmware with a Big Screen build is on [Big Screen FWs](https://aikellogg.com/#/bigscreen-fws); every night
at midnight the builds follow The Firmware Hub's new and updated firmwares.

In the next release the app also asks fm1-base's mirror for the whole screen again when a frame goes missing on the way (a gap
in its frame numbers).

## For the curious

- `src/keys.rs`: Keys (the keyboard passed on to the FM-1) and what's been played; `src/glass.rs`:
  the spyglass; `src/chord.rs`, `src/staff.rs`, `src/glyphs.rs`: chord names and the staff, from
  Synth Spyglass.
- `src/screen.rs`: the screen messages. The computer sends `F0 7D 'F' 'S' 00 F7` about once a second
  (`01` to have the whole screen sent again); the FM-1 sends each row it paints as
  `F0 7D 'F' 'S' 01 row col <runs> F7`, each run a count and an RGB565 colour.
  Firmware that knows it also sends the sound playing as `F0 7D 'F' 'S' 02 <name> F7` (ASCII), after each
  hello and whenever it changes; `F0 7D 'F' 'S' 02 F7` asks for only that, without the screen.
  `F0 7D 'F' 'L' 01 F7` asks a firmware of the Felucca family its name (its editor's INFO): the answer starts with
  `FELUCCA SLOOP 2.8.4`, or `FELUCCA v2.1.1` from Skiff, told from Felucca by its identity (`FM-1_7xx`).
- `src/macros.rs` and `macros/`: Macros, one text file per firmware family ([the format](../macros/README.md));
  `tools/sloop_macro_test.py` checks SLOOP's on a real FM-1.
- `src/install.rs`: the installer, a port of M-VAVE's own web updater (`sdk/WebUpdate.js` in their
  source): the FM-1's updater asks for each block of the firmware and checks it itself.
- `firmware/`: the Big Screen firmware package this app installs, and its build identity. Built from
  [pfkellogg/fm1_open, branch `screen-out`](https://github.com/pfkellogg/fm1_open/tree/screen-out).
- `tools/simulate_fm1.py`: a pretend FM-1 for trying the app without one;
  `tools/flash_fm1.py`: the installer as a script.
- The Android app, FM-1 Big Screen + Spyglass, has its own repository:
  [pfkellogg/fm1-big-screen-android](https://github.com/pfkellogg/fm1-big-screen-android).

Build it yourself with Rust: `cargo build --release` (on Linux, install `libasound2-dev` first);
on a Mac, `./make_app.sh` makes the app.

## Thanks

To M-VAVE for opening the FM-1's firmware ([FM1 Open](https://github.com/m-vave/fm1_open)). The Big
Screen firmware is their work with a small addition; it's not an official M-VAVE product, and
M-VAVE doesn't support it.

## License

GPL-3.0 (see LICENSE), like M-VAVE's FM1 Open application code it builds on.

The AIK Piano's samples: the Salamander Grand Piano by Alexander Holm, CC BY 3.0.

Contact: **pfkellogg@gmail.com**
