# PinkPelican

Fast search by title **and** lyrics/text across ProPresenter 7 library files (`.pro`, protobuf with embedded RTF).
A portable, standalone desktop app: Rust core + Tauri 2, plain HTML/CSS/JS UI (no bundler).

## Use

Run `PinkPelican.exe` (or the app for your OS). There is nothing to install and no other files are needed.
On first launch it asks for your ProPresenter library folder (the folder holding the `.pro` files, e.g. `Libraries`).

Settings are saved in `settings.json` **next to the app**, so the app and its settings can be moved or copied together.
Keep the app in a folder you can write to. On macOS the file sits beside the `.app`; for an AppImage, beside the `.AppImage`.

Requires the WebView2 runtime on Windows (included with Windows 11 and current Windows 10).

## Build

Prerequisites: Rust (stable), Node.js, and on Windows the Visual Studio C++ build tools.

```powershell
npm install
npm run dev        # development window
npm run release    # optimised build, then copies the app to dist/
```

`npm run build` alone leaves the executable at `src-tauri/target/release/`.

In development the app looks for a library in `PINKPELICAN_LIBRARY`, then `files/Libraries` next to the project,
and keeps its `settings.json` beside the debug executable in `src-tauri/target/debug/`.

## Layout

- `src-tauri/src/pro.rs`   schemaless protobuf reader (title, UUID, slide groups, RTF blobs)
- `src-tauri/src/rtf.rs`   RTF to plain text
- `src-tauri/src/text.rs`  normalisation (case, accents, punctuation), edit distance, match highlighting
- `src-tauri/src/index.rs` in-memory index, ranking, search, preview detail, typo correction
  (words missing from the library are replaced by the closest library word: 1 edit for 4-7
  letters, 2 for 8+, none for short words or anything with digits; the last word also matches
  as a prefix while typing)
- `src-tauri/src/watch.rs` folder watcher (debounced, coalesces bursts, ignores `._*` and `.DS_Store`)
- `src-tauri/src/lib.rs`   Tauri commands, portable settings, and the auto-reindex wiring (`index-updated` event)
- `ui/`                    the interface
- `scripts/dist.mjs`       copies the built app into `dist/`
- `src-tauri/examples/dump.rs` CLI: `cargo run --release --example dump -- <library> [query]`

## Not built yet

- Inserting a song into a ProPresenter service through its network API (unverified; see project notes).
- Code signing and macOS notarisation (unsigned apps trigger an OS warning on first run).

## CI

`.github/workflows/build.yml` builds the app for Windows, Linux and macOS on every push to `main`
and uploads each as a workflow artifact (`PinkPelican-windows`, `-linux`, `-macos`).
The macOS build is a bare unsigned executable, not a `.app` bundle.
