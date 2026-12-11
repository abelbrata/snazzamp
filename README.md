# SnazzAMP

A small retro music player for Windows, macOS, and Linux, written in Rust. Skinned windows
— player, equalizer, playlist and radio — that stick to each other like magnets.

<p align="center"><img src="docs/screenshot.png" width="420" alt="SnazzAMP: player, equalizer and playlist windows"></p>

## Features

- Plays **MP3, WAV, FLAC, OGG Vorbis, AAC / M4A, AIFF, CAF and MIDI**.
  MIDI uses a small built-in synthesizer, so no soundfont is needed
  (it sounds like a chiptune, not like real instruments).
- **Internet radio.** A station browser (search by name, country and genre,
  favorites) and any Shoutcast / Icecast address; shows the song on air and
  reconnects by itself.
- **Magnetic windows.** Drop a window near another one, or near a screen edge,
  and it snaps into place. Drag the player and everything docked to it follows.
- **Resizable playlist.** Pull the corner at the bottom right to make it longer
  or shorter. Drag rows to change their order.
- **10-band equalizer** with preamp, presets and a live response curve.
  `AUTO` remembers the equalizer setting of each track.
- **Visualizer** in four styles (spectrum bars, fine spectrum, oscilloscope,
  mirror bars, fire), also on the full screen.
- Seek bar, volume, balance, shuffle and repeat. The volume, balance and
  equalizer sliders catch at their middle position.
- Reads artist and title from tags.
- Opens and saves the classic playlist formats: `.m3u`, `.m3u8` and `.pls`.
- Drag and drop files or folders onto any window.
- Scale the interface by dragging the bottom-right grip. The selected size is saved.
- The Windows executable is self-contained.

## Installation

### Download the installers

The platform builds are attached to successful GitHub Actions runs. Sign in to
GitHub, open the relevant run, and download its artifact from the **Artifacts**
section. GitHub Actions artifacts expire according to the repository's retention
settings.

