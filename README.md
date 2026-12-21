<p align="center"><img src="res/brim.png" width="88" alt="Brim icon"></p>

<h1 align="center">Brim</h1>

<p align="center">A light, native edge dashboard for Windows 10 and 11, written in Rust.</p>

<p align="center">
  <a href="https://github.com/iHakawaTi/brim/releases/latest"><b>Download Brim.exe</b></a>
  &nbsp;·&nbsp; <a href="#features">Features</a>
  &nbsp;·&nbsp; <a href="#how-it-stays-light">How it stays light</a>
  &nbsp;·&nbsp; <a href="#settings">Settings</a>
</p>

<p align="center">
  <img alt="License: GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue">
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4">
  <img alt="Written in Rust" src="https://img.shields.io/badge/Rust-native-B7410E">
  <a href="https://github.com/iHakawaTi/brim/actions"><img alt="Build" src="https://github.com/iHakawaTi/brim/actions/workflows/build.yml/badge.svg"></a>
</p>

<p align="center"><img src="docs/images/home.png" alt="Brim's Home page: the time, a song playing with its cover, quick toggles, volume, brightness and system readouts"></p>

Rest the mouse at the top middle of your screen, or press **Win+Alt+E**, and a panel pours out of the edge: what's playing, quick toggles, a calendar and timer, system stats and a few everyday tools. Move away and it tucks back in, hands its graphics memory back to Windows and goes quiet.

One small `.exe` of under 1 MB. No installer, no runtime, no web view, and no network access unless you turn on lyrics or weather.

## Get it

