<p align="center"><img src="res/brim.png" width="96" alt="Brim icon"></p>

# Brim

A light, native edge dashboard for Windows 10 and 11, written in Rust.

Rest the mouse at the top middle of your screen, or press **Win+Alt+B**, and a panel pours out of the edge with what's playing, quick toggles, system stats and a few everyday tools. Move away and it tucks back in, hands its graphics memory back to Windows and goes quiet.

One small `.exe`. No installer, no runtime, no web view, and no network access at all.

## Credit

Brim is a ground-up Rust rewrite inspired by [Astraeus](https://github.com/Icetist/Astraeus) by **Icetist**, which is released under the GNU GPL v3. Brim has its own name, look and code, and is released under the same license (see [LICENSE](LICENSE)).

## What's in 0.1

- **The island.** A small pill at the top of the screen while music plays (or always, or never). Hover it and it grows into the full panel.
- **Now playing.** Cover art, title, artist and app, play/pause, previous, next and a seek bar. Works with anything that uses Windows' media controls: Spotify, browsers, Media Player, VLC and more.
- **Album look.** The panel picks up a soft tint and accent from the cover of what's playing (or use plain dark or light).
- **Quick toggles.** Wi-Fi, Bluetooth, keep-awake and a timer, plus a volume slider with mute. Scroll over the slider to nudge the volume.
- **System.** CPU with a one-minute sparkline, memory, free space on C:, uptime and battery.
- **Tools.** Lock, sleep, sign out, restart, shut down (the last three need a press-and-hold), keep-awake, a timer and settings.
- **Timer.** Click adds 5 minutes, right-click pauses, middle-click clears. It counts down in the pill and beeps when done.
- **Keyboard.** Win+Alt+B opens it; arrows or 1 to 4 switch pages, Space plays or pauses, Esc closes.
- **Multi-monitor.** Opens on the screen the mouse is on, at that screen's scale.
- **Tray icon** with Settings, Start with Windows, Open log and Exit.
- **Hides during fullscreen** games, videos and presentations.

## How it stays light

- Nothing is drawn unless something moves. When the panel is still, the app sleeps in Windows' message queue and uses no CPU.
- Animation frames are paced to the display (DwmFlush), and springs settle exactly, so the frame loop stops the moment motion ends.
- The Direct3D/Direct2D device is dropped a few seconds after the panel closes, and the driver is asked to trim its memory.
- While closed, Brim asks Windows for efficiency mode (EcoQoS) and trims its working set.
- Stats are sampled once a second only while the panel is open. Media, radios and config changes arrive as events, not polling.
- Media and radio calls run on their own thread, so a slow app never stutters the UI.
- Cover art is decoded at 256px at most, whatever size the app hands over.
- Release builds use LTO, a single codegen unit, `panic = abort` and are stripped.

## Compared with Astraeus

Kept and rebuilt: the edge panel with hover and shortcut, the pill, media controls and cover art, album colors, Wi-Fi and Bluetooth toggles, volume and mute, system stats, power tools with hold-to-confirm, keep-awake, timer, fullscreen hiding, tray menu, start with Windows, live-reloading config.

Left out on purpose: stock, sports, crypto and account widgets (they need keys and network calls), the auto-updater, and themes copied from other apps.

Planned next: synced lyrics view, the file shelf, weather and calendar, a volume mixer, a Bluetooth device list, brightness, a settings screen inside the panel, and side-edge placement.

New in Brim: a single surface that morphs from pill to panel, frame-rate independent springs, no network access at all, and a plain-text config file with comments.

## Settings

Brim writes `%APPDATA%\Brim\config.toml` the first time it runs, with a comment on every key. Save the file and changes apply straight away. Bad values fall back to their defaults and are noted in `%APPDATA%\Brim\brim.log`.

| Key | Default | What it does |
| --- | --- | --- |
| `panel_width`, `panel_height`, `corner_radius` | 720, 280, 28 | Size of the open panel in pixels at 100% scaling |
| `hover_width`, `hover_delay_ms`, `close_delay_ms` | 220, 90, 380 | The hover strip at the top edge, and how long to wait |
| `hotkey` | `Win+Alt+B` | Shortcut, like `Ctrl+Shift+Space`, or `off` |
| `island` | `media` | Pill: `media`, `always` or `off` |
| `look`, `accent` | `album`, `#5EEAD4` | `dark`, `light` or `album`, and the accent color |
| `screen` | `mouse` | `mouse` or `primary` |
| `reduce_motion` | `false` | Skip animations |
| `hide_on_fullscreen` | `true` | Stay away during fullscreen apps |
| `release_gpu_after_sec` | `6` | Free graphics memory this long after closing |
| `clock_24h` | `false` | 24-hour clock |
| `start_page` | `home` | `home`, `media`, `system` or `tools` |

## Building

```
cargo build --release
```

The executable is `target\release\brim.exe`. `cargo test` runs the unit tests for the platform-independent core (animation, layout, colors, config, hotkeys, timer, formatting) on any OS. GitHub Actions builds, lints and tests on Windows for every push and attaches `Brim.exe` to tagged releases.

## Privacy

Brim makes no network requests. It reads Windows' media sessions, radio states, volume and system counters on your PC. Settings and the log live in `%APPDATA%\Brim`; start with Windows uses the usual `HKCU\...\Run` entry.

## License

GPL-3.0-or-later. Brim is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version.
