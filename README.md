# SnazzAMP

A small retro music player for Windows, written in Rust. Three skinned windows
— player, equalizer and playlist — that stick to each other like magnets.

<p align="center"><img src="docs/screenshot.png" width="420" alt="SnazzAMP: player, equalizer and playlist windows"></p>

## Features

- Plays **MP3, WAV, FLAC, OGG Vorbis, AAC / M4A, AIFF, CAF and MIDI**.
  MIDI uses a small built-in synthesizer, so no soundfont is needed
  (it sounds like a chiptune, not like real instruments).
- **Magnetic windows.** Drop a window near another one, or near a screen edge,
  and it snaps into place. Drag the player and everything docked to it follows.
- **Resizable playlist.** Pull the corner at the bottom right to make it longer
  or shorter. Drag rows to change their order.
- **10-band equalizer** with preamp, presets and a live response curve.
  `AUTO` remembers the equalizer setting of each track.
- **Visualizer** in four styles (spectrum bars, fine spectrum, oscilloscope,
  mirror bars), also on the full screen.
- Seek bar, volume, balance, shuffle and repeat. The volume, balance and
  equalizer sliders catch at their middle position.
- Reads artist and title from tags.
- Opens and saves the classic playlist formats: `.m3u`, `.m3u8` and `.pls`.
- Drag and drop files or folders onto any window.
- Five sizes, from 80 % to 200 %.
- One self-contained exe of about 5 MB. No runtime to install.

## Download

Get the latest build from the [Releases](https://github.com/abelbrata/snazzamp/releases) page:

| File | What it is |
|---|---|
| `SnazzAMP-x.y.z-windows-x64-setup.exe` | Installer for the current user. No administrator rights needed. |
| `SnazzAMP-x.y.z-windows-x64-portable.zip` | Unzip anywhere and run. Settings stay in the folder. |

Windows 10 or 11, 64-bit. The files are not code-signed, so Windows SmartScreen
shows a warning the first time: choose **More info → Run anyway**.

## Using it

| Where | What it does |
|---|---|
| Title bar, or any empty part of a window | Drag the window |
| `OC` / `RC` buttons | Show or hide the equalizer / the playlist |
| Square button in a title bar | Next size |
| Eject button | Open files (replaces the list and plays) |
| Clock | Switch between elapsed and remaining time |
| Visualizer (under the clock) | Click: next style. Double click: full screen |
| Logo | About |
| Slider near its middle | Catches at the middle; hold `Shift` to move it freely |
| Drag a playlist row | Move it (and the other selected rows) to a new place |
| Right click | Menu: open, sizes, always on top, exit |
| Right click on an equalizer slider | Back to 0 dB |
| Double click a playlist row | Play it |
| Ctrl / Shift + click in the playlist | Select several rows |
| Mouse wheel | Volume (player), scroll (playlist) |

Keyboard:

| Key | Action |
|---|---|
| `Z` `X` `C` `V` `B` | Previous, play, pause, stop, next |
| `Space` | Play / pause |
| `←` `→` | Seek 5 seconds |
| `↑` `↓` | Volume |
| `S` `R` | Shuffle, repeat |
| `F` or `F11` | Visualizer on the full screen (`Esc` or right click closes it; click changes the style) |
| `L` or `Ctrl+O` | Open files |
| `Enter` | Play the selected row |
| `Delete` | Remove the selected rows |
| `Ctrl+A` | Select all |

You can also start it with files or folders: `snazzamp.exe "D:\Music"`.

### Playlist files

| Format | Notes |
|---|---|
| `.m3u` | The classic playlist: one file name per line, in the one-byte Windows text of older players. |
| `.m3u8` | The same list saved as UTF-8, so names in any script survive. This is what players write today, and the default here. |
| `.pls` | The `File1=...` format. |

All three can be opened, added, dropped onto a window and saved (`LIST OPTS`).
Relative file names are taken relative to the playlist. Internet radio
addresses in a playlist are skipped.

Settings are kept in `%APPDATA%\SnazzAMP\config.json`. In the portable copy
(a `portable.txt` beside the exe) they are kept in a `settings` folder there.

## Building

You need [Rust](https://rustup.rs) (stable, MSVC toolchain) on Windows.

```powershell
cargo run --release              # build and start
cargo test                       # unit tests (window magnet, sliders, playlists)
.\build-release.ps1 -Verify      # tests, then installer and portable zip in dist\
```

### Layout of the code

| Path | Contents |
|---|---|
| `src/main.rs` | The three windows, mouse and keyboard, magnet snapping, menus |
| `src/draw.rs` | Paints each window |
| `src/skin.rs` | Where every button and slider sits on the skin |
| `src/gfx.rs` | Tiny software renderer: pictures, sprites, text |
| `src/audio.rs` | Decoding (symphonia), output (rodio), equalizer, spectrum |
| `src/midi.rs` | MIDI file reader and synthesizer |
| `src/state.rs` | Playlist, transport, settings |
| `src/win.rs` | The few Win32 calls winit does not cover |
| `installer/` | Setup / uninstall program (carries the player inside) |
| `assets/` | The skin artwork; `assets/skin/` holds the cut pieces the exe embeds |
| `tools/slice_assets.py` | Cuts `assets/layout-empty.png` and `Slider-Handles.png` into those pieces |

### Changing the skin

Edit `assets/layout-empty.png` (the three windows stacked, 998 px wide) and
`assets/Slider-Handles.png`, then run `python tools/slice_assets.py`
(needs Pillow and NumPy) and rebuild. If you move a button, update its
rectangle in `src/skin.rs`.

### Test switches

The exe has a few switches used for checking a build without touching the mouse:

```powershell
# play for 4 s, drag/snap/resize the windows by itself, write pictures and a report
snazzamp.exe "D:\Music" --snapshot out --wait 4.2 --volume 0.1 --selftest
```

`out\info.txt` then lists `PASS` / `FAIL` lines; `--seek SECONDS`, `--scale 0.75`,
`--demo`, `--about`, `--full` and `--vis 0..4` are also available. In this mode settings are neither read nor saved.

## Contributing

Issues and pull requests are welcome. Please run `cargo fmt` and
`cargo clippy --release` before sending a change; CI checks both.

## License

[MIT](LICENSE), code and artwork.

SnazzAMP builds on these libraries, each under its own license:
[winit](https://github.com/rust-windowing/winit),
[softbuffer](https://github.com/rust-windowing/softbuffer),
[symphonia](https://github.com/pdeljanov/Symphonia) (MPL-2.0),
[rodio](https://github.com/RustAudio/rodio),
[midly](https://github.com/kovaxis/midly),
[fontdue](https://github.com/mooman219/fontdue),
[image](https://github.com/image-rs/image) and
[rfd](https://github.com/PolyMeilex/rfd).

SnazzAMP is an independent project inspired by the look of late-1990s desktop
music players. It is not affiliated with, or endorsed by, any of them.