- [macOS and Debian builds](https://github.com/epitty1023/snazzamp/actions/workflows/desktop-packages.yml)
  include the universal Mac disk image and Debian packages.
- [Fedora RPM builds](https://github.com/epitty1023/snazzamp/actions/workflows/rpm-packages.yml)
  include Intel/AMD and ARM packages.
- The original [Windows releases](https://github.com/abelbrata/snazzamp/releases)
  provide the Windows installer and portable ZIP.

For these builds, select a successful run on the `port/macos-debian` branch.
Download the artifact for your computer and extract the downloaded ZIP.

### macOS

The universal disk image supports macOS 12 and later on Intel and Apple silicon,
including M4.

1. Open `SnazzAMP-0.4.0-macos-universal.dmg`.
2. Drag **SnazzAMP** to **Applications**, then open it from Applications.
3. If macOS blocks the first launch, open **System Settings → Privacy &
   Security** and choose **Open Anyway** after attempting to open SnazzAMP.

The app is ad hoc signed and is not notarized by Apple. When updating an existing
installation, quit SnazzAMP and replace the app in Applications. Its saved
settings include the selected window size.

### Debian Linux

The packages support Debian 12 and newer. Choose the package for your processor.
Run these commands from the folder containing the downloaded package.

For 64-bit Intel or AMD:

```bash
sudo apt install ./snazzamp_0.4.0_amd64.deb
```

For 64-bit ARM:

```bash
sudo apt install ./snazzamp_0.4.0_arm64.deb
```

Launch **SnazzAMP** from the applications menu or run `snazzamp`.

### Fedora Linux

These RPM packages have been tested on Fedora 42. Choose the package for your
processor and run the corresponding command from its download folder.

For 64-bit Intel or AMD:

```bash
sudo dnf install ./snazzamp-0.4.0-1.fc42.x86_64.rpm
```

For 64-bit ARM:

```bash
sudo dnf install ./snazzamp-0.4.0-1.fc42.aarch64.rpm
```

Launch **SnazzAMP** from the applications menu or run `snazzamp`. Other
RPM-based distributions have not been tested.

On Linux, SnazzAMP uses X11 or XWayland for magnetic window positioning.
Tray controls, global media controls, and in-app installer updates are available
on Windows.

### Building installers

Install stable Rust first. The scripts put packages in `dist/` by default.

- **macOS:** Install Xcode Command Line Tools, run
  `rustup target add aarch64-apple-darwin x86_64-apple-darwin`, then
  run `packaging/macos.sh`.
- **Debian:** Install `build-essential pkg-config libasound2-dev libgtk-3-dev`,
  then run `packaging/debian.sh`.
- **Fedora:** Install `gcc gcc-c++ make alsa-lib-devel gtk3-devel
  pkgconf-pkg-config rpm-build`, then run `packaging/rpm.sh`.

Drag the bottom-right grip of the player to resize the interface. The selected
size is saved when SnazzAMP exits.

## Using it

| Where | What it does |
|---|---|
| Title bar, or any empty part of a window | Drag the window |
| `OC` / `RC` / `RADIO` buttons | Show or hide the equalizer / the playlist / the radio window |
| Square button in a title bar | Next size |
| Eject button | Open files (replaces the list and plays) |
| Clock | Switch between elapsed and remaining time |
| Visualizer (under the clock) | Click: next style. Double click: full screen |
| Logo | About |
| Slider near its middle | Catches at the middle; hold `Shift` to move it freely |
| Drag a playlist row | Move it (and the other selected rows) to a new place |
| Right click | Menu: open, sizes, skin, crossfade, sleep timer, radio recording, always on top, exit |
| Right click a playlist row | Play, play next (queue), find, remove, track info |
| Double click the player's title bar | Mini mode: one line with clock, title and buttons |
| Right click on an equalizer slider | Back to 0 dB |
| Double click a playlist row | Play it |
| Ctrl / Shift + click in the playlist | Select several rows |
| Mouse wheel | Volume (player), scroll (playlist, radio) |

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
| `Ctrl+R` | Show or hide the radio window |
| `J` or `Ctrl+F` | Find in the playlist: type, `↑` `↓` choose, `Enter` plays, `Esc` closes |
| `I` | Track info: tags and cover picture |
| `Ctrl+M` | Mini mode |
| Media keys (Windows) | Play / pause, stop, next, previous, also while another program is in front |
| `Ctrl+L` | Open location: type or paste a stream address |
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
Relative file names are taken relative to the playlist. `http://` and
`https://` addresses in a playlist are played as radio stations.

### Radio

The `RADIO` button (or `Ctrl+R`) opens the station browser. It starts with the
most popular stations.

| Where | What it does |
|---|---|
| Text field + `SEARCH` (or `Enter`) | Look stations up by name. A stream address (`http...`) typed or pasted (`Ctrl+V`) here is played directly |
| `COUNTRY`, `GENRE` | Narrow the search |
| `FAVORITES` | Show your saved stations instead of the search results |
| Double click a station, or `PLAY` | Play it (it does not go into the playlist) |
| `ADD`, `ADD ALL` | Put the selected station, or all listed ones, into the playlist |
| Right click a station | Play, add, add to or remove from favorites |
| Corner at the bottom right | Make the window longer or shorter |

Stations are ordinary playlist rows: they can be mixed with files, reordered
and saved in a playlist. While a station plays, the title shows the song on
air (when the station tells), the clock shows how long you have listened, and
the seek bar rests.

The station list comes from [Radio Browser](https://www.radio-browser.info), a
free community directory; your search words are sent to it. MP3, AAC and Ogg
streams are played. HLS stations are not supported, and HE-AAC (`AAC+`)
streams play without their high-frequency extension.

Settings are kept in `%APPDATA%\SnazzAMP\config.json`. In the portable copy
(a `portable.txt` beside the exe) they are kept in a `settings` folder there.

### More

| Feature | How |
|---|---|
| Record radio | Menu, "Record radio", while a station plays. Files go to `Music\SnazzAMP Recordings`, one per song when the station sends titles (an Ogg stream stays one file). Recordings start and end where the song title changes, which is not exact. Record only what you may. |
| Crossfade | Menu, "Crossfade": the next track fades in under the end of the current one. |
| Sleep timer | Menu, "Sleep timer": stop after a time, or at the end of the track. |
| Queue | Right click a playlist row, "Play next". Queued rows are played first, in the order shown as `[1]`, `[2]`. |
| Explorer | The installer can add SnazzAMP to "Open with" and "Add to SnazzAMP playlist" to the right-click menu (on Windows 11 under "Show more options"). Which program opens music by default stays your choice in Windows. |
| Tray and taskbar | An icon in the notification area: a click hides or shows the player, a right-click has Play, Next and Exit. With "Close button hides to tray" the music goes on when the player is closed. The taskbar preview of the player has Previous, Play / Pause and Next buttons. |
| Edit tags | In the track info window (`I`), `EDIT` or `F2` opens the tag editor: title, artist, album, year, genre, track number and the cover picture (JPEG or PNG). `Enter` saves, `Esc` cancels. The file that plays goes on at the same place after saving. Works for MP3, FLAC, Ogg, Opus, M4A, WAV, AIFF and APE. |
| Updates | At start SnazzAMP asks GitHub for the newest release and says so when there is one. Nothing is downloaded by itself: "Update to SnazzAMP ... now" in the menu fetches the installer from the release page, checks it against the SHA-256 GitHub gives for it, closes the player, installs and starts the new one. A portable copy gets the release page in the browser instead. Switch the check off with "Check for updates at start" in the menu. |

### Skins

A skin is a folder of PNG pictures with the names of the built-in ones, in a
`skins` folder beside `snazzamp.exe` or in `%APPDATA%\SnazzAMP\skins`. Choose
it in the menu under "Skin". Pictures a skin leaves out come from the built-in
skin.

A skin can also change the colours of what the player draws itself (clock,
titles, list rows, the selected row, visualizer, equalizer curve) with a
`colors.json` in its folder; "Create skin template" writes one with the
built-in colours to start from.

Seven extra skins come with the player, each with its own colours:

| Skin | Look |
|---|---|
| **Neon Grid** | A dark head-up display: thin glowing lines, cut corners, outline buttons. |
| **Retro Hi-Fi** | A 1970s amplifier: brushed aluminium, chrome buttons, black glass, a strip of walnut. |
| **Cassette** | A portable tape player: black plastic, cream keys, a paper label, orange marks. |
| **Terminal** | A green text screen: line frames, block cursor, monospace letters. |
| **Block World** | Stone, dirt with grass and planks in chunky pixels, with pixel lettering. |
| **Vice Sunset** | Poster art of a city at dusk: sunset bands, palms, a skyline, slanted keys. |
| **Carbon Red** | The built-in shapes in carbon grey with red lines. |

Neon Grid is drawn by `tools/make_neon_skin.py`; Retro Hi-Fi, Cassette,
Terminal, Block World and Vice Sunset by `tools/make_retro_skins.py`, which walks one layout with a theme
per skin; Carbon Red is the built-in skin recoloured by `tools/make_skin.py`.
All three scripts are starting points for skins of your own.

"Create skin template" in that menu writes a complete copy of the built-in
skin to start from, with a `guide` folder: one picture per window on which
every button (pink) and every area the program draws into (blue) is marked
and named, and a `README.txt` with the sizes and rules. Positions are fixed;
a skin changes how things look, not where they are. Display areas are
filled black by the program, so choose text colours that read on black.

## Building

You need [Rust](https://rustup.rs) (stable, MSVC toolchain) on Windows.

```powershell
cargo run --release              # build and start
cargo test                       # unit tests (window magnet, sliders, playlists, radio)
.\build-release.ps1 -Verify      # tests, then installer and portable zip in dist\
```

### Layout of the code

| Path | Contents |
|---|---|
| `src/main.rs` | The windows, mouse and keyboard, magnet snapping, menus |
| `src/draw.rs` | Paints each window |
| `src/skin.rs` | Where every button and slider sits on the skin |
| `src/gfx.rs` | Tiny software renderer: pictures, sprites, text |
| `src/audio.rs` | Decoding (symphonia), output (rodio), equalizer, spectrum |
| `src/midi.rs` | MIDI file reader and synthesizer |
| `src/shell.rs` | Tray icon and the buttons in the taskbar preview |
| `src/tags.rs` | Reading and writing tags for the tag editor |
| `src/net.rs` | Internet radio: streams, song titles, recording, station directory; update check |
| `src/smtc.rs` | Media keys and Windows' media panel |
| `src/state.rs` | Playlist, transport, settings |
| `src/win.rs` | The few Win32 calls winit does not cover |
| `installer/` | Setup / uninstall program (carries the player inside) |
| `assets/` | The skin artwork; `assets/skin/` holds the cut pieces the exe embeds |
| `tools/slice_assets.py` | Cuts the layout pictures and sprite sheets into those pieces |
| `skins/` | Extra skins that are packed with the player |
| `tools/make_skin.py` | Makes the Carbon Red skin from the built-in one |
| `tools/make_neon_skin.py` | Draws the Neon Grid skin |
| `tools/make_retro_skins.py` | Draws the Retro Hi-Fi, Cassette, Terminal, Block World and Vice Sunset skins |

### Changing the skin

Edit `assets/layout-empty.png` (player, equalizer and playlist stacked, 998 px
wide), `assets/layout-radio.png`, `assets/Slider-Handles.png` and
`assets/buttons-radio.png`, then run `python tools/slice_assets.py`
(needs Pillow and NumPy) and rebuild. If you move a button, update its
rectangle in `src/skin.rs`.

### Test switches

The exe has a few switches used for checking a build without touching the mouse:

```powershell
# play for 4 s, drag/snap/resize the windows by itself, write pictures and a report
snazzamp.exe "D:\Music" --snapshot out --wait 4.2 --volume 0.1 --selftest
```

`out\info.txt` then lists `PASS` / `FAIL` lines; `--seek SECONDS`, `--scale 0.75`,
`--demo`, `--about`, `--full`, `--vis 0..4`, `--radio "words"` (open the radio
window and search) and `--radio-play` are also available. In this mode settings are neither read nor saved.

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
