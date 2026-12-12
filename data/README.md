# Doremon Mascot Data & Sounds

All mascot dialogue and bell audio run **100% offline** from local files.

## Editing Mascot Lines

- **Mild (default):** `data/mascot_lines.json`
- **Spicy mode:** `data/mascot_lines_spicy.json`

At runtime, `doremon-files` checks for a `data/` folder next to `doremon-files.exe` (or in the current working directory) first, falling back to the bundled JSON files if none is found on disk.

### Categories
- `click`, `idle`, `toggle_on`, `toggle_off`, `drive_full`, `drive_empty`, `delete`, `empty_folder`, `loading_slow`, `error`, `rapid_click`
- `drive_full` and `drive_empty` support `{drive}` and `{pct}` placeholders.
- `per_toggle` maps Quick Setup setting IDs (`open_folders`, `catch_explorer`, `dock`, `hyperglass`, `open_archives`, `start_with_windows`, `admin_features`) to `{ "on": [...], "off": [...] }` arrays.

## Customizing the Bell Sound

Place a custom `bell_ting.mp3` or `bell_ting.wav` in `data/sounds/` next to the executable (or in `assests/bell_ting.mp3` when building from source).
- The sound engine generates 4 pitch-shifted variations (`0.95×` to `1.15×`), caps concurrent voices at 3, and defaults to 30% volume.
- If no sound file can be decoded, it automatically falls back to a synthesized dual-tone bell (`1200 Hz` + `2400 Hz` with exponential decay).
