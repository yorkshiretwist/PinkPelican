# PinkPelican

**Find any ProPresenter song, prayer or reading in a second, by its title or by a line from it.**

Can't remember what a song is called, but you know a line from the chorus? Type it in and PinkPelican shows
every matching item in your ProPresenter 7 library, with the matching words highlighted and the slides they
appear on.

![PinkPelican searching for "praise the father"](docs/screenshot.png)

## What it does

- **Searches titles and lyrics together.** No need to remember the exact name.
- **Forgives typos.** "amazng grace" still finds Amazing Grace.
- **Shows a preview.** Click a result to read its slides and see exactly where your words appear.
- **Filters by library folder.** Use the tabs (Songs, Prayers, Bible Reading and so on) to narrow things down.
- **Stays up to date.** When you add or change songs in ProPresenter, PinkPelican notices and refreshes itself.
- **Is read-only.** It only reads your library and never changes your ProPresenter files.
- **Needs no installation.** It is a single small program that runs on Windows, macOS and Linux.

## Getting started

1. **Download the app for your computer** from the latest build on the
   [Actions page](../../actions/workflows/build.yml) (open the newest run and download
   `PinkPelican-windows`, `PinkPelican-macos` or `PinkPelican-linux` from the Artifacts section).
2. **Unzip it** into a folder you can write to, such as your Documents folder.
3. **Open it.** On Windows, double-click `PinkPelican.exe`.
4. **Pick your library.** The first time, PinkPelican asks for your ProPresenter library folder: the folder that
   contains your `.pro` files (usually called `Libraries`). Choose it once and you're done.
5. **Start typing.** Press **Ctrl + K** at any time to jump back to the search box.

### Good to know

- Your settings are saved in a small file called `settings.json` next to the app. To move PinkPelican to another
  computer, copy the app and that file together.
- Windows needs the WebView2 runtime. It is already included with Windows 11 and up-to-date Windows 10.
- The app is not yet code-signed, so Windows or macOS may show a "unknown publisher" warning the first time you
  open it. If you got it from this project's page, it is safe to choose "Run anyway" (Windows) or to open it
  from right-click, Open (macOS).

### Settings

Click the gear icon in the top right to change the library folder, switch between dark and light themes, make the
text bigger, or turn typo-forgiveness, accent-ignoring and automatic refresh on or off.

## Not available yet

- Sending a song straight into a ProPresenter service from PinkPelican.
- A signed, notarised build, which would remove the first-run warning.

---

## For developers

PinkPelican is a Rust core with a [Tauri 2](https://tauri.app) shell and a plain HTML/CSS/JS interface (no bundler).
It reads `.pro` files directly (protobuf with embedded RTF).

### Build

Prerequisites: Rust (stable), Node.js, and on Windows the Visual Studio C++ build tools.

```powershell
npm install
npm run dev        # development window
npm run release    # optimised build, then copies the app to dist/
```

`npm run build` alone leaves the executable at `src-tauri/target/release/`.

In development the app looks for a library in `PINKPELICAN_LIBRARY`, then `files/Libraries` next to the project,
and keeps its `settings.json` beside the debug executable in `src-tauri/target/debug/`.

### Layout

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

### CI

`.github/workflows/build.yml` builds the app for Windows, Linux and macOS on every push to `main`
and uploads each as a workflow artifact (`PinkPelican-windows`, `-linux`, `-macos`).
The macOS build is a bare unsigned executable, not a `.app` bundle.
