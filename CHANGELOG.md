# Changelog

## Unreleased

- Added Fedora RPM packages for x86_64 and aarch64.

- Added macOS support for Intel and Apple silicon, including M4, with a
  universal disk image for macOS 12 and later.
- Added Debian Linux support for 64-bit Intel/AMD and ARM, with installable
  .deb packages. Magnetic windows use X11 or XWayland.
- Added native desktop menus, clipboard integration, platform-specific
  settings folders, bundled skins, and build workflows for the new platforms.
- Added a visible grip at the bottom-right corner of the player. Drag it to
  scale the interface and its attached windows. The selected size is saved
  when the player exits.
- New installations start at a smaller size. Existing installations retain
  their saved size.
- Windows tray and taskbar controls, global media controls, and in-app
  installer updates remain specific to Windows.

## 0.4.0

- Update from inside the player: the menu entry fetches the new installer,
  checks its SHA-256 against the release, installs it and starts the new
  version. Portable copies still get the release page.
- Tray icon: click to hide or show the player, right-click for Play, Next
  and Exit; "Close button hides to tray" keeps the music going.
- Previous, Play / Pause and Next buttons in the taskbar preview.
- Tag editor in the track info window (`EDIT` or `F2`): title, artist, album,
  year, genre, track number and cover picture.
- Skins can set the colours of text, selection, visualizer and equalizer
  curve with a `colors.json`; all seven extra skins now have their own.

## 0.3.0

- Internet radio: a fourth window to find stations (name, country, genre,
  favorites), with data from the Radio Browser directory.
- Shoutcast / Icecast streams (MP3, AAC, Ogg) play from any `http(s)` address:
  typed into the radio window (`Ctrl+L`), or from a `.m3u` / `.pls` playlist.
  The title shows the song on air; a lost connection is made again by itself.
- A station plays straight from the radio window, without going into the
  playlist; `ADD` still puts it there.
- Record radio: the station is written to `Music\SnazzAMP Recordings` as it
  plays, one file per song where the station sends titles.
- Media keys of keyboards and headsets work while SnazzAMP is in the
  background, and Windows' media panel shows the title.
- Find in the playlist (`J` or `Ctrl+F`): type part of a title, `Enter` plays it.
- Play queue: right click a row, "Play next"; queued rows show their turn.
- Track info window (`I`): tags, technical data and the cover picture of the
  file. The cover also shows on the full-screen visualizer.
- A new visualizer style, Fire: flames that rise from the spectrum, in the
  player and on the full screen.
- Crossfade between tracks: off, 2, 4, 6 or 8 seconds.
- Mini mode (`Ctrl+M`, or double click the player's title bar): the player
  shrinks to one line with clock, title and transport buttons.
- Sleep timer: stop after 15 to 90 minutes, or at the end of the track.
- Skins: a folder of pictures in `skins` replaces the built-in look; "Create
  skin template" writes a copy of the built-in skin with a guide picture per
  window that marks every button and display area.
- Seven more skins come with the player: Neon Grid, Retro Hi-Fi, Cassette,
  Terminal, Block World, Vice Sunset (all drawn from nothing) and Carbon Red
  (a recolouring).
- Only one SnazzAMP runs: files opened from Explorer go to the running player.
  `snazzamp --enqueue FILES` adds them to the list instead of replacing it.
- The installer can offer SnazzAMP in Explorer's "Open with" and add "Add to
  SnazzAMP playlist" to the right-click menu of music files and folders.
- A message and a menu entry tell when a newer release is on GitHub (can be
  switched off in the menu).
- The playlist is as tall as the player and the equalizer together and starts
  beside them.

- Playback carries on by itself when the sound device goes away (headphones
  unplugged, Bluetooth off, a monitor with speakers asleep) instead of
  standing still.
- MP3 files whose ID3v2 tag cannot be read (compressed frames) are played
  instead of skipped.

## 0.2.0

- Volume, balance and equalizer sliders catch at their middle position
  (hold `Shift` to move them freely).
- Playlist rows can be dragged to a new place; several selected rows move together.
- About window (click the logo, or use the menu).
- Playlists: `.pls` can be opened and saved; `.m3u` files in the one-byte
  Windows text of older players are read correctly.
- Visualizer styles: spectrum bars, fine spectrum, oscilloscope, mirror bars, off.
  Click the visualizer for the next style.
- Full-screen visualizer: double click the visualizer, or press `F` / `F11`.

## 0.1.0

- First release: player, equalizer and playlist windows that snap together;
  MP3, WAV, FLAC, OGG, AAC/M4A, AIFF, CAF and MIDI playback; installer and
  portable zip.
