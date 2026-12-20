# Brim 1.0 plan

A brief for the Claude Code session that builds Brim 1.0 on Abdallah's Windows laptop.

## Ground rules

- **Repo:** `iHakawaTi/brim` (private), branch `main`. GitHub Actions builds, lints (`clippy -D warnings`) and tests on Windows for every push.
- **Commits:** only as Abdallah: `git config user.name "Abdallah El-Hakawati"` and `git config user.email "165614371+iHakawaTi@users.noreply.github.com"`. No Claude or co-author lines in commits or PRs.
- **License:** GPL-3.0-or-later, crediting Icetist's Astraeus as the inspiration. Brim keeps its own name, look and code. Don't copy another app's art, icons, themes or text.
- **Windows only:** 10 and 11.
- **Light above all:** his words about 0.2 were "very efficient like i want". Guardrails:
  - Closed: about 0% CPU and no timers, except ones that are needed and can be batched.
  - Memory: under ~15 MB closed and under ~40 MB open (Task Manager, private working set).
  - Drawing: only while something changes. A comparable Windows island app was reported to use about half a core at idle because it repainted every frame, so check this with Task Manager after every feature.
- **Calm and premium:** no bouncy motion; every button has a hover tip; settings are reachable in one place only (the Settings page; the tray opens that same page).
- **Laptop:** 16 cores, RTX 3060 plus Intel UHD, two monitors at 1920×1080, 60 Hz and 120 Hz.

## Where the code is

- `src/core/` is plain Rust with unit tests (`cargo test`): animation springs, layout, themes, config, hotkeys, timer, formatting, lyrics, weather, shelf.
- `src/win/` is the Windows layer:
  - `app.rs`: windows, state machine, input and rendering
  - `gfx.rs`: Direct3D 11, Direct2D and DirectComposition
  - `draw.rs`: painter, tooltips, cards
  - `pages.rs`: each page and its hover tips
  - `winrt.rs`: media sessions and radios
  - `web.rs`: WinHTTP lookups for lyrics and weather
  - `mixer.rs`, `shelf.rs` (OLE drag and drop), `sys.rs`, `tray.rs`
- **Conventions:**
  - New logic goes in `core/` with tests; `win/` only calls Windows.
  - Anything that can block runs on a worker thread and posts a message.
  - Hover and press fades go in the `anims` map.
  - A new clickable thing gets a `Hit` variant plus a line in `pages::tip()`.

## Start by checking 0.4 on the real machine

1. Build: `cargo build --release`, then run `target\release\brim.exe`.
2. **Glass:** Smoke and Frost should be see-through with smooth edges and never black.
3. **Quit:** Exit in the tray should end the process every time (it now calls TerminateProcess after cleanup).
4. **Basics:**
   - Hover tips appear after about half a second.
   - Keep awake: while it's on, `powercfg /requests` lists Brim under DISPLAY and SYSTEM.
   - On Home, the clock and the weather don't overlap.
5. **Two monitors:** the panel opens on the screen with the mouse, at that screen's scale, and the strip works on both.
6. **Shelf:** drop in and drag out, using Explorer, the Desktop and a chat app.

Fix whatever fails here before starting on new features.

## New features, in priority order

Features from comparable apps that fit Brim, each in Brim's own design:

1. **Live activities in the pill.** The pill widens briefly to show what just happened, then settles back.
   - **Animation:** a calm spring with no overshoot. Resize the window only at the start and end of a peek, not every frame.
   - **Volume and mute:** an icon and a bar for about 1.5 s. Use `IAudioEndpointVolumeCallback` (`#[implement]`, as in `shelf.rs`); it's event-driven, so no polling. Add a setting, on by default.
   - **Charging:** "Charging 64%" or "On battery", once at 20% and once at 10%. Use `WM_POWERBROADCAST` / `PBT_APMPOWERSTATUSCHANGE` on the host window.
   - **Song change:** the title and artist for about 2.5 s, only while the pill is already showing.
   - **Timer and focus phases:** a countdown, plus a short "Break" or "Focus" peek when the phase changes.
2. **Brightness slider (laptop screen).**
   - Read and set it through WMI (`root\wmi`, `WmiMonitorBrightness` / `WmiMonitorBrightnessMethods`) on a worker thread.
   - Show it on Home under the volume slider only if WMI reports a brightness level, so desktop monitors don't get a slider that does nothing.
   - The brightness keys can trigger a pill peek: a WMI event, or a re-read after the brightness keys.
3. **Focus sessions.** A Focus tile on Tools runs 25 minutes of focus, then a 5-minute break, repeating until stopped.
   - The pill shows the phase and the time left.
   - A soft sound plays at each change; it can be turned off.
   - The phase logic goes in `core/timer.rs`, with tests.
4. **Month calendar.** Clicking the date on Home opens a small month view with today marked and arrows to change month.
   - Local only, with no accounts.
   - The month grid maths goes in `core` with tests.
   - `.ics` import can wait until after 1.0.
5. **Network speed.**
   - Download and upload speed with a sparkline on the System page, from `GetIfTable2` deltas.
   - Sample only while that page is showing.
6. **Camera and mic in use.**
   - A small dot in the pill while an app uses the camera or microphone.
   - Watch Windows' CapabilityAccessManager consent-store keys with `RegNotifyChangeKeyValue`, which is event-driven. An app is in use when its `LastUsedTimeStop` is 0.
   - Add a setting, on by default.
7. **Quick note.**
   - One short note on Home, edited like the weather city field.
   - Saved to `%APPDATA%\Brim\note.txt`.
8. **Recent clips (opt-in, off by default).**
   - The last 10 copied texts as a section on the Shelf, kept in memory only.
   - Use `AddClipboardFormatListener`.

Left out on purpose:
- **Notifications:** reading them needs a packaged app.
- **Accounts, uploads, file conversion:** they need network and keys.
- **Playful effects:** not calm.

## Premium polish

- **Opening:**
  - The panel content grows from 98% to 100% around the top centre while it fades in.
  - The rail comes slightly before the cards.
  - Derive both from the open spring with `dc.SetTransform`, so it costs no extra frames.
- **Album glow:** a soft radial gradient in the cover's average color behind the now-playing card and the Media page. It's drawn once, not animated.
- **Steady digits:** use tabular figures (DirectWrite `tnum`) for the clock, timers and percentages so digits don't shift as they change.
- **Pill finish:** a hairline edge and a faint top-to-bottom gradient, matching the panel.
- **Settings additions:**
  - A row of six curated accent colors for Album when nothing plays
  - Panel size: Compact, Standard or Large
- **First run:** one small welcome card the first time the panel opens, with how to open it, the shortcut and dragging files to the shelf. Remember it with a marker file.
- **Spacing:** an 8-pixel spacing grid; card corners 16 to 22 and buttons fully rounded.
- **Motion:** keep it calm. Nothing overshoots, page slides stay under 8 px, and Reduce motion turns everything off.

## Finish

1. **Before every push:**
   - `cargo fmt`
   - `cargo clippy --release -- -D warnings`
   - `cargo test`
   - Check Task Manager against the limits under Ground rules.
2. **Docs:** update `README.md`: features, settings table, and privacy (any new network use, though none of the above needs any).
3. **Release:** bump to `1.0.0` in `Cargo.toml`, `res/brim.rc` and `res/brim.manifest`, then push a `v1.0.0` tag. The workflow attaches `Brim.exe` and its SHA-256 to a GitHub release.