1. Download `Brim.exe` from the [latest release](https://github.com/iHakawaTi/brim/releases/latest). A `.sha256` file sits next to it if you want to check the download.
2. Put it anywhere and run it. The first time, the panel opens to say hello.
3. To have it start with Windows, switch on **Start with Windows** in Settings.

Windows SmartScreen may warn about an unsigned app the first time; choose **More info**, then **Run anyway**. To quit, right-click the tray icon and choose **Exit**.

## The rim

<p align="center"><img src="docs/images/pill-states.png" width="600" alt="The pill showing a new song, resting with the song's progress along its rim, and showing the volume"></p>

A lit line runs along the bottom lip of the pill and the panel. It fills as the song plays, or empties as your timer runs down, so one glance at the edge tells you where you are.

The pill itself slides out of the edge while something plays (or always, or never). For a moment it opens up to show news: a new song with its cover, the volume as it changes, plugging in or unplugging, a low battery at 20% and 10%, or a finished timer. Scroll over it to change the volume; hover it to open the panel.

## Features

<table>
  <tr>
    <td><img src="docs/images/media.png" alt="Media page"></td>
    <td><img src="docs/images/time.png" alt="Time page with a calendar and a running timer"></td>
  </tr>
  <tr>
    <td><img src="docs/images/system.png" alt="System page"></td>
    <td><img src="docs/images/settings.png" alt="Settings page"></td>
  </tr>
</table>

- **Home.** The time, date and weather; what's playing with its cover; labelled toggles for Wi-Fi, Bluetooth, keep-awake and the timer; volume and, on laptops, screen brightness; processor, memory and battery. With nothing playing, the clock takes the space instead of an empty player.
- **Media.** A large cover that crossfades between songs, title, artist and album, a seek bar, play/pause, previous, next and volume. Works with anything that uses Windows' media controls: Spotify, browsers, Media Player, VLC and more.
- **Synced lyrics** (optional). Time-synced lyrics for the song you're playing, from lrclib.net. Click a line to jump there. Cached for the last 300 songs. Brim bundles no lyrics.
- **Time.** A month calendar whose weeks start on the day your region uses, and a timer with one-click lengths, pause and a ring that empties.
- **Shelf.** Drag files or text onto the top of the screen and the panel opens to keep them, up to ten. Click one to copy it (files paste as files) or drag it back out to drop it anywhere.
- **Sound.** Speaker volume, plus volume and mute for each app that's making sound.
- **System.** The processor's last minute as a chart, memory, free space on C:, battery and uptime. Lock, sleep and screenshot, then sign out, restart and shut down, which need a press-and-hold so they can't happen by accident.
- **Weather** (optional). Type a city and Home shows the temperature, sky and today's high and low from open-meteo.com.
- **Settings in the panel.** Themes, the pill, which screen it opens on and the common switches. Changes are written to `config.toml` with its comments kept; everything else lives in that file.
- **Keyboard.** Win+Alt+E opens it. Arrows or 1 to 7 switch pages, Tab moves through the buttons with a visible focus ring, Enter presses (hold it for the power buttons), arrows move a focused slider, Space plays or pauses, Esc closes.
- **Hover tips** on every button, **multi-monitor** support at each screen's scale, a **tray icon**, and it **stays out of the way** of fullscreen games, videos and slideshows.

### Themes

<table>
  <tr>
    <td><img src="docs/images/porcelain.png" alt="Porcelain theme"></td>
    <td><img src="docs/images/midnight.png" alt="Midnight theme"></td>
  </tr>
</table>

**Album**, the default, is lit by the cover of what's playing: its colors fall in from the top edge and its most vivid one becomes the accent, dimmed as far as the text needs to stay easy to read. Twelve more keep still: Graphite, Midnight, Obsidian (true black, for OLED), Emerald, Plum, Rosewood, Slate, Aurora, Smoke and Frost (see-through glass), Porcelain and Sand (light). Every theme's text contrast is checked by the tests.

## Motion

Everything moves on springs that are stepped by elapsed time, so it looks the same at 60, 120 or 30 frames a second and stops exactly when it settles. You can reverse any motion midway and it carries on from where it is.

- The pill slides out of the edge, stretches for news and grows into the panel.
- Pages glide a few pixels in from the side they come from, and the marker in the rail follows. Pages turned from the keyboard change at once.
- Buttons answer a press immediately and let go softly. The volume bar glides to its new level; covers and their light crossfade; lyrics scroll line to line.
- Digits all have the same width, so clocks and percentages never jiggle.
- **Reduce motion** in Settings turns all of it off.

## How it stays light

Measured on a 16-core laptop (memory is the working set, as Task Manager's Details tab shows it):

| State | CPU | Memory |
| --- | --- | --- |
| Hidden | 0% | about 6 MB |
| Pill always on, with the clock | about 0.2% of one core | about 19 MB |
| Panel open and still | about 0.5% of one core | about 42 MB, handed back a few seconds after it closes |

- Nothing is drawn unless something changes. When nothing moves, Brim sleeps in Windows' message queue.
- The pill wakes only when it would look different: every few pixels of a song's progress, every second of a running timer, or once a minute for the clock.
- Volume, speakers, media, Wi-Fi and Bluetooth, power and config changes arrive as events; nothing is polled. Stats are read once a second only while the panel is open, and the mixer only while its page shows.
- Animation frames are paced to the display. The Direct3D/Direct2D device is dropped a few seconds after the panel closes, and while closed Brim asks Windows for efficiency mode and trims its memory.
- Lyrics and weather use WinHTTP from Windows itself (no TLS library in the exe) on their own thread with short timeouts. Media and radio calls run on their own thread too, so a slow app never stutters the UI.
- The cover's light is 64 colored pixels stretched by the GPU, not a live blur. Cover art is decoded at 320 px at most.
- Release builds use LTO, a single codegen unit, `panic = abort` and are stripped.

## Settings

Brim writes `%APPDATA%\Brim\config.toml` the first time it runs, with a comment on every key. Save the file and changes apply straight away. Bad values fall back to their defaults and are noted in `%APPDATA%\Brim\brim.log`.

| Key | Default | What it does |
| --- | --- | --- |
| `panel_width`, `panel_height`, `corner_radius` | 900, 340, 28 | Size of the open panel in pixels at 100% scaling |
| `hover_width`, `hover_delay_ms`, `close_delay_ms` | 220, 90, 380 | The hover strip at the top edge, and how long to wait |
| `hotkey` | `Win+Alt+E` | Shortcut, like `Ctrl+Shift+Space`, or `off`. Up to 0.4 it was Win+Alt+B, which Windows 11 uses to switch HDR; if that's still in your file and taken, Brim uses Win+Alt+E |
| `island` | `media` | Pill: `media`, `always` or `off` |
| `look`, `accent` | `album`, `#8BD3C7` | `album`, `graphite`, `midnight`, `obsidian`, `emerald`, `plum`, `rosewood`, `slate`, `aurora`, `smoke`, `frost`, `porcelain` or `sand`, and the accent Album uses when nothing is playing |
| `screen` | `mouse` | `mouse` or `primary` |
| `reduce_motion` | `false` | Skip animations |
| `hide_on_fullscreen` | `true` | Stay away during fullscreen apps |
| `release_gpu_after_sec` | `6` | Free graphics memory this long after closing |
| `clock_24h` | `false` | 24-hour clock |
| `start_page` | `home` | `home`, `media`, `time`, `shelf`, `sound`, `system` or `settings` |
| `lyrics` | `false` | Fetch synced lyrics from lrclib.net |
| `weather_city` | empty | City for weather from open-meteo.com; empty means off |
| `temperature_unit` | `celsius` | `celsius` or `fahrenheit` |
| `shelf_keep` | `false` | Keep shelf items after a restart (saved to `shelf.txt`) |
| `alerts` | `true` | Open the pill for a moment for volume, songs and power |

## Building

Install [Rust](https://rustup.rs) with the MSVC toolchain, then:

```
cargo build --release
```

The executable is `target\release\brim.exe`. `cargo test` runs the unit tests for the platform-independent core (animation, layout, themes and their contrast, config, hotkeys, calendar, timer, formatting, lyrics and the weather and lyrics replies, with made-up sample data) on any OS. GitHub Actions builds, lints and tests every push on Windows and attaches `Brim.exe` to tagged releases.

```
src/core/   plain Rust with unit tests: springs, layout, themes, config, calendar, timer...
src/win/    the Windows layer: windows and input, Direct2D drawing, pages, media, audio, shelf
```

## Privacy

Out of the box Brim makes no network requests. Two optional features do, each straight to the service named:

| Feature | Service | What it sends | When |
| --- | --- | --- | --- |
| Synced lyrics | lrclib.net | Title, artist, album and length of the song | When a song starts, unless it's cached or lyrics are off |
| Weather | open-meteo.com | The city you typed, then its coordinates | When the panel opens, at most every 30 minutes, only with a city set |

Everything else stays on your PC: settings, the log and the lyrics cache live in `%APPDATA%\Brim`; start with Windows uses the usual `HKCU\...\Run` entry.

## Credit

Brim is a ground-up Rust rewrite inspired by [Astraeus](https://github.com/Icetist/Astraeus) by **Icetist**, which is released under the GNU GPL v3. Brim has its own name, look and code, and is released under the same license.

Left out on purpose: stock, sports, crypto and account widgets (they need keys and network calls), an auto-updater, clipboard history (Windows has Win+V, and Brim would have to read everything you copy) and other apps' notifications (Windows only gives those to packaged apps).

## License

GPL-3.0-or-later. Brim is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. See [LICENSE](LICENSE).
