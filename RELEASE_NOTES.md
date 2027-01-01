# Mystify 0.10.4

## What's new

- Spicetify extension importer & API compatibility (#238, Discussion #225): added a 1-click "Import from Spicetify" tool in Extensions that scans your Spicetify `Extensions` folder, checks each `.js` file for compatibility vs. browser DOM/React usage, and imports compatible scripts. Added a safe read-only `Spicetify.CosmosAsync.get(...)` bridge for music and listening Spotify Web API endpoints (behind `@permission library`, without sharing OAuth tokens), local `Mystify.stats`, and HTML-to-text cleanup in `Spicetify.PopupModal.display`.
- Lyrics provider selector, separate sizing & sidebar preview (#200, #228, #230, PR #206 by @zFra65): pick a preferred lyrics provider (`Auto` by default, or `Spotify`, `LRCLIB`, `lrc.red`, `LyricsPlus`) with automatic fallback; set separate text sizes for side-panel lyrics, full-screen lyrics, and romanization; and see a lyrics preview card in the Details sidebar.
- Clean UI toggles & customizable player bar (#232, #233, PR #211 by @zFra65, PR #213 by @jakg08-blip, PR #223 by @h0idp): added toggles under Settings -> Appearance to hide BPM, musical key, and audio quality in the player bar or move top-right utility icons into the profile menu; support for 1-8 customizable player bar buttons with responsive scaling; an opt-in spinning picture-disc cover style (`33 1/3 RPM`); and the "Open library" button in the folded sidebar.
- RAM, GPU & idle optimizations (PR #222 by @h0idp + idle trim): reduced frame work, playlist sorting overhead, canvas scaling cost, and idle RAM/GPU usage when minimized or occluded; stopped external cover videos from waking the GPU while unfocused, in Energy Saver, or with Reduce Motion enabled; and trimmed unused caches and mixer beat grids on idle.
- Bug fixes (#201, #202, #205, #214, #218, #226, #229, #237):
  - Fixed "Keep queue when changing playlists" (#229) so manually queued tracks survive playlist switches, single-track plays, and saved session resumes.
  - Added `spclient` Canvas protobuf fallback, Windows COM `RPC_E_CHANGED_MODE` handling, and Canvas diagnostics in `session.log` (#226).
  - Fixed Liquid Glass Listening History filter card clipping at 105% zoom (#218).
  - Fixed Windows `spotify:` links while playing and Default Apps link handling (PR #207 by @zFra65).
  - Fixed F11 fullscreen from a maximized window leaving a taskbar-sized bar at the bottom (PR #208 by @zFra65).
  - Brought fullscreen dynamic background colors to the main window (PR #209 by @zFra65).
  - Guarded seeks so stale seeks cannot offset the next song on skip or auto-advance (PR #220 by @h0idp).
  - Fixed CJK title overflow after font load and `.notdef` symbol fallback (PR #221 by @h0idp).
- Translations, bundled extension & packaging (PR #204 by @nolantw, PR #210 by @zFra65, PR #212 by @hasnainzxc, PR #216 by @omar-bakrr): added Traditional Chinese (`zh-tw`) UI translation and synced all 14 non-English language catalogs; added a macOS desktop widget and menu bar/notch queue & playlists; added Fedora RPM packaging and stable Rust 1.93 compatibility; and bundled the opt-in "Cat Jam Synced" extension.

## Downloads

| File | Use it to |
| --- | --- |
| `Mystify-0.10.4-Setup.exe` | Install Mystify on Windows 10 or 11 |
| `Mystify-0.10.4-Portable.exe` | Run Mystify without installing |
| `SHA256SUMS.txt` | Check the SHA-256 hash of each download |

The Windows builds are unsigned. Compare the SHA-256 hash of your download with its entry in `SHA256SUMS.txt` before running it.
