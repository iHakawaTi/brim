<p align="center"><img src="res/brim.png" width="96" alt="Brim icon"></p>

# Brim

A light, native edge dashboard for Windows 10 and 11, written in Rust.

Rest the mouse at the top middle of your screen, or press **Win+Alt+B**, and a panel pours out of the edge with what's playing, quick toggles, system stats and a few everyday tools. Move away and it tucks back in, hands its graphics memory back to Windows and goes quiet.

One small `.exe`. No installer, no runtime, no web view, and no network access unless you turn on lyrics or weather.

## Credit

Brim is a ground-up Rust rewrite inspired by [Astraeus](https://github.com/Icetist/Astraeus) by **Icetist**, which is released under the GNU GPL v3. Brim has its own name, look and code, and is released under the same license (see [LICENSE](LICENSE)).

## Features

- **The island.** A small pill at the top of the screen while music plays (or always, or never). Hover it and it grows into the full panel.
- **Now playing.** Cover art that crossfades between songs, title, artist and app, play/pause, previous, next and a seek bar. Works with anything that uses Windows' media controls: Spotify, browsers, Media Player, VLC and more.
- **Synced lyrics (optional).** Turn on Synced lyrics in Settings and the Media page shows time-synced lyrics for the song you're playing, fetched from lrclib.net. The current line is highlighted, the rest scroll smoothly, and clicking a line jumps there. Lyrics are cached for the last 300 songs, so a replay needs no network. Brim bundles no lyrics.
- **Weather (optional).** Type a city in Settings and Home shows the temperature, sky and today's high and low from open-meteo.com. Celsius or Fahrenheit.
- **Shelf.** Drag files or text onto the top of the screen (or the open panel) and the panel opens on the Shelf to keep them, up to ten, newest first. Click a card to copy it (files paste as files), or drag it back out to drop it anywhere. Only paths are kept, and nothing is saved to disk unless you turn on Keep the shelf after restart.
- **Sound page.** Speaker volume plus a mixer with volume and mute for each app making sound.
- **Quick toggles.** Wi-Fi, Bluetooth, keep-awake and a timer, plus volume with mute. Scroll over a slider to nudge it.
- **System.** CPU with a one-minute sparkline, memory, free space on C:, uptime and battery.
- **Tools.** Lock, sleep, sign out, restart, shut down (the last three need a press-and-hold), keep-awake, a timer and a screenshot shortcut.
- **Settings page.** Pick the theme, the pill, which screen it opens on, and switch the clock, motion, fullscreen hiding, start with Windows, lyrics and units, all inside the panel. Changes are written to `config.toml` with its comments kept.
- **Themes.** Thirteen of Brim's own, designed to feel calm: a quiet top-to-bottom gradient, translucent cards with hairline edges, light-weight numerals and accents used as soft tints rather than solid blocks. Album (follows the cover), Graphite, Midnight, Obsidian (true black), Emerald, Plum, Rosewood, Slate, Aurora, Smoke and Frost (see-through glass), Porcelain and Sand (light). Names from earlier versions still work in the config.
- **Hover tips.** Rest the mouse on any button for a moment and a short tip says what it does.
- **Keyboard.** Win+Alt+B opens it; arrows or 1 to 7 switch pages, Space plays or pauses, Esc closes.
- **Multi-monitor.** Opens on the screen the mouse is on, at that screen's scale.
- **Tray icon** with Settings, Start with Windows, Open log and Exit.
- **Hides during fullscreen** games, videos and presentations.

## Animation

Every motion runs on springs or short fades that are stepped by elapsed time, so they look the same at 60, 144 or 30 frames a second, and stop exactly when they settle:

- The pill grows into the panel with no bounce; content fades in just after the shape.
- Pages glide a few pixels in from the side they come from.
- Buttons, rows and sliders ease their highlight in and out on hover, and sink slightly when pressed.
- Switches slide their knob; covers crossfade; lyrics scroll line to line.
- Reduce motion in Settings turns all of it off.

Frames are only drawn while one of these is moving. The lyrics view doesn't redraw every frame either: Brim sets a timer for the exact moment the next line starts.

## How it stays light

- Nothing is drawn unless something moves. When the panel is still, the app sleeps in Windows' message queue and uses no CPU.
- Animation frames are paced to the display (DwmFlush), and springs settle exactly, so the frame loop stops the moment motion ends.
- The Direct3D/Direct2D device is dropped a few seconds after the panel closes, and the driver is asked to trim its memory.
- While closed, Brim asks Windows for efficiency mode (EcoQoS) and trims its working set.
- Stats are sampled once a second only while the panel is open; the mixer is read only while the Sound page shows. Media, radios and config changes arrive as events, not polling.
- Lyrics and weather use WinHTTP from Windows itself (no TLS library in the exe), on their own thread, with short timeouts. Weather refreshes at most every 30 minutes, and only when the panel opens.
- Media and radio calls run on their own thread, so a slow app never stutters the UI.
- Cover art is decoded at 256px at most, whatever size the app hands over.
- Release builds use LTO, a single codegen unit, `panic = abort` and are stripped.

## Compared with Astraeus

Kept and rebuilt: the edge panel with hover and shortcut, the pill, media controls and cover art, album colors, synced lyrics, weather, a volume mixer, the shelf, Wi-Fi and Bluetooth toggles, volume and mute, system stats, power tools with hold-to-confirm, keep-awake, timer, fullscreen hiding, tray menu, start with Windows, in-panel settings, live-reloading config.

Left out on purpose: stock, sports, crypto and account widgets (they need keys and network calls), the auto-updater, and themes copied from other apps. Brim's themes and animations are its own.

Planned next: a calendar, a Bluetooth device list, brightness, and side-edge placement.

## Settings

Brim writes `%APPDATA%\Brim\config.toml` the first time it runs, with a comment on every key. Save the file and changes apply straight away. Bad values fall back to their defaults and are noted in `%APPDATA%\Brim\brim.log`.

| Key | Default | What it does |
| --- | --- | --- |
| `panel_width`, `panel_height`, `corner_radius` | 900, 340, 28 | Size of the open panel in pixels at 100% scaling |
| `hover_width`, `hover_delay_ms`, `close_delay_ms` | 220, 90, 380 | The hover strip at the top edge, and how long to wait |
| `hotkey` | `Win+Alt+B` | Shortcut, like `Ctrl+Shift+Space`, or `off` |
| `island` | `media` | Pill: `media`, `always` or `off` |
| `look`, `accent` | `album`, `#8BD3C7` | `album`, `graphite`, `midnight`, `obsidian`, `emerald`, `plum`, `rosewood`, `slate`, `aurora`, `smoke`, `frost`, `porcelain` or `sand`, and the accent Album uses when nothing is playing |
| `screen` | `mouse` | `mouse` or `primary` |
| `reduce_motion` | `false` | Skip animations |
| `hide_on_fullscreen` | `true` | Stay away during fullscreen apps |
| `release_gpu_after_sec` | `6` | Free graphics memory this long after closing |
| `clock_24h` | `false` | 24-hour clock |
| `start_page` | `home` | `home`, `media`, `shelf`, `sound`, `system`, `tools` or `settings` |
| `lyrics` | `false` | Fetch synced lyrics from lrclib.net |
| `weather_city` | empty | City for weather from open-meteo.com; empty means off |
| `temperature_unit` | `celsius` | `celsius` or `fahrenheit` |
| `shelf_keep` | `false` | Keep shelf items after a restart (saved to `shelf.txt`) |

## Building

```
cargo build --release
```

The executable is `target\release\brim.exe`. `cargo test` runs the unit tests for the platform-independent core (animation, layout, themes, config, hotkeys, timer, formatting, the lyrics format and the weather and lyrics replies (with made-up sample data)) on any OS. GitHub Actions builds, lints and tests on Windows for every push and attaches `Brim.exe` to tagged releases.

## Privacy

Out of the box Brim makes no network requests. Two optional features do, each straight to the service named:

| Feature | Service | What it sends | When |
| --- | --- | --- | --- |
| Synced lyrics | lrclib.net | Title, artist, album and length of the song | When a song starts, unless it's cached or lyrics are off |
| Weather | open-meteo.com | The city you typed, then its coordinates | When the panel opens, at most every 30 minutes, only with a city set |

Everything else stays on your PC: settings, the log and the lyrics cache live in `%APPDATA%\Brim`; start with Windows uses the usual `HKCU\...\Run` entry.

## License

GPL-3.0-or-later. Brim is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version.
