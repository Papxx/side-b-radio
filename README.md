<h1 align="center">
  <br>
  <img src="logo.png" alt="Side B Radio" width="200">
  <br>
  Side B Radio
  <br>
</h1>

<h4 align="center">Your Spotify as a real station on GTA VI's radio wheel, played through the game's own audio</h4>

<p align="center">A fork of <a href="https://github.com/c4k3ss/GTA-VI-Spotify-Radio">GTA VI Spotify Radio</a> by <a href="https://github.com/c4k3ss">c4k3ss</a></p>

<p align="center">
  <a href="#about-this-fork">About This Fork</a> •
  <a href="#features">Features</a> •
  <a href="#screenshots">Screenshots</a> •
  <a href="#requirements">Requirements</a> •
  <a href="#install">Install</a> •
  <a href="#tested-layers">Tested Layers</a> •
  <a href="#what-it-touches">What It Touches</a> •
  <a href="#how-it-works">How It Works</a> •
  <a href="#building-from-source">Building From Source</a> •
  <a href="#license">License</a>
</p>

## About This Fork

Side B Radio is an unofficial fork of [GTA VI Spotify Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio), based on
its v0.3.5. The station, the audio, the song text, the dance and everything else described below is the work of
[c4k3ss](https://github.com/c4k3ss) and the original's contributors. If you just want a Spotify station in the game, take
the original.

What is different here so far:

* **Updates are off by default**, and only ever come from this repository, never from the original's.
* **The log names the fork**: each game start in `vi_radio.log` begins with a line that says Side B Radio, its version, and
  what it is based on. Its lines have the time of day to the millisecond.
* **Settings without a restart**: `live_settings = true` takes changes in `vi_radio.toml` over while the game runs (off by
  default).
* **The station's volume from the controller**: `controller_volume = hold` or `up_down` (off by default).
* **What the buttons do, on the wheel**: `wheel_hints = true` (off by default).
* **A Spotify app on the phone in the game**, also for music on foot: `phone_app = true` (off by default; new and
  little tested so far).
* **Deezer instead of Spotify**: `player = deezer` (not tried in the game with this fork yet).
* **Bass and treble** for the Spotify station: `bass_db` and `treble_db`, or a ready-made `eq_preset` (off by default: the
  original's sound).

The files keep their names (`vi_radio.asi`, `vi_radio.toml`, `vi_radio.log`), so existing settings keep working. That also
means it **replaces** the original: never put both into folders your game loads .asi files from.

Please report problems with this fork [here](../../issues), not to the original.

## Features

* **A station on the wheel** - "Spotify", with its own icon, next to the game's stations
* **Through the game's audio** - Spotify plays from the car's speakers like any station, with the game's radio volume
  and the car's sound
* **As loud as the game's stations** - the game sets every song to its own loudness target; your music is matched to
  it, whatever song the game would have played underneath
* **Local files too** - Spotify plays local files without its loudness normalization (often several dB louder); each
  file is measured beforehand and turned down to the same level
* **Follows the radio** - tune to it (in a car, on headphones, or on a radio like the one in your apartment) and
  Spotify plays, tune away or switch the radio off and it pauses (or, with `continuous_playback = true`, plays on unheard, like a live station)
* **Song and artists on the wheel** - the title and every artist of what's playing, live
* **Album cover (optional)** - the station's icon on the wheel can show the cover of the song that's playing
* **Dances to the beat** - your character's in-car dance follows the real tempo of the song
* **One file** - `vi_radio.asi`, loaded from your runtime's `mods` folder or through an .asi loader
* **Can update itself (optional)** - with `auto_update = on`, new releases of this fork download in the background and load
  at the next game start

## Screenshots

The station on the radio wheel with the song playing, with the Spotify icon:

<p align="center">
  <img src="docs/images/screenshot-1.png" alt="The Spotify station on the radio wheel: No Pole by Don Toliver" width="49%">
  <img src="docs/images/screenshot-2.png" alt="The Spotify station on the radio wheel: Light It Up by Young Thug" width="49%">
</p>

And with `album_art = true`, showing the cover of the song:

<p align="center">
  <img src="docs/images/screenshot-3.png" alt="The station's icon showing the album cover: TMSU by rexv2" width="49%">
  <img src="docs/images/screenshot-4.png" alt="The station's icon showing the album cover: Turbo by Glokk40Spaz" width="49%">
</p>

## Requirements

* GTA VI, the Xbox Series build **1.0.2.1**, running on PC under a runtime that loads .asi files, from its own `mods`
  folder or through an .asi loader (see Install). [Tested Layers](#tested-layers) lists the ones tried so far.
  The DLL finds the game by its code; on any other game build it logs it and changes nothing.
* The **Spotify desktop app** (Free or Premium), not the web player, with Settings > Display > "Show desktop overlay
  when using media keys" on: the mod finds and controls Spotify through Windows' media controls, which that setting
  turns off.
* **Windows 11**. Windows 10 is untested: capturing one app's audio needs a recent Windows.

## Install

**Only a test version is out so far** (a release candidate, `-rc` in its name). Its release notes say what has been tried in
the game and what has not.

1. Download `vi_radio.zip` from [Releases](../../releases) and check its SHA-256 against `SHA256SUMS.txt`.
2. Close the game.
3. Copy `vi_radio.asi` into the folder your runtime loads .asi files from:
   * **A runtime with its own `mods` folder**: that folder (make it if it isn't there).
     With America's Launcher, VODKA's is `<game folder>\Runners\sources\vodka\target\release\mods`, not
     `%LOCALAPPDATA%\larp\mods` (its **System > Logs** shows the folder in the "mod loaded" lines).
   * **Other runtimes** (see [Tested Layers](#tested-layers)): an .asi loader such as [VISE](https://github.com/letilav0/VISE) (its `plugins\`
     folder) or [ViceASI](https://github.com/PEVsufferer/ViceASI) (its own folder, `plugins\` or `scripts\`).
   Coming from the original: move its `vi_radio.asi` (or `vi_radio.dll`) out of that folder first, and keep it somewhere
   else if you may want to go back.
4. Start the game, get in a car, open the radio wheel and pick **Spotify**. Spotify can be opened before or after.

Close the game window (its X or Alt+F4): Spotify then gets its volume back at once. After a crash, a forced end of the
process, or the game ending or restarting itself from its own menu, Spotify stays turned down until the next game
start; raise it in Windows' volume mixer meanwhile.

Settings go in a `vi_radio.toml` text file next to `vi_radio.asi`, one per line, e.g. `album_art = true`. All are
optional; the ones below are explained where they matter. You make this file yourself, in Notepad for example (UTF-8 and
UTF-16 both work); if it can't be read, `vi_radio.log` says so, the defaults are used and nothing updates.

**Changing settings while you play** (new in this fork): with `live_settings = true` in `vi_radio.toml` when the game
starts, later changes to the file work about a second after you save it. `vi_radio.log` says what was taken over. The two
settings for local files and the update settings still need a game start, and so does turning `live_settings` on.

Keep Spotify's **Normalize volume** on (Settings > Playback, level *Normal*): songs then come out as loud as the
game's. With normalization off everything plays louder.

Keep Spotify's own **volume slider** (bottom right in the app) at 100%: the station plays what Spotify puts out, and
the slider is steep (at 70% Spotify is already about 13 dB quieter). Windows' volume and the game's entry in the volume
mixer turn the game and the station down together, and the mod handles Spotify's own entry in the mixer itself.

**Station volume:** the station plays as loud as the game's own stations (-14 LUFS). To change that for the Spotify
station alone, put `volume_db = 4` in `vi_radio.toml` for 4 dB louder (about -10 LUFS), or a negative number for
quieter. It goes from -20 to +10; much louder than that, the loudest songs would clip.

**Bass and treble** (new in this fork): `bass_db = 4` and `treble_db = -2` in `vi_radio.toml` make the station's bass louder
and its treble quieter, each from -12 to +12 (0, the default, leaves the sound untouched). Only the Spotify station
changes, not the game's own stations and not Spotify on your PC. Raising them takes from the same room as `volume_db`:
volume and the larger of the two together go up to +10 dB, beyond that the station is turned down as a whole.

**Equalizer presets** (new in this fork): `eq_preset = bass_boost` sets bass and treble for you. A `bass_db` or `treble_db`
of your own in the file wins over the preset's.

| `eq_preset` | Bass | Treble | |
| --- | --- | --- | --- |
| `off` | 0 | 0 | The default |
| `bass_boost` | +6 | 0 | More punch |
| `treble_boost` | 0 | +5 | Brighter |
| `loudness` | +5 | +4 | Fuller at low volume |
| `warm` | +3 | -3 | Softer, less sharp |
| `voice` | -6 | +3 | Podcasts and audiobooks |
| `night` | -6 | -3 | Held back, little bass |

**Deezer** (new in this fork): `player = deezer` in `vi_radio.toml` plays the Deezer desktop app instead of Spotify, from the
next game start. The station is then called Deezer and has a record as its icon. Skipping, the volume, the song, the cover and
the dancing work as with Spotify. The wheel shows the artists as Deezer names them, songs are as loud as Deezer plays them, and
local files are not measured. It follows
[SrCapuchino's pull request](https://github.com/c4k3ss/GTA-VI-Spotify-Radio/pull/16) for the original, which was tried in the
game; this fork's version has not been yet.

**Local files:** Spotify doesn't normalize them, so the DLL does. Soon after the game starts it reads Spotify's list of
your local files and measures each file's loudness the way Spotify measures streamed songs (ITU-R BS.1770), in the
background and once per file (about a quarter of a second each). A louder one is turned down to -14 LUFS while it
plays; a quieter one is left as it is. The results are kept in `vi_radio_loudness.txt`. A file it can't read is
measured while it plays instead: then it settles within a few seconds the first time, and starts right after that.
Streamed songs are never changed. In `vi_radio.toml`: `normalize_local_files = false` turns this off, and
`local_files_lufs = -11` (Spotify's *Loud*) or `-19` (*Quiet*) matches another Spotify volume level.

**Skipping songs:** on a controller, hold d-pad left (the radio wheel) and press **B** for the next song or **X** to
go back, while the radio plays the Spotify station (**Circle** and **Square** on a DualSense or DualShock 4). Or skip in Spotify or
with your keyboard's media keys (Next / Previous Track). The wheel follows. `controller_skip = false` in
`vi_radio.toml` turns the controller buttons off.

**Volume from the controller** (new in this fork): with `controller_volume = hold` in `vi_radio.toml`, hold d-pad left (the
radio wheel) and keep **B** pressed to make the Spotify station louder or **X** to make it quieter (**Circle** and
**Square** on a DualSense or DualShock 4): 2 dB after 0.4 seconds, then 2 dB more every 0.3 seconds. A short press skips as
before, once you let go of the button. With `controller_volume = up_down`, roll the d-pad from left to up-left or down-left
instead, 2 dB each time. (The wheel uses the other buttons itself: LB and RB change the station, A turns the radio off.) It
works while the station plays, starts from `volume_db`, and lasts until the game closes (or until you save another
`volume_db`, with `live_settings`). `vi_radio.log` shows the value, to put into `volume_db` if you want to keep it.

**Buttons on the wheel** (new in this fork): with `wheel_hints = true`, the line with the artists also says what the buttons
do, while you hold the wheel open with the controller on the Spotify station, and shows the volume for 2 seconds after you
changed it.

**Spotify on the phone** (new in this fork): with `phone_app = true` in `vi_radio.toml`, the phone in the game gets a Spotify
app with the cover, the song and its artists. It needs [ViceHook](https://github.com/0x000NULL/vicehook) 0.31 or newer, or
VISE, which brings its own. Open the phone and pick its tile; the buttons are also written in the app:

| Button | |
| --- | --- |
| **A** (Cross) | Play / pause |
| D-pad left / right | Previous / next song |
| D-pad up / down | The station's volume, while it plays |
| **B** (Circle) | Back |

The tile has this fork's own picture with VISE; ViceHook's is always the game's grey placeholder. `phone_app_icon = false`
gives VISE's tile that placeholder too, so that no picture of ours is made for it. This is for finding out where a crash
comes from, not a remedy for one. It is read when the game starts.

It also starts Spotify where there is no radio, as on foot. That music comes straight from Spotify, at the volume Spotify has
on your PC and without the station's equalizer. It waits while your radio plays another station, the Spotify station takes
it over, and closing the game window pauses it. If the game ends or restarts from its own menu or crashes, it plays on: pause
it in Spotify then. A pause in the app also holds the station until you press play or leave it.

**Spotify already playing when the game starts:** it is paused once the game world has loaded, so your music only
plays through the station. To keep it playing on your PC instead, put `pause_on_start = false` in `vi_radio.toml`;
the station then takes it over while you listen and gives it back playing when you tune away.

**Radios in the world:** only your own radio plays Spotify: the car you're in, headphones, or a radio you tune to the
station yourself with its wheel (the one in your apartment, say). It keeps playing when you get out of the car, walk
away from that radio or a cutscene starts, for as long as the game keeps that radio playing; when you tune it to
another station, or the game stops playing it (you're far enough away), Spotify pauses. With `world_radios = true` in
`vi_radio.toml`, a radio elsewhere that the game tunes to the station (a shop's, another car's) plays it too; Spotify then also runs while such a radio plays out of earshot, so
songs can move on unheard.

**Continuous playback:** with `continuous_playback = true` in `vi_radio.toml`, the station behaves like the game's
own: once you have tuned to it, Spotify never pauses for you leaving it. It plays on unheard while you're on another
station or out of the car, and coming back you hear whatever is playing now. When the game window is closed, Spotify is
paused (unless it was already playing before the station took it and `pause_on_start = false`). While the game runs,
Spotify then plays only through the station.

**Album cover:** `album_art = true` in `vi_radio.toml` shows the cover of the song that's playing as the station's icon
(the one Spotify gives Windows for its media controls, cropped square). A song without a cover shows the Spotify icon.

**Your own icon:** the Spotify icon is built into `vi_radio.asi`; no separate icon file is needed. An optional
`icon_rgba.bin` next to it overrides the built-in icon, so existing icons keep working. Any square picture works:
with Python and Pillow, run `python tools/make_icon.py picture.png icon_rgba.bin`, then put the file next to
`vi_radio.asi`. A missing, unreadable or incorrectly sized override falls back to the built-in icon.

**Updates:** off by default. With `auto_update = on` in `vi_radio.toml`, it checks this repository's latest release when the
game starts. A newer `vi_radio.asi` (or `vi_radio.dll`, for a copy installed under that name) is downloaded, checked
against the size and SHA-256 GitHub reports for it, and put in place for the next game start; the previous one stays as
`vi_radio.asi.old` until the new one has run a minute. If a new version doesn't get going (it rejects your game build, or
a few starts go by without it running a minute), the previous one comes back by itself and that version is skipped. Your
own `icon_rgba.bin` is never replaced. Two settings in `vi_radio.toml` choose what happens:

* `auto_update = off` (the default) never checks, `on` updates by itself, and `ask` asks you first in a Yes / No box when
  the game starts (`true` / `false` work too).
* `auto_update_rc = off` (the default) leaves release candidates (test versions before a release) alone; `on` or
  `ask` takes them as well. It is never freer than `auto_update`: with `auto_update` off nothing updates.

A version that was only just installed checks for updates once it has run a minute instead; then `ask` waits for the
next game start, so no box comes up while you play.

**Uninstall:** delete `vi_radio.asi`, any optional `icon_rgba.bin`, and the `vi_radio*` files it wrote next to them.

**Something wrong?** [Open a bug report](../../issues/new?template=bug_report.yml) and attach `vi_radio.log` (next to
`vi_radio.asi`); it says what the mod did.

## Tested Layers

The runtimes (the compatibility layers that run the Xbox game on PC) all run the same game build, and the mod finds the
game by its code, so it should work on any of them. Only a real run shows it does.

**No version of this fork has been reported as tested on any runtime yet.** For the original there are reports for Coroq,
Darner, larp, Larp-More-Better, VODKA and YOTIKZ: see [its table](https://github.com/c4k3ss/GTA-VI-Spotify-Radio#tested-layers).

**Tried this fork?** [Send a test report](../../issues/new?template=layer_report.yml) with your `vi_radio.log`. A working
run helps as much as a broken one.

**Linux** (through Proton): this build doesn't work there, since it finds Spotify through Windows' own media controls
and the Windows Spotify app. The original has a Linux/Proton version on its [`linux`](https://github.com/c4k3ss/GTA-VI-Spotify-Radio/tree/linux) branch, made,
maintained and tested by [vantajem](https://github.com/c4k3ss/GTA-VI-Spotify-Radio/issues/21).

## What It Touches

* **The running game's memory**, while it runs: a copy of a station for the wheel, its name and icon, the song text,
  the dance, and the audio of that one station. No game file is changed, and nothing is left behind when the game
  closes.
* **Spotify's volume in the Windows volume mixer**: while the station plays, Spotify's own output is turned down to
  -80 dB, so you only hear it through the game, and it is put back when you tune away or close the game window. The old
  volume is kept in `vi_radio_spotify_volume.txt` until then. Windows keeps that volume per sound device, so only the
  device Spotify plays on is turned down, and `vi_radio_spotify_devices.txt` lists it until its volume is back. That
  works for a headset that was switched off meanwhile too: it has its old volume when it is back. If the game ends any
  other way (a crash, a forced end of the process, the game ending or restarting itself), or Spotify has no
  sound output at that moment, the next game start puts it back (or raise Spotify in the volume mixer yourself).
* **The game window's messages**: it watches the thread that owns the game window for the window being closed
  (two Windows message hooks on that one thread; nothing in other programs). While Spotify is turned down, the close
  waits about half a second, so Spotify can be paused and get its volume back first. A console handler does the same
  when the console the game was started from is closed or gets Ctrl+C.
* **Spotify's sound**: it records what Spotify plays, using Windows' per-app audio capture (Spotify's own process only,
  never your microphone or any other app), to play it through the station and to follow its beat for the dancing. Some
  antivirus programs, Kaspersky for one, count any audio recording as microphone access, so they may ask whether the
  game's runtime may use the microphone. That's this capture: allow it, or the station can't play
  Spotify.
* **Spotify's playback**: it plays and pauses Spotify through Windows' media controls (the ones your keyboard's media
  keys use), pauses a Spotify that was already playing when the game world loads (unless `pause_on_start = false`), and
  reads the song from them and the artists (and whether it is a local file) from Spotify's window (UI Automation,
  read-only). With `album_art = true` it also reads the song's cover from those media controls. It reads Spotify's
  settings file to see whether its loudness normalization is on. No Spotify account or keys.
* **Your local files**, read-only: it reads Spotify's list of them (`local-files.bnk` in Spotify's folder) and decodes
  each file once, with Windows' own decoders at background priority, to measure its loudness. Nothing is written to
  them.
* **Your controller**, read-only: while the game window is in front it reads the buttons through XInput (Windows'
  controller API) to see d-pad left + X / B, and with `controller_volume` also d-pad up / down. A DualSense or DualShock 4
  is not an XInput device, so when no XInput controller is connected it opens that pad's HID device (shared, read-only,
  USB or Bluetooth) and reads the same buttons from its input reports. Nothing is sent to the controller.
* **Spotify's mute**: muting Spotify in the volume mixer would silence it in the game too, so it is unmuted while the
  station plays and muted again afterwards.
* **The internet, for updates only, and only if you turn them on**: with `auto_update = on` or `ask` in `vi_radio.toml`, it
  asks GitHub's API once per game start for this repository's latest release (and, with `auto_update_rc` on, its list of
  recent releases) and, if there is a newer one, downloads its `vi_radio.asi` (or `vi_radio.dll`) from GitHub. Nothing else
  is fetched, and nothing is sent but a plain HTTPS request (user agent `vi_radio/<version>`). By default there is no
  network access at all.
* **A message box**, only with `auto_update = ask` (or `auto_update_rc = ask`) and only when an update is out: it
  asks at game start whether to update, and says when the update is in place.
* **Files next to the DLL**: `vi_radio.log` (what it did; look here if something is off), `vi_radio_state.json`,
  `vi_radio_spotify_volume.txt`, `vi_radio_spotify_devices.txt`, `vi_radio_loudness.txt` (local files measured); after an update `vi_radio.asi.old` and `vi_radio_update.txt` for a while.

## How It Works

* **The station** is a copy of one of the game's stations, made at start-up and added to the wheel with its own name
  and icon.
* **The audio:** the game still streams one of its own songs for the copy (the "carrier"). The DLL hooks the game's
  wave player, and each mixer tick (256 samples) it overwrites the carrier's freshly decoded audio with Spotify's,
  captured from the Spotify process. Everything after that is the game's own mixing: car, distance, volume, effects.
* **The loudness:** every song the game plays has a headroom value in its audio header, and the game plays it at
  minus that headroom (its songs are mastered so that this lands on -14 LUFS). The carrier's headroom would apply to
  your music too, so the DLL raises each block by it. Spotify normalizes to -14 LUFS as well, so they match. Local
  files, which Spotify doesn't normalize, are measured from the files themselves (or from the captured audio, if a
  file can't be read) and turned down to -14 LUFS by the DLL.
* **Song text:** the wheel's title and artist text lookups for this station, on any radio tuned to it, are answered
  with the current song.
* **The icon:** a texture the DLL makes with the game's own texture function, put in place of an off-wheel station's
  icon; a cover is a new texture over a second picture buffer.
* **The dance:** the dance reads a beat clock from the station's stream; the DLL gives it one, timed from the tempo it
  measures in Spotify's audio.

Code comments mention research scripts (`tools/*.py` other than `make_icon.py`) and dev notes that are not part of
this repository; every address they refer to is in the source.

## Building From Source

Needs Rust (MSVC toolchain) installed through rustup. `asi/rust-toolchain.toml` pins the compiler the releases are
built and tested with (rustc 1.100.1), and rustup uses it in `asi/`. A standalone Rust install ignores that file and
builds with whatever version it is.

```
cd asi
cargo build --release
```

The DLL is `asi/target/release/vi_radio.dll`; rename it to `vi_radio.asi` for an .asi loader. `--features dev` adds
research exports (memory dumps, text logs, watchpoints, a mixer recorder) for poking at the game; the normal build leaves
them out.

## Credits

* **[GTA VI Spotify Radio](https://github.com/c4k3ss/GTA-VI-Spotify-Radio)** by [c4k3ss](https://github.com/c4k3ss) and its contributors: the mod this fork is built
  on
* **[VI-Patch](https://github.com/ZiZc3/VI-Patch)** (PS5): the custom radio's wave player method, found again on the
  Xbox build

## License

[MIT](LICENSE), copyright (c) 2026 c4k3ss. Not affiliated with Rockstar Games, Take-Two Interactive or Spotify. Contains no game files or game
code.
